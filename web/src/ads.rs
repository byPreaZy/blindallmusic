use crate::auth::use_auth;
use crate::i18n::t;
use leptos::prelude::*;
use leptos_router::components::A;
use leptos_router::hooks::use_location;
use wasm_bindgen::JsCast;

fn excluded(path: &str) -> bool {
    const PREFIXES: &[&str] = &["/auth/", "/callback/", "/guest/", "/admin", "/moderation"];
    const EXACT: &[&str] = &[
        "/login",
        "/register",
        "/user/banned",
        "/premium",
        "/create/room",
        "/minigames/quiz",
        "/minigames/who-sang",
        "/minigames/anagram",
        "/minigames/first-letter",
        "/minigames/album-cover",
    ];
    if EXACT.contains(&path) || PREFIXES.iter().any(|p| path.starts_with(p)) {
        return true;
    }
    if let Some(rest) = path.strip_prefix("/rooms/") {
        let _ = rest;
        return true;
    }
    if let Some(rest) = path.strip_prefix("/playlists/") {
        if rest.ends_with("/edit") {
            return true;
        }
    }
    false
}

pub fn should_serve_ads(path: &str, ads_disabled: bool) -> bool {
    !ads_disabled && !excluded(path)
}

// (fetched_at_ms, ads_disabled, client, slot), refreshed every 60s so a
// plan flag granted mid-session actually turns ads off without a reload.
fn ads_state_sig() -> ArcRwSignal<Option<(f64, bool, String, String)>> {
    thread_local! {
        static SIG: ArcRwSignal<Option<(f64, bool, String, String)>> = ArcRwSignal::new(None);
    }
    SIG.with(|s| s.clone())
}

const ADS_STATE_TTL_MS: f64 = 60_000.0;

fn ads_state() -> (bool, String, String) {
    let s = ads_state_sig();
    let fetched_at = s.get_untracked().map(|v| v.0).unwrap_or(0.0);
    if js_sys::Date::now() - fetched_at > ADS_STATE_TTL_MS {
        // Stamp the attempt first so concurrent render passes don't double-fetch.
        s.update(|v| {
            let entry = v.get_or_insert((0.0, false, String::new(), String::new()));
            entry.0 = js_sys::Date::now();
        });
        let sig = s.clone();
        leptos::task::spawn_local(async move {
            let v = crate::api::get::<serde_json::Value>("/api/v1/billing/status")
                .await
                .unwrap_or_default();
            sig.set(Some((
                js_sys::Date::now(),
                v["ads_disabled"].as_bool().unwrap_or(false),
                v["adsense_client"].as_str().unwrap_or("").to_string(),
                v["adsense_slot"].as_str().unwrap_or("").to_string(),
            )));
        });
    }
    s.get()
        .map(|(_, d, c, sl)| (d, c, sl))
        .unwrap_or_default()
}

fn ensure_adsense_script(client: &str) {
    let Some(w) = web_sys::window() else { return };
    if js_sys::Reflect::get(&w, &wasm_bindgen::JsValue::from_str("__adsense_loaded"))
        .ok()
        .and_then(|v| v.as_bool())
        .unwrap_or(false)
    {
        return;
    }
    let Some(doc) = w.document() else { return };
    // The loader may already be in <head> (AdSense site-verification snippet).
    if doc
        .query_selector("script[src*='adsbygoogle.js']")
        .ok()
        .flatten()
        .is_some()
    {
        let _ = js_sys::Reflect::set(
            &w,
            &wasm_bindgen::JsValue::from_str("__adsense_loaded"),
            &wasm_bindgen::JsValue::TRUE,
        );
        return;
    }
    let Ok(el) = doc.create_element("script") else {
        return;
    };
    el.set_attribute("async", "").ok();
    el.set_attribute(
        "src",
        &format!("https://pagead2.googlesyndication.com/pagead/js/adsbygoogle.js?client={client}"),
    )
    .ok();
    el.set_attribute("crossorigin", "anonymous").ok();
    if let Some(head) = doc.head() {
        head.append_child(&el).ok();
        let _ = js_sys::Reflect::set(
            &w,
            &wasm_bindgen::JsValue::from_str("__adsense_loaded"),
            &wasm_bindgen::JsValue::TRUE,
        );
    }
}

fn push_adsense_slot() {
    if let Some(w) = web_sys::window() {
        let arr = js_sys::Reflect::get(&w, &wasm_bindgen::JsValue::from_str("adsbygoogle"))
            .unwrap_or_else(|_| js_sys::Array::new().into());
        let arr = if arr.is_array() {
            arr
        } else {
            let a = js_sys::Array::new();
            let _ = js_sys::Reflect::set(
                &w,
                &wasm_bindgen::JsValue::from_str("adsbygoogle"),
                a.as_ref(),
            );
            a.into()
        };
        if let Ok(arr) = arr.dyn_into::<js_sys::Array>() {
            arr.push(&js_sys::Object::new());
        }
    }
}

#[component]
pub fn Adsense(
    #[prop(optional)] ad_slot: Option<&'static str>,
    #[prop(optional, default = false)] compact: bool,
    #[prop(optional, default = "")] wrapper_class: &'static str,
    #[prop(optional, default = false)] force_serve: bool,
) -> impl IntoView {
    let auth = use_auth();
    let location = use_location();
    let pushed = RwSignal::new(false);

    let visible = move || {
        let (disabled, _, _) = ads_state();
        let plan_ad_free = auth
            .user
            .get()
            .map(|u| u.donor_perks.iter().any(|p| p == "ad_free"))
            .unwrap_or(false);
        if disabled || plan_ad_free {
            return false;
        }
        if force_serve {
            return true;
        }
        should_serve_ads(&location.pathname.get(), false)
    };

    Effect::new(move |_| {
        let v = visible();
        if !v {
            pushed.set(false);
            return;
        }
        if !pushed.get_untracked() {
            pushed.set(true);
            let (_, client, _) = ads_state();
            if !client.is_empty() {
                ensure_adsense_script(&client);
                push_adsense_slot();
            }
        }
    });

    view! {
        <Show when=visible>
            <div class=format!(
                "adsense-slot relative overflow-hidden rounded-xl border border-slate-700/40 bg-slate-800/20 {} {}",
                if compact { "min-h-[60px]" } else { "min-h-[90px]" },
                wrapper_class,
            )>
                <div class="absolute inset-0 z-0 flex flex-col items-center justify-center gap-2 px-4 text-center sm:flex-row sm:gap-3">
                    <span class="text-sm text-white/60">
                        {t("Plus: 30-player rooms, daily archive, advanced stats")}
                    </span>
                    <A href="/premium" attr:class="shrink-0 rounded-lg bg-amber-400/90 px-3 py-1.5 text-xs font-bold text-amber-950 transition hover:bg-amber-300">
                        {t("Discover Premium")}
                    </A>
                </div>
                <Show when=move || !ads_state().1.is_empty()>
                    <ins class="adsbygoogle relative z-10 bg-slate-800" style="display: block"
                        attr:data-ad-client=ads_state().1
                        attr:data-ad-slot=ad_slot.map(str::to_string).or_else(|| {
                            let slot = ads_state().2;
                            (!slot.is_empty()).then_some(slot)
                        })
                        attr:data-ad-format="auto"
                        attr:data-full-width-responsive="true"></ins>
                </Show>
            </div>
        </Show>
    }
}
