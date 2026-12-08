use crate::api;
use crate::auth::use_auth;
use crate::components::answer_input::AnswerInput;
use crate::components::answers_grid::{apply_track_voted, PlaylistPanel};
use crate::components::chat::RoomChat;
use crate::components::minigame::{game_name, MINIGAME_TYPES};
use crate::components::navbar::Spinner;
use crate::components::player::Player;
use crate::components::ranking::RankingPanel;
use crate::i18n::{t, tr};
use crate::types::{JoinedPayload, RoomConfig, RoomUser, Round, Track};
use crate::ws::Realtime;
use leptos::prelude::*;
use leptos_router::components::A;
use leptos_router::hooks::{use_navigate, use_params, use_query_map};
use leptos_router::params::Params;
use send_wrapper::SendWrapper;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::rc::Rc;

#[derive(Params, Debug, PartialEq, Clone)]
struct RoomParams {
    id: Option<String>,
}

fn parse_scores(v: &Value) -> HashMap<i64, f64> {
    match v {
        Value::Object(m) => m
            .iter()
            .filter_map(|(k, s)| {
                k.parse::<i64>()
                    .ok()
                    .map(|id| (id, s.as_f64().unwrap_or(0.0)))
            })
            .collect(),
        Value::Array(arr) => arr
            .iter()
            .filter_map(|s| {
                let uid = s["user_id"].as_i64()?;
                Some((uid, s["score"].as_f64().unwrap_or(0.0)))
            })
            .collect(),
        _ => HashMap::new(),
    }
}

fn apply_room_head(room: &RoomConfig, seo: Option<&Value>, password_protected: bool) {
    let tokens = |stats: Option<&Value>| {
        let cat = room
            .category
            .as_ref()
            .and_then(|c| c["name"].as_str())
            .map(|n| t(n).to_string())
            .unwrap_or_default();
        let mut rep = vec![
            ("room", room.name.clone()),
            ("category", cat),
            (
                "rounds",
                stats
                    .and_then(|s| s["rounds"].as_i64())
                    .map(|n| n.to_string())
                    .unwrap_or_default(),
            ),
            (
                "tracks",
                stats
                    .and_then(|s| s["tracks"].as_i64())
                    .map(|n| n.to_string())
                    .unwrap_or_default(),
            ),
            (
                "players",
                stats
                    .and_then(|s| s["players_online"].as_i64())
                    .map(|n| n.to_string())
                    .unwrap_or_default(),
            ),
        ];
        rep.retain(|(_, v)| !v.is_empty());
        rep
    };
    let stats = seo.and_then(|s| s.get("stats"));
    let description = if seo.is_some() {
        match seo
            .and_then(|s| s["content"]["intro"].as_str())
            .filter(|_| crate::i18n::locale() == "fr")
        {
            Some(intro) => crate::seo::truncate160(intro),
            None => crate::seo::truncate160(&tr("Room page meta description", &tokens(stats))),
        }
    } else {
        match &room.description {
            Some(d) if !d.is_empty() => crate::seo::truncate160(d),
            _ => tr("Room default description", &tokens(stats)),
        }
    };

    let slug = room.slug.clone().unwrap_or_else(|| room.id.to_string());
    let path = format!("/rooms/{slug}");
    let url = crate::seo::canonical_url(&path);
    let title = format!("{} : {}", room.name, t("Room title suffix"));
    let full_title = format!("{title} | Blind'All Music");
    let image = room
        .photo
        .clone()
        .unwrap_or_else(|| "/images/statics/og-cover.jpg".into());
    let image = if image.starts_with("http") || image.starts_with('/') {
        image
    } else {
        format!("/{image}")
    };
    let image_abs = if image.starts_with("http") {
        image.clone()
    } else {
        format!(
            "{}{}",
            web_sys::window()
                .and_then(|w| w.location().origin().ok())
                .unwrap_or_default(),
            image
        )
    };
    let image_alt = tr("Room OG image alt", &[("room", room.name.clone())]);

    crate::seo::set_meta("name", "description", &description);
    crate::seo::set_canonical(&url);
    crate::seo::apply_alternates(&path);
    if password_protected {
        crate::seo::set_noindex();
    }
    crate::seo::set_meta("property", "og:type", "website");
    crate::seo::set_meta("property", "og:title", &full_title);
    crate::seo::set_meta("property", "og:description", &description);
    crate::seo::set_meta("property", "og:url", &url);
    crate::seo::set_meta("property", "og:image", &image_abs);
    crate::seo::set_meta("property", "og:image:alt", &image_alt);
    crate::seo::set_meta("property", "og:image:width", "1200");
    crate::seo::set_meta("property", "og:image:height", "630");
    crate::seo::set_meta("property", "og:site_name", "Blind'All Music");
    crate::seo::set_meta("property", "og:locale", crate::seo::og_locale());
    crate::seo::set_meta("name", "twitter:card", "summary_large_image");
    crate::seo::set_meta("name", "twitter:site", "@blindall");
    crate::seo::set_meta("name", "twitter:creator", "@blindall");
    crate::seo::set_meta("name", "twitter:title", &full_title);
    crate::seo::set_meta("name", "twitter:description", &description);
    crate::seo::set_meta("name", "twitter:image", &image_abs);
    crate::seo::set_meta("name", "twitter:image:alt", &image_alt);

    let schema_desc = seo
        .and_then(|s| s["content"]["intro"].as_str())
        .map(str::to_string)
        .or_else(|| room.description.clone())
        .unwrap_or_else(|| {
            tr(
                "Room schema default description",
                &[("room", room.name.clone())],
            )
        });
    let genre = room
        .category
        .as_ref()
        .and_then(|c| c["name"].as_str())
        .map(|n| t(n).to_string())
        .unwrap_or_else(|| "Music Quiz".into());
    let mut schema = serde_json::json!({
        "@context": "https://schema.org",
        "@type": "VideoGame",
        "name": room.name,
        "description": schema_desc,
        "url": url,
        "image": image_abs,
        "gamePlatform": "Web Browser",
        "applicationCategory": "Game",
        "genre": genre,
        "gameItem": {
            "@type": "Thing",
            "name": t("Room schema game item name"),
            "description": t("Room schema game item description"),
        },
        "offers": {
            "@type": "Offer",
            "price": "0",
            "priceCurrency": "EUR",
            "availability": "https://schema.org/InStock",
        },
        "publisher": {
            "@type": "Organization",
            "name": "Blind'All Music",
            "url": web_sys::window().and_then(|w| w.location().origin().ok()).unwrap_or_default(),
            "logo": {
                "@type": "ImageObject",
                "url": format!("{}/images/statics/blindall-music-logo.png",
                    web_sys::window().and_then(|w| w.location().origin().ok()).unwrap_or_default()),
            },
        },
        "inLanguage": ["fr", "en", "es"],
        "isAccessibleForFree": true,
        "playMode": "MultiPlayer",
        "numberOfPlayers": { "minValue": 1, "maxValue": 100 },
        "mainEntity": {
            "@type": "Thing",
            "name": t("Room schema main entity name"),
            "description": t("Room schema main entity description"),
        },
    });
    if let Some(owner) = &room.owner {
        if let Some(name) = owner["name"].as_str() {
            schema["author"] = serde_json::json!({"@type": "Person", "name": name});
        }
    }
    crate::seo::set_json_ld("room", &schema);

    if let Some(s) = seo {
        let crumbs: Vec<Value> = s["breadcrumbs"].as_array().cloned().unwrap_or_default();
        if !crumbs.is_empty() {
            let items: Vec<Value> = crumbs
                .iter()
                .enumerate()
                .map(|(i, c)| {
                    let mut item = serde_json::json!({
                        "@type": "ListItem",
                        "position": i + 1,
                        "name": c["label"].as_str().unwrap_or_default(),
                    });
                    if let Some(href) = c["href"].as_str() {
                        let origin = web_sys::window()
                            .and_then(|w| w.location().origin().ok())
                            .unwrap_or_default();
                        item["item"] = serde_json::json!(format!("{origin}{href}"));
                    }
                    item
                })
                .collect();
            crate::seo::set_json_ld(
                "room-breadcrumb",
                &serde_json::json!({
                    "@context": "https://schema.org",
                    "@type": "BreadcrumbList",
                    "itemListElement": items,
                }),
            );
        }
        let faq = resolved_faq(room, s);
        if !faq.is_empty() {
            crate::seo::set_json_ld(
                "room-faq",
                &serde_json::json!({
                    "@context": "https://schema.org",
                    "@type": "FAQPage",
                    "mainEntity": faq.iter().map(|(q, a)| serde_json::json!({
                        "@type": "Question",
                        "name": q,
                        "acceptedAnswer": {"@type": "Answer", "text": a},
                    })).collect::<Vec<_>>(),
                }),
            );
        }
    }
}

fn seo_tokens(room: &RoomConfig, s: &Value) -> Vec<(&'static str, String)> {
    vec![
        ("room", room.name.clone()),
        (
            "category",
            room.category
                .as_ref()
                .and_then(|c| c["name"].as_str())
                .map(|n| t(n).to_string())
                .unwrap_or_default(),
        ),
        (
            "rounds",
            s["stats"]["rounds"]
                .as_i64()
                .unwrap_or_default()
                .to_string(),
        ),
        (
            "tracks",
            s["stats"]["tracks"]
                .as_i64()
                .unwrap_or_default()
                .to_string(),
        ),
        (
            "players",
            s["stats"]["players_online"]
                .as_i64()
                .unwrap_or_default()
                .to_string(),
        ),
    ]
}

fn resolved_intro(room: &RoomConfig, s: &Value, secondary: bool) -> String {
    let field = if secondary {
        "intro_secondary"
    } else {
        "intro"
    };
    if crate::i18n::locale() == "fr" {
        if let Some(txt) = s["content"][field].as_str() {
            return txt.to_string();
        }
    }
    let key = if secondary {
        "Room page intro secondary"
    } else {
        "Room page intro"
    };
    tr(key, &seo_tokens(room, s))
}

fn resolved_faq(room: &RoomConfig, s: &Value) -> Vec<(String, String)> {
    let rep = seo_tokens(room, s);
    vec![
        (tr("Room page FAQ q1", &rep), tr("Room page FAQ a1", &rep)),
        (tr("Room page FAQ q2", &rep), tr("Room page FAQ a2", &rep)),
    ]
}

#[component]
fn RoomSeoPanel(
    room: RwSignal<RoomConfig>,
    seo: RwSignal<Option<Value>>,
    players_online: RwSignal<i64>,
) -> impl IntoView {
    view! {
        <Show when=move || seo.get().is_some()>
            {move || {
                let s = seo.get().unwrap();
                let crumbs = s["breadcrumbs"].as_array().cloned().unwrap_or_default();
                let stats = s["stats"].clone();
                let stats_online = stats["players_online"].as_i64().unwrap_or_default();
                let similar = s["similar_rooms"].as_array().cloned().unwrap_or_default();
                let r = room.get();
                let intro = resolved_intro(&r, &s, false);
                let intro_secondary = resolved_intro(&r, &s, true);
                let faq = resolved_faq(&r, &s);
                view! {
                    <section id="room-seo" class="room-seo-panel retro-card mt-8">
                        <main class="retro-card__body space-y-6">
                            <nav class="text-sm text-white/50" aria-label="Breadcrumb">
                                <ol class="flex flex-wrap items-center gap-2">
                                    {crumbs.iter().enumerate().map(|(i, c)| {
                                        let label = t(c["label"].as_str().unwrap_or_default()).to_string();
                                        let href = c["href"].as_str().map(str::to_string);
                                        let last = i + 1 == crumbs.len();
                                        view! {
                                            <li class="flex items-center gap-2">
                                                {match &href {
                                                    Some(h) => view! {
                                                        <A href=h.clone() attr:class="transition-colors hover:text-brand-secondary">{label.clone()}</A>
                                                    }.into_any(),
                                                    None => view! {
                                                        <span class="text-white/80">{label.clone()}</span>
                                                    }.into_any(),
                                                }}
                                                {(!last).then(|| view! { <span aria-hidden="true">"/"</span> })}
                                            </li>
                                        }
                                    }).collect_view()}
                                </ol>
                            </nav>

                            <header class="space-y-3">
                                <h2 class="text-lg font-bold text-white md:text-xl">
                                    {tr("About this room", &[("room", room.get().name.clone())])}
                                </h2>
                                <p class="text-sm leading-relaxed text-white/80 md:text-base">{intro}</p>
                                <p class="text-sm leading-relaxed text-white/60">{intro_secondary}</p>
                            </header>

                            <dl class="grid grid-cols-2 gap-3 sm:grid-cols-3">
                                <div class="rounded-lg border border-white/10 bg-brand-midnight/80 px-3 py-2.5">
                                    <dt class="text-xs uppercase tracking-wide text-white/50">{t("Tracks")}</dt>
                                    <dd class="text-lg font-bold text-white">{stats["tracks"].as_i64().unwrap_or_default()}</dd>
                                </div>
                                <div class="rounded-lg border border-white/10 bg-brand-midnight/80 px-3 py-2.5">
                                    <dt class="text-xs uppercase tracking-wide text-white/50">{t("Rounds played")}</dt>
                                    <dd class="text-lg font-bold text-white">{stats["rounds"].as_i64().unwrap_or_default()}</dd>
                                </div>
                                <div class="col-span-2 rounded-lg border border-white/10 bg-brand-midnight/80 px-3 py-2.5 sm:col-span-1">
                                    <dt class="text-xs uppercase tracking-wide text-white/50">{t("Players online")}</dt>
                                    <dd class="text-lg font-bold text-white">
                                        {move || {
                                            let n = players_online.get();
                                            if n > 0 { n } else { stats_online }
                                        }}
                                    </dd>
                                </div>
                            </dl>

                            {(!similar.is_empty()).then(|| view! {
                                <section class="space-y-3" aria-labelledby="similar-rooms-heading">
                                    <h3 id="similar-rooms-heading" class="text-sm font-medium uppercase tracking-wider text-brand-secondary">
                                        {t("Similar official rooms")}
                                    </h3>
                                    <div class="grid grid-cols-2 gap-3 md:grid-cols-4">
                                        {similar.iter().map(|sr| {
                                            let slug = sr["slug"].as_str().unwrap_or_default().to_string();
                                            let name = sr["name"].as_str().unwrap_or_default().to_string();
                                            let photo = sr["photo"].as_str().map(str::to_string);
                                            view! {
                                                <A href=format!("/rooms/{slug}") attr:class="retro-card group flex flex-col overflow-hidden transition-transform hover:scale-[1.02]">
                                                    {photo.map(|p| view! {
                                                        <img src=p alt=name.clone() class="aspect-video w-full object-cover"/>
                                                    })}
                                                    <span class="px-3 py-2 text-sm font-medium text-white/90 group-hover:text-brand-secondary">{name}</span>
                                                </A>
                                            }
                                        }).collect_view()}
                                    </div>
                                </section>
                            })}

                            <section class="rounded-xl border border-white/10 bg-brand-midnight/40 p-4" aria-labelledby="room-faq-heading">
                                <h3 id="room-faq-heading" class="mb-3 text-base font-bold text-white">
                                    {tr("Room page FAQ title", &[("room", room.get().name.clone())])}
                                </h3>
                                <dl class="space-y-3">
                                    {faq.iter().map(|(q, a)| view! {
                                        <div>
                                            <dt class="text-sm font-semibold text-white">{q.clone()}</dt>
                                            <dd class="mt-1 text-sm leading-relaxed text-white/60">{a.clone()}</dd>
                                        </div>
                                    }).collect_view()}
                                </dl>
                            </section>
                        </main>
                    </section>
                }
            }}
        </Show>
    }
}

