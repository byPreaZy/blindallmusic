use crate::api;
use crate::i18n::t;
use leptos::prelude::*;
use leptos_router::components::A;
use leptos_router::hooks::use_query_map;
use serde_json::Value;

#[component]
pub fn PremiumPage() -> impl IntoView {
    crate::i18n::set_title_key("Blind'All Premium");
    let status = RwSignal::new(Value::Null);
    let loading = RwSignal::new(true);
    // Art. L221-28 13° C. conso: the 14-day withdrawal right is waived only
    // by an express request, the CGV wording ("en cochant la case")
    // requires a real checkbox gating the Stripe redirect.
    let consent = RwSignal::new(false);
    let auth = crate::auth::use_auth();
    // Stripe Payment Link after_completion redirects here with
    // ?subscribed=plus|pro, show a confirmation banner.
    let query = use_query_map();
    let just_subscribed = move || {
        matches!(
            query.get().get("subscribed").as_deref(),
            Some("plus") | Some("pro")
        )
    };
    // Return from a successful Stripe checkout: the last funnel step.
    // Fire-and-forget here, the webhook is the source of truth for the
    // subscription itself.
    if just_subscribed() {
        crate::track::track(
            "checkout_completed",
            serde_json::json!({"plan": query.get().get("subscribed").unwrap_or_default()}),
        );
    }

    leptos::task::spawn_local(async move {
        if let Ok(v) = api::get::<Value>("/api/v1/billing/status").await {
            status.set(v);
        }
        loading.set(false);
    });

    view! {
        <div class="mx-auto max-w-4xl px-4 py-8">
            <h1 class="retro-title retro-title--white mb-2 text-2xl">"⭐ Blind'All Premium"</h1>
            <p class="mb-8 text-white/60">
                {t("Go further: bigger rooms, daily archive, advanced stats, unlimited creation and venue branding for bars & events.")}
            </p>
            {move || {
                just_subscribed().then(|| {
                    let plan_q = query.get().get("subscribed").unwrap_or_default();
                    view! {
                        <div class="mb-6 flex flex-wrap items-center justify-between gap-3 rounded-xl border border-emerald-400/30 bg-emerald-500/10 px-4 py-3 text-sm text-emerald-200">
                            <span>{t("Subscription activated, welcome aboard!")}</span>
                            {(plan_q == "pro").then(|| view! {
                                <A href="/pro" attr:class="rounded-lg bg-emerald-400/80 px-3 py-1.5 text-xs font-bold text-emerald-950 transition hover:bg-emerald-300">
                                    {t("Open my Pro space")}
                                </A>
                            })}
                        </div>
                    }
                })
            }}

            <Show
                when=move || !loading.get()
                fallback=move || view! { <div class="text-white/60">{t("Loading")}"…"</div> }
            >
                {move || {
                    let p = status.get();
                    if p.is_null() {
                        return view! { <div/> }.into_any();
                    }
                    let plus_url = p["plus_url"].as_str().unwrap_or("").to_string();
                    let pro_url = p["pro_url"].as_str().unwrap_or("").to_string();
                    let pass_url = p["pass_url"].as_str().unwrap_or("").to_string();
                    let plan = p["plan"].as_str().unwrap_or("").to_string();
                    // Show the cards whenever Plus is offered or the
                    // viewer is subscribed, even anonymous (CTA -> /login).
                    let offered = p["plus_offered"].as_bool().unwrap_or(false);
                    if !offered && plan.is_empty() {
                        return view! {
                            <div class="rounded-xl border border-white/10 bg-surface-raised/60 p-6 text-center text-white/50">
                                {t("Subscriptions are not available yet.")}
                            </div>
                        }.into_any();
                    }
                    let sub_btn = move |url: String, label: &'static str| {
                        if !consent.get() {
                            return view! {
                                <span class="btn-primary cursor-not-allowed !px-5 !py-2 whitespace-nowrap opacity-40">
                                    {t(label)}
                                </span>
                            }
                            .into_any();
                        }
                        // Anonymous/guest never reaches Stripe: the payment
                        // must attach to a persistent account, so they first
                        // create or convert one, then come back here.
                        let member = crate::auth::is_member(auth);
                        if member && url.is_empty() {
                            // Stripe not configured server-side: never send
                            // a member through a broken checkout.
                            return view! {
                                <span class="btn-primary cursor-not-allowed !px-5 !py-2 whitespace-nowrap opacity-40">
                                    {t(label)}
                                </span>
                            }
                            .into_any();
                        }
                        let (href, external, cta) = if !member && auth.ready.get() {
                            (
                                crate::auth::auth_link("/register", Some("/premium")),
                                false,
                                "Create a free account",
                            )
                        } else {
                            (url, true, label)
                        };
                        view! {
                            <a href=href class="btn-primary !px-5 !py-2 whitespace-nowrap"
                                target=external.then_some("_blank")
                                rel=external.then_some("noopener")
                                on:click=move |_| {
                                    crate::track::track("premium_clicked", serde_json::json!({"external": external}));
                                    crate::track::flush();
                                }>
                                {t(cta)}
                            </a>
                        }
                        .into_any()
                    };
                    view! {
                        <label class="mb-4 flex cursor-pointer items-start gap-2 text-xs leading-relaxed text-white/60">
                            <input type="checkbox" class="mt-0.5"
                                prop:checked=move || consent.get()
                                on:change=move |ev| consent.set(event_target_checked(&ev)) />
                            <span>
                                {t("I accept the Terms of Sale, request immediate access and waive my 14-day withdrawal right (art. L221-28).")}
                            </span>
                        </label>
                        <div class="grid gap-4 sm:grid-cols-2">
                            <div class="rounded-2xl border border-amber-400/30 bg-gradient-to-br from-amber-500/10 to-transparent p-5">
                                <div>
                                    <h3 class="text-lg font-bold text-amber-300">
                                        "⭐ Blind'All Plus"
                                        {(plan == "plus").then(|| view! {
                                            <span class="ml-2 rounded bg-amber-400/20 px-2 py-0.5 text-xs uppercase text-amber-200">
                                                {t("Active plan")}
                                            </span>
                                        })}
                                    </h3>
                                    <p class="mt-1 text-sm font-semibold text-amber-200">
                                        {t("4.99 €/month, cancel anytime")}
                                    </p>
                                    <ul class="mt-2 space-y-1 text-sm text-white/70">
                                        <li>"👥 " {t("Plus perk room cap")}</li>
                                        <li>"📅 " {t("Plus perk archive")}</li>
                                        <li>"📊 " {t("Plus perk stats")}</li>
                                        <li>"♾️ " {t("Unlimited rooms, playlists and tracks")}</li>
                                        <li>"💛 " {t("Daily-challenge revive")}</li>
                                        <li>"🏷️ " {t("Custom tag, crown and reactions")}</li>
                                        <li>"🚫 " {t("No promo banners")}</li>
                                    </ul>
                                </div>
                                <div class="mt-4 flex flex-wrap gap-2">
                                    {(plan == "plus").then(|| view! {
                                        <A href="/pro" attr:class="inline-block rounded-lg border border-purple-400/40 px-4 py-2 text-xs font-semibold text-purple-200 transition hover:bg-purple-400/10">
                                            {t("Discover Pro")}
                                        </A>
                                    })}
                                    {(plan.is_empty()).then(|| sub_btn(plus_url.clone(), "Subscribe"))}
                                </div>
                            </div>
                            <div class="rounded-2xl border border-purple-400/30 bg-gradient-to-br from-purple-500/10 to-transparent p-5">
                                <div>
                                    <h3 class="text-lg font-bold text-purple-300">
                                        "🏢 Blind'All Pro"
                                        {(plan == "pro").then(|| view! {
                                            <span class="ml-2 rounded bg-purple-400/20 px-2 py-0.5 text-xs uppercase text-purple-200">
                                                {t("Active plan")}
                                            </span>
                                        })}
                                    </h3>
                                    <p class="mt-1 text-sm font-semibold text-purple-200">
                                        {t("29.00 €/month, cancel anytime")}
                                    </p>
                                    <ul class="mt-2 space-y-1 text-sm text-white/70">
                                        <li>"👑 " {t("Everything in Plus")}</li>
                                        <li>"🎉 " {t("Pro perk unlimited players")}</li>
                                        <li>"📍 " {t("Venue branding on the TV screen")}</li>
                                        <li>"📺 " {t("Room photo for your venue")}</li>
                                        <li>"🧭 " {t("Pro space: setup checklist and room stats")}</li>
                                        <li>"🎪 " {t("Multiple branded event rooms")}</li>
                                    </ul>
                                    <p class="mt-2 text-xs text-purple-200/60">
                                        {t("For bars & events")}
                                    </p>
                                </div>
                                <div class="mt-4 flex flex-wrap gap-2">
                                    {(plan == "pro").then(|| view! {
                                        <A href="/pro" attr:class="btn-primary inline-block !px-5 !py-2">{t("Open my Pro space")}</A>
                                    })}
                                    {(plan.is_empty()).then(|| sub_btn(pro_url.clone(), "Subscribe"))}
                                </div>
                            </div>
                            <div class="rounded-2xl border border-amber-500/30 bg-gradient-to-br from-amber-500/10 to-transparent p-5 md:col-span-2">
                                <div class="flex flex-wrap items-center justify-between gap-3">
                                    <div>
                                        <h3 class="text-lg font-bold text-amber-300">
                                            "🎉 " {t("Evening Pass 24h")}
                                        </h3>
                                        <p class="mt-1 text-sm font-semibold text-amber-200">
                                            {t("7.90 € one time, no commitment")}
                                        </p>
                                        <p class="mt-1 text-sm text-white/70">
                                            {t("Everything Pro unlocks for 24 hours: unlimited players in your rooms, branding, the works. Perfect for a single party or a first test.")}
                                        </p>
                                    </div>
                                    {sub_btn(pass_url.clone(), "Get the 24h pass")}
                                </div>
                            </div>
                        </div>
                        {(!plan.is_empty()).then(|| view! {
                            <p class="mt-4 text-xs text-white/40">
                                {t("To switch between Plus and Pro, cancel your current subscription first, then subscribe to the other plan once the current period ends.")}
                            </p>
                        })}
                        // Art. L221-28 13° C. conso: immediate execution
                        // of digital content requires express waiver of
                        // the 14-day withdrawal right, stated before the
                        // Stripe redirect.
                        <p class="mt-3 text-xs leading-relaxed text-white/40">
                            {t("By subscribing you accept our")}
                            " "
                            <A href="/pages/conditions-generales-vente" attr:class="underline hover:text-white/70">{t("Terms of Sale")}</A>
                            ". "
                            {t("You expressly request immediate access and waive your 14-day withdrawal right (art. L221-28 French Consumer Code).")}
                        </p>
                    }.into_any()
                }}
            </Show>
        </div>
    }
}
