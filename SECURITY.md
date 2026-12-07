# Security policy

## Reporting a vulnerability

Please do not open public issues for security vulnerabilities.
Report them privately via GitHub's private vulnerability reporting
(Security tab, "Report a vulnerability") or by contacting the maintainer
through the contact form at https://blindallmusic.clerely.fr/contact.

We aim to acknowledge reports within 72 hours and to ship a fix within
a week for confirmed issues.

## Scope

The production service is https://blindallmusic.clerely.fr. Do not run
active scans or tests against production without explicit permission.

## Security posture summary (as of December 2026)

Application layer:

- Passwords hashed with bcrypt; API tokens are 40-char random strings
  stored SHA-256-hashed in the database (Laravel Sanctum style `id|plain`
  format), never in plaintext.
- Password reset tokens are HMAC-hashed at rest, single-use, expiring,
  and the forgot-password endpoint never reveals whether an email is
  registered.
- WebSocket authentication uses single-use 60-second tickets obtained
  through an authenticated POST: no bearer tokens in URLs.
- Rate limiting on login, guest creation (venue-WiFi aware), registration,
  password reset, chat, contact, suggestions, presence, answer checks and
  the public funnel-events endpoint.
- Stripe webhooks verified with constant-time HMAC comparison and a
  5-minute timestamp tolerance; verification fails closed when the secret
  is missing.
- Uploads are size-capped, decoded and re-encoded to WebP server-side
  (polyglot payloads do not survive), stored under UUID names.
- All SQL is parameterized; the rare dynamic query fragments interpolate
  compile-time constants only.
- Admin and moderation endpoints are gated server-side on every handler.
- OAuth state parameter verified on callback.

HTTP hardening:

- Content-Security-Policy (default-src 'self', no third-party scripts),
  X-Frame-Options DENY / frame-ancestors 'none', X-Content-Type-Options
  nosniff, Referrer-Policy strict-origin-when-cross-origin,
  Permissions-Policy disabling camera/microphone/geolocation,
  Strict-Transport-Security max-age=31536000.
- Query strings are never written to request logs.

Infrastructure:

- PostgreSQL and Redis bind to 127.0.0.1 inside the host; only the web
  container is exposed, behind Traefik-terminated TLS.
- Production secrets live only on the VPS and in GitHub Actions secrets;
  no secrets in the repository or its history (verified by full-history
  scan). GitHub secret scanning and push protection are enabled.
- The main branch is protected against force pushes and deletions.