#[component]
pub fn RoomPage() -> impl IntoView {
    let auth = use_auth();
    let navigate = use_navigate();
    let params = use_params::<RoomParams>();
    let param = params.get().ok().and_then(|p| p.id).unwrap_or_default();
    let room_id = RwSignal::new(param.parse::<i64>().unwrap_or(0));

    // ---- state ------------------------------------------------------------
    let room = RwSignal::new(RoomConfig::default());
    let round = RwSignal::new(Option::<Round>::None);
    let track = RwSignal::new(Option::<Track>::None);
    let start_offset = RwSignal::new(0.0_f64);
    let users = RwSignal::new(Vec::<RoomUser>::new());
    let scores = RwSignal::new(HashMap::<i64, f64>::new());
    let round_id = RwSignal::new(Option::<i64>::None);
    let played_tracks = RwSignal::new(Vec::<Value>::new());
    let users_podium = RwSignal::new(Vec::<Value>::new());
    let teams_podium = RwSignal::new(Vec::<Value>::new());
    let round_finished = RwSignal::new(false);
    let finalizing = RwSignal::new(false);
    let joined = RwSignal::new(false);
    // /joined hydration failed after its retries: without a visible error
    // the user stared at an infinite "Connecting to the room" spinner.
    let join_error = RwSignal::new(false);
    // 409 from the entry endpoint: the room hit its concurrent player
    // cap (owner's plan). (count, cap) for the message.
    let room_full = RwSignal::new(Option::<(i64, i64)>::None);
    let party = RwSignal::new(Option::<Value>::None);
    let party_feedback = RwSignal::new(Option::<Value>::None);
    let current_time = RwSignal::new(0.0_f64);
    let next_track_at = RwSignal::new(Option::<String>::None);
    let next_audio_url = RwSignal::new(Option::<(i64, String)>::None);
    let paused = RwSignal::new(false);
    let answers_by_user = RwSignal::new(HashMap::<i64, Vec<Value>>::new());
    let found_all_markers = RwSignal::new(Vec::<Value>::new());
    // Buzzer mode: Some(payload) while a player's buzz awaits the host
    // verdict, None when the race is open. Cleared on every track change.
    let buzz_lock = RwSignal::new(Option::<Value>::None);
    // Special rounds: the modifier of the running round (badge), and the
    // dramatic announcement overlay while it plays.
    let round_modifier = RwSignal::new(Option::<String>::None);
    let modifier_announce = RwSignal::new(Option::<String>::None);

    // ---- view state (Show.vue layout) --------------------------------------
    // Pad/buzzer mode (TV QR code): the phone answers, the TV plays.
    // Triggered by /rooms/{id}/pad OR legacy ?pad=1. No <Player> is mounted
    // so no audio is fetched on the device; the answer clock is driven by
    // the server's track started_at timestamps instead.
    let pad_mode = use_query_map().with_untracked(|q| {
        q.get("pad")
            .map(|v| v == "1" || v == "true")
            .unwrap_or(false)
    }) || web_sys::window()
        .and_then(|w| w.location().pathname().ok())
        .map(|p| p.ends_with("/pad"))
        .unwrap_or(false);
    let pad_clock_base = RwSignal::new(0.0_f64);
    let volume = RwSignal::new(crate::components::player::saved_volume());
    let display_chat = RwSignal::new(true);
    let podium_open = RwSignal::new(false);
    let share_open = RwSignal::new(false);
    let mobile_tab = RwSignal::new("playlist");
    let public_rooms = RwSignal::new(Vec::<Value>::new());
    let suggestion_open = RwSignal::new(false);
    // First-visit onboarding: a one-time 3-step explainer, persisted once
    // dismissed. New players previously had to infer the rules from the UI.
    let onboarding_seen = RwSignal::new(
        web_sys::window()
            .and_then(|w| w.local_storage().ok().flatten())
            .and_then(|s| s.get_item("blindall_onboarded").ok().flatten())
            .is_some(),
    );

    let nav = navigate.clone();
    Effect::new(move |_| {
        if auth.ready.get() && !auth.is_authed() && api::stored_token().is_none() {
            leptos::task::spawn_local({
                let nav = nav.clone();
                async move {
                    let guest =
                        || api::post_empty::<crate::types::AuthResponse>("/api/v1/auth/guest");
                    match guest().await {
                        Ok(resp) => {
                            crate::track::track_simple("guest_created");
                            auth.complete_oauth(resp);
                        }
                        Err(e) if e.status == 429 => {
                            let wait = e.body["retry_after"].as_u64().unwrap_or(20).min(60);
                            gloo_timers::future::TimeoutFuture::new(wait as u32 * 1_000).await;
                            match guest().await {
                                Ok(resp) => auth.complete_oauth(resp),
                                Err(_) => nav("/login", Default::default()),
                            }
                        }
                        Err(_) => nav("/login", Default::default()),
                    }
                }
            });
        }
    });

    let rt = RwSignal::new_local(Option::<Realtime>::None);
    let shared_rt = use_context::<crate::app::SharedRealtime>();
    // Stale-callback guard: event listeners parked on the shared realtime
    // socket (and the reconnect hook) outlive this component, without the
    // flag they touch disposed signals → reactive panic.
    let rt_alive = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(true));
    {
        let rt_alive = rt_alive.clone();
        on_cleanup(move || rt_alive.store(false, std::sync::atomic::Ordering::Relaxed));
    }

    // ---- hydrate + wire events once we have a token -----------------------
    let hydrate = Rc::new(move |room_id: i64| {
        leptos::task::spawn_local(async move {
            // /joined 403s while presence isn't recorded, re-register and
            // retry once (first visit, or presence expired after a dropout).
            let mut data = None;
            for attempt in 0..2 {
                match api::get::<JoinedPayload>(&format!("/api/v1/rooms/{room_id}/joined")).await {
                    Ok(d) => {
                        data = Some(d);
                        break;
                    }
                    Err(_) if attempt == 0 => {
                        let _ = api::post_empty::<Value>(&format!(
                            "/api/v1/rooms/{room_id}/presence-joined"
                        ))
                        .await;
                    }
                    Err(_) => break,
                }
            }
            let Some(data) = data else {
                if !round_id.is_disposed() {
                    crate::track::track_simple("room_join_failed");
                    join_error.set(true);
                }
                return;
            };
            if round_id.is_disposed() {
                return;
            }
            crate::track::track_simple("room_joined");
            join_error.set(false);
            round.set(data.round);
            start_offset.set(data.start_time);
            track.set(data.track);
            pad_clock_base.set(js_sys::Date::now() / 1000.0 - data.start_time);
            scores.set(parse_scores(&data.scores));
            round_id.set(data.round_id);
            played_tracks.set(data.played_tracks);
            let parsed: Vec<RoomUser> = data
                .users
                .iter()
                .filter_map(|x| serde_json::from_value::<RoomUser>(x.clone()).ok())
                .collect();
            if !parsed.is_empty() {
                users.set(parsed);
            }
            if let Some(r) = data.room {
                if let Some(p) = r["is_playing"].as_bool() {
                    room.update(|c| c.is_playing = p);
                }
            }
            joined.set(true);
            // /party 404s when nothing is running, only fetch when the
            // server flagged an active party in the /joined payload.
            if data.party {
                if let Ok(p) = api::get::<Value>(&format!("/api/v1/rooms/{room_id}/party")).await {
                    party.set(Some(p));
                }
            }
            if let (Some(rid), Some(tid)) = (round_id.get(), track.get().map(|t| t.id)) {
                let _ = api::post_empty::<Value>(&format!(
                    "/api/v1/rounds/{rid}/tracks/{tid}/listened"
                ))
                .await;
            }
        });
    });

    let needs_password = RwSignal::new(false);
    let password_wrong = RwSignal::new(false);
    let not_found = RwSignal::new(false);
    let password_input = RwSignal::new(String::new());
    let room_password = RwSignal::new(String::new());
    let show_done = RwSignal::new(false);
    let seo_data = RwSignal::new(Option::<Value>::None);
    let players_online = RwSignal::new(0_i64);
    Effect::new(move |_| {
        let _ = auth.user.get();
        let pwd = room_password.get();
        if api::stored_token().is_none() || show_done.get() {
            return;
        }
        let param = param.clone();
        leptos::task::spawn_local(async move {
            #[derive(serde::Deserialize)]
            struct ShowResp {
                room: RoomConfig,
                #[serde(default)]
                public_rooms: Vec<Value>,
                #[serde(default)]
                seo: Option<Value>,
            }
            let url = if pwd.is_empty() {
                format!("/api/v1/rooms/{param}")
            } else {
                format!(
                    "/api/v1/rooms/{param}?password={}",
                    js_sys::encode_uri_component(&pwd)
                )
            };
            match api::get::<ShowResp>(&url).await {
                _ if show_done.is_disposed() => {}
                Ok(resp) => {
                    show_done.set(true);
                    needs_password.set(false);
                    room_id.set(resp.room.id);
                    crate::i18n::set_title(Some(&format!(
                        "{} : {}",
                        resp.room.name,
                        t("Room title suffix")
                    )));
                    apply_room_head(&resp.room, resp.seo.as_ref(), !pwd.is_empty());
                    if let Some(n) = resp
                        .seo
                        .as_ref()
                        .and_then(|s| s["stats"]["players_online"].as_i64())
                    {
                        players_online.set(n);
                    }
                    seo_data.set(resp.seo);
                    room.set(resp.room);
                    public_rooms.set(resp.public_rooms);
                }
                Err(e) if e.status == 403 => {
                    if let Some(name) = e.body["room"]["name"].as_str() {
                        room.update(|c| c.name = name.to_string());
                        crate::i18n::set_title(Some(&format!(
                            "{} : {}",
                            name,
                            t("Room title suffix")
                        )));
                    }
                    crate::seo::set_noindex();
                    password_wrong.set(!pwd.is_empty());
                    needs_password.set(true);
                }
                Err(e) if e.status == 404 => not_found.set(true),
                Err(e) if e.status == 409 => {
                    crate::seo::set_noindex();
                    room_full.set(Some((
                        e.body["count"].as_i64().unwrap_or(0),
                        e.body["cap"].as_i64().unwrap_or(0),
                    )));
                }
                Err(_) => {}
            }
        });
    });

    Effect::new(move |_| {
        let _ = auth.user.get();
        let rid = room_id.get();
        if rid == 0 || rt.get().is_some() {
            return;
        }
        let channel = format!("room:{rid}");
        let shared = shared_rt.unwrap();
        let realtime = match shared.get() {
            Some(r) => r,
            None => {
                let Some(token) = api::stored_token() else {
                    return;
                };
                let r = Realtime::connect(&token);
                shared.set(Some(r.clone()));
                r
            }
        };
        rt.set(Some(realtime.clone()));

        let ch = channel.clone();
        realtime.on_presence(
            &ch,
            Rc::new(move |kind, list| {
                let parsed: Vec<RoomUser> = list
                    .iter()
                    .filter_map(|v| serde_json::from_value(v.clone()).ok())
                    .collect();
                match kind {
                    "sync" => users.set(parsed),
                    "join" => {
                        for u in parsed {
                            users.update(|us| {
                                if !us.iter().any(|x| x.id == u.id) {
                                    us.push(u.clone());
                                }
                            });
                        }
                    }
                    "leave" => {
                        let ids: Vec<i64> = parsed.iter().map(|u| u.id).collect();
                        users.update(|us| us.retain(|x| !ids.contains(&x.id)));
                    }
                    _ => {}
                }
            }),
        );

        macro_rules! on {
            ($event:literal, $body:expr) => {{
                let cb: Rc<dyn Fn(&Value)> = Rc::new($body);
                realtime.listen(&channel, $event, cb);
            }};
        }

        on!("RoomState", move |e| {
            scores.set(parse_scores(&e["scores"]));
            if let Some(id) = e["roundId"].as_i64() {
                round_id.set(Some(id));
            }
        });
        on!("NewScore", move |e| {
            let score = if e["score"].is_object() {
                &e["score"]
            } else {
                e
            };
            if let Some(uid) = score["user_id"].as_i64() {
                let total = score["total"].as_f64().unwrap_or(0.0);
                scores.update(|m| {
                    m.insert(uid, total);
                });
                if let Some(ans) = score["answers"].as_array() {
                    answers_by_user.update(|m| {
                        m.entry(uid).or_default().extend(ans.iter().cloned());
                    });
                }
            }
        });
        on!("RoundStarted", move |e| {
            if let Ok(r) = serde_json::from_value::<Round>(e["round"].clone()) {
                round_id.set(Some(r.id));
                round.set(Some(r));
            }
            round_modifier.set(None);
            modifier_announce.set(None);
            if let Some(td) = e["round"]["room"]["track_duration"].as_f64() {
                room.update(|c| c.track_duration = td);
            }
            played_tracks.set(vec![]);
            teams_podium.set(vec![]);
            round_finished.set(false);
            finalizing.set(false);
            scores.set(HashMap::new());
            answers_by_user.set(HashMap::new());
            found_all_markers.set(vec![]);
        });
        on!("RoundModifierAnnounced", move |e| {
            let m = e["modifier"].as_str().unwrap_or("").to_string();
            if m.is_empty() {
                return;
            }
            round_modifier.set(Some(m.clone()));
            modifier_announce.set(Some(m));
            let secs = e["duration_secs"].as_u64().unwrap_or(4);
            leptos::task::spawn_local(async move {
                gloo_timers::future::TimeoutFuture::new((secs as u32) * 1000).await;
                modifier_announce.set(None);
            });
        });
        on!("RoundFinalizing", move |_| {
            finalizing.set(true);
        });
        let fin_alive = rt_alive.clone();
        on!("RoundFinished", move |e| {
            if let Ok(r) = serde_json::from_value::<Round>(e["round"].clone()) {
                round.set(Some(r));
            }
            users_podium.set(e["users_podium"].as_array().cloned().unwrap_or_default());
            teams_podium.set(e["teams_podium"].as_array().cloned().unwrap_or_default());
            finalizing.set(false);
            round_finished.set(true);
            // PHP reconciles the scoreboard from the API at round end (events
            // may have been missed). Same fallback here.
            if let Some(rid) = e["round"]["id"].as_i64() {
                let alive = fin_alive.clone();
                let _ = leptos::task::spawn_local(async move {
                    if !alive.load(std::sync::atomic::Ordering::Relaxed) {
                        return;
                    }
                    if let Ok(v) = api::get::<Value>(&format!("/api/v1/rounds/{rid}/scores")).await
                    {
                        scores.set(parse_scores(&v["scores"]));
                    }
                });
            }
        });
        on!("TrackPlayed", move |e| {
            if let Some(td) = e["room"]["track_duration"].as_f64() {
                room.update(|c| c.track_duration = td);
            }
            let now_epoch = js_sys::Date::now() / 1000.0;
            let started_epoch = e["round"]["current_track_started_at"]
                .as_str()
                .map(|s| js_sys::Date::parse(s) / 1000.0)
                .filter(|v| v.is_finite())
                .unwrap_or(now_epoch);
            pad_clock_base.set(started_epoch);
            start_offset.set(
                (now_epoch - started_epoch)
                    .max(0.0)
                    .min(room.get_untracked().track_duration.max(1.0)),
            );
            if let Ok(r) = serde_json::from_value::<Round>(e["round"].clone()) {
                round.set(Some(r));
            }
            if let Ok(tr) = serde_json::from_value::<Track>(e["track"].clone()) {
                track.set(Some(tr.clone()));
                if let (Some(rid), Some(trk)) = (round_id.get(), track.get()) {
                    let _ = leptos::task::spawn_local(async move {
                        let _ = api::post_empty::<Value>(&format!(
                            "/api/v1/rounds/{rid}/tracks/{}/listened",
                            trk.id
                        ))
                        .await;
                    });
                }
            }
            answers_by_user.set(HashMap::new());
            found_all_markers.set(vec![]);
            buzz_lock.set(None);
        });
        on!("TrackEnded", move |e| {
            track.set(None);
            next_track_at.set(e["next_track_at"].as_str().map(str::to_string));
            let url = e["next_track_audio_url"]
                .as_str()
                .or(e["next_track_preview_url"].as_str())
                .filter(|u| u.starts_with("http"))
                .map(str::to_string);
            next_audio_url.set(e["next_track_id"].as_i64().zip(url));
            if let Some(tp) = e.get("track").cloned() {
                played_tracks.update(|v| v.push(tp));
            }
        });
        on!("TrackVoted", move |e| {
            apply_track_voted(played_tracks, &e["track"]);
        });
        on!("TrackPaused", move |_| {
            room.update(|c| c.is_playing = false);
            paused.set(true);
        });
        on!("TrackResumed", move |_| {
            room.update(|c| c.is_playing = true);
            paused.set(false);
        });
        on!("UserEloUpdated", move |e| {
            if let (Some(uid), Some(elo)) = (e["user_id"].as_i64(), e["elo"].as_i64()) {
                users.update(|us| {
                    if let Some(u) = us.iter_mut().find(|x| x.id == uid) {
                        u.elo = elo;
                    }
                });
            }
        });
        on!("UserHasFoundAllTheAnswers", move |e| {
            found_all_markers.update(|v| {
                let u = if e["user"].is_object() {
                    e["user"].clone()
                } else {
                    e.clone()
                };
                if !v
                    .iter()
                    .any(|x: &Value| x["id"].as_i64() == u["id"].as_i64())
                {
                    v.push(u);
                }
            });
        });
        on!("BuzzLocked", move |e| {
            buzz_lock.set(Some(e.clone()));
        });
        on!("BuzzRejected", move |_| {
            buzz_lock.set(None);
        });
        on!("BuzzValidated", move |e| {
            if let Some(uid) = e["user_id"].as_i64() {
                let total = e["total_score"].as_f64().unwrap_or(0.0);
                scores.update(|m| {
                    m.insert(uid, total);
                });
            }
            buzz_lock.set(None);
        });
        on!("PartyQuestion", move |e| {
            party_feedback.set(None);
            party.set(Some(e.clone()));
        });
        on!("PartyReveal", move |e| party.set(Some(e.clone())));
        on!("PartyFinished", move |e| party.set(Some(e.clone())));
        on!("PartyStopped", move |_| party.set(None));
        on!("PartyScore", move |e| {
            party.update(|p| {
                let Some(p) = p.as_mut() else { return };
                let Some(arr) = p["scores"].as_array_mut() else {
                    return;
                };
                let uid = e["user_id"].as_i64().unwrap_or(0);
                let sc = e["score"].as_i64().unwrap_or(0);
                if let Some(row) = arr.iter_mut().find(|r| r["user_id"].as_i64() == Some(uid)) {
                    row["score"] = json!(sc);
                } else {
                    arr.push(json!({"user_id": uid, "name": e["name"], "score": sc}));
                }
            });
        });

        realtime.join(&channel);
        let pub_channel = format!("room.public:{rid}");
        realtime.subscribe(&pub_channel);
        realtime.listen(
            &pub_channel,
            "RoomPublicState",
            Rc::new(move |e: &Value| {
                if let Some(n) = e["memberCount"].as_i64() {
                    players_online.set(n);
                }
            }),
        );
        {
            let hb = SendWrapper::new(realtime.start_heartbeat());
            on_cleanup(move || drop(hb));
        }

        let hydrate2 = hydrate.clone();
        leptos::task::spawn_local(async move {
            // presence-joined MUST precede hydrate: /joined 403s while the
            // user isn't recorded as a participant yet.
            let _ = api::post_empty::<Value>(&format!("/api/v1/rooms/{rid}/presence-joined")).await;
            hydrate2(rid);
        });
        {
            let rt2 = realtime.clone();
            let iv = SendWrapper::new(gloo_timers::callback::Interval::new(25_000, move || {
                let rt2 = rt2.clone();
                if joined.try_get_untracked().unwrap_or(false) {
                    leptos::task::spawn_local(async move {
                        let _ = api::post_empty::<Value>(&format!(
                            "/api/v1/rooms/{rid}/presence-joined"
                        ))
                        .await;
                    });
                }
                let _ = rt2;
            }));
            on_cleanup(move || drop(iv));
        }
        {
            let hydrate = hydrate.clone();
            let rt_alive = rt_alive.clone();
            realtime.on_reconnect(Rc::new(move || {
                // The shared socket outlives this component: without the
                // guard, a reconnect after unmount touches disposed signals
                // → reactive panic.
                if rt_alive.load(std::sync::atomic::Ordering::Relaxed) {
                    hydrate(rid)
                }
            }));
        }
    });

    {
        on_cleanup(move || {
            let rid = room_id.get_untracked();
            if rid == 0 {
                return;
            }
            if let Some(realtime) = rt.get_untracked() {
                realtime.leave(&format!("room:{rid}"));
                realtime.leave(&format!("room.public:{rid}"));
            }
            leptos::task::spawn_local(async move {
                let _ =
                    api::post_empty::<Value>(&format!("/api/v1/rooms/{rid}/presence-left")).await;
            });
        });
    }

    let conn = move || {
        rt.get()
            .map(|r| r.conn_state().get())
            .unwrap_or("reconnecting")
    };
    let conn_label = Signal::derive(move || conn().to_string());

    // Pad clock: no audio element exists, so `current_time` follows the
    // server-emitted track start instead of <audio>.timeupdate.
    if pad_mode {
        let iv = SendWrapper::new(gloo_timers::callback::Interval::new(250, move || {
            if track.try_get().flatten().is_some() && !paused.try_get().unwrap_or(true) {
                let now = js_sys::Date::now() / 1000.0;
                let _ = current_time.try_set(now - pad_clock_base.try_get().unwrap_or(now));
            }
        }));
        on_cleanup(move || drop(iv));
    }
    let _me_id = auth.user.get_untracked().map(|u| u.id);
    let can_moderate_chat = auth
        .user
        .get_untracked()
        .map(|u| u.is_administrator || u.is_public_moderator)
        .unwrap_or(false);
    let can_moderate_tracks = Signal::derive(move || {
        auth.user
            .get()
            .map(|u| u.is_administrator || u.is_public_moderator)
            .unwrap_or(false)
    });

    let chat_inited = RwSignal::new(false);
    Effect::new(move |_| {
        let r = room.get();
        if r.id != 0 && !chat_inited.get_untracked() {
            chat_inited.set(true);
            display_chat.set(r.is_chat_active);
        }
    });

    let is_moderator = Memo::new(move |_| {
        let Some(me) = auth.user.get().map(|u| u.id) else {
            return false;
        };
        room.get()
            .moderators
            .iter()
            .any(|m| m["id"].as_i64() == Some(me))
    });
    let can_host_party = Signal::derive(move || {
        let r = room.get();
        r.can_edit
            || is_moderator.get()
            || auth.user.get().map(|u| u.is_administrator).unwrap_or(false)
    });
    let can_vote = Signal::derive(move || auth.user.get().is_some());
    let me_sig = Signal::derive(move || auth.user.get().map(|u| u.id));
    let is_guest_sig = Signal::derive(move || auth.user.get().map(|u| u.is_guest).unwrap_or(true));
    let moderator_ids = Signal::derive(move || {
        room.get()
            .moderators
            .iter()
            .filter_map(|m| m["id"].as_i64())
            .collect::<std::collections::HashSet<i64>>()
    });
    let chat_visible = Memo::new(move |_| {
        room.get().is_chat_active
            && rt.get().is_some()
            && (display_chat.get() || mobile_tab.get() == "chat")
    });

    view! {
        <div class="flex h-full min-h-[calc(100vh-3.5rem)] flex-col">
            <Show
                when=move || joined.get()
                fallback=move || view! {
                    <Show
                        when=move || not_found.get()
                        fallback=move || view! {
                            <Show
                                when=move || needs_password.get()
                                fallback=move || view! {
                                    {move || if let Some((count, cap)) = room_full.get() {
                                        view! {
                                            <div class="flex flex-1 items-center justify-center px-4">
                                                <div class="w-full max-w-sm space-y-4 rounded-xl border border-amber-500/30 bg-surface-raised/60 p-6 text-center">
                                                    <h2 class="text-xl font-medium text-white">{t("This room is full")}</h2>
                                                    <p class="text-sm text-white/60">
                                                        {tr("Room full count", &[("count", count.to_string()), ("cap", cap.to_string())])}
                                                    </p>
                                                    <p class="text-xs text-white/40">{t("Room full host hint")}</p>
                                                    <button type="button" class="btn-primary w-full"
                                                        on:click=move |_| {
                                                            // Spots free up as players leave, a retry
                                                            // can genuinely succeed here.
                                                            if let Some(w) = web_sys::window() {
                                                                let _ = w.location().reload();
                                                            }
                                                        }>
                                                        {t("Retry")}
                                                    </button>
                                                    <div>
                                                        <A href="/" attr:class="text-sm text-white/50 underline hover:text-white">{t("Back to home")}</A>
                                                    </div>
                                                </div>
                                            </div>
                                        }.into_any()
                                    } else if join_error.get() {
                                        view! {
                                            <div class="flex flex-1 items-center justify-center px-4">
                                                <div class="w-full max-w-sm space-y-4 rounded-xl border border-red-500/30 bg-surface-raised/60 p-6 text-center">
                                                    <h2 class="text-xl font-medium text-white">{t("Could not join the room")}</h2>
                                                    <p class="text-sm text-white/60">{t("Check your connection and try again.")}</p>
                                                    <button type="button" class="btn-primary w-full"
                                                        on:click=move |_| {
                                                            // Full reload: the join flow (guest auth,
                                                            // presence, hydration, realtime wiring)
                                                            // restarts cleanly, nothing is input yet.
                                                            if let Some(w) = web_sys::window() {
                                                                let _ = w.location().reload();
                                                            }
                                                        }>
                                                        {t("Retry")}
                                                    </button>
                                                    <div>
                                                        <A href="/" attr:class="text-sm text-white/50 underline hover:text-white">{t("Back to home")}</A>
                                                    </div>
                                                </div>
                                            </div>
                                        }.into_any()
                                    } else {
                                        view! {
                                            <div class="flex flex-1 items-center justify-center gap-4">
                                                <Spinner/>
                                                <div>
                                                    <h2 class="text-xl font-medium text-white">{t("Loading")}"…"</h2>
                                                    <p class="mt-1 text-sm text-white/60">{t("Connecting to the room")}</p>
                                                </div>
                                            </div>
                                        }.into_any()
                                    }}
                                }
                            >
                        <div class="flex flex-1 items-center justify-center">
                            <form
                                class="w-full max-w-sm space-y-4 rounded-xl border border-white/10 bg-surface-raised/60 p-6"
                                on:submit=move |e| {
                                    e.prevent_default();
                                    room_password.set(password_input.get_untracked());
                                }
                            >
                                <h1 class="text-xl font-medium uppercase text-white">
                                    {move || room.get().name.clone()}
                                </h1>
                                <p class="flex items-center text-sm text-orange-400">
                                    {t("This room is secured by a password")}
                                </p>
                                <Show when=move || password_wrong.get()>
                                    <p class="form-error">{t("Incorrect password")}</p>
                                </Show>
                                <div>
                                    <label class="form-label">{t("Password")}</label>
                                    <input bind:value=password_input type="password" required class="form-input"/>
                                </div>
                                <button type="submit" class="btn-primary w-full">
                                    {t("Enter the room")}
                                </button>
                                <p class="text-center text-xs text-white/50">
                                    {t("If you are the owner of the room and have forgotten the password, you can change it on")}" "
                                    <a href="/rooms" class="underline hover:text-white/80">
                                        {t("the room's editing page")}
                                    </a>
                                </p>
                            </form>
                        </div>
                    </Show>
                }
            >
                <div class="flex flex-1 items-center justify-center">
                    <div class="rounded-xl border border-white/10 bg-surface-raised/60 px-8 py-10 text-center">
                        <h1 class="mb-2 text-2xl font-bold text-white">404</h1>
                        <p class="text-white/60">{t("Page not found")}</p>
                    </div>
                </div>
            </Show>
                }
            >
                <Show
                    when=move || !pad_mode
                    fallback=move || {
                        view! {
                            <RoomPadView
                                room=room
                                round=round
                                track=track
                                current_time=current_time
                                volume=volume
                                scores=scores
                                users=users
                                played_tracks=played_tracks
                                found_all=found_all_markers
                                paused=paused
                                me_id=me_sig
                                conn_label=conn_label
                                buzz_lock=buzz_lock
                                can_control=can_host_party
                            />
                            <ModifierOverlay announce=modifier_announce modifier=round_modifier/>
                        }
                    }
                >
                <div class="room-show-root h-full min-w-0 overflow-x-hidden md:flex"
                    style="height:calc(100dvh - 3.5rem)">
                    <ModifierOverlay announce=modifier_announce modifier=round_modifier/>
                    <div class="room-show-scroll relative min-w-0 flex-1 overflow-y-auto overflow-x-hidden p-4 md:px-12 md:py-8">
                        <article class="room-show-header flex flex-col gap-2 sm:flex-row sm:flex-wrap sm:items-center sm:justify-between md:mb-6 md:gap-3">
                            <div class="flex min-w-0 items-center gap-2 sm:gap-3">
                                <h1 class="retro-title retro-title--white min-w-0 truncate text-xl sm:text-2xl">
                                    {move || if room.get().name.is_empty() { format!("Room #{}", room_id.get()) } else { room.get().name } }
                                </h1>
                                <Show when=move || room.get().can_edit && !room.get().is_active>
                                    <span class="shrink-0 rounded-md border border-amber-400/40 bg-amber-400/10 px-1.5 py-0.5 text-[10px] font-semibold uppercase tracking-wide text-amber-300"
                                        title=t("Hidden from public lists, reactivate it in room options")>
                                        {t("Hidden")}
                                    </span>
                                </Show>
                                <span class=move || format!(
                                    "flex shrink-0 items-center gap-1.5 text-xs font-medium sm:text-sm {}",
                                    if conn() == "reconnecting" { "text-brand-secondary" } else { "text-white/60" }
                                )>
                                    <span class=move || format!(
                                        "h-2 w-2 shrink-0 rounded-full {}",
                                        if conn() == "connected" { "bg-brand-accent" } else { "animate-pulse bg-brand-secondary" }
                                    )></span>
                                    {move || if conn() == "connected" { t("Connected") } else { t("Reconnecting") }}
                                </span>
                            </div>
                            <div class="w-full min-w-0 sm:w-auto">
                                <RoomActions
                                    room=room
                                    me=auth.user
                                    _round=round
                                    room_id=room_id
                                    display_chat=display_chat
                                    podium_open=podium_open
                                    share_open=share_open
                                    is_moderator=is_moderator
                                />
                            </div>
                        </article>

                        <Show when=move || {
                            let r = room.get();
                            !r.is_autostart && !r.is_playing && round.get().map(|x| x.is_playing).unwrap_or(false) == false
                        }>
                            <div class="mb-6 flex items-center gap-2 rounded-lg border border-brand-secondary/30 bg-brand-secondary/10 px-4 py-3 text-white/80">
                                <svg xmlns="http://www.w3.org/2000/svg" class="h-5 w-5 shrink-0" viewBox="0 0 20 20" fill="currentColor">
                                    <path fill-rule="evenodd" d="M18 10a8 8 0 11-16 0 8 8 0 0116 0zm-7-4a1 1 0 11-2 0 1 1 0 012 0zM9 9a1 1 0 000 2v3a1 1 0 001 1h1a1 1 0 100-2v-3a1 1 0 00-1-1H9z" clip-rule="evenodd"/>
                                </svg>
                                <div>
                                    <span class="font-bold">{t("This room is in manual start mode")}</span>
                                    <p class="text-sm">{t("The person responsible for the room (moderators) must be present to start the game")}</p>
                                </div>
                            </div>
                        </Show>

                        <PartyPanel room_id=room_id.get_untracked() party=party can_host=can_host_party feedback=party_feedback/>

                        {move || (round.get().map(|r| r.current == 1).unwrap_or(false)
                            && track.get().is_none()
                            && !round_finished.get()).then(|| view! {
                            <div class="mb-3 flex items-center justify-center gap-3 rounded-lg border border-brand-accent/40 bg-brand-accent/15 px-4 py-3 text-sm font-semibold text-white shadow-lg">
                                <span class="h-4 w-4 animate-spin rounded-full border-2 border-brand-accent border-t-transparent"></span>
                                {t("Game starting")}
                            </div>
                        })}

                        <div class="room-show-player mb-2 min-w-0 md:mb-8">
                            <Player
                                track=track
                                track_duration=move || room.get().track_duration.max(1.0)
                                start_offset=start_offset
                                next_track_at=next_track_at
                                next_audio_url=next_audio_url
                                paused=paused
                                pause_between_tracks=room.get_untracked().pause_between_tracks.max(1.0)
                                current_time=current_time
                                found_all=found_all_markers
                                volume=volume
                            />
                            <AnswerInput round=round track=track current_time=current_time.read_only() volume=volume silent=false/>
                        </div>

                        <div class="room-mobile-shell mb-4 md:hidden">
                            <div class="mb-3 flex gap-2 overflow-x-auto">
                                {["playlist", "ranking", "chat", "info"].iter().map(|tab| {
                                    let tab = *tab;
                                    let active = move || mobile_tab.get() == tab;
                                    let label = match tab {
                                        "playlist" => t("Playlist"),
                                        "ranking" => t("Ranking"),
                                        "chat" => t("Chat"),
                                        _ => t("Infos"),
                                    };
                                    view! {
                                        <button type="button"
                                            class=move || format!(
                                                "flex-1 whitespace-nowrap rounded-lg border px-2 py-2 text-xs font-semibold uppercase tracking-wider transition-colors {}",
                                                if active() {
                                                    "border-brand-accent/50 bg-brand-accent/15 text-brand-accent"
                                                } else {
                                                    "border-white/10 bg-brand-deep text-white/60"
                                                }
                                            )
                                            on:click=move |_| mobile_tab.set(tab)>
                                            {label}
                                        </button>
                                    }
                                }).collect_view()}
                            </div>
                            <Show when=move || mobile_tab.get() == "playlist">
                                <PlaylistPanel played_tracks=played_tracks round=round room_id=room_id.get_untracked() can_vote=can_vote can_moderate=can_moderate_tracks/>
                            </Show>
                            <Show when=move || mobile_tab.get() == "ranking">
                                <RankingPanel users=users scores=scores answers_by_user=answers_by_user track=track room_id=room_id.get_untracked() me_id=me_sig podium_open=podium_open/>
                            </Show>
                            <Show when=move || mobile_tab.get() == "info">
                                <RoomInfoCard room=room users=users suggestion_open=suggestion_open/>
                            </Show>
                        </div>

                        <div class="hidden gap-8 md:grid md:grid-cols-2">
                            <PlaylistPanel played_tracks=played_tracks round=round room_id=room_id.get_untracked() can_vote=can_vote can_moderate=can_moderate_tracks/>
                            <RankingPanel users=users scores=scores answers_by_user=answers_by_user track=track room_id=room_id.get_untracked() me_id=me_sig podium_open=podium_open/>
                        </div>

                        <RoomInfoCard room=room users=users suggestion_open=suggestion_open wrapper_class="mt-8 hidden md:block"/>

                        <Show when=move || !public_rooms.get().is_empty()>
                            <section class="retro-card mt-8 hidden md:block">
                                <main class="retro-card__body">
                                    <div class="flex flex-col gap-3">
                                        <span class="text-sm font-medium uppercase tracking-wider text-brand-secondary">{t("Public Rooms")}</span>
                                        <div class="-mx-1 flex gap-2 overflow-x-auto px-1 pb-1 sm:flex-wrap sm:overflow-visible">
                                            <For
                                                each=move || public_rooms.get()
                                                key=|p| p["slug"].as_str().unwrap_or_default().to_string()
                                                children=|p: Value| {
                                                    let slug = p["slug"].as_str().unwrap_or_default().to_string();
                                                    let name = p["name"].as_str().unwrap_or_default().to_string();
                                                    let photo = p["photo"].as_str().map(str::to_string);
                                                    view! {
                                                        <A href=format!("/rooms/{slug}")
                                                            attr:class="flex shrink-0 items-center space-x-2 border border-white/10 bg-brand-midnight px-3 py-1.5 transition-colors hover:border-white/20 hover:bg-brand-deep-hover">
                                                            {photo.map(|ph| view! {
                                                                <img src=ph alt=name.clone() class="h-5 w-5 rounded-full ring-1 ring-white/20"/>
                                                            })}
                                                            <span class="whitespace-nowrap font-medium text-white/80">{name}</span>
                                                        </A>
                                                    }
                                                }
                                            />
                                        </div>
                                    </div>
                                </main>
                            </section>
                        </Show>

                        <RoomSeoPanel room=room seo=seo_data players_online=players_online/>

                        <Show when=move || {
                            joined.get()
                                && !round.get().map(|r| r.is_playing).unwrap_or(false)
                                && !room.get().is_playing
                        }>
                            <crate::ads::Adsense force_serve=true wrapper_class="mt-8"/>
                        </Show>
                    </div>

                    <Show when=move || chat_visible.get()>
                        <div class=move || {
                            if mobile_tab.get() == "chat" {
                                // min-h stays small: on short phones a 24rem
                                // floor would squeeze the game area/clips.
                                "chat-panel flex h-[48dvh] max-h-[32rem] min-h-[10rem] w-full shrink-0 flex-col md:h-full md:max-h-none md:min-h-0 md:w-1/5"
                            } else {
                                "chat-panel hidden h-full w-1/5 shrink-0 flex-col md:flex"
                            }
                        }>
                            <Show when=move || rt.get().is_some()>
                                <RoomChat room_id=room_id.get_untracked() rt=rt.get_untracked().unwrap() can_delete=can_moderate_chat is_guest=is_guest_sig moderator_ids=moderator_ids/>
                            </Show>
                        </div>
                    </Show>
                </div>
                </Show>

                <Show when=move || finalizing.get() && !round_finished.get()>
                    <div class="round-finalizing-overlay">
                        <div class="round-finalizing-overlay__panel">
                            <div class="round-finalizing-overlay__pulse"></div>
                            <span class="relative h-10 w-10 animate-spin rounded-full border-2 border-brand-accent border-t-transparent"></span>
                            <div class="round-finalizing-overlay__title">{t("Calculating scores")}</div>
                        </div>
                    </div>
                </Show>
                <crate::components::finished_round::FinishedRoundModal
                    show=round_finished
                    users_podium=users_podium
                    teams_podium=teams_podium
                    room=room
                    room_id=room_id
                />

                <crate::components::share::ShareModal open=share_open title=move || t("Share this room").to_string() url=move || {
                    room.get().url.clone().unwrap_or_else(|| format!("/rooms/{}", room_id.get()))
                }/>
                <SuggestionModal open=suggestion_open room_id=room_id track=track/>

                <Show when=move || !onboarding_seen.get() && !pad_mode>
                    <div class="fixed inset-0 z-[80] flex items-center justify-center px-4">
                        <div class="retro-modal-overlay" on:click=move |_| {
                            if let Some(s) = web_sys::window().and_then(|w| w.local_storage().ok().flatten()) {
                                let _ = s.set_item("blindall_onboarded", "1");
                            }
                            onboarding_seen.set(true);
                        }></div>
                        <div class="retro-modal-panel relative max-w-md" role="dialog" aria-modal="true" aria-label=t("How it works")>
                            <div class="border-b border-white/10 px-6 py-4">
                                <h3 class="retro-title retro-title--accent text-lg">{t("How it works")}</h3>
                            </div>
                            <div class="space-y-4 p-6">
                                <ol class="space-y-3 text-sm text-white/80">
                                    <li class="flex gap-3">
                                        <span class="flex h-6 w-6 shrink-0 items-center justify-center rounded-full bg-brand-accent/20 text-xs font-bold text-brand-accent">"1"</span>
                                        <span>{t("Listen carefully to the music excerpt.")}</span>
                                    </li>
                                    <li class="flex gap-3">
                                        <span class="flex h-6 w-6 shrink-0 items-center justify-center rounded-full bg-brand-accent/20 text-xs font-bold text-brand-accent">"2"</span>
                                        <span>{t("Type the artist or the title in the answer field.")}</span>
                                    </li>
                                    <li class="flex gap-3">
                                        <span class="flex h-6 w-6 shrink-0 items-center justify-center rounded-full bg-brand-accent/20 text-xs font-bold text-brand-accent">"3"</span>
                                        <span>{t("The faster you answer, the more points you score.")}</span>
                                    </li>
                                </ol>
                                <p class="text-xs text-white/50">
                                    {t("If the sound does not start by itself, your browser is waiting for a first tap: use the sound button when it appears.")}
                                </p>
                                <p class="text-xs text-white/50">
                                    {t("Fair play: leaving this tab during a track locks answering until the next one.")}
                                </p>
                                <button type="button" class="btn-primary w-full"
                                    on:click=move |_| {
                                        if let Some(s) = web_sys::window().and_then(|w| w.local_storage().ok().flatten()) {
                                            let _ = s.set_item("blindall_onboarded", "1");
                                        }
                                        onboarding_seen.set(true);
                                    }>
                                    {t("Let's play!")}
                                </button>
                            </div>
                        </div>
                    </div>
                </Show>
            </Show>
        </div>
    }
}

