use crate::api;
use crate::auth::use_auth;
use crate::i18n::t;
use leptos::prelude::*;
use leptos_router::components::A;
use serde_json::{json, Value};
use wasm_bindgen::JsCast;

// ---- shared shell ------------------------------------------------------------

const SECTIONS: &[(&str, &str)] = &[
    ("/admin", "Dashboard"),
    ("/admin/users", "Users"),
    ("/admin/teams", "Teams"),
    ("/admin/rooms", "Rooms"),
    ("/admin/playlists", "Playlists"),
    ("/admin/categories", "Categories"),
    ("/admin/answer-types", "Answer Types"),
    ("/admin/pages", "Pages"),
    ("/admin/faqs", "FAQ"),
    ("/admin/data-quality", "Data Quality"),
];

#[component]
pub fn AdminShell(active: &'static str, children: ChildrenFn) -> impl IntoView {
    let auth = use_auth();
    view! {
        <div class="mx-auto max-w-6xl px-4 py-8">
            <Show when=move || {
                auth.ready.get()
                    && auth.user.get().map(|u| u.is_administrator).unwrap_or(false)
            }
                fallback=move || {
                    if auth.ready.get() {
                        view! {
                            <div class="py-24 text-center">
                                <h1 class="retro-title retro-title--white mb-4 text-2xl">"403"</h1>
                                <p class="text-white/60">{t("You do not have access to this page.")}</p>
                            </div>
                        }.into_any()
                    } else {
                        view! { <div class="py-24 text-center text-white/60">{t("Loading")}"…"</div> }.into_any()
                    }
                }>
                <h1 class="retro-title retro-title--white mb-6 text-3xl">"Admin"</h1>
                <nav class="mb-8 flex flex-wrap gap-2">
                    {SECTIONS.iter().map(|(href, label)| {
                        let is = *href == active;
                        view! {
                            <A href=*href attr:class=move || if is {
                                "rounded-lg bg-brand-accent px-3 py-1.5 text-sm font-semibold text-black"
                            } else {
                                "rounded-lg border border-white/10 px-3 py-1.5 text-sm text-white/70 hover:bg-white/5"
                            }>{t(*label)}</A>
                        }
                    }).collect::<Vec<_>>()}
                </nav>
                {children()}
            </Show>
        </div>
    }
}

// ---- helpers -----------------------------------------------------------------

fn pager(
    page: RwSignal<i64>,
    last_page: RwSignal<i64>,
    reload: impl Fn() + Copy + Send + Sync + 'static,
) -> impl IntoView {
    view! {
        <Show when=move || { last_page.get() > 1 }>
            <div class="mt-4 flex items-center justify-center gap-3">
                <button type="button" class="rounded border border-white/10 px-3 py-1 text-sm text-white/70 disabled:opacity-40"
                    disabled=move || { page.get() <= 1 }
                    on:click=move |_| { page.update(|p| *p -= 1); reload(); }>"←"</button>
                <span class="text-sm text-white/60">{move || format!("{} / {}", page.get(), last_page.get())}</span>
                <button type="button" class="rounded border border-white/10 px-3 py-1 text-sm text-white/70 disabled:opacity-40"
                    disabled=move || { page.get() >= last_page.get() }
                    on:click=move |_| { page.update(|p| *p += 1); reload(); }>"→"</button>
            </div>
        </Show>
    }
}

fn filter_bar(
    search: RwSignal<String>,
    trashed: Option<RwSignal<String>>,
    reload: impl Fn() + Copy + Send + Sync + 'static,
) -> impl IntoView {
    view! {
        <form class="mb-4 flex flex-wrap gap-2" on:submit=move |ev| { ev.prevent_default(); reload(); }>
            <input type="text" placeholder=t("Search")
                class="rounded-lg border border-white/10 bg-surface-base px-3 py-2 text-sm text-white outline-none"
                prop:value=search on:input=move |ev| search.set(event_target_value(&ev))/>
            {trashed.map(|tr| view! {
                <select class="rounded-lg border border-white/10 bg-surface-base px-3 py-2 text-sm text-white"
                    prop:value=tr on:change=move |ev| { tr.set(event_target_value(&ev)); reload(); }>
                    <option value="">{t("Active")}</option>
                    <option value="with">{t("With trashed")}</option>
                    <option value="only">{t("Only trashed")}</option>
                </select>
            })}
            <button type="submit" class="btn-primary !px-4 !py-2 text-sm">{t("Filter")}</button>
        </form>
    }
}

#[component]
fn ErrorLine(error: RwSignal<Option<String>>) -> impl IntoView {
    view! {
        {move || error.get().map(|e| view! {
            <div class="mb-3 rounded-lg border border-red-500/30 bg-red-500/10 px-4 py-2 text-sm text-red-300">{e}</div>
        })}
    }
}

fn badge(ok: bool, yes: &'static str, no: &'static str) -> impl IntoView {
    view! {
        <span class=move || if ok {
            "rounded bg-emerald-500/20 px-2 py-0.5 text-xs text-emerald-300"
        } else {
            "rounded bg-white/10 px-2 py-0.5 text-xs text-white/60"
        }>{t(if ok { yes } else { no })}</span>
    }
}

fn role_badge(role: &str) -> impl IntoView {
    let (label, cls) = match role {
        "admin" => (
            "Admin",
            "rounded bg-amber-500/20 px-2 py-0.5 text-xs text-amber-300",
        ),
        "moderator" => (
            "Moderator",
            "rounded bg-emerald-500/20 px-2 py-0.5 text-xs text-emerald-300",
        ),
        _ => (
            "Player",
            "rounded bg-white/10 px-2 py-0.5 text-xs text-white/60",
        ),
    };
    view! { <span class=cls>{t(label)}</span> }
}

fn plan_badge(sub: &Value) -> impl IntoView {
    let plan = sub["plan"].as_str().unwrap_or("");
    if plan.is_empty() {
        return view! { <span class="text-xs text-white/30">{t("Free")}</span> }.into_any();
    }
    // `entitled` mirrors SubscriptionRepo::active_plan (status + period
    // end), a stale 'active' row must not glow like a paying member.
    let entitled = sub["entitled"].as_bool().unwrap_or(false);
    let status = sub["status"].as_str().unwrap_or("");
    let label = if plan == "pro" { "Pro" } else { "Plus" };
    let cls = if !entitled {
        "rounded bg-white/10 px-2 py-0.5 text-xs text-white/40"
    } else if status == "past_due" {
        "rounded bg-amber-500/20 px-2 py-0.5 text-xs text-amber-300"
    } else if plan == "pro" {
        "rounded bg-violet-500/20 px-2 py-0.5 text-xs text-violet-300"
    } else {
        "rounded bg-emerald-500/20 px-2 py-0.5 text-xs text-emerald-300"
    };
    let manual = sub["manual"].as_bool().unwrap_or(false);
    view! {
        <span class="inline-flex items-center gap-1">
            <span class=cls>{label}</span>
            {manual.then(|| view! {
                <span class="text-[10px] font-semibold uppercase text-sky-300/70">{t("comp")}</span>
            })}
        </span>
    }.into_any()
}

// ---- dashboard -----------------------------------------------------------------

fn mv(m: &Value, section: &str, key: &str) -> String {
    m[section][key]
        .as_i64()
        .map(|n| n.to_string())
        .unwrap_or_else(|| "-".to_string())
}

#[component]
fn Stat(label_key: &'static str, value: String) -> impl IntoView {
    view! {
        <div class="rounded-lg bg-white/5 px-3 py-2">
            <div class="text-lg font-bold text-white">{value}</div>
            <div class="text-xs text-white/50">{t(label_key)}</div>
        </div>
    }
}

/// Product funnel: distinct visitors per step over the sliding window,
/// widths relative to the funnel entry (home_viewed). Steps are grouped
/// by branch because the funnel is not linear: playing, registering and
/// creating a room are parallel paths, a single ordered list would
/// invent drop-offs that do not exist.
fn funnel_view(d: &Value) -> AnyView {
    let steps = &d["funnel"]["steps"];
    if steps.is_null() {
        return view! { <p class="text-sm text-white/50">{t("No data yet.")}</p> }.into_any();
    }
    let count = |key: &str| steps[key].as_i64().unwrap_or(0);
    let entry = count("home_viewed").max(1) as f64;

    let groups: Vec<(&str, Vec<(&str, i64)>)> = vec![
        ("Play", vec![
            ("home_viewed", count("home_viewed")),
            ("room_card_clicked", count("room_card_clicked")),
            ("guest_created", count("guest_created")),
            ("room_joined", count("room_joined")),
            ("audio_unlocked", count("audio_unlocked")),
            ("first_answer_submitted", count("first_answer_submitted")),
            ("round_completed", count("round_completed")),
        ]),
        ("Account", vec![
            ("register_started", count("register_started")),
            ("register_completed", count("register_completed")),
        ]),
        ("Revenue", vec![
            ("premium_clicked", count("premium_clicked")),
            ("checkout_completed", count("checkout_completed")),
        ]),
        ("Creation", vec![
            ("room_created", count("room_created")),
            ("first_room_started", count("first_room_started")),
        ]),
    ];

    let sources = d["funnel"]["sources"].as_array().cloned().unwrap_or_default();

    view! {
        <div class="grid gap-5 md:grid-cols-2">
            {groups.into_iter().map(|(group, rows)| view! {
                <div>
                    <h3 class="mb-2 text-xs font-bold uppercase tracking-wider text-white/40">{t(group)}</h3>
                    <div class="space-y-1.5">
                        {rows.into_iter().map(|(key, n)| {
                            let pct = (n as f64 / entry * 100.0).min(100.0);
                            view! {
                                <div>
                                    <div class="flex items-baseline justify-between text-xs">
                                        <span class="text-white/70">{key}</span>
                                        <span class="font-mono text-white/90">
                                            {n}" "<span class="text-white/40">{format!("({pct:.0}%)")}</span>
                                        </span>
                                    </div>
                                    <div class="mt-0.5 h-1.5 overflow-hidden rounded-full bg-white/5">
                                        <div class="h-full rounded-full bg-brand-accent/70" style=format!("width:{pct}%")/>
                                    </div>
                                </div>
                            }
                        }).collect_view()}
                    </div>
                </div>
            }).collect_view()}
        </div>
        {(!sources.is_empty()).then(|| view! {
            <div class="mt-5 border-t border-white/10 pt-4">
                <h3 class="mb-2 text-xs font-bold uppercase tracking-wider text-white/40">{t("Acquisition sources")}</h3>
                <div class="flex flex-wrap gap-2">
                    {sources.iter().map(|s| {
                        let src = s["source"].as_str().unwrap_or("?").to_string();
                        let n = s["visitors"].as_i64().unwrap_or(0);
                        view! {
                            <span class="rounded-full bg-white/5 px-3 py-1 text-xs text-white/70">
                                {src}": "<span class="font-mono font-bold text-white">{n}</span>
                            </span>
                        }
                    }).collect_view()}
                </div>
            </div>
        })}
    }.into_any()
}

fn top_rooms_table(m: &Value) -> AnyView {
    let rooms = m["top_rooms_30d"].as_array().cloned().unwrap_or_default();
    if rooms.is_empty() {
        return view! { <p class="text-sm text-white/50">{t("No data yet.")}</p> }.into_any();
    }
    view! {
        <div class="overflow-x-auto">
            <table class="w-full text-sm">
                <thead>
                    <tr class="border-b border-white/10 text-left text-xs text-white/50">
                        <th class="pb-2 pr-4">{t("Room")}</th>
                        <th class="pb-2 text-right">{t("Rounds")}</th>
                    </tr>
                </thead>
                <tbody>
                    {rooms.iter().map(|r| view! {
                        <tr class="border-b border-white/5">
                            <td class="py-2 pr-4 text-white/80">{r["name"].as_str().unwrap_or("-").to_string()}</td>
                            <td class="py-2 text-right text-white/80">{r["plays"].as_i64().unwrap_or(0)}</td>
                        </tr>
                    }).collect::<Vec<_>>()}
                </tbody>
            </table>
        </div>
    }
    .into_any()
}

fn sparkline(values: &[i64], color: &str) -> AnyView {
    if values.len() < 2 {
        return view! { <div class="h-10"></div> }.into_any();
    }
    let min = *values.iter().min().unwrap() as f64;
    let max = *values.iter().max().unwrap() as f64;
    let range = (max - min).max(1.0);
    let pts = values
        .iter()
        .enumerate()
        .map(|(i, v)| {
            let x = i as f64 / (values.len() - 1) as f64 * 100.0;
            let y = 29.0 - ((*v as f64 - min) / range) * 27.0;
            format!("{x:.1},{y:.1}")
        })
        .collect::<Vec<_>>()
        .join(" ");
    view! {
        <svg viewBox="0 0 100 30" preserveAspectRatio="none" class="h-10 w-full">
            <polyline points=pts fill="none" stroke=color stroke-width="1.5"
                vector-effect="non-scaling-stroke" stroke-linejoin="round" stroke-linecap="round"/>
        </svg>
    }
    .into_any()
}

fn series(history: &[Value], section: &str, key: &str) -> Vec<i64> {
    // Downsample to ~120 points max for a clean polyline.
    let all: Vec<i64> = history
        .iter()
        .map(|row| row["metrics"][section][key].as_i64().unwrap_or(0))
        .collect();
    if all.len() <= 120 {
        return all;
    }
    let step = all.len() as f64 / 120.0;
    (0..120)
        .map(|i| all[(i as f64 * step) as usize])
        .collect()
}

fn delta(values: &[i64]) -> i64 {
    match (values.first(), values.last()) {
        (Some(a), Some(b)) => b - a,
        _ => 0,
    }
}

#[component]
fn TrendRow(label_key: &'static str, values: Vec<i64>, color: &'static str) -> impl IntoView {
    let d = delta(&values);
    let arrow = if d > 0 { "▲" } else if d < 0 { "▼" } else { "·" };
    let delta_txt = format!("{d:+}");
    let cls = if d > 0 {
        "text-emerald-400"
    } else if d < 0 {
        "text-red-400"
    } else {
        "text-white/40"
    };
    view! {
        <div>
            <div class="mb-1 flex items-baseline justify-between">
                <span class="text-xs text-white/60">{t(label_key)}</span>
                <span class=format!("text-xs font-semibold {cls}")>
                    {arrow}" "{delta_txt}
                </span>
            </div>
            {sparkline(&values, color)}
        </div>
    }
}

#[component]
fn MetricsHistory() -> impl IntoView {
    let history = RwSignal::new(Vec::<Value>::new());
    leptos::task::spawn_local(async move {
        if let Ok(v) = api::get::<Value>("/api/v1/admin/dashboard/history?days=30").await {
            if let Some(arr) = v["history"].as_array() {
                history.set(arr.clone());
            }
        }
    });
    let export_csv = move |_| {
        leptos::task::spawn_local(async move {
            if let Ok(csv) = api::get_text("/api/v1/admin/dashboard/export").await {
                let arr = js_sys::Array::of1(&wasm_bindgen::JsValue::from_str(&csv));
                if let Ok(blob) = web_sys::Blob::new_with_str_sequence(&arr) {
                    if let Ok(url) = web_sys::Url::create_object_url_with_blob(&blob) {
                        if let Some(d) = web_sys::window()
                            .and_then(|w| w.document())
                            .and_then(|d| d.create_element("a").ok())
                        {
                            let _ = d.set_attribute("href", &url);
                            let _ = d.set_attribute("download", "blindall-metrics.csv");
                            if let Some(b) = d.dyn_ref::<web_sys::HtmlElement>() {
                                b.click();
                            }
                            let _ = web_sys::Url::revoke_object_url(&url);
                        }
                    }
                }
            }
        });
    };
    view! {
        <div class="card mb-6 p-5">
            <div class="mb-4 flex items-center justify-between">
                <h2 class="font-bold text-white">{t("Evolution (30 days)")}</h2>
                <button type="button"
                    class="rounded-lg border border-white/10 px-3 py-1.5 text-xs text-white/70 hover:bg-white/5"
                    on:click=export_csv>
                    {t("Export CSV")}
                </button>
            </div>
            {move || {
                let h = history.get();
                if h.len() < 2 {
                    return view! {
                        <p class="text-sm text-white/50">
                            {t("Snapshots are recorded hourly, check back later.")}
                        </p>
                    }.into_any();
                }
                view! {
                    <div class="grid gap-6 md:grid-cols-3">
                        <TrendRow label_key="Total users" values=series(&h, "users", "total") color="#f59e0b"/>
                        <TrendRow label_key="Plus subscribers" values=series(&h, "subscriptions", "plus") color="#34d399"/>
                        <TrendRow label_key="Pro subscribers" values=series(&h, "subscriptions", "pro") color="#60a5fa"/>
                        <TrendRow label_key="Comp grants" values=series(&h, "subscriptions", "manual") color="#38bdf8"/>
                    </div>
                }.into_any()
            }}
        </div>
    }
}

