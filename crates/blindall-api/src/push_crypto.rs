//! Pure-Rust web push wire format: VAPID (ES256 JWT, RFC 8292) and payload
//! encryption (RFC 8291 key derivation over RFC 8188 aes128gcm content
//! coding). Implemented directly instead of pulling the `web-push` crate
//! because its ece backend hard-depends on OpenSSL, which the Windows dev
//! hosts cannot build; p256/aes-gcm/hkdf are portable everywhere.

use base64ct::{Base64UrlUnpadded, Encoding};

pub struct VapidKeys {
    pub private: [u8; 32],
    /// Uncompressed SEC1 point (65 bytes), what browsers subscribe with.
    pub public: Vec<u8>,
}

impl VapidKeys {
    pub fn from_base64_private(b64: &str) -> Option<Self> {
        let raw = Base64UrlUnpadded::decode_vec(b64).ok()?;
        let private: [u8; 32] = raw.as_slice().try_into().ok()?;
        let secret = p256::SecretKey::from_slice(&private).ok()?;
        let public = secret.public_key();
        use p256::elliptic_curve::sec1::ToEncodedPoint;
        let point = public.to_encoded_point(false);
        Some(Self {
            private,
            public: point.as_bytes().to_vec(),
        })
    }

    pub fn public_base64(&self) -> String {
        Base64UrlUnpadded::encode_string(&self.public)
    }
}