// ---- RoomInfoCard --------------------------------------------------------------

/// Room description, moderator list, track/round stats and the "send a
/// suggestion" entry point. Desktop renders it as a card below the game
/// panels (`hidden md:block`); on mobile it fills the "Infos" tab of
/// `room-mobile-shell`.
#[component]
fn RoomInfoCard(
    room: RwSignal<RoomConfig>,
    users: RwSignal<Vec<RoomUser>>,
    suggestion_open: RwSignal<bool>,
    #[prop(optional, default = "")] wrapper_class: &'static str,
) -> impl IntoView {
    let auth = use_auth();
    view! {
        <section class=format!("retro-card {wrapper_class}")>
            <Show when=move || room.get().description.is_some()>
                <header class="retro-card__header">
                    <h3 class="text-sm">{move || room.get().description.unwrap_or_default()}</h3>
                </header>
            </Show>
            <main class="retro-card__body">
                <div class="flex flex-col gap-6 text-sm lg:flex-row lg:justify-between">
                    <div class="w-full">
                        <div class="flex flex-wrap items-center gap-4">
                            <span class="text-sm font-medium uppercase tracking-wider text-brand-secondary">{t("Moderators")}</span>
                            <div class="flex flex-wrap gap-3">
                                <For
                                    each=move || room.get().moderators
                                    key=|m| m["id"].as_i64().unwrap_or_default()
                                    children=move |m: Value| {
                                        let mid = m["id"].as_i64().unwrap_or_default();
                                        let name = m["name"].as_str().unwrap_or("?").to_string();
                                        let photo = m["photo"].as_str().map(str::to_string);
                                        let online = move || users.get().iter().any(|u| u.id == mid);
                                        view! {
                                            <span class=move || format!(
                                                "flex items-center space-x-2 border border-white/10 bg-brand-midnight px-3 py-1.5 {}",
                                                if online() { "ring-2 ring-brand-accent" } else { "" }
                                            )>
                                                {photo.map(|p| view! {
                                                    <img src=p alt=name.clone() title=name.clone() class="h-6 w-6 rounded-full ring-1 ring-white/20"/>
                                                })}
                                                <span class=move || format!(
                                                    "font-medium {}",
                                                    if online() { "text-brand-accent" } else { "text-white/80" }
                                                )>{name}</span>
                                            </span>
                                        }
                                    }
                                />
                            </div>
                        </div>
                    </div>
                    <div class="flex flex-wrap items-center gap-2 sm:gap-3 md:flex-nowrap lg:gap-4">
                        <button type="button" class="btn-secondary btn-sm shrink-0 whitespace-nowrap">
                            <span class="font-medium">
                                {move || room.get().tracks_count.map(|n| n.to_string()).unwrap_or_else(|| "-".into())}
                            </span>
                            " "{t("Tracks")}
                        </button>
                        <Show when=move || room.get().rounds_count.unwrap_or(0).gt(&0)>
                            <button type="button" class="btn-secondary btn-sm shrink-0 whitespace-nowrap">
                                <span class="font-medium">{move || room.get().rounds_count.unwrap_or(0)}</span>
                                " "{t("Rounds played")}
                            </button>
                        </Show>
                        // Mirrors the server gate, hides the
                        // button for accounts that would 429.
                        <Show when=move || auth.user.get().map(|u| u.can.send_suggestion).unwrap_or(false)>
                            <button type="button" class="btn-secondary btn-sm shrink-0 whitespace-nowrap"
                                on:click=move |_| suggestion_open.set(true)>
                                <svg xmlns="http://www.w3.org/2000/svg" fill="none" viewBox="0 0 24 24" stroke-width="1.5" stroke="currentColor" class="h-5 w-5">
                                    <path stroke-linecap="round" stroke-linejoin="round" d="M12 18v-5.25m0 0a6.01 6.01 0 001.5-.189m-1.5.189a6.01 6.01 0 01-1.5-.189m3.75 7.478a12.06 12.06 0 01-4.5 0m3.75 2.383a14.406 14.406 0 01-3 0M14.25 18v-.192c0-.983.658-1.823 1.508-2.316a7.5 7.5 0 10-7.517 0c.85.493 1.509 1.333 1.509 2.316V18" />
                                </svg>
                                <span>{t("Send a suggestion")}</span>
                            </button>
                        </Show>
                    </div>
                </div>
            </main>
        </section>
    }
}