#[component]
fn MetricsGrid(data: RwSignal<Value>) -> impl IntoView {
    view! {
        <div class="mb-6 grid gap-4 md:grid-cols-2 xl:grid-cols-3">
            {move || {
                let d = data.get();
                let m = &d["metrics"];
                if m.is_null() {
                    return view! {
                        <div class="card p-5 text-white/50 md:col-span-2 xl:col-span-3">
                            {t("Loading")}"…"
                        </div>
                    }.into_any();
                }
                view! {
                    <div class="card p-5">
                        <h2 class="mb-3 font-bold text-white">{t("Users")}</h2>
                        <div class="grid grid-cols-2 gap-2 sm:grid-cols-3">
                            <Stat label_key="Total" value=mv(m, "users", "total")/>
                            <Stat label_key="Members" value=mv(m, "users", "members")/>
                            <Stat label_key="Guests" value=mv(m, "users", "guests")/>
                            <Stat label_key="New (7d)" value=mv(m, "users", "new_7d")/>
                            <Stat label_key="New (30d)" value=mv(m, "users", "new_30d")/>
                            <Stat label_key="Banned" value=mv(m, "users", "banned")/>
                        </div>
                    </div>
                    <div class="card p-5">
                        <h2 class="mb-3 font-bold text-white">{t("Rooms")}</h2>
                        <div class="grid grid-cols-2 gap-2 sm:grid-cols-3">
                            <Stat label_key="Total" value=mv(m, "rooms", "total")/>
                            <Stat label_key="Public" value=mv(m, "rooms", "public")/>
                            <Stat label_key="Playing now" value=mv(m, "rooms", "playing_now")/>
                            <Stat label_key="Featured" value=mv(m, "rooms", "featured")/>
                            <Stat label_key="Pro" value=mv(m, "rooms", "pro")/>
                            <Stat label_key="Active" value=mv(m, "rooms", "active")/>
                        </div>
                    </div>
                    <div class="card p-5">
                        <h2 class="mb-3 font-bold text-white">{t("Subscriptions")}</h2>
                        <div class="grid grid-cols-2 gap-2 sm:grid-cols-3">
                            <Stat label_key="Plus" value=mv(m, "subscriptions", "plus")/>
                            <Stat label_key="Pro" value=mv(m, "subscriptions", "pro")/>
                            <Stat label_key="Past due" value=mv(m, "subscriptions", "past_due")/>
                            <Stat label_key="Comp grants" value=mv(m, "subscriptions", "manual")/>
                        </div>
                    </div>
                    <div class="card p-5">
                        <h2 class="mb-3 font-bold text-white">{t("Activity (7 days)")}</h2>
                        <div class="grid grid-cols-2 gap-2 sm:grid-cols-3">
                            <Stat label_key="Rounds" value=mv(m, "activity", "rounds_7d")/>
                            <Stat label_key="Players" value=mv(m, "activity", "players_7d")/>
                            <Stat label_key="Messages" value=mv(m, "activity", "messages_7d")/>
                            <Stat label_key="Minigame plays" value=mv(m, "minigames", "plays_7d")/>
                        </div>
                    </div>
                    <div class="card p-5">
                        <h2 class="mb-3 font-bold text-white">{t("Content")}</h2>
                        <div class="grid grid-cols-2 gap-2 sm:grid-cols-3">
                            <Stat label_key="Tracks" value=mv(m, "content", "tracks")/>
                            <Stat label_key="Local tracks" value=mv(m, "content", "local_tracks")/>
                            <Stat label_key="Playlists" value=mv(m, "content", "playlists")/>
                            <Stat label_key="Public playlists" value=mv(m, "content", "public_playlists")/>
                            <Stat label_key="Categories" value=mv(m, "content", "categories")/>
                        </div>
                    </div>
                    <div class="card p-5">
                        <h2 class="mb-3 font-bold text-white">{t("All-time totals")}</h2>
                        <div class="grid grid-cols-2 gap-2 sm:grid-cols-3">
                            <Stat label_key="Rounds" value=mv(m, "activity", "rounds_total")/>
                            <Stat label_key="Messages" value=mv(m, "activity", "messages_total")/>
                            <Stat label_key="Minigame plays" value=mv(m, "minigames", "plays_total")/>
                        </div>
                    </div>
                    <div class="card p-5 md:col-span-2 xl:col-span-3">
                        <h2 class="mb-3 font-bold text-white">{t("Conversion funnel (30 days)")}</h2>
                        {funnel_view(&d)}
                    </div>
                    <div class="card p-5 md:col-span-2 xl:col-span-3">
                        <h2 class="mb-3 font-bold text-white">{t("Top rooms (30 days)")}</h2>
                        {top_rooms_table(m)}
                    </div>
                }.into_any()
            }}
        </div>
    }
}

#[component]
pub fn AdminDashboard() -> impl IntoView {
    let data = RwSignal::new(Value::Null);
    let msg = RwSignal::new(Option::<String>::None);
    leptos::task::spawn_local(async move {
        if let Ok(v) = api::get::<Value>("/api/v1/admin/dashboard").await {
            data.set(v);
        }
    });
    let action = move |path: &'static str| {
        msg.set(None);
        leptos::task::spawn_local(async move {
            match api::post_empty::<Value>(path).await {
                Ok(v) => msg.set(Some(v["message"].as_str().unwrap_or("OK").to_string())),
                Err(e) => msg.set(Some(e.message)),
            }
        });
    };
    view! {
        <AdminShell active="/admin">
            <ErrorLine error=msg/>
            {move || msg.get().map(|m| view! {
                <div class="mb-4 rounded-lg border border-emerald-500/30 bg-emerald-500/10 px-4 py-2 text-sm text-emerald-300">{m}</div>
            })}
            <MetricsGrid data=data/>
            <MetricsHistory/>
            <div class="grid gap-4 md:grid-cols-2">
                <div class="card p-5">
                    <h2 class="mb-2 font-bold text-white">{t("Disk space")}</h2>
                    <pre class="max-h-40 overflow-auto whitespace-pre-wrap text-xs text-white/60">
                        {move || data.get()["diskSpace"].as_str().unwrap_or("…").to_string()}
                    </pre>
                </div>
                <div class="card p-5">
                    <h2 class="mb-2 font-bold text-white">{t("Cache")}</h2>
                    <p class="text-sm text-white/60">
                        "driver: " {move || data.get()["cacheDriver"].as_str().unwrap_or("…").to_string()}
                    </p>
                    <div class="mt-4 flex flex-wrap gap-2">
                        <button type="button" class="rounded-lg border border-white/10 px-3 py-2 text-sm text-white/70 hover:bg-white/5"
                            on:click=move |_| action("/api/v1/admin/clear-cache")>
                            {t("Clear cache")}
                        </button>
                        <button type="button" class="rounded-lg border border-white/10 px-3 py-2 text-sm text-white/70 hover:bg-white/5"
                            on:click=move |_| action("/api/v1/admin/force-clear-rounds")>
                            {t("Force clear rounds")}
                        </button>
                        <button type="button" class="rounded-lg border border-white/10 px-3 py-2 text-sm text-white/70 hover:bg-white/5"
                            on:click=move |_| action("/api/v1/admin/regenerate-top-10")>
                            {t("Regenerate top 10")}
                        </button>
                    </div>
                </div>
            </div>
        </AdminShell>
    }
}

// ---- users -------------------------------------------------------------------

