//! Product funnel tracking.
//!
//! Events are buffered in memory and flushed in small batches, so a
//! tracking call never adds a request waterfall to the user interaction
//! it measures. Failures are dropped silently: analytics must never
//! degrade the product itself.
//!
//! Identity model: a random `visitor_id` persists in localStorage across
//! sessions, a `session_id` lives in sessionStorage per tab. The backend
//! attaches `user_id` from the bearer token when one exists, which is
//! what lets the funnel follow a visitor through guest creation and
//! registration.
//!
//! Attribution: the first UTM parameters ever seen are persisted
//! (first-touch attribution) and sent with every event, so conversion
//! rates can be broken down by acquisition source.

use serde_json::{json, Value};
use std::cell::RefCell;
use wasm_bindgen::JsCast;

const VISITOR_KEY: &str = "blindall_visitor_id";
const SESSION_KEY: &str = "blindall_session_id";
const UTM_KEY: &str = "blindall_utm";
const FLUSH_INTERVAL_MS: u32 = 8_000;
const FLUSH_THRESHOLD: usize = 8;

thread_local! {
    static BUFFER: RefCell<Vec<Value>> = const { RefCell::new(Vec::new()) };
}

fn storage() -> Option<web_sys::Storage> {
    web_sys::window()?.local_storage().ok()?
}

fn session_storage() -> Option<web_sys::Storage> {
    web_sys::window()?.session_storage().ok()?
}

fn random_id() -> String {
    // Math.random is not cryptographic, it does not need to be: the id is
    // a correlation key for funnel counts, not a secret.
    let mut out = String::with_capacity(32);
    for _ in 0..32 {
        let n = (js_sys::Math::random() * 16.0) as u32;
        out.push(char::from_digit(n, 16).unwrap_or('0'));
    }
    out
}

pub fn visitor_id() -> String {
    if let Some(s) = storage() {
        if let Ok(Some(v)) = s.get_item(VISITOR_KEY) {
            return v;
        }
        let v = random_id();
        let _ = s.set_item(VISITOR_KEY, &v);
        return v;
    }
    random_id()
}

fn session_id() -> String {
    if let Some(s) = session_storage() {
        if let Ok(Some(v)) = s.get_item(SESSION_KEY) {
            return v;
        }
        let v = random_id();
        let _ = s.set_item(SESSION_KEY, &v);
        return v;
    }
    random_id()
}

/// Capture acquisition attribution on first touch only. Later internal
/// navigation never overwrites it. UTM parameters win when present;
/// otherwise the external referrer host is used, so plainly shared links
/// (social posts without UTM tags) still carry attribution.
pub fn capture_utm() {
    let Some(w) = web_sys::window() else { return };
    let Some(s) = storage() else { return };
    // First-touch: never overwrite an existing attribution.
    if let Ok(Some(_)) = s.get_item(UTM_KEY) {
        return;
    }
    let search = w.location().search().unwrap_or_default();
    if search.contains("utm_") {
        let params = web_sys::UrlSearchParams::new_with_str(&search).ok();
        let Some(params) = params else { return };
        let get = |k: &str| params.get(k).unwrap_or_default();
        let utm = json!({
            "utm_source": get("utm_source"),
            "utm_medium": get("utm_medium"),
            "utm_campaign": get("utm_campaign"),
        });
        if utm["utm_source"].as_str().unwrap_or_default().is_empty() {
            return;
        }
        let _ = s.set_item(UTM_KEY, &utm.to_string());
        return;
    }
    let referrer = w.document().map(|d| d.referrer()).unwrap_or_default();
    if !referrer.starts_with("http") {
        return;
    }
    let after_scheme = referrer.split("://").nth(1).unwrap_or_default();
    let host_port = after_scheme.split('/').next().unwrap_or_default();
    let bare = host_port.split(':').next().unwrap_or_default();
    let host = bare.strip_prefix("www.").unwrap_or(bare);
    if host.is_empty() {
        return;
    }
    let self_raw = w.location().host().unwrap_or_default();
    let self_host = self_raw.strip_prefix("www.").unwrap_or(self_raw.as_str());
    if host == self_host {
        return;
    }
    let utm = json!({
        "utm_source": host,
        "utm_medium": "referral",
        "utm_campaign": "",
    });
    let _ = s.set_item(UTM_KEY, &utm.to_string());
}

fn utm() -> Value {
    storage()
        .and_then(|s| s.get_item(UTM_KEY).ok().flatten())
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_else(|| json!({}))
}

/// Queue one funnel event. Cheap and infallible by design.
pub fn track(event: &str, properties: Value) {
    let u = utm();
    let row = json!({
        "event": event,
        "visitor_id": visitor_id(),
        "session_id": session_id(),
        "utm_source": u["utm_source"],
        "utm_medium": u["utm_medium"],
        "utm_campaign": u["utm_campaign"],
        "properties": properties,
    });
    let should_flush = BUFFER.with(|b| {
        let mut b = b.borrow_mut();
        b.push(row);
        b.len() >= FLUSH_THRESHOLD
    });
    if should_flush {
        flush();
    }
}

pub fn track_simple(event: &str) {
    track(event, json!({}));
}

/// Send buffered events, dropping them on failure. Uses fetch with
/// keepalive so the flush also works during page unload.
pub fn flush() {
    let events: Vec<Value> = BUFFER.with(|b| std::mem::take(&mut *b.borrow_mut()));
    if events.is_empty() {
        return;
    }
    leptos::task::spawn_local(async move {
        let body = json!({ "events": events });
        let _ = crate::api::post::<Value, _>("/api/v1/events", &body).await;
    });
}

/// Install the periodic flush and the unload flush. Called once at app
/// start; events fired before this still sit in the buffer and get
/// flushed by the first tick.
pub fn init() {
    capture_utm();
    gloo_timers::callback::Interval::new(FLUSH_INTERVAL_MS, || {
        flush();
    })
    .forget();
    if let Some(w) = web_sys::window() {
        let cb = wasm_bindgen::closure::Closure::<dyn Fn()>::new(move || {
            flush();
        });
        let _ = w.add_event_listener_with_callback("pagehide", cb.as_ref().unchecked_ref());
        cb.forget();
    }
}