// ---- RoomActions ---------------------------------------------------------------

#[component]
fn RoomActions(
    room: RwSignal<RoomConfig>,
    me: RwSignal<Option<crate::types::User>>,
    _round: RwSignal<Option<Round>>,
    room_id: RwSignal<i64>,
    display_chat: RwSignal<bool>,
    podium_open: RwSignal<bool>,
    share_open: RwSignal<bool>,
    is_moderator: Memo<bool>,
) -> impl IntoView {
    let ctrl_error = RwSignal::new(Option::<String>::None);
    let start_round = move |_| {
        let rid = room_id.get_untracked();
        leptos::task::spawn_local(async move {
            match api::post_empty::<Value>(&format!("/api/v1/rooms/{rid}/start")).await {
                Ok(_) => {
                    crate::track::track_simple("first_room_started");
                    ctrl_error.set(None);
                }
                Err(e) => ctrl_error.set(Some(e.message)),
            }
        });
    };
    let stop_round = move |_| {
        let rid = room_id.get_untracked();
        leptos::task::spawn_local(async move {
            match api::post_empty::<Value>(&format!("/api/v1/rooms/{rid}/stop")).await {
                Ok(_) => ctrl_error.set(None),
                Err(e) => ctrl_error.set(Some(e.message)),
            }
        });
    };
    let toggle_bookmark = move |_| {
        let rid = room_id.get_untracked();
        let saved = room.get_untracked().is_bookmarked;
        leptos::task::spawn_local(async move {
            let ok = if saved {
                api::delete::<Value>(&format!("/api/v1/rooms/{rid}/bookmark"))
                    .await
                    .is_ok()
            } else {
                api::post_empty::<Value>(&format!("/api/v1/rooms/{rid}/bookmark"))
                    .await
                    .is_ok()
            };
            if ok {
                room.try_update(|r| r.is_bookmarked = !saved);
            }
        });
    };
    let options_open = RwSignal::new(false);

    view! {
        <div class="room-actions-bar">
            <RoomOptionsModal open=options_open room=room room_id=room_id me=me/>
            <Show when=move || ctrl_error.get().is_some()>
                <p class="px-3 py-1 text-xs text-rose-400">{move || ctrl_error.get().unwrap_or_default()}</p>
            </Show>
            <div class="room-actions">
                <button type="button" class="room-action-btn" aria-label=t("Share this room")
                    on:click=move |_| share_open.set(true)>
                    <svg xmlns="http://www.w3.org/2000/svg" fill="none" viewBox="0 0 24 24" stroke-width="1.5" stroke="currentColor" class="h-4 w-4 shrink-0">
                        <path stroke-linecap="round" stroke-linejoin="round" d="M7.217 10.907a2.25 2.25 0 100 2.186m0-2.186c.18.324.283.696.283 1.093s-.103.77-.283 1.093m0-2.186l9.566-5.314m-9.566 7.5l9.566 5.314m0 0a2.25 2.25 0 103.935 2.186 2.25 2.25 0 00-3.935-2.186zm0-12.814a2.25 2.25 0 103.933-2.185 2.25 2.25 0 00-3.933 2.185z" />
                    </svg>
                    <span class="room-action-btn__label">{t("Share")}</span>
                </button>

                <A href=move || format!("/rooms/{}/live", room_id.get())
                    attr:class="room-action-btn" attr:aria-label=t("TV mode")
                    attr:title=t("TV mode")>
                    <svg xmlns="http://www.w3.org/2000/svg" fill="none" viewBox="0 0 24 24" stroke-width="1.5" stroke="currentColor" class="h-4 w-4 shrink-0">
                        <path stroke-linecap="round" stroke-linejoin="round" d="M6 20.25h12m-7.5-3v3m3-3v3m-10.125-3h17.25c.621 0 1.125-.504 1.125-1.125V4.875c0-.621-.504-1.125-1.125-1.125H3.375c-.621 0-1.125.504-1.125 1.125v14.25c0 .621.504 1.125 1.125 1.125z" />
                    </svg>
                    <span class="room-action-btn__label">{t("TV mode")}</span>
                </A>

                <Show when=move || is_moderator.get()>
                    <div class="room-actions__group flex items-center gap-2">
                        <button type="button" class="room-action-btn" on:click=move |_| options_open.set(true)>
                            <svg xmlns="http://www.w3.org/2000/svg" fill="none" viewBox="0 0 24 24" stroke-width="1.5" stroke="currentColor" class="h-4 w-4 shrink-0">
                                <path stroke-linecap="round" stroke-linejoin="round" d="M6 13.5V3.75m0 9.75a1.5 1.5 0 010 3m0-3a1.5 1.5 0 000 3m0 3.75V16.5m12-3V3.75m0 9.75a1.5 1.5 0 010 3m0-3a1.5 1.5 0 000 3m0 3.75V16.5m-6-9V3.75m0 3.75a1.5 1.5 0 010 3m0-3a1.5 1.5 0 000 3m0 9.75V10.5" />
                            </svg>
                            <span class="room-action-btn__label">{t("Options")}</span>
                        </button>
                        <Show when=move || !room.get().is_autostart>
                            <Show when=move || room.get().is_playing fallback=move || view! {
                                <button type="button" class="room-action-btn room-action-btn--play" on:click=start_round>
                                    <svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="currentColor" class="h-4 w-4 shrink-0">
                                        <path fill-rule="evenodd" d="M4.5 5.653c0-1.426 1.529-2.33 2.779-1.643l11.54 6.348c1.295.712 1.295 2.573 0 3.285L7.28 19.991c-1.25.687-2.779-.217-2.779-1.643V5.653z" clip-rule="evenodd"/>
                                    </svg>
                                    <span class="room-action-btn__label">{t("Start round")}</span>
                                </button>
                            }>
                                <button type="button" class="room-action-btn room-action-btn--danger" on:click=stop_round>
                                    <svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="currentColor" class="h-4 w-4 shrink-0">
                                        <path fill-rule="evenodd" d="M4.5 7.5a3 3 0 013-3h9a3 3 0 013 3v9a3 3 0 01-3 3h-9a3 3 0 01-3-3v-9z" clip-rule="evenodd"/>
                                    </svg>
                                    <span class="room-action-btn__label">{t("Stop round")}</span>
                                </button>
                            </Show>
                        </Show>
                    </div>
                </Show>

                <Show when=move || me.get().is_some()>
                    <button type="button" class="room-action-btn room-action-btn--highlight"
                        aria-label=t("Show rankings for this room")
                        on:click=move |_| podium_open.set(true)>
                        <svg xmlns="http://www.w3.org/2000/svg" fill="none" viewBox="0 0 24 24" stroke-width="1.5" stroke="currentColor" class="h-4 w-4 shrink-0">
                            <path stroke-linecap="round" stroke-linejoin="round" d="M2.25 18L9 11.25l4.306 4.307a11.95 11.95 0 015.814-5.519l2.74-1.22m0 0l-5.94-2.28m5.94 2.28l-2.28 5.941" />
                        </svg>
                        <span class="room-action-btn__label">{t("Rankings")}</span>
                    </button>

                    <button type="button"
                        class=move || if room.get().is_bookmarked {
                            "room-action-btn room-action-btn--saved"
                        } else {
                            "room-action-btn"
                        }
                        on:click=toggle_bookmark>
                        {move || if room.get().is_bookmarked {
                            view! {
                                <svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="currentColor" class="h-4 w-4 shrink-0">
                                    <path fill-rule="evenodd" d="M10.788 3.21c.448-1.077 1.976-1.077 2.424 0l2.082 5.007 5.404.433c1.164.093 1.636 1.545.749 2.305l-4.117 3.527 1.257 5.273c.271 1.136-.964 2.033-1.96 1.425L12 18.354 7.373 21.18c-.996.608-2.231-.29-1.96-1.425l1.257-5.273-4.117-3.527c-.887-.76-.415-2.212.749-2.305l5.404-.433 2.082-5.006z" clip-rule="evenodd"/>
                                </svg>
                            }.into_any()
                        } else {
                            view! {
                                <svg xmlns="http://www.w3.org/2000/svg" fill="none" viewBox="0 0 24 24" stroke-width="1.5" stroke="currentColor" class="h-4 w-4 shrink-0">
                                    <path stroke-linecap="round" stroke-linejoin="round" d="M11.48 3.499a.562.562 0 011.04 0l2.125 5.111a.563.563 0 00.475.345l5.518.442c.499.04.701.663.321.988l-4.204 3.602a.563.563 0 00-.182.557l1.285 5.385a.562.562 0 01-.84.61l-4.725-2.885a.563.563 0 00-.586 0L6.982 20.54a.562.562 0 01-.84-.61l1.285-5.386a.562.562 0 00-.182-.557l-4.204-3.602a.563.563 0 01.321-.988l5.518-.442a.563.563 0 00.475-.345L11.48 3.5z" />
                                </svg>
                            }.into_any()
                        }}
                        <span class="room-action-btn__label">{t("Bookmark")}</span>
                    </button>
                </Show>

                <Show when=move || me.get().is_some() && room.get().is_chat_active>
                    <button type="button"
                        class=move || if display_chat.get() {
                            "room-action-btn room-action-btn--active"
                        } else {
                            "room-action-btn"
                        }
                        aria-label=move || if display_chat.get() { t("Hide chatbox") } else { t("Show chatbox") }
                        aria-pressed=move || display_chat.get()
                        on:click=move |_| display_chat.update(|v| *v = !*v)>
                        <svg xmlns="http://www.w3.org/2000/svg" class="h-4 w-4 shrink-0" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2">
                            <path stroke-linecap="round" stroke-linejoin="round" d="M8 12h.01M12 12h.01M16 12h.01M21 12c0 4.418-4.03 8-9 8a9.863 9.863 0 01-4.255-.949L3 20l1.395-3.72C3.512 15.042 3 13.574 3 12c0-4.418 4.03-8 9-8s9 3.582 9 8z" />
                        </svg>
                        <span class="room-action-btn__label">{t("Chat")}</span>
                    </button>
                </Show>
            </div>
        </div>
    }
}