#[component]
pub fn AdminUsers() -> impl IntoView {
    let data = RwSignal::new(Value::Null);
    let loading = RwSignal::new(true);
    let error = RwSignal::new(Option::<String>::None);
    let page = RwSignal::new(1i64);
    let last_page = RwSignal::new(1i64);
    let search = RwSignal::new(String::new());
    let trashed = RwSignal::new(String::new());
    let role = RwSignal::new(String::new());
    let editing = RwSignal::new(Option::<i64>::None);
    let form = RwSignal::new(
        json!({"name":"","email":"","team_id":null,"is_administrator":false,"password":""}),
    );
    let creating = RwSignal::new(false);
    // Comp subscription management, only meaningful while editing an
    // existing user (creating has no id to attach a plan to yet).
    let subs_data = RwSignal::new(Value::Null);
    let grant_plan = RwSignal::new("pro".to_string());
    let grant_months = RwSignal::new("1".to_string());
    let subs_busy = RwSignal::new(false);

    let load_subs = move |uid: i64| {
        leptos::task::spawn_local(async move {
            match api::get::<Value>(&format!("/api/v1/admin/users/{uid}/subscription")).await {
                Ok(v) => subs_data.set(v["subscriptions"].clone()),
                Err(_) => subs_data.set(json!([])),
            }
        });
    };

    let load = move || {
        let s = search.get_untracked();
        let tr = trashed.get_untracked();
        let ro = role.get_untracked();
        let p = page.get_untracked();
        leptos::task::spawn_local(async move {
            let mut q = format!("/api/v1/admin/users?page={p}&search={}", urlencoding(&s));
            if !tr.is_empty() {
                q += &format!("&trashed={tr}");
            }
            if !ro.is_empty() {
                q += &format!("&role={ro}");
            }
            match api::get::<Value>(&q).await {
                Ok(v) => {
                    last_page.set(v["users"]["last_page"].as_i64().unwrap_or(1));
                    data.set(v["users"].clone());
                }
                Err(e) => error.set(Some(e.message)),
            }
            loading.set(false);
        });
    };
    load();

    view! {
        <AdminShell active="/admin/users">
            <ErrorLine error=error/>
            <div class="mb-4 flex flex-wrap items-end gap-2">
                <form class="flex flex-wrap gap-2" on:submit=move |ev| { ev.prevent_default(); page.set(1); load(); }>
                    <input type="text" placeholder=t("Search")
                        class="rounded-lg border border-white/10 bg-surface-base px-3 py-2 text-sm text-white outline-none"
                        prop:value=search on:input=move |ev| search.set(event_target_value(&ev))/>
                    <select class="rounded-lg border border-white/10 bg-surface-base px-3 py-2 text-sm text-white"
                        prop:value=role on:change=move |ev| { role.set(event_target_value(&ev)); page.set(1); load(); }>
                        <option value="">{t("All")}</option>
                        <option value="admin">{t("Admins")}</option>
                        <option value="moderator">{t("Moderators")}</option>
                        <option value="user">{t("Players")}</option>
                        <option value="guest">{t("Guests")}</option>
                    </select>
                    <select class="rounded-lg border border-white/10 bg-surface-base px-3 py-2 text-sm text-white"
                        prop:value=trashed on:change=move |ev| { trashed.set(event_target_value(&ev)); page.set(1); load(); }>
                        <option value="">{t("Active")}</option>
                        <option value="with">{t("With trashed")}</option>
                        <option value="only">{t("Only trashed")}</option>
                    </select>
                    <button type="submit" class="btn-primary !px-4 !py-2 text-sm">{t("Filter")}</button>
                </form>
                <button type="button" class="rounded-lg border border-emerald-500/30 px-3 py-2 text-sm text-emerald-300"
                    on:click=move |_| {
                        form.set(json!({"name":"","email":"","team_id":null,"role":"","password":""}));
                        creating.set(true); editing.set(None);
                    }>{t("New user")}</button>
            </div>

            <Show when=move || loading.get() fallback=move || view! {
                <div class="card overflow-x-auto">
                    <table class="w-full text-left text-sm">
                        <thead class="text-xs uppercase text-white/40">
                            <tr>
                                <th class="px-4 py-3">{t("User")}</th>
                                <th class="px-4 py-3">{t("Email")}</th>
                                <th class="px-4 py-3">{t("Team")}</th>
                                <th class="px-4 py-3">{t("Plan")}</th>
                                <th class="px-4 py-3">{t("Role")}</th>
                                <th class="px-4 py-3">{t("Created")}</th>
                                <th class="px-4 py-3 text-right">{t("Actions")}</th>
                            </tr>
                        </thead>
                        <tbody>
                            {move || data.get()["data"].as_array().cloned().unwrap_or_default()
                                .into_iter().map(|u| {
                                    let uid = u["id"].as_i64().unwrap_or(0);
                                    let name = u["name"].as_str().unwrap_or("").to_string();
                                    let email = u["email"].as_str().unwrap_or("-").to_string();
                                    let team = u["team"]["name"].as_str().unwrap_or("-").to_string();
                                    let role_v = u["role"].as_str().unwrap_or("").to_string();
                                    let provider = u["provider"].as_str().unwrap_or("blindall").to_string();
                                    let deleted = !u["deleted_at"].is_null();
                                    let created = u["created_at"].as_str().unwrap_or("").chars().take(10).collect::<String>();
                                    let edit_u = u.clone();
                                    let sub_entitled = u["subscription"]["entitled"].as_bool().unwrap_or(false);
                                    let del_name = name.clone();
                                    view! {
                                        <tr class="border-b border-white/5 last:border-0">
                                            <td class="px-4 py-2">
                                                <A href=format!("/profile/{uid}") attr:class="font-medium text-white hover:text-brand-accent-light">
                                                    {name}
                                                </A>
                                                <div class="text-xs text-white/40">{provider}</div>
                                            </td>
                                            <td class="px-4 py-2 text-white/70">{email}</td>
                                            <td class="px-4 py-2 text-white/70">{team}</td>
                                            <td class="px-4 py-2">{plan_badge(&u["subscription"])}</td>
                                            <td class="px-4 py-2">{role_badge(&role_v)}</td>
                                            <td class="px-4 py-2 text-white/50">{created}</td>
                                            <td class="px-4 py-2 text-right">
                                                <div class="flex justify-end gap-1">
                                                    {(!deleted).then(|| view! {
                                                        <button type="button" class="rounded px-2 py-1 text-xs text-white/60 hover:bg-white/10"
                                                            on:click=move |_| {
                                                                form.set(json!({
                                                                    "name": edit_u["name"].as_str().unwrap_or(""),
                                                                    "email": edit_u["email"].as_str().unwrap_or(""),
                                                                    "team_id": edit_u["team"]["id"],
                                                                    "role": edit_u["role"].as_str().unwrap_or(""),
                                                                    "role_at_open": edit_u["role"].as_str().unwrap_or(""),
                                                                    "password": "",
                                                                }));
                                                                editing.set(Some(uid)); creating.set(false);
                                                                load_subs(uid);
                                                            }>{t("Edit")}</button>
                                                    })}
                                                    {if deleted { view! {
                                                        <button type="button" class="rounded px-2 py-1 text-xs text-emerald-300 hover:bg-emerald-500/10"
                                                            on:click=move |_| {
                                                                leptos::task::spawn_local(async move {
                                                                    let _ = api::put::<Value,_>(&format!("/api/v1/admin/users/{uid}/restore"), &json!({})).await;
                                                                    load();
                                                                });
                                                            }>{t("Restore")}</button>
                                                    }.into_any() } else { view! {
                                                        <button type="button" class="rounded px-2 py-1 text-xs text-red-400 hover:bg-red-500/10"
                                                            on:click=move |_| {
                                                                let msg = if sub_entitled {
                                                                    format!("{del_name} has an active paid subscription: Stripe keeps billing until it is canceled in the Stripe dashboard. Delete anyway?")
                                                                } else {
                                                                    format!("Delete {del_name}?")
                                                                };
                                                                let ok = web_sys::window()
                                                                    .and_then(|w| w.confirm_with_message(&msg).ok())
                                                                    .unwrap_or(false);
                                                                if !ok { return; }
                                                                leptos::task::spawn_local(async move {
                                                                    let _ = api::delete::<Value>(&format!("/api/v1/admin/users/{uid}")).await;
                                                                    load();
                                                                });
                                                            }>{t("Delete")}</button>
                                                    }.into_any() }}
                                                </div>
                                            </td>
                                        </tr>
                                    }
                                }).collect::<Vec<_>>()}
                        </tbody>
                    </table>
                </div>
                {pager(page, last_page, load)}
            }>
                <div class="py-16 text-center text-white/60">{t("Loading")}"…"</div>
            </Show>

            <Show when=move || creating.get() || editing.get().is_some()>
                <form class="card mt-6 grid gap-3 p-5 md:grid-cols-2" on:submit=move |ev| {
                    ev.prevent_default();
                    let f = form.get();
                    let eid = editing.get();
                    leptos::task::spawn_local(async move {
                        let mut body = f.clone();
                        let role = body["role"].as_str().unwrap_or("").to_string();
                        let role_at_open = body["role_at_open"].as_str().unwrap_or("").to_string();
                        body["is_administrator"] = json!(role == "admin");
                        if let Some(o) = body.as_object_mut() {
                            o.remove("role");
                            o.remove("role_at_open");
                        }
                        if body["password"].as_str().map(|p| p.is_empty()).unwrap_or(true) {
                            body.as_object_mut().map(|o| o.remove("password"));
                        }
                        let r = if let Some(id) = eid {
                            api::put::<Value,_>(&format!("/api/v1/admin/users/{id}"), &body).await
                        } else {
                            api::post::<Value,_>("/api/v1/admin/users", &body).await
                        };
                        match r {
                            Ok(v) => {
                                // Sync moderation/admin through the single role endpoint so
                                // moderables stay consistent everywhere (badge, rooms, chat).
                                let uid = eid.or_else(|| v["id"].as_i64());
                                let role_changed = eid.map(|_| role != role_at_open)
                                    .unwrap_or(role != "");
                                if let Some(uid) = uid.filter(|_| role_changed) {
                                    if let Err(e) = api::put::<Value,_>(
                                        &format!("/api/v1/admin/users/{uid}/role"),
                                        &json!({"role": if role.is_empty() { "user" } else { &role }}),
                                    ).await {
                                        error.set(Some(e.message));
                                    }
                                }
                                creating.set(false); editing.set(None); load();
                            }
                            Err(e) => error.set(Some(e.message)),
                        }
                    });
                }>
                    <h2 class="font-bold text-white md:col-span-2">
                        {move || if editing.get().is_some() { t("Edit user") } else { t("New user") }}
                    </h2>
                    <label class="text-sm text-white/60">{t("Name")}
                        <input type="text" required maxlength="50"
                            class="mt-1 w-full rounded-lg border border-white/10 bg-surface-base px-3 py-2 text-white outline-none"
                            prop:value=move || form.get()["name"].as_str().unwrap_or("").to_string()
                            on:input=move |ev| form.update(|f| f["name"] = json!(event_target_value(&ev)))/>
                    </label>
                    <label class="text-sm text-white/60">{t("Email")}
                        <input type="email" required maxlength="50"
                            class="mt-1 w-full rounded-lg border border-white/10 bg-surface-base px-3 py-2 text-white outline-none"
                            prop:value=move || form.get()["email"].as_str().unwrap_or("").to_string()
                            on:input=move |ev| form.update(|f| f["email"] = json!(event_target_value(&ev)))/>
                    </label>
                    <label class="text-sm text-white/60">{t("Password")}
                        <input type="password" minlength="8"
                            class="mt-1 w-full rounded-lg border border-white/10 bg-surface-base px-3 py-2 text-white outline-none"
                            prop:value=move || form.get()["password"].as_str().unwrap_or("").to_string()
                            on:input=move |ev| form.update(|f| f["password"] = json!(event_target_value(&ev)))/>
                    </label>
                    <label class="text-sm text-white/60">{t("Team ID")}
                        <input type="number" min="0"
                            class="mt-1 w-full rounded-lg border border-white/10 bg-surface-base px-3 py-2 text-white outline-none"
                            prop:value=move || form.get()["team_id"].as_i64().map(|i| i.to_string()).unwrap_or_default()
                            on:input=move |ev| form.update(|f| {
                                let v = event_target_value(&ev);
                                f["team_id"] = v.parse::<i64>().ok().map(|n| json!(n)).unwrap_or(Value::Null);
                            })/>
                    </label>
                    <label class="text-sm text-white/60 md:col-span-2">{t("Role")}
                        <select class="mt-1 w-full rounded-lg border border-white/10 bg-surface-base px-3 py-2 text-white outline-none"
                            prop:value=move || form.get()["role"].as_str().unwrap_or("").to_string()
                            on:change=move |ev| form.update(|f| f["role"] = json!(event_target_value(&ev)))>
                            <option value="">{t("Player")}</option>
                            <option value="moderator">{t("Moderator")}</option>
                            <option value="admin">{t("Admin")}</option>
                        </select>
                    </label>
                    <Show when=move || editing.get().is_some()>
                        <div class="border-t border-white/10 pt-3 md:col-span-2">
                            <div class="mb-2 text-sm font-medium text-white/80">{t("Subscription")}</div>
                            <div class="mb-3 flex flex-wrap items-center gap-x-3 gap-y-1">
                                {move || {
                                    let rows = subs_data.get();
                                    let rows = rows.as_array().cloned().unwrap_or_default();
                                    if rows.is_empty() {
                                        return view! {
                                            <span class="text-xs text-white/40">{t("No subscription")}</span>
                                        }.into_any();
                                    }
                                    view! {
                                        <span class="flex flex-wrap items-center gap-x-3 gap-y-1">
                                            {rows.iter().map(|s| {
                                                let status = s["status"].as_str().unwrap_or("").to_string();
                                                let entitled = s["entitled"].as_bool().unwrap_or(false);
                                                let end = s["current_period_end"].as_str()
                                                    .unwrap_or("").chars().take(10).collect::<String>();
                                                view! {
                                                    <span class="inline-flex items-center gap-1 text-xs">
                                                        {plan_badge(s)}
                                                        <span class="text-white/40">{status}</span>
                                                        {(entitled && !end.is_empty()).then(|| view! {
                                                            <span class="text-white/30">{format!("{} {}", t("until"), end)}</span>
                                                        })}
                                                    </span>
                                                }
                                            }).collect::<Vec<_>>()}
                                        </span>
                                    }.into_any()
                                }}
                            </div>
                            {move || {
                                let has_stripe = subs_data.get().as_array()
                                    .map(|a| a.iter().any(|s| {
                                        s["entitled"].as_bool().unwrap_or(false)
                                            && !s["manual"].as_bool().unwrap_or(false)
                                    }))
                                    .unwrap_or(false);
                                has_stripe.then(|| view! {
                                    <p class="mb-2 text-xs text-amber-300/80">
                                        {t("This user also has an active Stripe subscription: revoking the comp plan does not cancel Stripe billing.")}
                                    </p>
                                })
                            }}
                            <div class="flex flex-wrap items-end gap-2">
                                <label class="text-xs text-white/60">{t("Plan")}
                                    <select class="ml-1 rounded-lg border border-white/10 bg-surface-base px-2 py-1.5 text-xs text-white"
                                        prop:value=move || grant_plan.get()
                                        on:change=move |ev| grant_plan.set(event_target_value(&ev))>
                                        <option value="pro">Pro</option>
                                        <option value="plus">Plus</option>
                                    </select>
                                </label>
                                <label class="text-xs text-white/60">{t("Duration")}
                                    <select class="ml-1 rounded-lg border border-white/10 bg-surface-base px-2 py-1.5 text-xs text-white"
                                        prop:value=move || grant_months.get()
                                        on:change=move |ev| grant_months.set(event_target_value(&ev))>
                                        <option value="1">{t("1 month")}</option>
                                        <option value="3">{t("3 months")}</option>
                                        <option value="6">{t("6 months")}</option>
                                        <option value="12">{t("12 months")}</option>
                                    </select>
                                </label>
                                <button type="button" class="rounded-lg border border-sky-500/30 px-3 py-1.5 text-xs text-sky-300 hover:bg-sky-500/10"
                                    disabled=move || subs_busy.get()
                                    on:click=move |_| {
                                        let Some(uid) = editing.get_untracked() else { return };
                                        let plan = grant_plan.get_untracked();
                                        let months: i64 = grant_months.get_untracked().parse().unwrap_or(1);
                                        subs_busy.set(true);
                                        leptos::task::spawn_local(async move {
                                            let r = api::put::<Value,_>(
                                                &format!("/api/v1/admin/users/{uid}/subscription"),
                                                &json!({"plan": plan, "months": months}),
                                            ).await;
                                            subs_busy.set(false);
                                            match r {
                                                Ok(_) => { load_subs(uid); load(); }
                                                Err(e) => error.set(Some(e.message)),
                                            }
                                        });
                                    }>{t("Grant")}</button>
                                {move || {
                                    let has_manual = subs_data.get().as_array()
                                        .map(|a| a.iter().any(|s| {
                                            s["entitled"].as_bool().unwrap_or(false)
                                                && s["manual"].as_bool().unwrap_or(false)
                                        }))
                                        .unwrap_or(false);
                                    has_manual.then(|| view! {
                                        <button type="button" class="rounded-lg border border-red-500/30 px-3 py-1.5 text-xs text-red-300 hover:bg-red-500/10"
                                            disabled=move || subs_busy.get()
                                            on:click=move |_| {
                                                let Some(uid) = editing.get_untracked() else { return };
                                                subs_busy.set(true);
                                                leptos::task::spawn_local(async move {
                                                    let r = api::delete::<Value>(
                                                        &format!("/api/v1/admin/users/{uid}/subscription"),
                                                    ).await;
                                                    subs_busy.set(false);
                                                    match r {
                                                        Ok(_) => { load_subs(uid); load(); }
                                                        Err(e) => error.set(Some(e.message)),
                                                    }
                                                });
                                            }>{t("Revoke comp plan")}</button>
                                    })
                                }}
                            </div>
                        </div>
                    </Show>
                    <div class="flex gap-2 md:col-span-2">
                        <button type="submit" class="btn-primary !px-4 !py-2 text-sm">{t("Save")}</button>
                        <button type="button" class="rounded-lg border border-white/10 px-4 py-2 text-sm text-white/70"
                            on:click=move |_| { creating.set(false); editing.set(None); }>{t("Cancel")}</button>
                    </div>
                </form>
            </Show>
        </AdminShell>
    }
}

fn urlencoding(s: &str) -> String {
    s.replace('%', "%25")
        .replace('&', "%26")
        .replace('=', "%3D")
        .replace(' ', "%20")
        .replace('#', "%23")
}

// ---- generic list pages (teams / rooms / playlists) ---------------------------

#[component]
pub fn AdminTeams() -> impl IntoView {
    let data = RwSignal::new(Value::Null);
    let loading = RwSignal::new(true);
    let error = RwSignal::new(Option::<String>::None);
    let page = RwSignal::new(1i64);
    let last_page = RwSignal::new(1i64);
    let search = RwSignal::new(String::new());
    let trashed = RwSignal::new(String::new());
    let editing = RwSignal::new(Option::<i64>::None);
    let form = RwSignal::new(json!({"name":"","user_id":0}));

    let load = move || {
        let s = search.get_untracked();
        let tr = trashed.get_untracked();
        let p = page.get_untracked();
        leptos::task::spawn_local(async move {
            let mut q = format!("/api/v1/admin/teams?page={p}&search={}", urlencoding(&s));
            if !tr.is_empty() {
                q += &format!("&trashed={tr}");
            }
            match api::get::<Value>(&q).await {
                Ok(v) => {
                    last_page.set(v["teams"]["last_page"].as_i64().unwrap_or(1));
                    data.set(v["teams"].clone());
                }
                Err(e) => error.set(Some(e.message)),
            }
            loading.set(false);
        });
    };
    load();

    view! {
        <AdminShell active="/admin/teams">
            <ErrorLine error=error/>
            {filter_bar(search, Some(trashed), move || { page.set(1); load(); })}
            <Show when=move || !loading.get() fallback=move || view! {
                <div class="py-16 text-center text-white/60">{t("Loading")}"…"</div>
            }>
                <div class="card overflow-x-auto">
                    <table class="w-full text-left text-sm">
                        <thead class="text-xs uppercase text-white/40">
                            <tr><th class="px-4 py-3">{t("Name")}</th><th class="px-4 py-3">{t("Owner")}</th>
                                <th class="px-4 py-3">{t("Members")}</th><th class="px-4 py-3 text-right">{t("Actions")}</th></tr>
                        </thead>
                        <tbody>
                            {move || data.get()["data"].as_array().cloned().unwrap_or_default()
                                .into_iter().map(|tm| {
                                    let tid = tm["id"].as_i64().unwrap_or(0);
                                    let name = tm["name"].as_str().unwrap_or("").to_string();
                                    let owner = tm["owner"]["name"].as_str().unwrap_or("-").to_string();
                                    let count = tm["members_count"].as_i64().unwrap_or(0);
                                    let deleted = !tm["deleted_at"].is_null();
                                    let edit_tm = tm.clone();
                                    view! {
                                        <tr class="border-b border-white/5 last:border-0">
                                            <td class="px-4 py-2 font-medium text-white">
                                                <A href=format!("/teams/{tid}") attr:class="hover:text-brand-accent-light">{name}</A>
                                            </td>
                                            <td class="px-4 py-2 text-white/70">{owner}</td>
                                            <td class="px-4 py-2 text-white/70">{count}</td>
                                            <td class="px-4 py-2 text-right">
                                                <div class="flex justify-end gap-1">
                                                    {(!deleted).then(|| view! {
                                                        <button type="button" class="rounded px-2 py-1 text-xs text-white/60 hover:bg-white/10"
                                                            on:click=move |_| {
                                                                form.set(json!({"name": edit_tm["name"].as_str().unwrap_or(""), "user_id": edit_tm["user_id"].as_i64().unwrap_or(0)}));
                                                                editing.set(Some(tid));
                                                            }>{t("Edit")}</button>
                                                    })}
                                                    {if deleted { view! {
                                                        <button type="button" class="rounded px-2 py-1 text-xs text-emerald-300 hover:bg-emerald-500/10"
                                                            on:click=move |_| leptos::task::spawn_local(async move {
                                                                let _ = api::put::<Value,_>(&format!("/api/v1/admin/teams/{tid}/restore"), &json!({})).await; load();
                                                            })>{t("Restore")}</button>
                                                    }.into_any() } else { view! {
                                                        <button type="button" class="rounded px-2 py-1 text-xs text-red-400 hover:bg-red-500/10"
                                                            on:click=move |_| leptos::task::spawn_local(async move {
                                                                let _ = api::delete::<Value>(&format!("/api/v1/admin/teams/{tid}")).await; load();
                                                            })>{t("Delete")}</button>
                                                    }.into_any() }}
                                                </div>
                                            </td>
                                        </tr>
                                    }
                                }).collect::<Vec<_>>()}
                        </tbody>
                    </table>
                </div>
                {pager(page, last_page, load)}
            </Show>
            <Show when=move || editing.get().is_some()>
                <form class="card mt-6 grid max-w-lg gap-3 p-5" on:submit=move |ev| {
                    ev.prevent_default();
                    let f = form.get(); let tid = editing.get().unwrap_or(0);
                    leptos::task::spawn_local(async move {
                        match api::put::<Value,_>(&format!("/api/v1/admin/teams/{tid}"), &f).await {
                            Ok(_) => { editing.set(None); load(); }
                            Err(e) => error.set(Some(e.message)),
                        }
                    });
                }>
                    <h2 class="font-bold text-white">{t("Edit team")}</h2>
                    <label class="text-sm text-white/60">{t("Name")}
                        <input type="text" required maxlength="50"
                            class="mt-1 w-full rounded-lg border border-white/10 bg-surface-base px-3 py-2 text-white outline-none"
                            prop:value=move || form.get()["name"].as_str().unwrap_or("").to_string()
                            on:input=move |ev| form.update(|f| f["name"] = json!(event_target_value(&ev)))/>
                    </label>
                    <label class="text-sm text-white/60">{t("Owner (user id)")}
                        <input type="number" required min="1"
                            class="mt-1 w-full rounded-lg border border-white/10 bg-surface-base px-3 py-2 text-white outline-none"
                            prop:value=move || form.get()["user_id"].as_i64().unwrap_or(0).to_string()
                            on:input=move |ev| form.update(|f| f["user_id"] = json!(event_target_value(&ev).parse::<i64>().unwrap_or(0)))/>
                    </label>
                    <div class="flex gap-2">
                        <button type="submit" class="btn-primary !px-4 !py-2 text-sm">{t("Save")}</button>
                        <button type="button" class="rounded-lg border border-white/10 px-4 py-2 text-sm text-white/70"
                            on:click=move |_| editing.set(None)>{t("Cancel")}</button>
                    </div>
                </form>
            </Show>
        </AdminShell>
    }
}

