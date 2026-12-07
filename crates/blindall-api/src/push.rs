//! Web push notifications (VAPID). One reminder per day at most, sent in
//! the late afternoon (Europe) to subscribers who have not answered any
//! daily question yet. The copy leads with the streak, the strongest
//! retention hook the product has.

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use chrono::Timelike;
use serde_json::json;

use crate::auth::CurrentUser;
use crate::state::AppState;

/// Public VAPID key the browser needs to subscribe, safe to expose by
/// design (only the private key signs).
pub async fn vapid_key(State(state): State<AppState>) -> Response {
    match &state.vapid_public_key {
        Some(k) => Json(json!({ "public_key": k })).into_response(),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

pub async fn subscribe(
    State(state): State<AppState>,
    CurrentUser(user): CurrentUser,
    headers: axum::http::HeaderMap,
    Json(body): Json<serde_json::Value>,
) -> Response {
    let endpoint = body["endpoint"].as_str().unwrap_or("");
    let p256dh = body["keys"]["p256dh"].as_str().unwrap_or("");
    let auth = body["keys"]["auth"].as_str().unwrap_or("");
    if endpoint.len() < 16 || endpoint.len() > 512 || !endpoint.starts_with("https://")
        || p256dh.is_empty() || p256dh.len() > 256
        || auth.is_empty() || auth.len() > 256
    {
        return StatusCode::UNPROCESSABLE_ENTITY.into_response();
    }
    let ua = headers
        .get(axum::http::header::USER_AGENT)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .chars()
        .take(256)
        .collect::<String>();
    match state
        .push
        .upsert(user.id, endpoint, p256dh, auth, &ua)
        .await
    {
        Ok(()) => StatusCode::CREATED.into_response(),
        Err(e) => {
            tracing::warn!(error = %e, "push subscribe failed");
            StatusCode::INTERNAL_SERVER_ERROR.into_response()
        }
    }
}

pub async fn unsubscribe(
    State(state): State<AppState>,
    CurrentUser(user): CurrentUser,
    Json(body): Json<serde_json::Value>,
) -> Response {
    let endpoint = body["endpoint"].as_str().unwrap_or("");
    let _ = state.push.delete_for_user(user.id, endpoint).await;
    StatusCode::NO_CONTENT.into_response()
}

/// Sender half, constructed once in main and handed to the sweeper. Kept
/// out of AppState because only the hourly sweep uses it.
#[derive(Clone)]
pub struct PushSender {
    pub repo: blindall_db::PushRepo,
    pub http: reqwest::Client,
    pub vapid_private_key: String,
    /// VAPID "sub" claim, a contact the push services can reach out to.
    pub contact: String,
}

impl PushSender {
    pub fn from_env(repo: blindall_db::PushRepo, http: reqwest::Client) -> Option<Self> {
        let key = std::env::var("VAPID_PRIVATE_KEY").ok().filter(|k| !k.is_empty())?;
        let contact = std::env::var("VAPID_CONTACT")
            .ok()
            .filter(|c| !c.is_empty())
            .unwrap_or_else(|| "mailto:contact@blindallmusic.clerely.fr".into());
        Some(Self {
            repo,
            http,
            vapid_private_key: key,
            contact,
        })
    }

    /// Daily-reminder pass: everyone subscribed who has not played today
    /// and has not been notified yet. One sweep per hour is enough, the
    /// per-day budget is enforced by last_notified_on regardless.
    pub async fn send_daily_reminders(&self) {
        // Before mid-afternoon UTC the day is still young, players have
        // evenings to play: nagging early trains them to ignore pushes.
        let now = chrono::Utc::now();
        if now.hour() < 15 {
            return;
        }
        let today = now.date_naive();
        let due = match self.repo.due_for_reminder(today).await {
            Ok(d) => d,
            Err(e) => {
                tracing::warn!(error = %e, "push: due_for_reminder failed");
                return;
            }
        };
        if due.is_empty() {
            return;
        }
        let keys = match crate::push_crypto::VapidKeys::from_base64_private(
            &self.vapid_private_key,
        ) {
            Some(k) => k,
            None => {
                tracing::warn!("push: invalid VAPID private key");
                return;
            }
        };
        let payload = json!({
            "title": "Blind'All Music",
            "body": "Ton daily t'attend, ne laisse pas ta série s'arrêter !",
            "url": "/daily",
            "icon": "/favicon-192x192.png",
        })
        .to_string();
        let mut sent = 0u32;
        for sub in due {
            let Some(body) =
                crate::push_crypto::encrypt_payload(&sub.p256dh, &sub.auth, payload.as_bytes())
            else {
                tracing::debug!("push: payload encryption failed");
                continue;
            };
            let aud = crate::push_crypto::endpoint_origin(&sub.endpoint);
            let Some(jwt) = crate::push_crypto::vapid_jwt(&keys, &aud, &self.contact) else {
                continue;
            };
            let authz = format!("vapid t={jwt}, k={}", keys.public_base64());
            let result = self
                .http
                .post(&sub.endpoint)
                .header("TTL", "43200")
                .header("Content-Encoding", "aes128gcm")
                .header("Authorization", authz)
                .header(reqwest::header::CONTENT_TYPE, "application/octet-stream")
                .body(body)
                .send()
                .await;
            match result {
                Ok(resp) if resp.status().is_success() => {
                    sent += 1;
                    let _ = self.repo.mark_notified(sub.id, today).await;
                }
                Ok(resp) if resp.status().as_u16() == 404 || resp.status().as_u16() == 410 => {
                    // Endpoint is dead (uninstalled, expired), drop it so we
                    // stop paying send attempts for it.
                    let _ = self.repo.delete_endpoint(&sub.endpoint).await;
                }
                Ok(resp) => {
                    tracing::debug!(status = %resp.status(), "push: service rejected a send");
                }
                Err(e) => {
                    tracing::debug!(error = %e, "push: send failed");
                }
            }
        }
        if sent > 0 {
            tracing::info!(sent, "push: daily reminders sent");
        }
    }
}