// ---- ShareModal ----------------------------------------------------------------

// ---- SuggestionModal -----------------------------------------------------------

#[component]
fn SuggestionModal(
    open: RwSignal<bool>,
    room_id: RwSignal<i64>,
    track: RwSignal<Option<Track>>,
) -> impl IntoView {
    let body = RwSignal::new(String::new());
    let sent = RwSignal::new(false);
    let sending = RwSignal::new(false);
    let failed = RwSignal::new(false);
    // PHP: "Check if the song is already in the playlist" track lookup
    let search = RwSignal::new(String::new());
    let found = RwSignal::new(Vec::<Value>::new());
    let search_timeout = StoredValue::new(SendWrapper::new(
        Option::<gloo_timers::callback::Timeout>::None,
    ));
    let on_search_input = move |ev| {
        let v = event_target_value(&ev);
        search.set(v.clone());
        let rid = room_id.get_untracked();
        search_timeout.update_value(|t| **t = None);
        search_timeout.update_value(|t| {
            **t = Some(gloo_timers::callback::Timeout::new(300, move || {
                if v.trim().is_empty() {
                    found.set(Vec::new());
                    return;
                }
                leptos::task::spawn_local(async move {
                    let q = js_sys::encode_uri_component(&v);
                    match api::get::<Value>(&format!(
                        "/api/v1/rooms/{rid}/tracks/search?search={q}"
                    ))
                    .await
                    {
                        Ok(list) => found.set(list.as_array().cloned().unwrap_or_default()),
                        Err(_) => found.set(Vec::new()),
                    }
                });
            }))
        });
    };
    let submit = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let text = body.get().trim().to_string();
        if text.is_empty() || sending.get() {
            return;
        }
        sending.set(true);
        failed.set(false);
        let rid = room_id.get_untracked();
        let track_id = track.get_untracked().map(|t| t.id);
        #[derive(serde::Serialize)]
        struct B {
            suggestion: String,
            #[serde(skip_serializing_if = "Option::is_none")]
            track_id: Option<i64>,
        }
        leptos::task::spawn_local(async move {
            if api::post::<Value, _>(
                &format!("/api/v1/rooms/{rid}/suggestion"),
                &B {
                    suggestion: text,
                    track_id,
                },
            )
            .await
            .is_ok()
            {
                sent.try_set(true);
                body.try_set(String::new());
            } else {
                failed.try_set(true);
            }
            sending.try_set(false);
        });
    };
    view! {
        <Show when=move || open.get()>
            <div class="fixed inset-0 z-50 flex items-center justify-center px-4">
                <div class="retro-modal-overlay" on:click=move |_| { open.set(false); sent.set(false); }></div>
                <div class="retro-modal-panel relative max-w-md">
                    <div class="flex items-center justify-between border-b border-white/10 px-6 py-4">
                        <h3 class="retro-title retro-title--accent text-lg">{t("Send a suggestion")}</h3>
                        <button type="button" class="retro-icon-btn !h-8 !w-8" on:click=move |_| { open.set(false); sent.set(false); }>
                            <svg xmlns="http://www.w3.org/2000/svg" fill="none" viewBox="0 0 24 24" stroke-width="1.5" stroke="currentColor" class="h-5 w-5">
                                <path stroke-linecap="round" stroke-linejoin="round" d="M6 18L18 6M6 6l12 12" />
                            </svg>
                        </button>
                    </div>
                    <form class="p-6" on:submit=submit>
                        {move || if sent.get() {
                            view! { <p class="text-sm text-brand-accent">{t("Suggestion sent, thank you!")}</p> }.into_any()
                        } else {
                            view! {
                                <div>
                                    {move || track.get().map(|tr| {
                                        let label = tr.answers.iter()
                                            .find(|a| a.name == "Title" || a.name == "Titre")
                                            .and_then(|a| a.value.clone())
                                            .unwrap_or_else(|| format!("#{}", tr.id));
                                        view! {
                                            <p class="mb-2 text-xs text-white/50">
                                                {t("About the current track")}" : "<span class="text-white/80">{label}</span>
                                            </p>
                                        }.into_any()
                                    })}
                                    <textarea bind:value=body rows="4" maxlength="500"
                                        class="form-input w-full"
                                        placeholder=t("Suggest a track, an artist, a playlist…")></textarea>
                                    <input type="text" prop:value=search on:input=on_search_input
                                        class="form-input mt-3 w-full"
                                        placeholder=t("Check if the song is already in the playlist")/>
                                    {move || {
                                        let items = found.get();
                                        if items.is_empty() { return ().into_any(); }
                                        view! {
                                            <ul class="mt-3 max-h-48 w-full overflow-y-auto rounded-lg border border-white/10 bg-white/5 px-3 py-2 text-sm">
                                                {items.into_iter().map(|tr| {
                                                    let answers = tr["answers"].as_array().cloned().unwrap_or_default();
                                                    view! {
                                                        <li class="my-2 flex gap-3 border-b border-white/5 pb-2 last:border-0">
                                                            <svg xmlns="http://www.w3.org/2000/svg" fill="none" viewBox="0 0 24 24" stroke-width="1.5" stroke="currentColor" class="h-5 w-5 shrink-0 text-green-500">
                                                                <path stroke-linecap="round" stroke-linejoin="round" d="M9 12.75L11.25 15 15 9.75M21 12a9 9 0 11-18 0 9 9 0 0118 0z" />
                                                            </svg>
                                                            <ul>
                                                                {answers.into_iter().map(|a| {
                                                                    let ty = a["type"].as_str().unwrap_or("").to_string();
                                                                    let val = a["value"].as_str().unwrap_or("").to_string();
                                                                    view! { <li class="text-white/70"><span class="text-white/40">{t(&ty).to_string()}" : "</span>{val}</li> }
                                                                }).collect::<Vec<_>>()}
                                                            </ul>
                                                        </li>
                                                    }
                                                }).collect::<Vec<_>>()}
                                            </ul>
                                        }.into_any()
                                    }}
                                    <p class="mt-3 text-xs text-white/40">{t("No need to send suggestions separately. Gather them in a single suggestion, to give better readability for moderators")}</p>
                                    <button type="submit" class="btn-primary mt-3" disabled=move || sending.get()>
                                        {t("Send")}
                                    </button>
                                    {move || failed.get().then(|| view! {
                                        <p class="mt-2 text-xs text-red-400">{t("Could not send the suggestion.")}</p>
                                    })}
                                </div>
                            }.into_any()
                        }}
                    </form>
                </div>
            </div>
        </Show>
    }
}