#[component]
pub fn AdminRooms() -> impl IntoView {
    let data = RwSignal::new(Value::Null);
    let loading = RwSignal::new(true);
    let error = RwSignal::new(Option::<String>::None);
    let page = RwSignal::new(1i64);
    let last_page = RwSignal::new(1i64);
    let search = RwSignal::new(String::new());
    let trashed = RwSignal::new(String::new());
    let editing = RwSignal::new(Option::<i64>::None);
    let creating = RwSignal::new(false);
    let form = RwSignal::new(Value::Null);
    let categories = RwSignal::new(Vec::<Value>::new());

    let load = move || {
        let s = search.get_untracked();
        let tr = trashed.get_untracked();
        let p = page.get_untracked();
        leptos::task::spawn_local(async move {
            let mut q = format!("/api/v1/admin/rooms?page={p}&search={}", urlencoding(&s));
            if !tr.is_empty() {
                q += &format!("&trashed={tr}");
            }
            match api::get::<Value>(&q).await {
                Ok(v) => {
                    last_page.set(v["rooms"]["last_page"].as_i64().unwrap_or(1));
                    data.set(v["rooms"].clone());
                }
                Err(e) => error.set(Some(e.message)),
            }
            loading.set(false);
        });
    };
    load();
    leptos::task::spawn_local(async move {
        if let Ok(v) = api::get::<Value>("/api/v1/categories").await {
            categories.set(v["categories"].as_array().cloned().unwrap_or_default());
        }
    });

    view! {
        <AdminShell active="/admin/rooms">
            <ErrorLine error=error/>
            <div class="mb-4 flex items-start justify-between gap-2">
                {filter_bar(search, Some(trashed), move || { page.set(1); load(); })}
                <button type="button" class="btn-primary shrink-0 !px-4 !py-2 text-sm"
                    on:click=move |_| { form.set(json!({})); editing.set(None); creating.set(true); }>
                    {t("New room")}</button>
            </div>
            <Show when=move || !loading.get() fallback=move || view! {
                <div class="py-16 text-center text-white/60">{t("Loading")}"…"</div>
            }>
                <div class="card overflow-x-auto">
                    <table class="w-full text-left text-sm">
                        <thead class="text-xs uppercase text-white/40">
                            <tr><th class="px-4 py-3">{t("Room")}</th><th class="px-4 py-3">{t("Owner")}</th>
                                <th class="px-4 py-3">{t("Playlists")}</th><th class="px-4 py-3">{t("Public")}</th>
                                <th class="px-4 py-3 text-right">{t("Actions")}</th></tr>
                        </thead>
                        <tbody>
                            {move || data.get()["data"].as_array().cloned().unwrap_or_default()
                                .into_iter().map(|r| {
                                    let rid = r["id"].as_i64().unwrap_or(0);
                                    let name = r["name"].as_str().unwrap_or("").to_string();
                                    let slug = r["slug"].as_str().unwrap_or("").to_string();
                                    let owner = r["owner"]["name"].as_str().unwrap_or("-").to_string();
                                    let playlists = r["playlists"].as_array().map(|p| p.iter()
                                        .filter_map(|x| x["name"].as_str()).collect::<Vec<_>>().join(", "))
                                        .unwrap_or_else(|| "-".to_string());
                                    let is_public = r["is_public"].as_bool().unwrap_or(false);
                                    let is_pro = r["is_pro"].as_bool().unwrap_or(false);
                                    let deleted = !r["deleted_at"].is_null();
                                    let edit_r = r.clone();
                                    view! {
                                        <tr class="border-b border-white/5 last:border-0">
                                            <td class="px-4 py-2 font-medium text-white">
                                                <A href=format!("/rooms/{slug}") attr:class="hover:text-brand-accent-light">{name}</A>
                                            </td>
                                            <td class="px-4 py-2 text-white/70">{owner}</td>
                                            <td class="px-4 py-2 text-xs text-white/60">{playlists}</td>
                                            <td class="px-4 py-2">
                                                <div class="flex items-center gap-1">
                                                    {badge(is_public, "Public", "Private")}
                                                    {is_pro.then(|| view! {
                                                        <span class="rounded bg-violet-500/20 px-2 py-0.5 text-xs text-violet-300">"Pro"</span>
                                                    })}
                                                </div>
                                            </td>
                                            <td class="px-4 py-2 text-right">
                                                <div class="flex justify-end gap-1">
                                                    {(!deleted).then(|| view! {
                                                        <button type="button" class="rounded px-2 py-1 text-xs text-white/60 hover:bg-white/10"
                                                            on:click=move |_| {
                                                                form.set(edit_r.clone());
                                                                editing.set(Some(rid));
                                                            }>{t("Edit")}</button>
                                                    })}
                                                    {if deleted { view! {
                                                        <button type="button" class="rounded px-2 py-1 text-xs text-emerald-300 hover:bg-emerald-500/10"
                                                            on:click=move |_| leptos::task::spawn_local(async move {
                                                                let _ = api::put::<Value,_>(&format!("/api/v1/admin/rooms/{rid}/restore"), &json!({})).await; load();
                                                            })>{t("Restore")}</button>
                                                    }.into_any() } else { view! {
                                                        <button type="button" class="rounded px-2 py-1 text-xs text-red-400 hover:bg-red-500/10"
                                                            on:click=move |_| leptos::task::spawn_local(async move {
                                                                let _ = api::delete::<Value>(&format!("/api/v1/admin/rooms/{rid}")).await; load();
                                                            })>{t("Delete")}</button>
                                                    }.into_any() }}
                                                </div>
                                            </td>
                                        </tr>
                                    }
                                }).collect::<Vec<_>>()}
                        </tbody>
                    </table>
                </div>
                {pager(page, last_page, load)}
            </Show>
            <Show when=move || editing.get().is_some() || creating.get()>
                {move || {
                    let f = form.get();
                    if f.is_null() { return view! {<div/>}.into_any(); }
                    let rid = editing.get().unwrap_or(0);
                    let is_new = creating.get_untracked();
                    let name = RwSignal::new(f["name"].as_str().unwrap_or("").to_string());
                    let description = RwSignal::new(f["description"].as_str().unwrap_or("").to_string());
                    let category_id = RwSignal::new(f["category_id"].as_i64().unwrap_or(1));
                    let tracks_by_round = RwSignal::new(f["tracks_by_round"].as_i64().unwrap_or(15));
                    let track_duration = RwSignal::new(f["track_duration"].as_i64().unwrap_or(30));
                    let pbt = RwSignal::new(f["pause_between_tracks"].as_i64().unwrap_or(5));
                    let pbr = RwSignal::new(f["pause_between_rounds"].as_i64().unwrap_or(10));
                    let is_public = RwSignal::new(f["is_public"].as_bool().unwrap_or(false));
                    let is_pro = RwSignal::new(f["is_pro"].as_bool().unwrap_or(false));
                    let is_random = RwSignal::new(f["is_random"].as_bool().unwrap_or(false));
                    let is_active = RwSignal::new(f["is_active"].as_bool().unwrap_or(true));
                    let is_chat = RwSignal::new(f["is_chat_active"].as_bool().unwrap_or(true));
                    let webhook = RwSignal::new(f["discord_webhook_url"].as_str().unwrap_or("").to_string());
                    let color = RwSignal::new(f["color"].as_str().unwrap_or("").to_string());
                    let password = RwSignal::new(String::new());
                    view! {
                        <form class="card mt-6 grid gap-3 p-5 md:grid-cols-3" on:submit=move |ev| {
                            ev.prevent_default();
                            let body = json!({
                                "name": name.get_untracked(), "description": description.get_untracked(),
                                "category_id": category_id.get_untracked(),
                                "tracks_by_round": tracks_by_round.get_untracked(),
                                "track_duration": track_duration.get_untracked(),
                                "pause_between_tracks": pbt.get_untracked(),
                                "pause_between_rounds": pbr.get_untracked(),
                                "is_public": is_public.get_untracked(), "is_pro": is_pro.get_untracked(),
                                "is_random": is_random.get_untracked(), "is_active": is_active.get_untracked(),
                                "is_chat_active": is_chat.get_untracked(),
                                "discord_webhook_url": webhook.get_untracked(),
                                "color": color.get_untracked(),
                                "password": if password.get_untracked().is_empty() { Value::Null } else { json!(password.get_untracked()) },
                            });
                            leptos::task::spawn_local(async move {
                                let r = if is_new {
                                    api::post::<Value,_>("/api/v1/admin/rooms", &body).await
                                } else {
                                    api::put::<Value,_>(&format!("/api/v1/admin/rooms/{rid}"), &body).await
                                };
                                match r {
                                    Ok(_) => { editing.set(None); creating.set(false); load(); }
                                    Err(e) => error.set(Some(e.message)),
                                }
                            });
                        }>
                            <h2 class="font-bold text-white md:col-span-3">
                                {move || if creating.get() { t("New room") } else { t("Edit room") }}</h2>
                            <label class="text-sm text-white/60">{t("Name")}
                                <input type="text" required maxlength="30" class="mt-1 w-full rounded-lg border border-white/10 bg-surface-base px-3 py-2 text-white outline-none"
                                    prop:value=name on:input=move |ev| name.set(event_target_value(&ev))/></label>
                            <label class="text-sm text-white/60">{t("Category")}
                                <select class="mt-1 w-full rounded-lg border border-white/10 bg-surface-base px-3 py-2 text-white"
                                    prop:value=move || category_id.get().to_string()
                                    on:change=move |ev| category_id.set(event_target_value(&ev).parse().unwrap_or(1))>
                                    {categories.get().into_iter().map(|c| view! {
                                        <option value=c["id"].as_i64().unwrap_or(0).to_string()>{c["name"].as_str().unwrap_or("").to_string()}</option>
                                    }).collect::<Vec<_>>()}
                                </select></label>
                            <label class="text-sm text-white/60 md:col-span-1">{t("Description")}
                                <input type="text" class="mt-1 w-full rounded-lg border border-white/10 bg-surface-base px-3 py-2 text-white outline-none"
                                    prop:value=description on:input=move |ev| description.set(event_target_value(&ev))/></label>
                            <label class="text-sm text-white/60">{t("Tracks/round")}
                                <input type="number" min="1" max="50" class="mt-1 w-full rounded-lg border border-white/10 bg-surface-base px-3 py-2 text-white outline-none"
                                    prop:value=move || tracks_by_round.get().to_string()
                                    on:input=move |ev| tracks_by_round.set(event_target_value(&ev).parse().unwrap_or(15))/></label>
                            <label class="text-sm text-white/60">{t("Track duration")}
                                <input type="number" min="5" max="30" class="mt-1 w-full rounded-lg border border-white/10 bg-surface-base px-3 py-2 text-white outline-none"
                                    prop:value=move || track_duration.get().to_string()
                                    on:input=move |ev| track_duration.set(event_target_value(&ev).parse().unwrap_or(30))/></label>
                            <label class="text-sm text-white/60">{t("Pause tracks")}
                                <input type="number" min="0" max="60" class="mt-1 w-full rounded-lg border border-white/10 bg-surface-base px-3 py-2 text-white outline-none"
                                    prop:value=move || pbt.get().to_string()
                                    on:input=move |ev| pbt.set(event_target_value(&ev).parse().unwrap_or(5))/></label>
                            <label class="text-sm text-white/60">{t("Pause rounds")}
                                <input type="number" min="0" max="60" class="mt-1 w-full rounded-lg border border-white/10 bg-surface-base px-3 py-2 text-white outline-none"
                                    prop:value=move || pbr.get().to_string()
                                    on:input=move |ev| pbr.set(event_target_value(&ev).parse().unwrap_or(10))/></label>
                            <label class="text-sm text-white/60">{t("Discord webhook")}
                                <input type="url" class="mt-1 w-full rounded-lg border border-white/10 bg-surface-base px-3 py-2 text-white outline-none"
                                    prop:value=webhook on:input=move |ev| webhook.set(event_target_value(&ev))/></label>
                            <label class="text-sm text-white/60">{t("New password")}
                                <input type="text" class="mt-1 w-full rounded-lg border border-white/10 bg-surface-base px-3 py-2 text-white outline-none"
                                    prop:value=password on:input=move |ev| password.set(event_target_value(&ev))/></label>
                            <div class="flex flex-wrap gap-4 md:col-span-3">
                                {[("Public", is_public), ("Pro", is_pro), ("Random", is_random), ("Active", is_active), ("Chat", is_chat)]
                                    .into_iter().map(|(lbl, sig)| view! {
                                        <label class="flex items-center gap-2 text-sm text-white/70">
                                            <input type="checkbox" prop:checked=sig
                                                on:change=move |ev| sig.set(event_target_checked(&ev))/>{t(lbl)}
                                        </label>
                                    }).collect::<Vec<_>>()}
                            </div>
                            <div class="flex gap-2 md:col-span-3">
                                <button type="submit" class="btn-primary !px-4 !py-2 text-sm">{t("Save")}</button>
                                <button type="button" class="rounded-lg border border-white/10 px-4 py-2 text-sm text-white/70"
                                    on:click=move |_| { editing.set(None); creating.set(false); }>{t("Cancel")}</button>
                            </div>
                        </form>
                    }.into_any()
                }}
            </Show>
        </AdminShell>
    }
}