/// ES256-sign a VAPID JWT for `aud` (push service origin). Signature is
/// the JWS raw r||s form, not the ASN.1/DER one.
pub fn vapid_jwt(keys: &VapidKeys, aud: &str, contact: &str) -> Option<String> {
    use p256::ecdsa::signature::Signer;
    let signing = p256::ecdsa::SigningKey::from_slice(&keys.private).ok()?;
    let header = Base64UrlUnpadded::encode_string(br#"{"typ":"JWT","alg":"ES256"}"#);
    let exp = (chrono::Utc::now() + chrono::Duration::hours(12)).timestamp();
    let claims = format!(r#"{{"aud":"{aud}","exp":{exp},"sub":"{contact}"}}"#);
    let payload = Base64UrlUnpadded::encode_string(claims.as_bytes());
    let signing_input = format!("{header}.{payload}");
    let sig: p256::ecdsa::Signature = signing.sign(signing_input.as_bytes());
    let sig_b64 = Base64UrlUnpadded::encode_string(&sig.to_bytes());
    Some(format!("{signing_input}.{sig_b64}"))
}

/// Origin (scheme + host[:port]) of a push endpoint, the VAPID aud claim.
pub fn endpoint_origin(endpoint: &str) -> String {
    let rest = endpoint.strip_prefix("https://").unwrap_or(endpoint);
    match rest.find('/') {
        Some(i) => format!("https://{}", &rest[..i]),
        None => format!("https://{rest}"),
    }
}

/// Encrypt `plaintext` for one subscription per RFC 8291 + RFC 8188
/// (aes128gcm single record). Returns the full body including the salt,
/// record size and ephemeral public key header block.
pub fn encrypt_payload(p256dh_b64: &str, auth_b64: &str, plaintext: &[u8]) -> Option<Vec<u8>> {
    let mut rng = rand::rng();
    use rand::Rng;
    let mut as_priv_bytes = [0u8; 32];
    loop {
        rng.fill(&mut as_priv_bytes);
        if p256::SecretKey::from_slice(&as_priv_bytes).is_ok() {
            break;
        }
    }
    let mut salt = [0u8; 16];
    rng.fill(&mut salt);
    encrypt_payload_with(p256dh_b64, auth_b64, plaintext, &as_priv_bytes, &salt)
}

/// Deterministic core, split out so the RFC 8291 example vector can be
/// reproduced exactly in tests.
fn encrypt_payload_with(
    p256dh_b64: &str,
    auth_b64: &str,
    plaintext: &[u8],
    as_priv_bytes: &[u8; 32],
    salt: &[u8; 16],
) -> Option<Vec<u8>> {
    use aes_gcm::aead::{Aead, KeyInit};
    use hkdf::Hkdf;
    use p256::elliptic_curve::sec1::ToEncodedPoint;
    use sha2::Sha256;

    let ua_pub_bytes = Base64UrlUnpadded::decode_vec(p256dh_b64).ok()?;
    let auth = Base64UrlUnpadded::decode_vec(auth_b64).ok()?;
    let ua_public = p256::PublicKey::from_sec1_bytes(&ua_pub_bytes).ok()?;
    let as_secret = p256::SecretKey::from_slice(as_priv_bytes).ok()?;
    let as_public_bytes = as_secret.public_key().to_encoded_point(false);
    let as_public_bytes = as_public_bytes.as_bytes();

    // RFC 8291 section 3.3: ECDH, then auth-secret-keyed HKDF into the IKM.
    let shared = p256::ecdh::diffie_hellman(
        as_secret.to_nonzero_scalar(),
        ua_public.as_affine(),
    );
    let ecdh_secret = shared.raw_secret_bytes();
    let hk = Hkdf::<Sha256>::new(Some(&auth), ecdh_secret.as_slice());
    let mut key_info = b"WebPush: info\x00".to_vec();
    key_info.extend_from_slice(&ua_pub_bytes);
    key_info.extend_from_slice(as_public_bytes);
    let mut ikm = [0u8; 32];
    hk.expand(&key_info, &mut ikm).ok()?;

    // RFC 8188 section 2.3: salt-keyed HKDF into CEK and nonce.
    let hk = Hkdf::<Sha256>::new(Some(salt), &ikm);
    let mut cek = [0u8; 16];
    hk.expand(b"Content-Encoding: aes128gcm\x00", &mut cek).ok()?;
    let mut nonce = [0u8; 12];
    hk.expand(b"Content-Encoding: nonce\x00", &mut nonce).ok()?;

    // Single final record: data then the 0x02 delimiter, no padding needed.
    let mut record = plaintext.to_vec();
    record.push(0x02);
    let cipher = aes_gcm::Aes128Gcm::new_from_slice(&cek).ok()?;
    let ciphertext = cipher
        .encrypt(aes_gcm::Nonce::from_slice(&nonce), record.as_ref())
        .ok()?;

    // Body header block: salt | rs (u32 BE) | keyid len | sender public key.
    let mut body = Vec::with_capacity(16 + 4 + 1 + as_public_bytes.len() + ciphertext.len());
    body.extend_from_slice(salt);
    body.extend_from_slice(&4096u32.to_be_bytes());
    body.push(as_public_bytes.len() as u8);
    body.extend_from_slice(as_public_bytes);
    body.extend_from_slice(&ciphertext);
    Some(body)
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64ct::{Base64UrlUnpadded, Encoding};

    /// RFC 8291 section 5 worked example: exact keys, salt drawn from the
    /// published body, ciphertext must match byte for byte.
    #[test]
    fn rfc8291_example_vector() {
        let ua_pub = "BCVxsr7N_eNgVRqvHtD0zTZsEc6-VV-JvLexhqUzORcxaOzi6-AYWXvTBHm4bjyPjs7Vd8pZGH6SRpkNtoIAiw4";
        let auth = "BTBZMqHH6r4Tts7J_aSIgg";
        let as_priv_b64 = "yfWPiYE-n46HLnH0KqZOF1fJJU3MYrct3AELtAQ-oRw";
        let expected_b64 = concat!(
            "DGv6ra1nlYgDCS1FRnbzlwAAEABBBP4z9KsN6nGRTbVYI_c7VJSPQTBtkgcy27ml",
            "mlMoZIIgDll6e3vCYLocInmYWAmS6TlzAC8wEqKK6PBru3jl7A_yl95bQpu6cVPT",
            "pK4Mqgkf1CXztLVBSt2Ks3oZwbuwXPXLWyouBWLVWGNWQexSgSxsj_Qulcy4a-fN",
        );
        let expected = Base64UrlUnpadded::decode_vec(expected_b64).unwrap();
        let salt: [u8; 16] = expected[..16].try_into().unwrap();
        let mut as_priv = [0u8; 32];
        as_priv.copy_from_slice(&Base64UrlUnpadded::decode_vec(as_priv_b64).unwrap());

        let body = encrypt_payload_with(
            &ua_pub,
            auth,
            b"When I grow up, I want to be a watermelon",
            &as_priv,
            &salt,
        )
        .expect("encryption succeeds");
        assert_eq!(
            Base64UrlUnpadded::encode_string(&body),
            expected_b64,
            "RFC 8291 vector mismatch"
        );
    }
}