// ---- RoomOptionsModal ---------------------------------------------------------

#[component]
fn RoomOptionsModal(
    open: RwSignal<bool>,
    room: RwSignal<RoomConfig>,
    room_id: RwSignal<i64>,
    me: RwSignal<Option<crate::types::User>>,
) -> impl IntoView {
    let tbr = RwSignal::new(10i64);
    let dur = RwSignal::new(30i64);
    let pt = RwSignal::new(5i64);
    let pr = RwSignal::new(30i64);
    let chat_active = RwSignal::new(true);
    let random = RwSignal::new(false);
    let autostart = RwSignal::new(false);
    let featured = RwSignal::new(false);
    let has_password = RwSignal::new(false);
    let password = RwSignal::new(String::new());
    let saving = RwSignal::new(false);

    Effect::new(move |_| {
        if open.get() {
            let r = room.get();
            tbr.set(r.tracks_by_round);
            dur.set(r.track_duration as i64);
            pt.set(r.pause_between_tracks as i64);
            pr.set(r.pause_between_rounds as i64);
            chat_active.set(r.is_chat_active);
            random.set(r.is_random);
            autostart.set(r.is_autostart);
            featured.set(r.is_featured);
            has_password.set(r.has_password);
            password.set(String::new());
        }
    });

    let save = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        if saving.get_untracked() {
            return;
        }
        saving.set(true);
        let rid = room_id.get_untracked();
        let body = serde_json::json!({
            "tracks_by_round": tbr.get_untracked(),
            "track_duration": dur.get_untracked(),
            "pause_between_tracks": pt.get_untracked(),
            "pause_between_rounds": pr.get_untracked(),
            "is_chat_active": chat_active.get_untracked(),
            "is_random": random.get_untracked(),
            "is_autostart": autostart.get_untracked(),
            "is_featured": featured.get_untracked(),
            "has_password": has_password.get_untracked(),
            "password": password.get_untracked(),
        });
        leptos::task::spawn_local(async move {
            if api::put::<Value, _>(&format!("/api/v1/rooms/{rid}/options"), &body)
                .await
                .is_ok()
            {
                room.try_update(|r| {
                    r.tracks_by_round = body["tracks_by_round"]
                        .as_i64()
                        .unwrap_or(r.tracks_by_round);
                    r.track_duration = body["track_duration"].as_f64().unwrap_or(r.track_duration);
                    r.pause_between_tracks = body["pause_between_tracks"]
                        .as_f64()
                        .unwrap_or(r.pause_between_tracks);
                    r.pause_between_rounds = body["pause_between_rounds"]
                        .as_f64()
                        .unwrap_or(r.pause_between_rounds);
                    r.is_chat_active = body["is_chat_active"].as_bool().unwrap_or(r.is_chat_active);
                    r.is_random = body["is_random"].as_bool().unwrap_or(r.is_random);
                    r.is_autostart = body["is_autostart"].as_bool().unwrap_or(r.is_autostart);
                    r.is_featured = body["is_featured"].as_bool().unwrap_or(r.is_featured);
                    r.has_password = body["has_password"].as_bool().unwrap_or(r.has_password);
                });
                open.try_set(false);
            }
            saving.try_set(false);
        });
    };

    let slider = move |label: &'static str,
                       val: RwSignal<i64>,
                       min: i64,
                       max: i64,
                       suffix: &'static str| {
        view! {
            <div>
                <div class="mb-2 flex justify-between">
                    <label class="text-sm font-medium text-neutral-300">{t(label)}</label>
                    <span class="rounded bg-purple-900/50 px-2 py-0.5 text-xs font-bold text-purple-300">
                        {val} " " {t(suffix)}
                    </span>
                </div>
                <input type="range" min=min max=max step="1"
                    class="h-2 w-full cursor-pointer appearance-none rounded-lg bg-neutral-700 accent-purple-500"
                    prop:value=val
                    on:input=move |ev| val.set(event_target_value(&ev).parse().unwrap_or(val.get_untracked()))/>
                <div class="mt-1 flex justify-between text-xs text-neutral-500">
                    <span>{min}</span><span>{max}</span>
                </div>
            </div>
        }
    };

    let toggle = move |label: &'static str, val: RwSignal<bool>| {
        view! {
            <label class="flex cursor-pointer items-center gap-2 rounded-lg bg-neutral-700/50 p-3 text-sm text-neutral-200 transition-colors duration-200 hover:bg-neutral-700">
                <input type="checkbox" class="accent-purple-500" prop:checked=val
                    on:change=move |ev| val.set(event_target_checked(&ev))/>
                <span>{t(label)}</span>
            </label>
        }
    };

    view! {
        <Show when=move || open.get()>
            <div class="fixed inset-0 z-50 flex items-center justify-center px-4">
                <div class="retro-modal-overlay" on:click=move |_| open.set(false)></div>
                <div class="retro-modal-panel relative max-w-lg">
                    <div class="flex items-center justify-between border-b border-white/10 px-6 py-4">
                        <h3 class="retro-title retro-title--accent text-lg">{t("Room options")}</h3>
                        <button type="button" class="retro-icon-btn !h-8 !w-8" on:click=move |_| open.set(false)>
                            <svg xmlns="http://www.w3.org/2000/svg" fill="none" viewBox="0 0 24 24" stroke-width="1.5" stroke="currentColor" class="h-5 w-5">
                                <path stroke-linecap="round" stroke-linejoin="round" d="M6 18L18 6M6 6l12 12" />
                            </svg>
                        </button>
                    </div>
                    <form class="max-h-[75vh] space-y-5 overflow-y-auto p-6" on:submit=save>
                        {slider("Tracks per round", tbr, 1, 50, "tracks")}
                        {slider("Track duration", dur, 5, 30, "seconds")}
                        {slider("Pause between tracks", pt, 0, 30, "seconds")}
                        {slider("Pause between rounds", pr, 0, 60, "seconds")}
                        <div class="grid grid-cols-1 gap-3 md:grid-cols-2">
                            {move || (me.get().map(|u| u.is_administrator).unwrap_or(false)).then(|| toggle("Featured", featured))}
                            {toggle("Chatbox", chat_active)}
                            {toggle("Random", random)}
                            {toggle("Autostart", autostart)}
                            {toggle("Password", has_password)}
                        </div>
                        <Show when=move || has_password.get()>
                            <input type="password" autocomplete="new-password"
                                class="form-input w-full"
                                placeholder=t("Password")
                                prop:value=password
                                on:input=move |ev| password.set(event_target_value(&ev))/>
                        </Show>
                        <div class="flex justify-end gap-3 pt-2">
                            <button type="button"
                                class="rounded-lg border border-neutral-600 bg-neutral-800 px-4 py-2 text-neutral-300 transition-colors duration-200 hover:bg-neutral-700"
                                on:click=move |_| open.set(false)>
                                {t("Close")}
                            </button>
                            <button type="submit" class="btn-primary !px-4 !py-2" disabled=move || saving.get()>
                                {t("Update")}
                            </button>
                        </div>
                    </form>
                </div>
            </div>
        </Show>
    }
}