#[component]
pub fn AdminPlaylists() -> impl IntoView {
    let data = RwSignal::new(Value::Null);
    let loading = RwSignal::new(true);
    let error = RwSignal::new(Option::<String>::None);
    let page = RwSignal::new(1i64);
    let last_page = RwSignal::new(1i64);
    let search = RwSignal::new(String::new());
    let editing = RwSignal::new(Option::<i64>::None);
    let creating = RwSignal::new(false);
    let form = RwSignal::new(json!({"name":"","description":"","is_public":false}));

    let load = move || {
        let s = search.get_untracked();
        let p = page.get_untracked();
        leptos::task::spawn_local(async move {
            match api::get::<Value>(&format!(
                "/api/v1/admin/playlists?page={p}&search={}",
                urlencoding(&s)
            ))
            .await
            {
                Ok(v) => {
                    last_page.set(v["playlists"]["last_page"].as_i64().unwrap_or(1));
                    data.set(v["playlists"].clone());
                }
                Err(e) => error.set(Some(e.message)),
            }
            loading.set(false);
        });
    };
    load();

    view! {
        <AdminShell active="/admin/playlists">
            <ErrorLine error=error/>
            <div class="mb-4 flex items-center justify-between gap-2">
                {filter_bar(search, None, move || { page.set(1); load(); })}
                <button type="button" class="btn-primary !px-4 !py-2 text-sm"
                    on:click=move |_| {
                        form.set(json!({"name":"","description":"","is_public":false}));
                        editing.set(None);
                        creating.set(true);
                    }>{t("New playlist")}</button>
            </div>
            <Show when=move || !loading.get() fallback=move || view! {
                <div class="py-16 text-center text-white/60">{t("Loading")}"…"</div>
            }>
                <div class="card overflow-x-auto">
                    <table class="w-full text-left text-sm">
                        <thead class="text-xs uppercase text-white/40">
                            <tr><th class="px-4 py-3">{t("Playlist")}</th><th class="px-4 py-3">{t("Owner")}</th>
                                <th class="px-4 py-3">{t("Tracks")}</th><th class="px-4 py-3">{t("Public")}</th>
                                <th class="px-4 py-3 text-right">{t("Actions")}</th></tr>
                        </thead>
                        <tbody>
                            {move || data.get()["data"].as_array().cloned().unwrap_or_default()
                                .into_iter().map(|p| {
                                    let pid = p["id"].as_i64().unwrap_or(0);
                                    let name = p["name"].as_str().unwrap_or("").to_string();
                                    let owner = p["owner"]["name"].as_str().unwrap_or("-").to_string();
                                    let count = p["tracks_count"].as_i64().unwrap_or(0);
                                    let is_public = p["is_public"].as_bool().unwrap_or(false);
                                    let edit_p = p.clone();
                                    view! {
                                        <tr class="border-b border-white/5 last:border-0">
                                            <td class="px-4 py-2 font-medium text-white">
                                                <A href=format!("/playlists/{pid}/edit") attr:class="hover:text-brand-accent-light">{name}</A>
                                            </td>
                                            <td class="px-4 py-2 text-white/70">{owner}</td>
                                            <td class="px-4 py-2 text-white/70">{count}</td>
                                            <td class="px-4 py-2">{badge(is_public, "Public", "Private")}</td>
                                            <td class="px-4 py-2 text-right">
                                                <div class="flex justify-end gap-1">
                                                    <button type="button" class="rounded px-2 py-1 text-xs text-white/60 hover:bg-white/10"
                                                        on:click=move |_| {
                                                            form.set(json!({
                                                                "name": edit_p["name"].as_str().unwrap_or(""),
                                                                "description": edit_p["description"].as_str().unwrap_or(""),
                                                                "is_public": edit_p["is_public"].as_bool().unwrap_or(false),
                                                            }));
                                                            editing.set(Some(pid));
                                                        }>{t("Edit")}</button>
                                                    <button type="button" class="rounded px-2 py-1 text-xs text-red-400 hover:bg-red-500/10"
                                                        on:click=move |_| leptos::task::spawn_local(async move {
                                                            let _ = api::delete::<Value>(&format!("/api/v1/admin/playlists/{pid}")).await; load();
                                                        })>{t("Delete")}</button>
                                                </div>
                                            </td>
                                        </tr>
                                    }
                                }).collect::<Vec<_>>()}
                        </tbody>
                    </table>
                </div>
                {pager(page, last_page, load)}
            </Show>
            <Show when=move || editing.get().is_some() || creating.get()>
                <form class="card mt-6 grid max-w-lg gap-3 p-5" on:submit=move |ev| {
                    ev.prevent_default();
                    let f = form.get(); let pid = editing.get().unwrap_or(0); let is_new = creating.get_untracked();
                    leptos::task::spawn_local(async move {
                        let r = if is_new {
                            api::post::<Value,_>("/api/v1/admin/playlists", &f).await
                        } else {
                            api::put::<Value,_>(&format!("/api/v1/admin/playlists/{pid}"), &f).await
                        };
                        match r {
                            Ok(_) => { editing.set(None); creating.set(false); load(); }
                            Err(e) => error.set(Some(e.message)),
                        }
                    });
                }>
                    <h2 class="font-bold text-white">{move || if creating.get() { t("New playlist") } else { t("Edit playlist") }}</h2>
                    <label class="text-sm text-white/60">{t("Name")}
                        <input type="text" required maxlength="50" class="mt-1 w-full rounded-lg border border-white/10 bg-surface-base px-3 py-2 text-white outline-none"
                            prop:value=move || form.get()["name"].as_str().unwrap_or("").to_string()
                            on:input=move |ev| form.update(|f| f["name"] = json!(event_target_value(&ev)))/></label>
                    <label class="text-sm text-white/60">{t("Description")}
                        <input type="text" class="mt-1 w-full rounded-lg border border-white/10 bg-surface-base px-3 py-2 text-white outline-none"
                            prop:value=move || form.get()["description"].as_str().unwrap_or("").to_string()
                            on:input=move |ev| form.update(|f| f["description"] = json!(event_target_value(&ev)))/></label>
                    <label class="flex items-center gap-2 text-sm text-white/70">
                        <input type="checkbox" prop:checked=move || form.get()["is_public"].as_bool().unwrap_or(false)
                            on:change=move |ev| form.update(|f| f["is_public"] = json!(event_target_checked(&ev)))/>
                        {t("Public")}
                    </label>
                    <div class="flex gap-2">
                        <button type="submit" class="btn-primary !px-4 !py-2 text-sm">{t("Save")}</button>
                        <button type="button" class="rounded-lg border border-white/10 px-4 py-2 text-sm text-white/70"
                            on:click=move |_| { editing.set(None); creating.set(false); }>{t("Cancel")}</button>
                    </div>
                </form>
            </Show>
        </AdminShell>
    }
}

// ---- categories / answer-types / pages / faqs --------------------------------

#[component]
pub fn AdminCategories() -> impl IntoView {
    let items = RwSignal::new(Vec::<Value>::new());
    let error = RwSignal::new(Option::<String>::None);
    let name = RwSignal::new(String::new());
    let editing = RwSignal::new(Option::<i64>::None);
    let edit_name = RwSignal::new(String::new());

    let load = move || {
        leptos::task::spawn_local(async move {
            if let Ok(v) = api::get::<Value>("/api/v1/admin/categories").await {
                items.set(v["categories"].as_array().cloned().unwrap_or_default());
            }
        })
    };
    load();

    view! {
        <AdminShell active="/admin/categories">
            <ErrorLine error=error/>
            <form class="mb-6 flex max-w-md gap-2" on:submit=move |ev| {
                ev.prevent_default();
                let n = name.get_untracked();
                leptos::task::spawn_local(async move {
                    match api::post::<Value,_>("/api/v1/admin/categories", &json!({"name": n})).await {
                        Ok(_) => { name.set(String::new()); load(); }
                        Err(e) => error.set(Some(e.message)),
                    }
                });
            }>
                <input type="text" required maxlength="50" placeholder=t("New category")
                    class="flex-1 rounded-lg border border-white/10 bg-surface-base px-3 py-2 text-white outline-none"
                    prop:value=name on:input=move |ev| name.set(event_target_value(&ev))/>
                <button type="submit" class="btn-primary !px-4 !py-2 text-sm">{t("Add")}</button>
            </form>
            <div class="card">
                {move || items.get().into_iter().map(|c| {
                    let cid = c["id"].as_i64().unwrap_or(0);
                    let cname = c["name"].as_str().unwrap_or("").to_string();
                    let ec = cname.clone();
                    if editing.get() == Some(cid) {
                        view! {
                            <div class="flex items-center justify-between border-b border-white/5 px-4 py-3 last:border-0">
                                <input type="text" class="rounded border border-white/10 bg-surface-base px-2 py-1 text-white"
                                    prop:value=edit_name on:input=move |ev| edit_name.set(event_target_value(&ev))/>
                                <div class="flex gap-1">
                                    <button type="button" class="rounded px-2 py-1 text-xs text-emerald-300 hover:bg-emerald-500/10"
                                        on:click=move |_| {
                                            let n = edit_name.get_untracked();
                                            leptos::task::spawn_local(async move {
                                                let _ = api::put::<Value,_>(&format!("/api/v1/admin/categories/{cid}"), &json!({"name": n})).await;
                                                editing.set(None); load();
                                            });
                                        }>{t("Save")}</button>
                                    <button type="button" class="rounded px-2 py-1 text-xs text-white/60 hover:bg-white/10"
                                        on:click=move |_| editing.set(None)>{t("Cancel")}</button>
                                </div>
                            </div>
                        }.into_any()
                    } else {
                        view! {
                            <div class="flex items-center justify-between border-b border-white/5 px-4 py-3 last:border-0">
                                <span class="text-white">{cname}</span>
                                <div class="flex gap-1">
                                    <button type="button" class="rounded px-2 py-1 text-xs text-white/60 hover:bg-white/10"
                                        on:click=move |_| { edit_name.set(ec.clone()); editing.set(Some(cid)); }>
                                        {t("Edit")}
                                    </button>
                                    <button type="button" class="rounded px-2 py-1 text-xs text-red-400 hover:bg-red-500/10"
                                        on:click=move |_| leptos::task::spawn_local(async move {
                                            let _ = api::delete::<Value>(&format!("/api/v1/admin/categories/{cid}")).await; load();
                                        })>{t("Delete")}</button>
                                </div>
                            </div>
                        }.into_any()
                    }
                }).collect::<Vec<_>>()}
            </div>
        </AdminShell>
    }
}

#[component]
pub fn AdminAnswerTypes() -> impl IntoView {
    let items = RwSignal::new(Vec::<Value>::new());
    let error = RwSignal::new(Option::<String>::None);
    let form = RwSignal::new(json!({"name":"","pronoun":"","svg_icon":""}));
    let editing = RwSignal::new(Option::<i64>::None);

    let load = move || {
        leptos::task::spawn_local(async move {
            if let Ok(v) = api::get::<Value>("/api/v1/admin/answer-types").await {
                items.set(v["answer_types"].as_array().cloned().unwrap_or_default());
            }
        })
    };
    load();

    view! {
        <AdminShell active="/admin/answer-types">
            <ErrorLine error=error/>
            <form class="card mb-6 grid gap-3 p-5 md:grid-cols-4" on:submit=move |ev| {
                ev.prevent_default();
                let f = form.get(); let eid = editing.get();
                leptos::task::spawn_local(async move {
                    let r = if let Some(id) = eid {
                        api::put::<Value,_>(&format!("/api/v1/admin/answer-types/{id}"), &f).await
                    } else {
                        api::post::<Value,_>("/api/v1/admin/answer-types", &f).await
                    };
                    match r {
                        Ok(_) => { form.set(json!({"name":"","pronoun":"","svg_icon":""})); editing.set(None); load(); }
                        Err(e) => error.set(Some(e.message)),
                    }
                });
            }>
                <input type="text" required maxlength="50" placeholder=t("Name")
                    class="rounded-lg border border-white/10 bg-surface-base px-3 py-2 text-white outline-none"
                    prop:value=move || form.get()["name"].as_str().unwrap_or("").to_string()
                    on:input=move |ev| form.update(|f| f["name"] = json!(event_target_value(&ev)))/>
                <input type="text" maxlength="10" placeholder=t("Pronoun")
                    class="rounded-lg border border-white/10 bg-surface-base px-3 py-2 text-white outline-none"
                    prop:value=move || form.get()["pronoun"].as_str().unwrap_or("").to_string()
                    on:input=move |ev| form.update(|f| f["pronoun"] = json!(event_target_value(&ev)))/>
                <input type="text" placeholder="svg icon"
                    class="rounded-lg border border-white/10 bg-surface-base px-3 py-2 text-white outline-none"
                    prop:value=move || form.get()["svg_icon"].as_str().unwrap_or("").to_string()
                    on:input=move |ev| form.update(|f| f["svg_icon"] = json!(event_target_value(&ev)))/>
                <div class="flex gap-2">
                    <button type="submit" class="btn-primary !px-4 !py-2 text-sm">
                        {move || if editing.get().is_some() { t("Save") } else { t("Add") }}
                    </button>
                    <Show when=move || editing.get().is_some()>
                        <button type="button" class="rounded-lg border border-white/10 px-4 py-2 text-sm text-white/70"
                            on:click=move |_| { editing.set(None); form.set(json!({"name":"","pronoun":"","svg_icon":""})); }>
                            {t("Cancel")}
                        </button>
                    </Show>
                </div>
            </form>
            <div class="card">
                {move || items.get().into_iter().map(|a| {
                    let aid = a["id"].as_i64().unwrap_or(0);
                    let aname = a["name"].as_str().unwrap_or("").to_string();
                    let ea = a.clone();
                    view! {
                        <div class="flex items-center justify-between border-b border-white/5 px-4 py-3 last:border-0">
                            <span class="text-white">{aname}</span>
                            <div class="flex gap-1">
                                <button type="button" class="rounded px-2 py-1 text-xs text-white/60 hover:bg-white/10"
                                    on:click=move |_| {
                                        form.set(json!({
                                            "name": ea["name"].as_str().unwrap_or(""),
                                            "pronoun": ea["pronoun"].as_str().unwrap_or(""),
                                            "svg_icon": ea["icon"].as_str().or(ea["svg_icon"].as_str()).unwrap_or(""),
                                        }));
                                        editing.set(Some(aid));
                                    }>{t("Edit")}</button>
                                <button type="button" class="rounded px-2 py-1 text-xs text-red-400 hover:bg-red-500/10"
                                    on:click=move |_| leptos::task::spawn_local(async move {
                                        let _ = api::delete::<Value>(&format!("/api/v1/admin/answer-types/{aid}")).await; load();
                                    })>{t("Delete")}</button>
                            </div>
                        </div>
                    }
                }).collect::<Vec<_>>()}
            </div>
        </AdminShell>
    }
}

