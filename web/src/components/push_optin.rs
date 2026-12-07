use crate::i18n::t;
use leptos::prelude::*;

/// Value-framed push opt-in, shown at the moment of maximum motivation
 /// (daily just completed, streak freshly extended). Never rendered when
/// the browser can't do push, already denied, or already subscribed:
/// asking at the wrong time or after a refusal trains users to ignore.
#[component]
pub fn PushOptin() -> impl IntoView {
    let visible = RwSignal::new(false);
    let done = RwSignal::new(false);

    leptos::task::spawn_local(async move {
        if permission().await == "default" && !is_subscribed().await {
            visible.set(true);
        }
    });

    let enable = move |_| {
        visible.set(false);
        leptos::task::spawn_local(async move {
            if subscribe().await {
                done.set(true);
            }
        });
    };

    view! {
        {move || if done.get() {
            view! {
                <p class="mt-3 text-sm text-teal-400">"🔔 " {t("Daily reminders on")}</p>
            }.into_any()
        } else if visible.get() {
            view! {
                <div class="mx-auto mt-5 max-w-sm rounded-xl border border-amber-500/30 bg-amber-500/10 p-4">
                    <p class="text-sm font-semibold text-amber-200">{t("Never lose your streak")}</p>
                    <p class="mt-1 text-xs text-neutral-400">{t("Get one reminder when your daily is waiting. Nothing more.")}</p>
                    <button type="button"
                        class="mt-3 w-full rounded-lg bg-amber-500 px-3 py-2 text-sm font-bold text-neutral-900 transition hover:bg-amber-400"
                        on:click=enable>
                        {t("Enable notifications")}
                    </button>
                </div>
            }.into_any()
        } else {
            view! { <div/> }.into_any()
        }}
    }
}

fn push_bridge() -> Option<wasm_bindgen::JsValue> {
    let w = web_sys::window()?;
    js_sys::Reflect::get(&w, &wasm_bindgen::JsValue::from_str("blindallPush")).ok()
}

async fn call0(name: &str) -> wasm_bindgen::JsValue {
    use wasm_bindgen::JsCast;
    let Some(bridge) = push_bridge() else {
        return wasm_bindgen::JsValue::UNDEFINED;
    };
    let Ok(f) = js_sys::Reflect::get(&bridge, &wasm_bindgen::JsValue::from_str(name)) else {
        return wasm_bindgen::JsValue::UNDEFINED;
    };
    let Ok(f) = f.dyn_into::<js_sys::Function>() else {
        return wasm_bindgen::JsValue::UNDEFINED;
    };
    let Ok(ret) = f.call0(&bridge) else {
        return wasm_bindgen::JsValue::UNDEFINED;
    };
    let Ok(promise) = ret.clone().dyn_into::<js_sys::Promise>() else {
        return ret;
    };
    wasm_bindgen_futures::JsFuture::from(promise)
        .await
        .unwrap_or(wasm_bindgen::JsValue::UNDEFINED)
}

async fn permission() -> String {
    call0("permission").await.as_string().unwrap_or_default()
}

async fn is_subscribed() -> bool {
    call0("isSubscribed").await.as_bool().unwrap_or(false)
}

async fn subscribe() -> bool {
    call0("subscribe").await.as_bool().unwrap_or(false)
}