// ---- realtime party quiz -------------------------------------------------------

/// Server-driven quiz inside the room: questions advance for everyone at
/// the same time via room-channel events (PartyQuestion/Reveal/Finished).
/// The host (owner/moderator/admin) starts and stops it.
#[component]
fn PartyPanel(
    room_id: i64,
    party: RwSignal<Option<Value>>,
    can_host: Signal<bool>,
    feedback: RwSignal<Option<Value>>,
) -> impl IntoView {
    let answering = RwSignal::new(false);
    let ptype = RwSignal::new("quiz".to_string());

    let start_party = move |_| {
        let game_type = ptype.get_untracked();
        leptos::task::spawn_local(async move {
            let _ = api::post::<Value, _>(
                &format!("/api/v1/rooms/{room_id}/party/start"),
                &json!({"game_type": game_type, "count": 10}),
            )
            .await;
        });
    };
    let stop_party = move |_| {
        leptos::task::spawn_local(async move {
            let _ =
                api::post::<Value, _>(&format!("/api/v1/rooms/{room_id}/party/stop"), &json!({}))
                    .await;
        });
    };
    let submit = Callback::new(move |value: String| {
        let Some(p) = party.get_untracked() else {
            return;
        };
        let idx = p["idx"].as_i64().unwrap_or(-1);
        answering.set(true);
        leptos::task::spawn_local(async move {
            match api::post::<Value, _>(
                &format!("/api/v1/rooms/{room_id}/party/answer"),
                &json!({"idx": idx, "value": value}),
            )
            .await
            {
                Ok(v) => feedback.set(Some(v)),
                Err(e) => feedback.set(Some(json!({"correct": false, "error": e.message}))),
            }
            answering.set(false);
        });
    });

    view! {
        {move || {
            let Some(p) = party.get() else {
                // no party running, hosts see a start button
                return can_host.get().then(|| view! {
                    <div class="mb-4 rounded-xl border border-purple-500/30 bg-purple-500/10 px-4 py-3">
                        <div class="flex items-center justify-between gap-3">
                            <div>
                                <p class="font-bold text-purple-200">{t("Party quiz")}</p>
                                <p class="text-xs text-white/50">{t("10 questions for everyone in the room, same time.")}</p>
                            </div>
                            <div class="flex items-center gap-2">
                                <select class="rounded-lg border border-white/10 bg-neutral-900 px-2 py-1.5 text-xs text-white"
                                    prop:value=ptype
                                    on:change=move |ev| ptype.set(event_target_value(&ev))>
                                    {MINIGAME_TYPES.into_iter().map(|ty| view! {
                                        <option value=ty>{t(game_name(ty))}</option>
                                    }).collect::<Vec<_>>()}
                                </select>
                                <button type="button" class="btn-primary text-sm" on:click=start_party>
                                    {t("Start party")}
                                </button>
                            </div>
                        </div>
                    </div>
                }.into_any());
            };
            let phase = p["phase"].as_str().unwrap_or("").to_string();
            let gtype = p["game_type"].as_str().unwrap_or("quiz").to_string();
            let idx = p["idx"].as_i64().unwrap_or(0);
            let total = p["total"].as_i64().unwrap_or(0);
            let ends = p["ends_at"].as_i64().unwrap_or(0);
            let scores = p["scores"].as_array().cloned().unwrap_or_default();
            let finished = phase == "finished";

            let scores_table = view! {
                <div class="mt-3 border-t border-white/10 pt-3">
                    <p class="mb-1 text-[10px] font-bold uppercase tracking-wider text-white/40">{t("Party scores")}</p>
                    <div class="flex flex-wrap gap-2">
                        {scores.iter().map(|s| view! {
                            <span class="rounded-full border border-white/15 px-2.5 py-1 text-xs text-white/80">
                                {s["name"].as_str().map(|n| n.to_string())
                                    .unwrap_or_else(|| format!("#{}", s["user_id"].as_i64().unwrap_or(0)))}
                                ": "<span class="font-bold text-purple-300">{s["score"].as_i64().unwrap_or(0)}</span>
                            </span>
                        }).collect::<Vec<_>>()}
                    </div>
                </div>
            };

            Some(view! {
                <div class="mb-4 rounded-xl border-2 border-purple-500/30 bg-neutral-900/80 p-4">
                    <div class="mb-3 flex items-center justify-between">
                        <p class="text-sm font-black uppercase tracking-wider text-purple-300">
                            {t("Party")}" · "{t(game_name(&gtype))}" · "{idx + 1}"/"{total}
                        </p>
                        <div class="flex items-center gap-2">
                            <span class="font-mono text-xs text-white/40">
                                {format!("t+{}s", (ends - js_sys::Date::now() as i64 / 1000).max(0))}
                            </span>
                            {can_host.get().then(|| view! {
                                <button type="button"
                                    class="rounded border border-red-500/40 px-2 py-1 text-[10px] font-bold uppercase text-red-400 hover:bg-red-500/10"
                                    on:click=stop_party>{t("Stop")}</button>
                            })}
                        </div>
                    </div>

                    {if finished {
                        view! {
                            <div class="py-4 text-center">
                                <p class="text-xl font-black text-white">{t("Party over!")}</p>
                                <p class="text-sm text-white/50">{t("Final scores below, thanks for playing.")}</p>
                            </div>
                        }.into_any()
                    } else if phase == "reveal" {
                        let cv = p["reveal_value"].as_str().unwrap_or("").to_string();
                        view! {
                            <div class="py-4 text-center">
                                <p class="text-xs uppercase tracking-wider text-white/40">{t("Answer was")}</p>
                                <p class="mt-1 text-xl font-black text-teal-400">{cv}</p>
                            </div>
                        }.into_any()
                    } else {
                        let q = p["question"]["question"].clone();
                        if let Some(fb) = feedback.get() {
                            let correct = fb["correct"].as_bool().unwrap_or(false);
                            let cv = fb["correct_value"].as_str().unwrap_or("").to_string();
                            view! {
                                <div class="py-4 text-center">
                                    <p class=move || if correct { "text-lg font-bold text-teal-400" } else { "text-lg font-bold text-amber-500" }>
                                        {if correct { t("Correct!").to_string() } else { t("Not quite!").to_string() }}
                                    </p>
                                    {(!correct).then(|| view! {
                                        <p class="text-sm text-white/50">
                                            {t("Correct answer")}": "<span class="font-semibold text-white">{cv}</span>
                                        </p>
                                    })}
                                    <p class="mt-2 text-xs text-white/40">{t("Waiting for the next question…")}</p>
                                </div>
                            }.into_any()
                        } else {
                            view! {
                                <crate::pages::duels::QuestionView
                                    q=q
                                    game_type=gtype.clone()
                                    disabled=answering.get()
                                    revealed=Signal::derive(move || feedback.get().is_some())
                                    on_answer=submit/>
                            }.into_any()
                        }
                    }}

                    {scores_table}
                </div>
            }.into_any())
        }}
    }
}