#[component]
pub fn AdminPages() -> impl IntoView {
    let items = RwSignal::new(Vec::<Value>::new());
    let error = RwSignal::new(Option::<String>::None);
    let form = RwSignal::new(json!({"title":"","content":"","parent_id":null}));
    let editing = RwSignal::new(Option::<i64>::None);
    let show_form = RwSignal::new(false);

    let load = move || {
        leptos::task::spawn_local(async move {
            if let Ok(v) = api::get::<Value>("/api/v1/admin/pages").await {
                items.set(v["pages"].as_array().cloned().unwrap_or_default());
            }
        })
    };
    load();

    view! {
        <AdminShell active="/admin/pages">
            <ErrorLine error=error/>
            <button type="button" class="btn-primary mb-4 !px-4 !py-2 text-sm"
                on:click=move |_| { form.set(json!({"title":"","content":"","parent_id":null})); editing.set(None); show_form.set(true); }>
                {t("New page")}
            </button>
            <Show when=move || show_form.get()>
                <form class="card mb-6 grid gap-3 p-5" on:submit=move |ev| {
                    ev.prevent_default();
                    let f = form.get(); let eid = editing.get();
                    leptos::task::spawn_local(async move {
                        let r = if let Some(id) = eid {
                            api::put::<Value,_>(&format!("/api/v1/admin/pages/{id}"), &f).await
                        } else {
                            api::post::<Value,_>("/api/v1/admin/pages", &f).await
                        };
                        match r {
                            Ok(_) => { show_form.set(false); editing.set(None); load(); }
                            Err(e) => error.set(Some(e.message)),
                        }
                    });
                }>
                    <input type="text" required maxlength="50" placeholder=t("Title")
                        class="rounded-lg border border-white/10 bg-surface-base px-3 py-2 text-white outline-none"
                        prop:value=move || form.get()["title"].as_str().unwrap_or("").to_string()
                        on:input=move |ev| form.update(|f| f["title"] = json!(event_target_value(&ev)))/>
                    <textarea required rows="10" placeholder="Contenu (markdown)"
                        class="rounded-lg border border-white/10 bg-surface-base px-3 py-2 text-white outline-none"
                        prop:value=move || form.get()["content"].as_str().unwrap_or("").to_string()
                        on:input=move |ev| form.update(|f| f["content"] = json!(event_target_value(&ev)))/>
                    <div class="flex gap-2">
                        <button type="submit" class="btn-primary !px-4 !py-2 text-sm">{t("Save")}</button>
                        <button type="button" class="rounded-lg border border-white/10 px-4 py-2 text-sm text-white/70"
                            on:click=move |_| show_form.set(false)>{t("Cancel")}</button>
                    </div>
                </form>
            </Show>
            <div class="card">
                {move || items.get().into_iter().map(|p| {
                    let pid = p["id"].as_i64().unwrap_or(0);
                    let title = p["title"].as_str().unwrap_or("").to_string();
                    let slug = p["slug"].as_str().unwrap_or("").to_string();
                    let ep = p.clone();
                    view! {
                        <div class="flex items-center justify-between border-b border-white/5 px-4 py-3 last:border-0">
                            <A href=format!("/pages/{slug}") attr:class="text-white hover:text-brand-accent-light">{title}</A>
                            <div class="flex gap-1">
                                <button type="button" class="rounded px-2 py-1 text-xs text-white/60 hover:bg-white/10"
                                    on:click=move |_| {
                                        form.set(json!({
                                            "title": ep["title"].as_str().unwrap_or(""),
                                            "content": ep["content"].as_str().unwrap_or(""),
                                            "parent_id": ep["original_id"].as_i64().or(ep["id"].as_i64()),
                                        }));
                                        editing.set(Some(pid)); show_form.set(true);
                                    }>{t("Edit")}</button>
                                <button type="button" class="rounded px-2 py-1 text-xs text-red-400 hover:bg-red-500/10"
                                    on:click=move |_| leptos::task::spawn_local(async move {
                                        let _ = api::delete::<Value>(&format!("/api/v1/admin/pages/{pid}")).await; load();
                                    })>{t("Delete")}</button>
                            </div>
                        </div>
                    }
                }).collect::<Vec<_>>()}
            </div>
        </AdminShell>
    }
}

#[component]
pub fn AdminFaqs() -> impl IntoView {
    let items = RwSignal::new(Vec::<Value>::new());
    let error = RwSignal::new(Option::<String>::None);
    let form = RwSignal::new(json!({"locale":"en","question":"","answer":""}));
    let editing = RwSignal::new(Option::<i64>::None);
    let show_form = RwSignal::new(false);

    let load = move || {
        leptos::task::spawn_local(async move {
            if let Ok(v) = api::get::<Value>("/api/v1/admin/faqs").await {
                items.set(v["faqs"].as_array().cloned().unwrap_or_default());
            }
        })
    };
    load();

    view! {
        <AdminShell active="/admin/faqs">
            <ErrorLine error=error/>
            <button type="button" class="btn-primary mb-4 !px-4 !py-2 text-sm"
                on:click=move |_| { form.set(json!({"locale":"en","question":"","answer":""})); editing.set(None); show_form.set(true); }>
                {t("New question")}
            </button>
            <Show when=move || show_form.get()>
                <form class="card mb-6 grid gap-3 p-5" on:submit=move |ev| {
                    ev.prevent_default();
                    let f = form.get(); let eid = editing.get();
                    leptos::task::spawn_local(async move {
                        let r = if let Some(id) = eid {
                            api::put::<Value,_>(&format!("/api/v1/admin/faqs/{id}"), &f).await
                        } else {
                            api::post::<Value,_>("/api/v1/admin/faqs", &f).await
                        };
                        match r {
                            Ok(_) => { show_form.set(false); editing.set(None); load(); }
                            Err(e) => error.set(Some(e.message)),
                        }
                    });
                }>
                    <div class="flex gap-3">
                        <select class="rounded-lg border border-white/10 bg-surface-base px-3 py-2 text-white"
                            prop:value=move || form.get()["locale"].as_str().unwrap_or("en").to_string()
                            on:change=move |ev| form.update(|f| f["locale"] = json!(event_target_value(&ev)))>
                            <option value="en">"en"</option>
                            <option value="fr">"fr"</option>
                        </select>
                        <input type="text" required maxlength="255" placeholder=t("Question")
                            class="flex-1 rounded-lg border border-white/10 bg-surface-base px-3 py-2 text-white outline-none"
                            prop:value=move || form.get()["question"].as_str().unwrap_or("").to_string()
                            on:input=move |ev| form.update(|f| f["question"] = json!(event_target_value(&ev)))/>
                    </div>
                    <textarea required rows="6" placeholder=t("Answer")
                        class="rounded-lg border border-white/10 bg-surface-base px-3 py-2 text-white outline-none"
                        prop:value=move || form.get()["answer"].as_str().unwrap_or("").to_string()
                        on:input=move |ev| form.update(|f| f["answer"] = json!(event_target_value(&ev)))/>
                    <div class="flex gap-2">
                        <button type="submit" class="btn-primary !px-4 !py-2 text-sm">{t("Save")}</button>
                        <button type="button" class="rounded-lg border border-white/10 px-4 py-2 text-sm text-white/70"
                            on:click=move |_| show_form.set(false)>{t("Cancel")}</button>
                    </div>
                </form>
            </Show>
            <div class="card">
                {move || items.get().into_iter().map(|fq| {
                    let fid = fq["id"].as_i64().unwrap_or(0);
                    let locale = fq["locale"].as_str().unwrap_or("").to_string();
                    let question = fq["question"].as_str().unwrap_or("").to_string();
                    let efq = fq.clone();
                    view! {
                        <div class="flex items-center justify-between border-b border-white/5 px-4 py-3 last:border-0">
                            <div>
                                <span class="mr-2 rounded bg-white/10 px-1.5 py-0.5 text-xs text-white/60">{locale}</span>
                                <span class="text-white">{question}</span>
                            </div>
                            <div class="flex gap-1">
                                <button type="button" class="rounded px-2 py-1 text-xs text-white/60 hover:bg-white/10"
                                    on:click=move |_| {
                                        form.set(json!({
                                            "locale": efq["locale"].as_str().unwrap_or("en"),
                                            "question": efq["question"].as_str().unwrap_or(""),
                                            "answer": efq["answer"].as_str().unwrap_or(""),
                                        }));
                                        editing.set(Some(fid)); show_form.set(true);
                                    }>{t("Edit")}</button>
                                <button type="button" class="rounded px-2 py-1 text-xs text-red-400 hover:bg-red-500/10"
                                    on:click=move |_| leptos::task::spawn_local(async move {
                                        let _ = api::delete::<Value>(&format!("/api/v1/admin/faqs/{fid}")).await; load();
                                    })>{t("Delete")}</button>
                            </div>
                        </div>
                    }
                }).collect::<Vec<_>>()}
            </div>
        </AdminShell>
    }
}

// ---- data quality ------------------------------------------------------------

/// Tracks present in a room but missing the room's expected screen answer type
/// (Movie/Anime/Cartoon/Video game/... inferred from the majority). Reviewers
/// (admins + public moderators) can preview, apply a suggested value, edit it,
/// or dismiss; structural ops (remove/move/undo) stay admin-only.
#[component]
pub fn AdminDataQuality() -> impl IntoView {
    view! {
        <AdminShell active="/admin/data-quality">
            <DataQualityBody/>
        </AdminShell>
    }
}

