//! Product funnel event collection.
//!
//! The admin metrics only expose aggregate counts, which cannot answer
//! "where do visitors drop off?". This endpoint accepts small batches of
//! client-side funnel events (home_viewed, room_joined, ...) and stores
//! them for the admin dashboard funnel view.
//!
//! Abuse considerations: the endpoint is public because the first funnel
//! steps happen before any account exists. Writes are bounded by a strict
//! event-name whitelist, batch size cap, and field length truncation, so
//! a malicious client can only waste a bounded amount of storage per
//! request, comparable to the public guest-creation endpoint.

use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::auth::OptionalUser;
use crate::state::AppState;

/// Whitelist of accepted event names. Anything else is dropped silently:
/// the funnel is a fixed product decision, not a free-form analytics sink.
const ALLOWED_EVENTS: &[&str] = &[
    "home_viewed",
    "room_card_clicked",
    "guest_created",
    "room_joined",
    "room_join_failed",
    "audio_unlocked",
    "first_answer_submitted",
    "first_correct_answer",
    "round_completed",
    "register_started",
    "register_completed",
    "premium_clicked",
    "checkout_completed",
    "room_created",
    "first_room_started",
];

const MAX_BATCH: usize = 20;

#[derive(Deserialize)]
pub struct EventIn {
    event: String,
    visitor_id: String,
    session_id: Option<String>,
    utm_source: Option<String>,
    utm_medium: Option<String>,
    utm_campaign: Option<String>,
    properties: Option<Value>,
}

#[derive(Deserialize)]
pub struct Batch {
    events: Vec<EventIn>,
}

fn truncate(s: &str, max: usize) -> String {
    s.chars().take(max).collect()
}

pub async fn collect(
    State(state): State<AppState>,
    OptionalUser(user): OptionalUser,
    headers: axum::http::HeaderMap,
    axum::extract::ConnectInfo(addr): axum::extract::ConnectInfo<std::net::SocketAddr>,
    Json(batch): Json<Batch>,
) -> Response {
    // Bounded storage abuse is already guaranteed per request (whitelist,
    // batch cap, truncation), but without a rate cap a bot can still insert
    // 20 rows per request forever. Legit clients flush at most one small
    // batch every few seconds per tab, so 60/min/IP leaves huge headroom
    // even for a shared venue WiFi during onboarding spikes.
    let ip = crate::auth_session::client_ip(&headers, &addr.ip().to_string());
    if state
        .events_rate
        .retry_after(&format!("events|{ip}"), 60, 60)
        .is_some()
    {
        // 202 like a normal drop: analytics must never surface errors to
        // the client, and the spammer learns nothing.
        return (StatusCode::ACCEPTED, Json(json!({"accepted": 0}))).into_response();
    }
    let mut accepted = 0usize;
    for ev in batch.events.iter().take(MAX_BATCH) {
        if !ALLOWED_EVENTS.contains(&ev.event.as_str()) {
            continue;
        }
        if ev.visitor_id.is_empty() || ev.visitor_id.len() > 64 {
            continue;
        }
        // Properties are capped in size: a small JSON bag (room slug,
        // answer correctness), never a payload vector.
        let props = ev
            .properties
            .clone()
            .unwrap_or_else(|| json!({}));
        let props = if props.to_string().len() > 1024 {
            json!({})
        } else {
            props
        };
        let r = sqlx::query(
            "INSERT INTO funnel_events \
             (event, visitor_id, user_id, session_id, utm_source, utm_medium, utm_campaign, properties) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
        )
        .bind(&ev.event)
        .bind(truncate(&ev.visitor_id, 64))
        .bind(user.as_ref().map(|u| u.id))
        .bind(ev.session_id.as_deref().map(|s| truncate(s, 64)))
        .bind(ev.utm_source.as_deref().map(|s| truncate(s, 128)))
        .bind(ev.utm_medium.as_deref().map(|s| truncate(s, 128)))
        .bind(ev.utm_campaign.as_deref().map(|s| truncate(s, 128)))
        .bind(&props)
        .execute(&state.pool)
        .await;
        if r.is_ok() {
            accepted += 1;
        }
    }
    // Always 202: the client must not retry on validation drops, and
    // probing which names are accepted is harmless anyway.
    (StatusCode::ACCEPTED, Json(json!({"accepted": accepted}))).into_response()
}

/// Conversion rates per funnel step for the admin dashboard, over a
/// sliding window. Counts are distinct visitors, not raw rows: a user
/// who reloads the home page twice is one person in the funnel.
pub async fn funnel_stats(pool: &sqlx::PgPool, days: i64) -> Value {
    let rows = sqlx::query_as::<_, (String, i64)>(
        "SELECT event, COUNT(DISTINCT visitor_id) \
         FROM funnel_events \
         WHERE created_at > NOW() - make_interval(days => $1) \
         GROUP BY event",
    )
    .bind(days as i32)
    .fetch_all(pool)
    .await
    .unwrap_or_default();
    let by_step: serde_json::Map<String, Value> = rows
        .into_iter()
        .map(|(e, n)| (e, json!(n)))
        .collect();

    let sources = sqlx::query_as::<_, (Option<String>, i64)>(
        "SELECT utm_source, COUNT(DISTINCT visitor_id) \
         FROM funnel_events \
         WHERE created_at > NOW() - make_interval(days => $1) \
           AND utm_source IS NOT NULL \
         GROUP BY utm_source ORDER BY 2 DESC LIMIT 10",
    )
    .bind(days as i32)
    .fetch_all(pool)
    .await
    .unwrap_or_default();
    let by_source: Vec<Value> = sources
        .into_iter()
        .map(|(s, n)| json!({"source": s.unwrap_or_default(), "visitors": n}))
        .collect();

    json!({
        "steps": Value::Object(by_step),
        "sources": by_source,
    })
}