// ---- pad (buzzer) view -------------------------------------------------------

/// `?pad=1` layout: what the QR-code joiner gets on their phone in a bar.
/// No audio element (the TV plays the extract for everyone), just the
/// answer input, the running score and a compact podium.
#[component]
fn RoomPadView(
    room: RwSignal<RoomConfig>,
    round: RwSignal<Option<Round>>,
    track: RwSignal<Option<Track>>,
    current_time: RwSignal<f64>,
    volume: RwSignal<f64>,
    scores: RwSignal<HashMap<i64, f64>>,
    users: RwSignal<Vec<RoomUser>>,
    played_tracks: RwSignal<Vec<Value>>,
    found_all: RwSignal<Vec<Value>>,
    paused: RwSignal<bool>,
    me_id: Signal<Option<i64>>,
    conn_label: Signal<String>,
    buzz_lock: RwSignal<Option<Value>>,
    can_control: Signal<bool>,
) -> impl IntoView {
    let my_score = Signal::derive(move || {
        me_id
            .get()
            .and_then(|id| scores.get().get(&id).copied())
            .unwrap_or(0.0)
    });
    let top = Signal::derive(move || {
        let sc = scores.get();
        let mut rows: Vec<(String, f64)> = users
            .get()
            .iter()
            .map(|u| (u.name.clone(), sc.get(&u.id).copied().unwrap_or(0.0)))
            .collect();
        rows.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
        rows.truncate(5);
        rows
    });
    let i_found_all = Signal::derive(move || {
        me_id
            .get()
            .is_some_and(|me| found_all.get().iter().any(|u| u["id"].as_i64() == Some(me)))
    });
    let progress = Signal::derive(move || {
        let dur = room.get().track_duration.max(1.0);
        (current_time.get() / dur * 100.0).clamp(0.0, 100.0)
    });

    view! {
        <div class="pad-root mx-auto flex min-h-dvh w-full max-w-md flex-col px-4 py-4 sm:max-w-lg
            landscape:h-dvh landscape:max-w-2xl landscape:overflow-y-auto landscape:px-5 landscape:py-3">
            <div class="flex w-full min-w-0 flex-1 flex-col gap-3 sm:gap-4 landscape:flex-none landscape:gap-2">
                <div class="flex items-center justify-between gap-3">
                    <div class="min-w-0">
                        <h1 class="truncate text-lg font-black text-white">
                            {move || if room.get().name.is_empty() { t("Blind test").to_string() } else { room.get().name } }
                        </h1>
                        <p class="mt-0.5 flex items-center gap-1.5 text-xs text-white/50">
                            <span class=move || format!(
                                "h-2 w-2 shrink-0 rounded-full {}",
                                if conn_label.get() == "connected" { "bg-brand-accent" } else { "animate-pulse bg-brand-secondary" }
                            )></span>
                            {move || if conn_label.get() == "connected" { t("Connected") } else { t("Reconnecting") }}
                        </p>
                    </div>
                    <span class="shrink-0 rounded-full border border-white/15 bg-white/5 px-3 py-1.5 text-xs font-bold text-white">
                        {move || format!(
                            "{}/{}",
                            round.get().map(|r| r.current).unwrap_or(0),
                            room.get().tracks_by_round,
                        )}
                    </span>
                </div>

                <div class="rounded-2xl border border-white/10 bg-neutral-900/80 px-4 py-3 text-center landscape:py-2">
                    {move || {
                        if paused.get() {
                            return view! {
                                <p class="text-xs font-bold uppercase tracking-[0.3em] text-amber-300">{t("Paused")}</p>
                                <p class="mt-2 text-sm text-white/60">{t("The game is paused by the host.")}</p>
                            }.into_any();
                        }
                        if track.get().is_some() {
                            return view! {
                                <div>
                                    <p class="text-xl">"🎧"</p>
                                    <p class="mt-1 text-[11px] font-bold uppercase tracking-[0.3em] text-purple-300">
                                        {t("Listen on the big screen!")}
                                    </p>
                                    <div class="mx-auto mt-3 h-2 w-full max-w-[10rem] overflow-hidden rounded-full bg-white/10">
                                        <div class="h-full rounded-full bg-gradient-to-r from-purple-500 to-teal-400 transition-[width] duration-200"
                                            style=move || format!("width:{}%", progress.get())></div>
                                    </div>
                                </div>
                            }.into_any();
                        }
                        if let Some(last) = played_tracks.get().last().cloned() {
                            let answers = last["answers"].as_array().cloned().unwrap_or_default();
                            return view! {
                                <div>
                                    <p class="text-xs font-bold uppercase tracking-[0.3em] text-amber-300">{t("It was")}</p>
                                    <div class="mt-3 flex flex-wrap justify-center gap-2">
                                        {answers.iter().map(|a| view! {
                                            <span class="rounded-lg border border-white/15 bg-white/5 px-3 py-1.5 text-sm font-semibold text-white">
                                                {a["value"].as_str().unwrap_or("").to_string()}
                                            </span>
                                        }).collect::<Vec<_>>()}
                                    </div>
                                </div>
                            }.into_any();
                        }
                        view! {
                            <p class="text-sm text-white/60">{t("Waiting for the next round…")}</p>
                        }.into_any()
                    }}
                </div>

                <div class="flex flex-1 flex-col justify-center gap-1">
                    {move || if room.get().buzzer_mode {
                        view! {
                            <BuzzPanel
                                room=room
                                track=track
                                buzz_lock=buzz_lock
                                can_control=can_control
                                me_id=me_id
                            />
                        }.into_any()
                    } else {
                        view! {
                            <AnswerInput round=round track=track current_time=current_time.read_only() volume=volume silent=true/>
                        }.into_any()
                    }}

                    {move || i_found_all.get().then(|| view! {
                        <p class="rounded-xl border border-teal-500/30 bg-teal-500/10 px-4 py-2.5 text-center text-sm font-bold text-teal-300">
                            "🎉 "{t("You found all the answers!")}
                        </p>
                    })}
                </div>

                <div class="rounded-2xl border border-white/10 bg-neutral-900/80 p-4 landscape:p-3">
                    <div class="flex items-center justify-between border-b border-white/10 pb-2">
                        <span class="text-sm font-bold text-white/70">{t("Your score")}</span>
                        <span class="text-xl font-black text-teal-300">{move || format!("{:.0}", my_score.get())}</span>
                    </div>
                    <ol class="mt-2 space-y-1">
                        {move || top.get().iter().enumerate().map(|(i, (name, sc))| {
                            let medal = match i { 0 => "🥇", 1 => "🥈", 2 => "🥉", _ => "" };
                            view! {
                                <li class="flex items-center gap-2.5 text-sm">
                                    <span class="w-6 text-center font-black text-white/50">
                                        {if medal.is_empty() { (i + 1).to_string() } else { medal.to_string() }}
                                    </span>
                                    <span class="flex-1 truncate font-semibold text-white">{name.clone()}</span>
                                    <span class="font-black text-teal-300/80">{format!("{sc:.0}")}</span>
                                </li>
                            }
                        }).collect::<Vec<_>>()}
                    </ol>
                </div>
            </div>
        </div>
    }
}
/// Buzzer mode player surface: a single giant button while the race is
/// open, the lockout state once someone buzzed, and the host verdict
/// buttons when the viewer controls the room. Typed answers do not exist
/// here, the answer is oral and the host judges it.
#[component]
fn BuzzPanel(
    room: RwSignal<RoomConfig>,
    track: RwSignal<Option<Track>>,
    buzz_lock: RwSignal<Option<Value>>,
    can_control: Signal<bool>,
    me_id: Signal<Option<i64>>,
) -> impl IntoView {
    let busy = RwSignal::new(false);
    let send_buzz = move |_| {
        if busy.get_untracked() {
            return;
        }
        busy.set(true);
        let rid = room.get_untracked().id;
        leptos::task::spawn_local(async move {
            // A 409 here just means someone else was faster, the
            // BuzzLocked event renders that outcome either way.
            let _ = api::post_empty::<Value>(&format!("/api/v1/rooms/{rid}/buzz")).await;
            busy.set(false);
        });
    };
    let verdict = move |correct: bool| {
        let rid = room.get_untracked().id;
        leptos::task::spawn_local(async move {
            let _ = api::post::<Value, _>(
                &format!("/api/v1/rooms/{rid}/buzz/verdict"),
                &json!({"correct": correct}),
            )
            .await;
        });
    };

    view! {
        <div class="flex flex-col items-center gap-3">
            {move || {
                let lock = buzz_lock.get();
                if let Some(l) = lock {
                    let uid = l["user_id"].as_i64().unwrap_or(0);
                    let name = l["name"].as_str().unwrap_or("").to_string();
                    let is_me = me_id.get() == Some(uid);
                    let ctrl = can_control.get();
                    return view! {
                        <div class="flex w-full flex-col items-center gap-3">
                            {if is_me {
                                view! {
                                    <p class="w-full rounded-xl border-2 border-amber-400 bg-amber-400/20 px-4 py-5 text-center text-lg font-black text-amber-200 animate-pulse">
                                        "🚨 " {t("You buzzed! Answer out loud!")}
                                    </p>
                                }.into_any()
                            } else {
                                view! {
                                    <p class="w-full rounded-xl border border-white/15 bg-white/5 px-4 py-5 text-center text-base font-bold text-white/80">
                                        {name} " " {t("buzzed, thinking…")}
                                    </p>
                                }.into_any()
                            }}
                            <p class="text-xs text-white/40">{t("Waiting for the host's verdict…")}</p>
                            {ctrl.then(|| view! {
                                <div class="mt-1 flex w-full gap-3">
                                    <button type="button"
                                        class="flex-1 rounded-xl border-2 border-teal-400 bg-teal-400/20 px-4 py-4 text-lg font-black text-teal-200 active:scale-95"
                                        on:click=move |_| verdict(true)>
                                        "✓ " {t("Correct")}
                                    </button>
                                    <button type="button"
                                        class="flex-1 rounded-xl border-2 border-red-400 bg-red-400/20 px-4 py-4 text-lg font-black text-red-200 active:scale-95"
                                        on:click=move |_| verdict(false)>
                                        "✗ " {t("Wrong")}
                                    </button>
                                </div>
                            })}
                        </div>
                    }.into_any();
                }
                if track.get().is_some() {
                    return view! {
                        <div class="flex w-full flex-col items-center gap-2">
                            <button type="button"
                                class="flex h-40 w-40 items-center justify-center rounded-full border-4 border-red-300 bg-gradient-to-br from-red-500 to-red-700 text-2xl font-black text-white shadow-[0_0_40px_rgba(239,68,68,0.5)] transition-transform active:scale-90 disabled:opacity-50"
                                disabled=move || busy.get()
                                on:click=send_buzz>
                                {t("BUZZ!")}
                            </button>
                            <p class="text-xs font-semibold uppercase tracking-widest text-white/40">
                                {t("Buzz first to answer")}
                            </p>
                        </div>
                    }.into_any();
                }
                view! {
                    <p class="text-sm text-white/50">{t("Waiting for the next round…")}</p>
                }.into_any()
            }}
        </div>
    }
}

/// Special rounds on player devices: full-screen dramatic overlay while the
/// announcement plays, then a persistent compact pill for the round so
/// players understand why time is short or points doubled.
#[component]
fn ModifierOverlay(
    announce: RwSignal<Option<String>>,
    modifier: RwSignal<Option<String>>,
) -> impl IntoView {
    view! {
        {move || {
            if let Some(m) = announce.get() {
                let (emoji, title, sub) = crate::types::modifier_meta(&m);
                view! {
                    <div class="modifier-announce fixed inset-0 z-50 flex flex-col items-center justify-center bg-neutral-950/95 px-6">
                        <p class="animate-bounce text-6xl sm:text-7xl">{emoji}</p>
                        <p class="mt-4 bg-gradient-to-r from-amber-300 via-fuchsia-300 to-teal-300 bg-clip-text text-center text-3xl font-black uppercase tracking-wide text-transparent sm:text-5xl">
                            {t(title)}
                        </p>
                        <p class="mt-3 text-center text-base font-semibold text-white/80 sm:text-xl">{t(sub)}</p>
                        <p class="mt-6 text-xs font-bold uppercase tracking-[0.3em] text-white/40">{t("Special round")}</p>
                    </div>
                }.into_any()
            } else if let Some(m) = modifier.get() {
                let (emoji, title, _) = crate::types::modifier_meta(&m);
                view! {
                    <div class="pointer-events-none fixed left-1/2 top-2 z-40 -translate-x-1/2 rounded-full border border-fuchsia-400/50 bg-neutral-950/85 px-4 py-1.5">
                        <span class="text-xs font-black uppercase tracking-[0.15em] text-fuchsia-200">
                            {emoji} " " {t(title)}
                        </span>
                    </div>
                }.into_any()
            } else {
                view! {}.into_any()
            }
        }}
    }
}