/// Shared queue body, rendered under AdminShell or ModShell.
#[component]
pub fn DataQualityBody() -> impl IntoView {
    let auth = use_auth();
    let is_admin = move || auth.user.get().map(|u| u.is_administrator).unwrap_or(false);
    let rooms = RwSignal::new(Vec::<Value>::new());
    let selected = RwSignal::new(Option::<(i64, String)>::None); // (room_id, room_name)
    let type_id = RwSignal::new(0i64);
    let type_name = RwSignal::new(String::new());
    let tracks = RwSignal::new(Vec::<Value>::new());
    let page = RwSignal::new(1i64);
    let last_page = RwSignal::new(1i64);
    let search = RwSignal::new(String::new());
    let error = RwSignal::new(Option::<String>::None);
    let loading = RwSignal::new(false);
    let drafts = RwSignal::new(std::collections::HashMap::<i64, String>::new());
    let busy = RwSignal::new(std::collections::HashSet::<i64>::new());
    let checked = RwSignal::new(std::collections::HashSet::<i64>::new());
    let move_drafts = RwSignal::new(std::collections::HashMap::<i64, String>::new());
    let playlist_options = RwSignal::new(Vec::<Value>::new());
    let show_history = RwSignal::new(false);
    let actions = RwSignal::new(Vec::<Value>::new());
    let dq_tab = RwSignal::new("missing");

    let load_options = move || {
        if !playlist_options.get_untracked().is_empty() {
            return;
        }
        leptos::task::spawn_local(async move {
            if let Ok(v) = api::get::<Value>("/api/v1/admin/data-quality/playlists").await {
                playlist_options.set(v["playlists"].as_array().cloned().unwrap_or_default());
            }
        });
    };

    let load_history = move || {
        leptos::task::spawn_local(async move {
            if let Ok(v) = api::get::<Value>("/api/v1/admin/data-quality/actions").await {
                actions.set(v["actions"].as_array().cloned().unwrap_or_default());
            }
        });
    };

    leptos::task::spawn_local(async move {
        if let Ok(v) = api::get::<Value>("/api/v1/admin/data-quality/rooms").await {
            rooms.set(v["rooms"].as_array().cloned().unwrap_or_default());
        }
    });

    let load = move || {
        let Some((room_id, _)) = selected.get_untracked() else {
            return;
        };
        let p = page.get_untracked();
        let s = search.get_untracked();
        loading.set(true);
        leptos::task::spawn_local(async move {
            match api::get::<Value>(&format!(
                "/api/v1/admin/data-quality/rooms/{room_id}/missing?page={p}&q={}",
                urlencoding(&s)
            ))
            .await
            {
                Ok(v) => {
                    last_page.set(v["last_page"].as_i64().unwrap_or(1).max(1));
                    type_id.set(v["answer_type_id"].as_i64().unwrap_or(0));
                    type_name.set(v["type_name"].as_str().unwrap_or("").to_string());
                    let rows = v["data"].as_array().cloned().unwrap_or_default();
                    let mut dm = drafts.get_untracked();
                    for r in &rows {
                        let tid = r["id"].as_i64().unwrap_or(0);
                        if let Some(sug) = r["suggestion"].as_str() {
                            dm.entry(tid).or_insert_with(|| sug.to_string());
                        }
                    }
                    drafts.set(dm);
                    tracks.set(rows);
                }
                Err(e) => error.set(Some(e.message)),
            }
            loading.set(false);
        });
    };

    let pick_room = move |room: Value| {
        let rid = room["room_id"].as_i64().unwrap_or(0);
        let name = room["room_name"].as_str().unwrap_or("").to_string();
        selected.set(Some((rid, name)));
        page.set(1);
        search.set(String::new());
        load();
    };

    let remove_row = move |tid: i64| {
        tracks.update(|ts| ts.retain(|r| r["id"].as_i64().unwrap_or(0) != tid));
        drafts.update(|d| {
            d.remove(&tid);
        });
        checked.update(|c| {
            c.remove(&tid);
        });
        move_drafts.update(|d| {
            d.remove(&tid);
        });
    };

    view! {
            <ErrorLine error=error/>
            <div class="mb-4 flex flex-wrap gap-2">
                {[("missing", "Missing answers"), ("artists", "Compilation artists"),
                  ("featuring", "Featuring"), ("dupes", "Provider duplicates")]
                    .into_iter().map(|(k, label)| {
                        view! {
                            <button type="button"
                                class=move || if dq_tab.get() == k {
                                    "rounded-lg bg-brand-accent px-3 py-1.5 text-sm font-semibold text-black"
                                } else {
                                    "rounded-lg border border-white/15 px-3 py-1.5 text-sm text-white/60 hover:bg-white/10"
                                }
                                on:click=move |_| dq_tab.set(k)>
                                {t(label)}
                            </button>
                        }
                    }).collect::<Vec<_>>()}
            </div>

            <Show when=move || dq_tab.get() != "missing">
                <DqExtra kind=dq_tab/>
            </Show>

            <div class=move || if dq_tab.get() == "missing" { "" } else { "hidden" }>
            <div class="mb-4 flex flex-wrap items-center justify-between gap-3">
                <p class="max-w-2xl text-sm text-white/60">
                    {t("Tracks present in a room but missing its expected answer type (inferred from the majority). Preview, type the answer, or remove the track.")}
                </p>
                <button type="button" class="rounded border border-white/10 px-3 py-1.5 text-sm text-white/70 hover:bg-white/10"
                    on:click=move |_| {
                        let on = !show_history.get_untracked();
                        show_history.set(on);
                        if on { load_history(); }
                    }>
                    {move || if show_history.get() { t("Back to queue") } else { t("History") }}
                </button>
            </div>

            {move || show_history.get().then(|| view! {
                <div class="overflow-x-auto overflow-hidden rounded-xl border border-white/10">
                    <table class="w-full text-left text-sm">
                        <thead class="border-b border-white/10 text-xs uppercase text-white/50">
                            <tr>
                                <th class="px-4 py-3">{t("Action")}</th>
                                <th class="px-4 py-3">{t("Room")}</th>
                                <th class="px-4 py-3">{t("Value")}</th>
                                <th class="px-4 py-3">{t("By")}</th>
                                <th class="px-4 py-3"></th>
                            </tr>
                        </thead>
                        <tbody>
                            {actions.get().into_iter().map(|a| {
                                let aid = a["id"].as_i64().unwrap_or(0);
                                let act = a["action"].as_str().unwrap_or("").to_string();
                                let is_dismiss = act == "dismiss";
                                let is_remove = act == "remove_track";
                                let badge_cls = match act.as_str() {
                                    "add_answer" => "rounded bg-emerald-500/20 px-1.5 py-0.5 text-xs text-emerald-300",
                                    "remove_track" => "rounded bg-red-500/20 px-1.5 py-0.5 text-xs text-red-300",
                                    _ => "rounded bg-white/10 px-1.5 py-0.5 text-xs text-white/60",
                                };
                                view! {
                                    <tr class="border-b border-white/5 last:border-0">
                                        <td class="px-4 py-2.5"><span class=badge_cls>{act.clone()}</span></td>
                                        <td class="px-4 py-2.5 text-white/70">{a["room_name"].as_str().unwrap_or("-").to_string()}</td>
                                        <td class="px-4 py-2.5 text-white">
                                            {a["value"].as_str().map(|v| v.to_string())
                                                .unwrap_or_else(|| format!("track #{}", a["track_id"].as_i64().unwrap_or(0)))}
                                        </td>
                                        <td class="px-4 py-2.5 text-white/50">{a["reviewer"].as_str().unwrap_or("").to_string()}</td>
                                        <td class="px-4 py-2.5 text-right">
                                            {is_dismiss.then(|| view! {
                                                <button type="button" class="rounded bg-white/10 px-2.5 py-1 text-xs text-white/70 hover:bg-white/20"
                                                    on:click=move |_| leptos::task::spawn_local(async move {
                                                        let _ = api::post_no_content(
                                                            &format!("/api/v1/admin/data-quality/actions/{aid}/restore"),
                                                            &json!({}),
                                                        ).await;
                                                        actions.update(|xs| xs.retain(|x| x["id"].as_i64().unwrap_or(0) != aid));
                                                    })>
                                                    {t("Undismiss")}
                                                </button>
                                            })}
                                            {(is_remove && is_admin()).then(|| view! {
                                                <button type="button" class="rounded bg-emerald-500/15 px-2.5 py-1 text-xs text-emerald-300 hover:bg-emerald-500/25"
                                                    title=t("Restore track and answers from the audit snapshot")
                                                    on:click=move |_| leptos::task::spawn_local(async move {
                                                        match api::post::<Value, Value>(
                                                            &format!("/api/v1/admin/data-quality/actions/{aid}/undo"),
                                                            &json!({}),
                                                        ).await {
                                                            Ok(_) => load_history(),
                                                            Err(e) => error.set(Some(e.message)),
                                                        }
                                                    })>
                                                    {t("Undo")}
                                                </button>
                                            })}
                                        </td>
                                    </tr>
                                }
                            }).collect::<Vec<_>>()}
                        </tbody>
                    </table>
                </div>
            })}

            {move || {
                if show_history.get() { return None; }
                selected.get().map(|(rid, rname)| {
                view! {
                    <div class="mb-3 flex flex-wrap items-center gap-3">
                        <button type="button" class="rounded border border-white/10 px-3 py-1.5 text-sm text-white/70 hover:bg-white/10"
                            on:click=move |_| { selected.set(None); tracks.set(vec![]); }>
                            "← " {t("All rooms")}
                        </button>
                        <h2 class="text-lg font-semibold text-white">{rname.clone()}</h2>
                        <span class="rounded bg-brand-accent/20 px-2 py-0.5 text-xs font-medium text-brand-accent">
                            {t("Expected type")} ": " {type_name.get()}
                        </span>
                    </div>
                    {filter_bar(search, None, load)}
                    <Show when=move || loading.get()>
                        <div class="py-8 text-center text-white/50">{t("Loading")}"…"</div>
                    </Show>
                    {move || (!checked.get().is_empty()).then(|| {
                        let n = checked.get().len();
                        view! {
                            <div class="mb-2 flex items-center gap-3 rounded-lg border border-brand-accent/30 bg-brand-accent/10 px-4 py-2">
                                <span class="text-sm text-white">{n} {t("selected")}</span>
                                <button type="button" class="rounded bg-brand-accent px-3 py-1 text-xs font-semibold text-black"
                                    on:click=move |_| {
                                        let ids: Vec<i64> = checked.get_untracked().iter().copied().collect();
                                        leptos::task::spawn_local(async move {
                                            for tid in ids {
                                                let value = drafts.get_untracked().get(&tid).cloned().unwrap_or_default();
                                                if value.trim().is_empty() { continue; }
                                                busy.update(|b| { b.insert(tid); });
                                                let res = api::post::<Value, Value>(
                                                    &format!("/api/v1/admin/data-quality/tracks/{tid}/answer"),
                                                    &json!({"room_id": rid, "playlist_id": tracks.get_untracked()
                                                        .iter().find(|r| r["id"].as_i64() == Some(tid))
                                                        .and_then(|r| r["playlist_id"].as_i64()).unwrap_or(0),
                                                         "value": value.trim()}),
                                                ).await;
                                                if let Err(e) = res { error.set(Some(e.message)); }
                                                else { remove_row(tid); }
                                                busy.update(|b| { b.remove(&tid); });
                                            }
                                            checked.set(std::collections::HashSet::new());
                                        });
                                    }>
                                    {t("Apply selected")}
                                </button>
                                <button type="button" class="rounded border border-white/15 px-3 py-1 text-xs text-white/60 hover:bg-white/10"
                                    on:click=move |_| checked.set(std::collections::HashSet::new())>
                                    {t("Clear")}
                                </button>
                            </div>
                        }
                    })}
                    <div class="overflow-hidden rounded-xl border border-white/10">
                        {move || tracks.get().into_iter().map(|tr| {
                            let tid = tr["id"].as_i64().unwrap_or(0);
                            let pid = tr["playlist_id"].as_i64().unwrap_or(0);
                            let artist = tr["artist"].as_str().unwrap_or("?").to_string();
                            let title = tr["title"].as_str().unwrap_or("?").to_string();
                            let preview = tr["preview_url"].as_str().unwrap_or("").to_string();
                            let purl = tr["provider_url"].as_str().map(|s| s.to_string());
                            let album = tr["album"].as_str().map(|s| s.to_string());
                            let mb = tr["mb_work"].as_str().map(|s| s.to_string());
                            let dict = tr["dict_work"].as_str().map(|s| s.to_string());
                            let conf = tr["confidence"].as_str().map(|s| s.to_string());
                            let rid2 = rid;
                            view! {
                                <div class="flex flex-wrap items-center gap-2 border-b border-white/5 px-4 py-2.5 last:border-0">
                                    <input type="checkbox" class="h-4 w-4 accent-brand-accent"
                                        prop:checked=move || checked.get().contains(&tid)
                                        on:change=move |ev| {
                                            let on = event_target_checked(&ev);
                                            checked.update(|c| { if on { c.insert(tid); } else { c.remove(&tid); } });
                                        }/>
                                    {(!preview.is_empty()).then(|| view! {
                                        <audio src=preview.clone() controls preload="none"
                                            class="h-8 w-40 rounded"></audio>
                                    })}
                                    <div class="min-w-48 flex-1">
                                        <div class="truncate text-sm text-white">{title.clone()}</div>
                                        <div class="truncate text-xs text-white/50">{artist.clone()}</div>
                                        <div class="mt-0.5 flex flex-wrap items-center gap-1">
                                            {conf.map(|c| {
                                                let cls = match c.as_str() {
                                                    "high" => "rounded bg-emerald-500/20 px-1.5 py-0.5 text-[10px] font-medium text-emerald-300",
                                                    "medium" => "rounded bg-amber-500/20 px-1.5 py-0.5 text-[10px] font-medium text-amber-300",
                                                    _ => "rounded bg-white/10 px-1.5 py-0.5 text-[10px] font-medium text-white/50",
                                                };
                                                view! { <span class=cls>{c.clone()}</span> }
                                            })}
                                            {album.map(|a| view! {
                                                <span class="max-w-60 truncate text-[10px] text-white/40" title=a.clone()>
                                                    "album: " {a.clone()}
                                                </span>
                                            })}
                                            {mb.map(|m| view! {
                                                <span class="rounded bg-sky-500/15 px-1.5 py-0.5 text-[10px] text-sky-300" title=m.clone()>
                                                    "MB: " {m.clone()}
                                                </span>
                                            })}
                                            {dict.map(|d| view! {
                                                <span class="rounded bg-violet-500/15 px-1.5 py-0.5 text-[10px] text-violet-300" title=d.clone()>
                                                    "dict: " {d.clone()}
                                                </span>
                                            })}
                                        </div>
                                    </div>
                                    {purl.map(|u| view! {
                                        <a href=u target="_blank" class="text-xs text-brand-accent hover:underline">"deezer ↗"</a>
                                    })}
                                    <input type="text"
                                        class="w-52 rounded-lg border border-white/10 bg-surface-base px-2.5 py-1.5 text-sm text-white outline-none"
                                        prop:value=move || drafts.get().get(&tid).cloned().unwrap_or_default()
                                        on:input=move |ev| {
                                            drafts.update(|d| { d.insert(tid, event_target_value(&ev)); });
                                        }/>
                                    <button type="button"
                                        class="rounded-lg bg-brand-accent px-3 py-1.5 text-xs font-semibold text-black disabled:opacity-40"
                                        disabled=move || busy.get().contains(&tid)
                                            || drafts.get().get(&tid).map(|v| v.trim().is_empty()).unwrap_or(true)
                                        on:click=move |_| {
                                            busy.update(|b| { b.insert(tid); });
                                            let value = drafts.get_untracked().get(&tid).cloned().unwrap_or_default();
                                            leptos::task::spawn_local(async move {
                                                let res = api::post::<Value, Value>(
                                                    &format!("/api/v1/admin/data-quality/tracks/{tid}/answer"),
                                                    &json!({"room_id": rid2, "playlist_id": pid, "value": value.trim()}),
                                                ).await;
                                                if let Err(e) = res { error.set(Some(e.message)); }
                                                else { remove_row(tid); }
                                                busy.update(|b| { b.remove(&tid); });
                                            });
                                        }>
                                        {t("Add")}
                                    </button>
                                    <button type="button"
                                        class="rounded-lg border border-white/15 px-3 py-1.5 text-xs text-white/60 hover:bg-white/10 disabled:opacity-40"
                                        title=t("Keep the track but stop flagging it")
                                        disabled=move || busy.get().contains(&tid)
                                        on:click=move |_| {
                                            busy.update(|b| { b.insert(tid); });
                                            leptos::task::spawn_local(async move {
                                                let res = api::post::<Value, Value>(
                                                    &format!("/api/v1/admin/data-quality/tracks/{tid}/dismiss"),
                                                    &json!({"room_id": rid2, "playlist_id": pid}),
                                                ).await;
                                                if let Err(e) = res { error.set(Some(e.message)); }
                                                else { remove_row(tid); }
                                                busy.update(|b| { b.remove(&tid); });
                                            });
                                        }>
                                        {t("Dismiss")}
                                    </button>
                                    {is_admin().then(|| view! {
                                    <button type="button"
                                        class="rounded-lg border border-red-500/30 px-3 py-1.5 text-xs text-red-400 hover:bg-red-500/10 disabled:opacity-40"
                                        disabled=move || busy.get().contains(&tid)
                                        on:click=move |_| {
                                            let label = format!("{} - {} ?", artist, title);
                                            let ok = web_sys::window()
                                                .and_then(|w| w.confirm_with_message(&label).ok())
                                                .unwrap_or(false);
                                            if !ok { return; }
                                            busy.update(|b| { b.insert(tid); });
                                            leptos::task::spawn_local(async move {
                                                let res = api::post::<Value, Value>(
                                                    &format!("/api/v1/admin/data-quality/tracks/{tid}/remove"),
                                                    &json!({"room_id": rid2, "playlist_id": pid}),
                                                ).await;
                                                if let Err(e) = res { error.set(Some(e.message)); }
                                                else { remove_row(tid); }
                                                busy.update(|b| { b.remove(&tid); });
                                            });
                                        }>
                                        {t("Remove")}
                                    </button>
                                    })}
                                    {is_admin().then(|| view! {
                                    <div class="flex items-center gap-1">
                                        <input type="text" list="dq-playlists" placeholder=t("Move to playlist #")
                                            class="w-36 rounded-lg border border-white/10 bg-surface-base px-2 py-1.5 text-xs text-white outline-none"
                                            on:focus=move |_| load_options()
                                            prop:value=move || move_drafts.get().get(&tid).cloned().unwrap_or_default()
                                            on:input=move |ev| {
                                                move_drafts.update(|d| { d.insert(tid, event_target_value(&ev)); });
                                            }/>
                                        <button type="button"
                                            class="rounded-lg border border-white/15 px-2.5 py-1.5 text-xs text-white/60 hover:bg-white/10 disabled:opacity-40"
                                            disabled=move || {
                                                busy.get().contains(&tid)
                                                    || move_drafts.get().get(&tid)
                                                        .and_then(|v| v.trim().parse::<i64>().ok())
                                                        .map(|to| to == pid).unwrap_or(true)
                                            }
                                            on:click=move |_| {
                                                let Some(to) = move_drafts.get_untracked().get(&tid)
                                                    .and_then(|v| v.trim().parse::<i64>().ok()) else { return };
                                                busy.update(|b| { b.insert(tid); });
                                                leptos::task::spawn_local(async move {
                                                    let res = api::post::<Value, Value>(
                                                        &format!("/api/v1/admin/data-quality/tracks/{tid}/move"),
                                                        &json!({"room_id": rid2, "playlist_id": pid, "to_playlist_id": to}),
                                                    ).await;
                                                    if let Err(e) = res { error.set(Some(e.message)); }
                                                    else { remove_row(tid); }
                                                    busy.update(|b| { b.remove(&tid); });
                                                });
                                            }>
                                            {t("Move")}
                                        </button>
                                    </div>
                                    })}
                                </div>
                            }
                        }).collect::<Vec<_>>()}
                    </div>
                    <datalist id="dq-playlists">
                        {move || playlist_options.get().into_iter().map(|p| {
                            let pid2 = p["id"].as_i64().unwrap_or(0);
                            let label = format!("{} · {} tracks",
                                p["name"].as_str().unwrap_or(""), p["tracks"].as_i64().unwrap_or(0));
                            view! { <option value=pid2.to_string() label=label></option> }
                        }).collect::<Vec<_>>()}
                    </datalist>
                    {move || (!loading.get() && tracks.get().is_empty()).then(|| view! {
                        <div class="py-8 text-center text-white/50">{t("Nothing left to review in this room.")}</div>
                    })}
                    {pager(page, last_page, load)}
                }
                })
            }}

            {move || (selected.get().is_none() && !show_history.get()).then(|| view! {
                <div class="overflow-x-auto overflow-hidden rounded-xl border border-white/10">
                    <table class="w-full text-left text-sm">
                        <thead class="border-b border-white/10 text-xs uppercase text-white/50">
                            <tr>
                                <th class="px-4 py-3">{t("Room")}</th>
                                <th class="px-4 py-3">{t("Expected type")}</th>
                                <th class="px-4 py-3">{t("Coverage")}</th>
                                <th class="px-4 py-3 text-right">{t("Missing")}</th>
                                <th class="px-4 py-3"></th>
                            </tr>
                        </thead>
                        <tbody>
                            {rooms.get().into_iter().map(|r| {
                                let total = r["total"].as_i64().unwrap_or(0).max(1);
                                let typed = r["typed"].as_i64().unwrap_or(0);
                                let missing = r["missing"].as_i64().unwrap_or(0);
                                let pct = typed * 100 / total;
                                let missing_cls =
                                    if missing > 0 { "text-amber-300" } else { "text-white/40" };
                                view! {
                                    <tr class="border-b border-white/5 last:border-0">
                                        <td class="px-4 py-2.5 text-white">{r["room_name"].as_str().unwrap_or("").to_string()}</td>
                                        <td class="px-4 py-2.5"><span class="rounded bg-white/10 px-1.5 py-0.5 text-xs text-white/70">{r["type_name"].as_str().unwrap_or("").to_string()}</span></td>
                                        <td class="px-4 py-2.5">
                                            <div class="flex items-center gap-2">
                                                <div class="h-1.5 w-28 overflow-hidden rounded bg-white/10">
                                                    <div class="h-full bg-brand-accent" style=format!("width:{pct}%")></div>
                                                </div>
                                                <span class="text-xs text-white/50">{format!("{typed}/{total}")}</span>
                                            </div>
                                        </td>
                                        <td class="px-4 py-2.5 text-right">
                                            <span class=missing_cls>{missing}</span>
                                        </td>
                                        <td class="px-4 py-2.5 text-right">
                                            <Show when=move || { missing > 0 }>
                                                <button type="button" class="rounded bg-white/10 px-3 py-1 text-xs text-white hover:bg-white/20"
                                                    on:click={
                                                        let r = r.clone();
                                                        move |_| pick_room(r.clone())
                                                    }>{t("Review")}</button>
                                            </Show>
                                        </td>
                                    </tr>
                                }
                            }).collect::<Vec<_>>()}
                        </tbody>
                    </table>
                </div>
                {move || rooms.get().is_empty().then(|| view! {
                    <div class="py-8 text-center text-white/50">{t("No room with a dominant screen answer type.")}</div>
                })}
            })}
            </div>
    }
}

// ---- extra data-quality queues (artists / featuring / duplicates) --------------

/// Wraps the three secondary queues behind the tab bar of DataQualityBody.
#[component]
fn DqExtra(kind: RwSignal<&'static str>) -> impl IntoView {
    view! {
        <div>
            {move || match kind.get() {
                "artists" => view! { <ArtistQueue/> }.into_any(),
                "featuring" => view! { <FeaturingQueue/> }.into_any(),
                _ => view! { <DuplicatesReport/> }.into_any(),
            }}
        </div>
    }
}

/// Shared queue row: preview audio + title/artist + actions slot.
fn queue_row_media(tr: &Value) -> impl IntoView {
    let artist = tr["artist"].as_str().unwrap_or("?").to_string();
    let title = tr["title"].as_str().unwrap_or("?").to_string();
    let playlist = tr["playlist_name"].as_str().unwrap_or("").to_string();
    let preview = tr["preview_url"].as_str().unwrap_or("").to_string();
    let purl = tr["provider_url"].as_str().map(|s| s.to_string());
    view! {
        {(!preview.is_empty()).then(|| view! {
            <audio src=preview.clone() controls preload="none" class="h-8 w-40 rounded"></audio>
        })}
        <div class="min-w-48 flex-1">
            <div class="truncate text-sm text-white">{title}</div>
            <div class="truncate text-xs text-white/50">{artist}</div>
            <div class="truncate text-[10px] text-white/30">{playlist}</div>
        </div>
        {purl.map(|u| view! {
            <a href=u target="_blank" class="text-xs text-brand-accent hover:underline">"deezer ↗"</a>
        })}
    }
}

/// Queue: artist value looks like a compilation/album name → re-artist.
#[component]
fn ArtistQueue() -> impl IntoView {
    let items = RwSignal::new(Vec::<Value>::new());
    let page = RwSignal::new(1i64);
    let last_page = RwSignal::new(1i64);
    let search = RwSignal::new(String::new());
    let loading = RwSignal::new(false);
    let error = RwSignal::new(Option::<String>::None);
    let drafts = RwSignal::new(std::collections::HashMap::<i64, String>::new());
    let busy = RwSignal::new(std::collections::HashSet::<i64>::new());

    let load = move || {
        let p = page.get_untracked();
        let s = search.get_untracked();
        loading.set(true);
        leptos::task::spawn_local(async move {
            match api::get::<Value>(&format!(
                "/api/v1/admin/data-quality/queue/artists?page={p}&q={}",
                urlencoding(&s)
            ))
            .await
            {
                Ok(v) => {
                    let total = v["total"].as_i64().unwrap_or(0);
                    let per = v["per_page"].as_i64().unwrap_or(50).max(1);
                    last_page.set(((total + per - 1) / per).max(1));
                    items.set(v["items"].as_array().cloned().unwrap_or_default());
                }
                Err(e) => error.set(Some(e.message)),
            }
            loading.set(false);
        });
    };
    load();

    let remove_row = move |tid: i64| {
        items.update(|ts| ts.retain(|r| r["id"].as_i64().unwrap_or(0) != tid));
        drafts.update(|d| {
            d.remove(&tid);
        });
    };

    view! {
        <ErrorLine error=error/>
        <p class="mb-4 max-w-2xl text-sm text-white/60">
            {t("Tracks whose artist is a compilation/album label, unguessable in game. Type the real artist, or dismiss.")}
        </p>
        {filter_bar(search, None, load)}
        <Show when=move || loading.get()>
            <div class="py-8 text-center text-white/50">{t("Loading")}"…"</div>
        </Show>
        <div class="overflow-hidden rounded-xl border border-white/10">
            {move || items.get().into_iter().map(|tr| {
                let tid = tr["id"].as_i64().unwrap_or(0);
                let pid = tr["playlist_id"].as_i64().unwrap_or(0);
                let rid = tr["room_id"].as_i64().unwrap_or(0);
                view! {
                    <div class="flex flex-wrap items-center gap-2 border-b border-white/5 px-4 py-2.5 last:border-0">
                        {queue_row_media(&tr)}
                        <input type="text"
                            class="w-52 rounded-lg border border-white/10 bg-surface-base px-2.5 py-1.5 text-sm text-white outline-none"
                            placeholder=t("Real artist…")
                            prop:value=move || drafts.get().get(&tid).cloned().unwrap_or_default()
                            on:input=move |ev| {
                                drafts.update(|d| { d.insert(tid, event_target_value(&ev)); });
                            }/>
                        <button type="button"
                            class="rounded-lg bg-brand-accent px-3 py-1.5 text-xs font-semibold text-black disabled:opacity-40"
                            disabled=move || busy.get().contains(&tid)
                                || drafts.get().get(&tid).map(|v| v.trim().is_empty()).unwrap_or(true)
                            on:click=move |_| {
                                busy.update(|b| { b.insert(tid); });
                                let value = drafts.get_untracked().get(&tid).cloned().unwrap_or_default();
                                leptos::task::spawn_local(async move {
                                    let res = api::post::<Value, Value>(
                                        &format!("/api/v1/admin/data-quality/tracks/{tid}/re-artist"),
                                        &json!({"room_id": rid, "playlist_id": pid, "value": value.trim()}),
                                    ).await;
                                    if let Err(e) = res { error.set(Some(e.message)); }
                                    else { remove_row(tid); }
                                    busy.update(|b| { b.remove(&tid); });
                                });
                            }>
                            {t("Set artist")}
                        </button>
                        <button type="button"
                            class="rounded-lg border border-white/15 px-3 py-1.5 text-xs text-white/60 hover:bg-white/10 disabled:opacity-40"
                            disabled=move || busy.get().contains(&tid)
                            on:click=move |_| {
                                busy.update(|b| { b.insert(tid); });
                                leptos::task::spawn_local(async move {
                                    let res = api::post::<Value, Value>(
                                        &format!("/api/v1/admin/data-quality/tracks/{tid}/dismiss-typed"),
                                        &json!({"room_id": rid, "playlist_id": pid, "answer_type_id": 1}),
                                    ).await;
                                    if let Err(e) = res { error.set(Some(e.message)); }
                                    else { remove_row(tid); }
                                    busy.update(|b| { b.remove(&tid); });
                                });
                            }>
                            {t("Dismiss")}
                        </button>
                    </div>
                }
            }).collect::<Vec<_>>()}
        </div>
        {move || (!loading.get() && items.get().is_empty()).then(|| view! {
            <div class="py-8 text-center text-white/50">{t("Queue is empty.")}</div>
        })}
        {pager(page, last_page, load)}
    }
}

/// Queue: feat./ft. markers in artist or title but no Featuring answer.
#[component]
fn FeaturingQueue() -> impl IntoView {
    let items = RwSignal::new(Vec::<Value>::new());
    let page = RwSignal::new(1i64);
    let last_page = RwSignal::new(1i64);
    let search = RwSignal::new(String::new());
    let loading = RwSignal::new(false);
    let error = RwSignal::new(Option::<String>::None);
    let drafts = RwSignal::new(std::collections::HashMap::<i64, String>::new());
    let busy = RwSignal::new(std::collections::HashSet::<i64>::new());

    let load = move || {
        let p = page.get_untracked();
        let s = search.get_untracked();
        loading.set(true);
        leptos::task::spawn_local(async move {
            match api::get::<Value>(&format!(
                "/api/v1/admin/data-quality/queue/featuring?page={p}&q={}",
                urlencoding(&s)
            ))
            .await
            {
                Ok(v) => {
                    let total = v["total"].as_i64().unwrap_or(0);
                    let per = v["per_page"].as_i64().unwrap_or(50).max(1);
                    last_page.set(((total + per - 1) / per).max(1));
                    let rows = v["items"].as_array().cloned().unwrap_or_default();
                    let mut dm = drafts.get_untracked();
                    for r in &rows {
                        let tid = r["id"].as_i64().unwrap_or(0);
                        if let Some(sug) = r["suggestion"].as_str() {
                            dm.entry(tid).or_insert_with(|| sug.to_string());
                        }
                    }
                    drafts.set(dm);
                    items.set(rows);
                }
                Err(e) => error.set(Some(e.message)),
            }
            loading.set(false);
        });
    };
    load();

    let remove_row = move |tid: i64| {
        items.update(|ts| ts.retain(|r| r["id"].as_i64().unwrap_or(0) != tid));
        drafts.update(|d| {
            d.remove(&tid);
        });
    };

    view! {
        <ErrorLine error=error/>
        <p class="mb-4 max-w-2xl text-sm text-white/60">
            {t("Tracks with feat./ft. markers but no Featuring answer. Check the suggestion, add it, or dismiss.")}
        </p>
        {filter_bar(search, None, load)}
        <Show when=move || loading.get()>
            <div class="py-8 text-center text-white/50">{t("Loading")}"…"</div>
        </Show>
        <div class="overflow-hidden rounded-xl border border-white/10">
            {move || items.get().into_iter().map(|tr| {
                let tid = tr["id"].as_i64().unwrap_or(0);
                let pid = tr["playlist_id"].as_i64().unwrap_or(0);
                let rid = tr["room_id"].as_i64().unwrap_or(0);
                view! {
                    <div class="flex flex-wrap items-center gap-2 border-b border-white/5 px-4 py-2.5 last:border-0">
                        {queue_row_media(&tr)}
                        <input type="text"
                            class="w-52 rounded-lg border border-white/10 bg-surface-base px-2.5 py-1.5 text-sm text-white outline-none"
                            placeholder=t("Featured artist…")
                            prop:value=move || drafts.get().get(&tid).cloned().unwrap_or_default()
                            on:input=move |ev| {
                                drafts.update(|d| { d.insert(tid, event_target_value(&ev)); });
                            }/>
                        <button type="button"
                            class="rounded-lg bg-brand-accent px-3 py-1.5 text-xs font-semibold text-black disabled:opacity-40"
                            disabled=move || busy.get().contains(&tid)
                                || drafts.get().get(&tid).map(|v| v.trim().is_empty()).unwrap_or(true)
                            on:click=move |_| {
                                busy.update(|b| { b.insert(tid); });
                                let value = drafts.get_untracked().get(&tid).cloned().unwrap_or_default();
                                leptos::task::spawn_local(async move {
                                    let res = api::post::<Value, Value>(
                                        &format!("/api/v1/admin/data-quality/tracks/{tid}/answer-typed"),
                                        &json!({"room_id": rid, "playlist_id": pid,
                                                "answer_type_id": 5, "value": value.trim()}),
                                    ).await;
                                    if let Err(e) = res { error.set(Some(e.message)); }
                                    else { remove_row(tid); }
                                    busy.update(|b| { b.remove(&tid); });
                                });
                            }>
                            {t("Add featuring")}
                        </button>
                        <button type="button"
                            class="rounded-lg border border-white/15 px-3 py-1.5 text-xs text-white/60 hover:bg-white/10 disabled:opacity-40"
                            disabled=move || busy.get().contains(&tid)
                            on:click=move |_| {
                                busy.update(|b| { b.insert(tid); });
                                leptos::task::spawn_local(async move {
                                    let res = api::post::<Value, Value>(
                                        &format!("/api/v1/admin/data-quality/tracks/{tid}/dismiss-typed"),
                                        &json!({"room_id": rid, "playlist_id": pid, "answer_type_id": 5}),
                                    ).await;
                                    if let Err(e) = res { error.set(Some(e.message)); }
                                    else { remove_row(tid); }
                                    busy.update(|b| { b.remove(&tid); });
                                });
                            }>
                            {t("Dismiss")}
                        </button>
                    </div>
                }
            }).collect::<Vec<_>>()}
        </div>
        {move || (!loading.get() && items.get().is_empty()).then(|| view! {
            <div class="py-8 text-center text-white/50">{t("Queue is empty.")}</div>
        })}
        {pager(page, last_page, load)}
    }
}

/// Read-only report: provider ids present on several tracks.
#[component]
fn DuplicatesReport() -> impl IntoView {
    let items = RwSignal::new(Vec::<Value>::new());
    let page = RwSignal::new(1i64);
    let last_page = RwSignal::new(1i64);
    let loading = RwSignal::new(false);
    let error = RwSignal::new(Option::<String>::None);
    let search = RwSignal::new(String::new());

    let load = move || {
        let p = page.get_untracked();
        let q = search.get_untracked();
        loading.set(true);
        leptos::task::spawn_local(async move {
            match api::get::<Value>(&format!(
                "/api/v1/admin/data-quality/duplicates?page={p}&q={}",
                js_sys::encode_uri_component(&q)
            ))
            .await
            {
                Ok(v) => {
                    let total = v["total"].as_i64().unwrap_or(0);
                    let per = v["per_page"].as_i64().unwrap_or(50).max(1);
                    last_page.set(((total + per - 1) / per).max(1));
                    items.set(v["items"].as_array().cloned().unwrap_or_default());
                }
                Err(e) => error.set(Some(e.message)),
            }
            loading.set(false);
        });
    };
    load();

    view! {
        <ErrorLine error=error/>
        <p class="mb-4 max-w-2xl text-sm text-white/60">
            {t("Provider ids present on more than one track, stats and votes are split across copies. Read-only report.")}
        </p>
        <div class="mb-4 flex gap-2">
            <input
                class="flex-1 rounded-lg border border-white/10 bg-neutral-900/70 px-3 py-2 text-sm text-white placeholder-white/30 focus:border-brand/50 focus:outline-none"
                placeholder=t("Search a provider id…")
                prop:value=search
                on:input=move |ev| { search.set(event_target_value(&ev)); page.set(1); load(); }
            />
        </div>
        <Show when=move || loading.get()>
            <div class="py-8 text-center text-white/50">{t("Loading")}"…"</div>
        </Show>
        <div class="space-y-3">
            {move || items.get().into_iter().map(|g| {
                let pid = g["provider_id"].as_str().unwrap_or("").to_string();
                let provider = g["provider"].as_str().unwrap_or("").to_string();
                let copies = g["copies"].as_i64().unwrap_or(0);
                let tracks = g["tracks"].as_array().cloned().unwrap_or_default();
                view! {
                    <details class="overflow-hidden rounded-xl border border-white/10 bg-neutral-900/50">
                        <summary class="flex cursor-pointer items-center gap-3 px-4 py-3 hover:bg-white/5">
                            <span class="rounded bg-white/10 px-2 py-0.5 font-mono text-xs text-white/70">{provider}</span>
                            <span class="font-mono text-xs text-white/50">{pid}</span>
                            <span class="ml-auto rounded bg-amber-500/15 px-2 py-0.5 text-xs font-semibold text-amber-300">
                                {copies}" "{t("copies")}
                            </span>
                        </summary>
                        <div class="border-t border-white/5">
                            {tracks.into_iter().map(|tr| {
                                let tid = tr["id"].as_i64().unwrap_or(0);
                                let artist = tr["artist"].as_str().unwrap_or("?").to_string();
                                let title = tr["title"].as_str().unwrap_or("?").to_string();
                                let playlist = tr["playlist_name"].as_str().unwrap_or("").to_string();
                                let scores = tr["score_rows"].as_i64().unwrap_or(0);
                                view! {
                                    <div class="flex items-center gap-3 border-b border-white/5 px-4 py-2 text-sm last:border-0">
                                        <span class="font-mono text-xs text-white/30">#{tid}</span>
                                        <span class="min-w-0 flex-1 truncate text-white">{title}", "<span class="text-white/50">{artist}</span></span>
                                        <span class="text-xs text-white/40">{playlist}</span>
                                        <span class="text-xs text-white/40">{scores}" "{t("scores")}</span>
                                    </div>
                                }
                            }).collect::<Vec<_>>()}
                        </div>
                    </details>
                }
            }).collect::<Vec<_>>()}
        </div>
        {move || (!loading.get() && items.get().is_empty()).then(|| view! {
            <div class="py-8 text-center text-white/50">{t("No duplicates found.")}</div>
        })}
        {pager(page, last_page, load)}
    }
}
