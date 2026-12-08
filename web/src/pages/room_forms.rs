use crate::api;
use crate::i18n::t;
use crate::types::{Category, IdName};
use leptos::prelude::*;
use leptos_router::components::A;
use leptos_router::hooks::{use_navigate, use_params_map};
use serde_json::{json, Value};

async fn put(path: &str, body: Value) -> Result<(), String> {
    let req = gloo_net::http::Request::put(path).header("Content-Type", "application/json");
    let req = match api::stored_token() {
        Some(tok) => req.header("Authorization", &format!("Bearer {tok}")),
        None => req,
    };
    let fut = req
        .body(body.to_string())
        .map_err(|e| e.to_string())?
        .send();
    match fut.await {
        Ok(resp) if resp.ok() => Ok(()),
        Ok(resp) => {
            let v: Value = resp.json().await.unwrap_or_default();
            Err(v["message"]
                .as_str()
                .or_else(|| v["error"].as_str())
                .unwrap_or("Update failed")
                .to_string())
        }
        Err(e) => Err(e.to_string()),
    }
}

async fn fetch_categories() -> Vec<Category> {
    match api::get::<Value>("/api/v1/categories").await {
        Ok(v) => v["categories"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|c| serde_json::from_value(c.clone()).ok())
                    .collect()
            })
            .unwrap_or_default(),
        Err(_) => vec![],
    }
}

#[component]
pub fn RoomCreatePage() -> impl IntoView {
    crate::i18n::set_title_key("Create Room");
    crate::auth::require_registered(crate::auth::use_auth());
    let navigate = StoredValue::new(use_navigate());
    let name = RwSignal::new(String::new());
    let categories = RwSignal::new(Vec::<Category>::new());
    let category_name = RwSignal::new(String::new());
    let busy = RwSignal::new(false);
    let error = RwSignal::new(Option::<String>::None);
    let billing = RwSignal::new(Value::Null);

    leptos::task::spawn_local(async move {
        if let Ok(v) = api::get::<Value>("/api/v1/billing/status").await {
            billing.set(v);
        }
    });

    let at_limit = move || {
        billing.get()["limits"]["rooms_max"]
            .as_i64()
            .map(|max| billing.get()["limits"]["rooms_used"].as_i64().unwrap_or(0) >= max)
            .unwrap_or(false)
    };
    let usage_label = move || {
        let l = billing.get()["limits"].clone();
        match (l["rooms_used"].as_i64(), l["rooms_max"].as_i64()) {
            (Some(u), Some(m)) => format!("{} / {}", u, m),
            _ => String::new(),
        }
    };

    leptos::task::spawn_local(async move {
        categories.set(fetch_categories().await);
    });

    // ---- wizard step 2: playlist choice ------------------------------------
    // The room is only playable once a playlist is attached. The old flow
    // dropped the user on the full edit form, most never found the attach
    // dropdown. Now they pick the music here and land in a ready room.
    let step = RwSignal::new(1u8);
    let playlists = RwSignal::new(Vec::<Value>::new());
    let selected_playlist = RwSignal::new(0i64);
    leptos::task::spawn_local(async move {
        if let Ok(v) = api::get::<Value>("/api/v1/playlists?scope=public").await {
            let list = v["playlists"].as_array().cloned().unwrap_or_default();
            if let Some(first) = list.first().and_then(|p| p["id"].as_i64()) {
                selected_playlist.set(first);
            }
            playlists.set(list);
        }
    });

    let submit = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        if step.get_untracked() == 1 {
            step.set(2);
            return;
        }
        busy.set(true);
        error.set(None);
        let navigate = navigate.with_value(|n| n.clone());
        let pid = selected_playlist.get_untracked();
        leptos::task::spawn_local(async move {
            let body = json!({
                "name": name.get_untracked(),
                "category_name": category_name.get_untracked(),
            });
            match api::post::<Value, _>("/api/v1/rooms", &body).await {
                Ok(v) => {
                    let slug = v["room"]["slug"].as_str().unwrap_or_default().to_string();
                    let room_id = v["room"]["id"].as_i64().unwrap_or(0);
                    // A failed attach is not fatal: the room exists and the
                    // user can attach from the edit page.
                    if room_id > 0 && pid > 0 {
                        let _ = api::post::<Value, _>(
                            &format!("/api/v1/rooms/{room_id}/playlists/attach"),
                            &json!({"playlist_id": pid}),
                        )
                        .await;
                    }
                    crate::track::track_simple("room_created");
                    crate::track::flush();
                    navigate(&format!("/rooms/{slug}"), Default::default());
                }
                Err(e) => {
                    error.set(Some(e.message));
                    busy.set(false);
                }
            }
        });
    };

    view! {
        <div class="mx-auto max-w-md px-4 py-12">
            <h1 class="retro-title retro-title--white mb-2 text-2xl">{t("Create a room")}</h1>
            {move || {
                let u = usage_label();
                (!u.is_empty()).then(|| view! {
                    <p class="mb-6 text-sm text-white/50">
                        {t("Your rooms")}": "<span class="font-medium text-white/80">{u}</span>
                    </p>
                })
            }}
            {move || at_limit().then(|| view! {
                <div class="rounded-xl border border-amber-400/30 bg-amber-500/10 p-6 text-center">
                    <p class="text-sm text-amber-200">
                        {t("Free plan allows 2 rooms.")}
                    </p>
                    <A href="/premium" attr:class="btn-primary mt-4 inline-block">{t("Upgrade to Plus")}</A>
                </div>
            })}
            <Show when=move || !at_limit()>
            <form on:submit=submit class="mt-6 space-y-5 rounded-xl border border-white/10 bg-surface-raised/60 p-6">
                <div class="flex items-center gap-2 text-xs font-semibold uppercase tracking-wider text-white/40">
                    <span class=move || if step.get() == 1 { "text-brand-accent" } else { "" }>{t("Name")}</span>
                    <span aria-hidden="true">"→"</span>
                    <span class=move || if step.get() == 2 { "text-brand-accent" } else { "" }>{t("Playlist")}</span>
                </div>
                {move || error.get().map(|e| view! {
                    <div class="rounded-lg border border-red-500/30 bg-red-500/10 px-4 py-3 text-sm text-red-300">{e}</div>
                })}
                <Show when=move || step.get() == 1 fallback=move || view! {
                    <div class="space-y-4">
                        <div>
                            <p class="text-sm font-medium text-white">{t("Choose a playlist")}</p>
                            <p class="mt-1 text-xs text-white/50">
                                {t("Pick the music your room will play. You can change everything later.")}
                            </p>
                        </div>
                        <Show when=move || playlists.get().is_empty() fallback=move || view! {
                            <div class="max-h-64 space-y-2 overflow-y-auto">
                                <For each=move || playlists.get() key=|p| p["id"].as_i64().unwrap_or(0) children=move |p: Value| {
                                    let pid = p["id"].as_i64().unwrap_or(0);
                                    let pname = p["name"].as_str().unwrap_or_default().to_string();
                                    let tracks = p["total_tracks"].as_i64()
                                        .or_else(|| p["tracks_count"].as_i64())
                                        .unwrap_or(0);
                                    view! {
                                        <button type="button"
                                            class=move || format!(
                                                "flex w-full items-center justify-between rounded-lg border px-3 py-2.5 text-left transition {}",
                                                if selected_playlist.get() == pid {
                                                    "border-brand-accent/60 bg-brand-accent/15 text-white"
                                                } else {
                                                    "border-white/10 bg-surface-base text-white/70 hover:border-white/25"
                                                }
                                            )
                                            on:click=move |_| selected_playlist.set(pid)>
                                            <span class="min-w-0 truncate text-sm font-medium">{pname}</span>
                                            <span class="ml-2 shrink-0 text-xs text-white/40">{tracks}" "{t("tracks")}</span>
                                        </button>
                                    }
                                }/>
                            </div>
                        }>
                            <div class="rounded-lg border border-white/10 bg-white/5 px-4 py-4 text-center">
                                <p class="text-sm text-white/60">{t("No playlists available yet")}</p>
                                <A href="/playlists/create" attr:class="mt-2 inline-block text-sm text-brand-accent hover:underline">
                                    {t("Create a playlist")}
                                </A>
                            </div>
                        </Show>
                        <div class="flex gap-2">
                            <button type="button" class="btn-secondary flex-1" on:click=move |_| step.set(1)>
                                {t("Back")}
                            </button>
                            <button type="submit" class="btn-primary flex-1"
                                disabled=move || busy.get() || (!playlists.get().is_empty() && selected_playlist.get() == 0)>
                                {move || if busy.get() { t("Setting up your room") } else { t("Create my room") }}
                            </button>
                        </div>
                    </div>
                }>
                    <div class="space-y-5">
                        <div>
                            <label class="mb-1.5 block text-sm text-white/70" for="room-create-name">{t("Name")}</label>
                            <input id="room-create-name" type="text" maxlength="25" required
                                class="w-full rounded-lg border border-white/10 bg-surface-base px-3 py-2 text-white outline-none focus:border-brand-accent/50"
                                prop:value=name on:input=move |ev| name.set(event_target_value(&ev))/>
                        </div>
                        <div>
                            <label class="mb-1.5 block text-sm text-white/70" for="room-create-category">
                                {t("Category")}{" "}<span class="text-white/40">{format!("({})", t("optional"))}</span>
                            </label>
                            <input id="room-create-category" type="text" maxlength="50" list="room-category-options-create"
                                class="w-full rounded-lg border border-white/10 bg-surface-base px-3 py-2 text-white outline-none focus:border-brand-accent/50"
                                placeholder={t("e.g. Quiz night, Karaoke...")}
                                prop:value=category_name on:input=move |ev| category_name.set(event_target_value(&ev))/>
                            <datalist id="room-category-options-create">
                                <For each=move || categories.get() key=|c| c.id children=|c: Category| {
                                    view! { <option value=c.name.clone()/> }
                                }/>
                            </datalist>
                        </div>
                        <button type="submit" class="btn-primary w-full"
                            disabled=move || name.get().trim().is_empty()>
                            {t("Continue")}
                        </button>
                    </div>
                </Show>
            </form>
            </Show>
        </div>
    }
}

#[component]
pub fn RoomEditPage() -> impl IntoView {
    crate::i18n::set_title_key("Edit Room");
    crate::auth::require_registered(crate::auth::use_auth());
    let params = use_params_map();
    let key = move || params.get().get("id").unwrap_or_default();
    let navigate = StoredValue::new(use_navigate());

    let room = RwSignal::new(Option::<Value>::None);
    let owned = RwSignal::new(false);
    let categories = RwSignal::new(Vec::<Category>::new());
    let available = RwSignal::new(Vec::<Value>::new());
    let loading = RwSignal::new(true);
    let flash = RwSignal::new(Option::<String>::None);
    let err = RwSignal::new(Option::<String>::None);

    let room_id = RwSignal::new(0i64);
    let name = RwSignal::new(String::new());
    let description = RwSignal::new(String::new());
    let category_name = RwSignal::new(String::new());
    let playlists = RwSignal::new(Vec::<IdName>::new());
    let mods = RwSignal::new(Vec::<IdName>::new());
    let tracks_by_round = RwSignal::new(10i64);
    let track_duration = RwSignal::new(30i64);
    let pause_tracks = RwSignal::new(5i64);
    let pause_rounds = RwSignal::new(30i64);
    let chat_active = RwSignal::new(true);
    let autostart = RwSignal::new(true);
    let random = RwSignal::new(false);
    let active = RwSignal::new(true);
    let color = RwSignal::new(String::new());
    let venue_name = RwSignal::new(String::new());
    let buzzer = RwSignal::new(false);
    let special = RwSignal::new(false);
    let difficulty = RwSignal::new(String::new());
    let variant_group = RwSignal::new(String::new());
    let has_password = RwSignal::new(false);
    let password = RwSignal::new(String::new());
    let attach_id = RwSignal::new(0i64);
    let photo_path = RwSignal::new(Option::<String>::None);

    let flash_for = move |msg: &'static str| {
        flash.set(Some(msg.to_string()));
        leptos::task::spawn_local(async move {
            gloo_timers::future::TimeoutFuture::new(2500).await;
            flash.set(None);
        });
    };

    leptos::task::spawn_local(async move {
        categories.set(fetch_categories().await);
        let k = key();
        match api::get::<Value>(&format!("/api/v1/rooms/{k}/edit")).await {
            Ok(v) => {
                owned.set(v["owned"].as_bool().unwrap_or(false));
                let r = &v["room"];
                room_id.set(r["id"].as_i64().unwrap_or(0));
                name.set(r["name"].as_str().unwrap_or_default().to_string());
                description.set(r["description"].as_str().unwrap_or_default().to_string());
                let cid = r["category_id"].as_i64();
                category_name.set(
                    cid.and_then(|id| {
                        categories
                            .get_untracked()
                            .iter()
                            .find(|c| c.id == id)
                            .map(|c| c.name.clone())
                    })
                    .unwrap_or_default(),
                );
                tracks_by_round.set(r["tracks_by_round"].as_i64().unwrap_or(10));
                track_duration.set(r["track_duration"].as_i64().unwrap_or(30));
                pause_tracks.set(r["pause_between_tracks"].as_i64().unwrap_or(5));
                pause_rounds.set(r["pause_between_rounds"].as_i64().unwrap_or(30));
                chat_active.set(r["is_chat_active"].as_bool().unwrap_or(true));
                autostart.set(r["is_autostart"].as_bool().unwrap_or(true));
                random.set(r["is_random"].as_bool().unwrap_or(false));
                active.set(r["is_active"].as_bool().unwrap_or(true));
                color.set(r["color"].as_str().unwrap_or_default().to_string());
                venue_name.set(r["venue_name"].as_str().unwrap_or_default().to_string());
                buzzer.set(r["buzzer_mode"].as_bool().unwrap_or(false));
                special.set(r["special_rounds"].as_bool().unwrap_or(false));
                difficulty.set(r["difficulty"].as_str().unwrap_or_default().to_string());
                variant_group.set(r["variant_group"].as_str().unwrap_or_default().to_string());
                has_password.set(r["has_password"].as_bool().unwrap_or(false));
                photo_path.set(r["photo_path"].as_str().map(str::to_string));
                mods.set(
                    r["moderators"]
                        .as_array()
                        .map(|a| {
                            a.iter()
                                .filter_map(|m| serde_json::from_value::<IdName>(m.clone()).ok())
                                .collect()
                        })
                        .unwrap_or_default(),
                );
                playlists.set(
                    r["playlists"]
                        .as_array()
                        .map(|a| {
                            a.iter()
                                .filter_map(|p| serde_json::from_value::<IdName>(p.clone()).ok())
                                .collect()
                        })
                        .unwrap_or_default(),
                );
                room.set(Some(r.clone()));
            }
            Err(e) => err.set(Some(match e.status {
                403 => "403 : This action is unauthorized.".into(),
                404 => "404 : Page not found".into(),
                _ => e.message,
            })),
        }
        if let Ok(v) = api::get::<Value>("/api/v1/playlists?scope=public").await {
            available.set(v["playlists"].as_array().cloned().unwrap_or_default());
        }
        loading.set(false);
    });

    let save_main = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let id = room_id.get();
        leptos::task::spawn_local(async move {
            match put(
                &format!("/api/v1/rooms/{id}"),
                json!({
                    "name": name.get_untracked(),
                    "description": description.get_untracked(),
                    "category_name": category_name.get_untracked(),
                }),
            )
            .await
            {
                Ok(()) => flash_for("Room updated"),
                Err(e) => err.set(Some(e)),
            }
        });
    };

    let save_options = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let id = room_id.get();
        leptos::task::spawn_local(async move {
            match put(
                &format!("/api/v1/rooms/{id}/options"),
                json!({
                    "password": password.get_untracked(),
                    "has_password": has_password.get_untracked(),
                    "tracks_by_round": tracks_by_round.get_untracked(),
                    "track_duration": track_duration.get_untracked(),
                    "pause_between_tracks": pause_tracks.get_untracked(),
                    "pause_between_rounds": pause_rounds.get_untracked(),
                    "is_chat_active": chat_active.get_untracked(),
                    "is_autostart": autostart.get_untracked(),
                    "is_random": random.get_untracked(),
                    "is_active": active.get_untracked(),
                    "color": color.get_untracked(),
                    "venue_name": venue_name.get_untracked(),
                    "buzzer_mode": buzzer.get_untracked(),
                    "special_rounds": special.get_untracked(),
                    "difficulty": difficulty.get_untracked(),
                    "variant_group": variant_group.get_untracked(),
                }),
            )
            .await
            {
                Ok(()) => flash_for("Options updated"),
                Err(e) => err.set(Some(e)),
            }
        });
    };

    let attach = move |_| {
        let id = room_id.get();
        let pid = attach_id.get();
        if pid == 0 {
            return;
        }
        leptos::task::spawn_local(async move {
            match api::post::<Value, _>(
                &format!("/api/v1/rooms/{id}/playlists/attach"),
                &json!({"playlist_id": pid}),
            )
            .await
            {
                Ok(_) => {
                    if let Some(p) = available
                        .get()
                        .iter()
                        .find(|p| p["id"].as_i64() == Some(pid))
                    {
                        playlists.update(|l| {
                            if !l.iter().any(|x| x.id == pid) {
                                l.push(IdName {
                                    id: pid,
                                    name: p["name"].as_str().unwrap_or_default().to_string(),
                                });
                            }
                        });
                    }
                    flash_for("Playlist attached");
                }
                Err(e) => err.set(Some(e.message)),
            }
        });
    };

    let detach = move |pid: i64| {
        let id = room_id.get();
        leptos::task::spawn_local(async move {
            let req =
                gloo_net::http::Request::delete(&format!("/api/v1/rooms/{id}/playlists/detach"))
                    .header("Content-Type", "application/json");
            let req = match api::stored_token() {
                Some(tok) => req.header("Authorization", &format!("Bearer {tok}")),
                None => req,
            };
            let ok = req
                .body(json!({"playlist_id": pid}).to_string())
                .map(|r| r.send());
            if let Ok(f) = ok {
                match f.await {
                    Ok(resp) if resp.ok() => {
                        playlists.update(|l| l.retain(|x| x.id != pid));
                        flash_for("Playlist detached");
                    }
                    _ => err.set(Some("Detach failed".into())),
                }
            }
        });
    };

    let delete_room = move |_| {
        if !web_sys::window()
            .and_then(|w| {
                w.confirm_with_message("Supprimer définitivement ce salon ?")
                    .ok()
            })
            .unwrap_or(false)
        {
            return;
        }
        let id = room_id.get();
        leptos::task::spawn_local(async move {
            match api::delete::<Value>(&format!("/api/v1/rooms/{id}")).await {
                Ok(_) => navigate.get_value()("/", Default::default()),
                Err(e) => err.set(Some(e.message)),
            }
        });
    };

    view! {
        <div class="mx-auto max-w-4xl px-4 py-8">
            <Show when=move || !loading.get() fallback=move || view! { <div class="text-white/60">{t("Loading")}"…"</div> }>
                <Show when=move || room.get().is_some() fallback=move || view! {
                    <div class="rounded-lg border border-red-500/30 bg-red-500/10 px-4 py-3 text-red-300">
                        {move || err.get().unwrap_or_else(|| "Room not found".into())}
                    </div>
                }>
                    <h1 class="retro-title retro-title--white mb-6 text-2xl">
                        {move || room.get().map(|r| r["name"].as_str().unwrap_or_default().to_string()).unwrap_or_default()}
                    </h1>

                    {move || flash.get().map(|m| view! {
                        <div class="mb-4 rounded-lg border border-green-500/30 bg-green-500/10 px-4 py-2 text-sm text-green-300">{m}</div>
                    })}
                    {move || err.get().map(|e| view! {
                        <div class="mb-4 rounded-lg border border-red-500/30 bg-red-500/10 px-4 py-2 text-sm text-red-300">{e}</div>
                    })}

                    <form on:submit=save_main class="mb-6 space-y-4 rounded-xl border border-white/10 bg-surface-raised/60 p-5">
                        <div class="grid gap-4 sm:grid-cols-2">
                            <div>
                                <label class="mb-1 block text-sm text-white/70">{t("Name")}</label>
                                <input type="text" maxlength="25" required
                                    class="w-full rounded-lg border border-white/10 bg-surface-base px-3 py-2 text-white outline-none focus:border-brand-accent/50"
                                    prop:value=name on:input=move |ev| name.set(event_target_value(&ev))/>
                            </div>
                            <div>
                                <label class="mb-1 block text-sm text-white/70">
                                    {t("Category")}{" "}<span class="text-white/40">{format!("({})", t("optional"))}</span>
                                </label>
                                <input type="text" maxlength="50" list="room-category-options-edit"
                                    class="w-full rounded-lg border border-white/10 bg-surface-base px-3 py-2 text-white outline-none focus:border-brand-accent/50"
                                    placeholder={t("e.g. Quiz night, Karaoke...")}
                                    prop:value=category_name on:input=move |ev| category_name.set(event_target_value(&ev))/>
                                <datalist id="room-category-options-edit">
                                    <For each=move || categories.get() key=|c| c.id children=|c: Category| {
                                        view! { <option value=c.name.clone()/> }
                                    }/>
                                </datalist>
                            </div>
                        </div>
                        <div>
                            <label class="mb-1 block text-sm text-white/70">{t("Description")}</label>
                            <textarea rows="2"
                                class="w-full rounded-lg border border-white/10 bg-surface-base px-3 py-2 text-white outline-none focus:border-brand-accent/50"
                                prop:value=description on:input=move |ev| description.set(event_target_value(&ev))></textarea>
                        </div>
                        <div class="flex justify-end">
                            <button type="submit" class="btn-primary !px-4 !py-2">{t("Save")}</button>
                        </div>
                    </form>

                    <div class="mb-6 rounded-xl border border-white/10 bg-surface-raised/60 p-5">
                        <h2 class="mb-3 font-semibold text-white">{t("Photo")}</h2>
                        <div class="flex items-center gap-4">
                            {move || match photo_path.get() {
                                Some(p) => view! {
                                    <img src=format!("/storage/{p}") class="h-16 w-16 rounded-lg object-cover" alt=""/>
                                }.into_any(),
                                None => view! {
                                    <div class="flex h-16 w-16 items-center justify-center rounded-lg border border-white/10 bg-surface-base text-white/30">"?"</div>
                                }.into_any(),
                            }}
                            <label class="btn-secondary cursor-pointer !px-4 !py-2 text-sm">
                                {t("Upload")}
                                <input type="file" accept="image/jpeg,image/png,image/webp" class="hidden"
                                    on:change=move |ev| {
                                        let id = room_id.get();
                                        let file = event_target::<web_sys::HtmlInputElement>(&ev)
                                            .files().and_then(|f| f.get(0));
                                        let Some(file) = file else { return };
                                        leptos::task::spawn_local(async move {
                                            let form = web_sys::FormData::new().unwrap();
                                            let _ = form.append_with_blob("photo", &file);
                                            let req = gloo_net::http::Request::post(
                                                &format!("/api/v1/rooms/{id}/photo"));
                                            let req = match api::stored_token() {
                                                Some(tok) => req.header("Authorization", &format!("Bearer {tok}")),
                                                None => req,
                                            };
                                            if let Ok(req) = req.body(form) {
                                                match api::finish(req.send().await).await {
                                                    Ok(resp) => {
                                                        if let Ok(v) = resp.json::<Value>().await {
                                                            photo_path.set(v["photo_path"].as_str().map(str::to_string));
                                                        }
                                                        flash_for("Photo updated");
                                                    }
                                                    Err(e) => err.set(Some(e.first("photo").unwrap_or(e.message))),
                                                }
                                            }
                                        });
                                    }/>
                            </label>
                            <Show when=move || photo_path.get().is_some()>
                                <button type="button" class="text-xs text-red-400 hover:underline"
                                    on:click=move |_| {
                                        let id = room_id.get();
                                        leptos::task::spawn_local(async move {
                                            match api::delete::<Value>(&format!("/api/v1/rooms/{id}/picture")).await {
                                                Ok(_) => { photo_path.set(None); flash_for("Photo deleted"); }
                                                Err(e) => err.set(Some(e.message)),
                                            }
                                        });
                                    }>
                                    {t("Delete")}
                                </button>
                            </Show>
                        </div>
                    </div>

                    <form on:submit=save_options class="mb-6 space-y-4 rounded-xl border border-white/10 bg-surface-raised/60 p-5">
                        <h2 class="font-semibold text-white">{t("Options")}</h2>
                        <div class="grid grid-cols-2 gap-4 sm:grid-cols-4">
                            <div>
                                <label class="mb-1 block text-xs text-white/60">{t("Tracks by round")}</label>
                                <input type="number" min="1" max="50" class="w-full rounded-lg border border-white/10 bg-surface-base px-3 py-2 text-white"
                                    prop:value=tracks_by_round on:input=move |ev| tracks_by_round.set(event_target_value(&ev).parse().unwrap_or(10))/>
                            </div>
                            <div>
                                <label class="mb-1 block text-xs text-white/60">{t("Track duration")}</label>
                                <input type="number" min="5" max="30" class="w-full rounded-lg border border-white/10 bg-surface-base px-3 py-2 text-white"
                                    prop:value=track_duration on:input=move |ev| track_duration.set(event_target_value(&ev).parse().unwrap_or(30))/>
                            </div>
                            <div>
                                <label class="mb-1 block text-xs text-white/60">{t("Pause tracks")}</label>
                                <input type="number" min="0" max="60" class="w-full rounded-lg border border-white/10 bg-surface-base px-3 py-2 text-white"
                                    prop:value=pause_tracks on:input=move |ev| pause_tracks.set(event_target_value(&ev).parse().unwrap_or(5))/>
                            </div>
                            <div>
                                <label class="mb-1 block text-xs text-white/60">{t("Pause rounds")}</label>
                                <input type="number" min="0" max="60" class="w-full rounded-lg border border-white/10 bg-surface-base px-3 py-2 text-white"
                                    prop:value=pause_rounds on:input=move |ev| pause_rounds.set(event_target_value(&ev).parse().unwrap_or(30))/>
                            </div>
                        </div>
                        <div>
                            <label class="mb-1 block text-xs text-white/60">
                                {t("Venue name (shown on the TV screen)")}
                            </label>
                            {move || {
                                let pro = crate::auth::use_auth().user.get().map(|u| {
                                    u.plan.as_deref() == Some("pro") || u.is_administrator
                                }).unwrap_or(false);
                                if pro {
                                    view! {
                                        <input type="text" maxlength="80" placeholder=t("e.g. Le Comptoir, jeudi soir") class="w-full max-w-md rounded-lg border border-white/10 bg-surface-base px-3 py-2 text-white"
                                            prop:value=venue_name on:input=move |ev| venue_name.set(event_target_value(&ev))/>
                                    }.into_any()
                                } else {
                                    view! {
                                        <div class="max-w-md rounded-lg border border-purple-500/25 bg-purple-500/5 px-3 py-2 text-sm text-white/50">
                                            "🏢 " {t("Venue branding is a Pro feature, for bars & events.")}
                                            " "
                                            <A href="/premium" attr:class="text-purple-300 underline underline-offset-2">{"Pro"}</A>
                                        </div>
                                    }.into_any()
                                }
                            }}
                        </div>
                        <div class="rounded-lg border border-white/10 bg-surface-base/40 p-4">
                            <p class="mb-1 text-xs font-bold uppercase tracking-widest text-white/50">{t("Difficulty level")}</p>
                            <p class="mb-3 text-xs text-white/40">{t("Easy only plays well-known hits, Expert leaves out the songs everyone knows.")}</p>
                            <div class="flex flex-wrap gap-2">
                                {[("easy", "Easy"), ("normal", "Normal"), ("hard", "Expert")].map(|(value, label)| {
                                    view! {
                                        <button type="button"
                                            class=move || {
                                                let active = {
                                                    let d = difficulty.get();
                                                    if d.is_empty() { value == "normal" } else { d == value }
                                                };
                                                if active {
                                                    "rounded-full border border-brand-accent/60 bg-brand-accent/20 px-4 py-1.5 text-sm font-semibold text-white"
                                                } else {
                                                    "rounded-full border border-white/10 bg-surface-base px-4 py-1.5 text-sm text-white/60 hover:border-white/25"
                                                }
                                            }
                                            on:click=move |_| difficulty.set(value.to_string())>
                                            {t(label)}
                                        </button>
                                    }
                                }).collect_view()}
                            </div>
                        </div>
                        {move || {
                            let admin = crate::auth::use_auth().user.get().map(|u| u.is_administrator).unwrap_or(false);
                            if admin {
                                view! {
                                    <div class="rounded-lg border border-white/10 bg-surface-base/40 p-4">
                                        <p class="mb-1 text-xs font-bold uppercase tracking-widest text-white/50">{t("Variant group")}</p>
                                        <p class="mb-3 text-xs text-white/40">{t("Rooms sharing the same group appear as one card with a difficulty picker on the home page. Admin only.")}</p>
                                        <input type="text" maxlength="80" placeholder="ex: hits-80s"
                                            class="w-full max-w-xs rounded border border-white/10 bg-surface-base px-3 py-2 text-sm text-white"
                                            prop:value=variant_group
                                            on:input=move |ev| variant_group.set(event_target_value(&ev))/>
                                    </div>
                                }.into_any()
                            } else {
                                ().into_any()
                            }
                        }}
                        <div class="rounded-lg border border-white/10 bg-surface-base/40 p-4">
                            <p class="mb-1 text-xs font-bold uppercase tracking-widest text-white/50">{t("Hosted quiz night")}</p>
                            <p class="mb-3 text-xs text-white/40">{t("For bar & event nights animated on a TV screen.")}</p>
                            {move || {
                                let pro = crate::auth::use_auth().user.get().map(|u| {
                                    u.plan.as_deref() == Some("pro") || u.is_administrator
                                }).unwrap_or(false);
                                if pro {
                                    view! {
                                        <div class="flex flex-wrap gap-5 text-sm text-white/70">
                                            <label class="flex items-center gap-2" title=t("Players buzz instead of typing, you validate the oral answer")>
                                                <input type="checkbox" prop:checked=buzzer on:change=move |ev| buzzer.set(event_target_checked(&ev))/>
                                                "🚨 " {t("Buzzer mode")}
                                            </label>
                                            <label class="flex items-center gap-2" title=t("~1 round in 4: double points, lightning intro or sprint, announced on the TV")>
                                                <input type="checkbox" prop:checked=special on:change=move |ev| special.set(event_target_checked(&ev))/>
                                                "🎲 " {t("Special rounds")}
                                            </label>
                                        </div>
                                    }.into_any()
                                } else {
                                    view! {
                                        <div class="rounded-lg border border-purple-500/25 bg-purple-500/5 px-3 py-2 text-sm text-white/50">
                                            "🚨🎲 " {t("Buzzer mode and special rounds are Pro features, for bars & events.")}
                                            " "
                                            <A href="/premium" attr:class="text-purple-300 underline underline-offset-2">{"Pro"}</A>
                                        </div>
                                    }.into_any()
                                }
                            }}
                        </div>
                        <div class="flex flex-wrap gap-5 text-sm text-white/70">
                            <label class="flex items-center gap-2">
                                <input type="checkbox" prop:checked=chat_active on:change=move |ev| chat_active.set(event_target_checked(&ev))/>
                                {t("Chat")}
                            </label>
                            <label class="flex items-center gap-2">
                                <input type="checkbox" prop:checked=autostart on:change=move |ev| autostart.set(event_target_checked(&ev))/>
                                {t("Autostart")}
                            </label>
                            <label class="flex items-center gap-2">
                                <input type="checkbox" prop:checked=random on:change=move |ev| random.set(event_target_checked(&ev))/>
                                {t("Random tracks")}
                            </label>
                            <label class="flex items-center gap-2">
                                <input type="checkbox" prop:checked=has_password on:change=move |ev| has_password.set(event_target_checked(&ev))/>
                                {t("Password")}
                            </label>
                            <label class="flex items-center gap-2" title=t("Uncheck to hide this room from public lists (seasonal rooms)")>
                                <input type="checkbox" prop:checked=active on:change=move |ev| active.set(event_target_checked(&ev))/>
                                {t("Active")}
                            </label>
                            <Show when=move || has_password.get()>
                                <input type="text" placeholder="…" class="rounded-lg border border-white/10 bg-surface-base px-3 py-1.5 text-white"
                                    prop:value=password on:input=move |ev| password.set(event_target_value(&ev))/>
                            </Show>
                        </div>
                        <div class="flex justify-end">
                            <button type="submit" class="btn-primary !px-4 !py-2">{t("Save options")}</button>
                        </div>
                    </form>

                    <Show when=move || owned.get()>
                        <div class="mb-6 rounded-xl border border-white/10 bg-surface-raised/60 p-5">
                            <h2 class="mb-3 font-semibold text-white">{t("Playlists")}</h2>
                            <div class="mb-3 space-y-2">
                                <For each=move || playlists.get() key=|p| p.id children=move |p: IdName| {
                                    view! {
                                        <div class="flex items-center justify-between rounded-lg border border-white/5 bg-surface-base/50 px-4 py-2">
                                            <span class="text-sm text-white">{p.name.clone()}</span>
                                            <button type="button" class="text-xs text-red-400 hover:underline"
                                                on:click=move |_| detach(p.id)>
                                                {t("Detach")}
                                            </button>
                                        </div>
                                    }
                                }/>
                                <Show when=move || playlists.get().is_empty()>
                                    <div class="rounded-lg border border-yellow-500/30 bg-yellow-500/10 px-4 py-2 text-sm text-yellow-300">
                                        {t("No playlist : the room won't start")}
                                    </div>
                                </Show>
                            </div>
                            <div class="flex items-center gap-3">
                                <select class="min-w-0 flex-1 rounded-lg border border-white/10 bg-surface-base px-3 py-2 text-white"
                                    on:change=move |ev| attach_id.set(event_target_value(&ev).parse().unwrap_or(0))>
                                    <option value="0">{t("Choose a playlist…")}</option>
                                    <For each=move || available.get() key=|p| p["id"].as_i64().unwrap_or(0) children=|p: Value| {
                                        view! {
                                            <option value=p["id"].as_i64().unwrap_or(0)>
                                                {format!("{} ({} tracks)", p["name"].as_str().unwrap_or_default(), p["tracks_count"].as_i64().unwrap_or(0))}
                                            </option>
                                        }
                                    }/>
                                </select>
                                <button type="button" class="btn-primary !px-4 !py-2" on:click=move |ev| attach(ev)>{t("Attach")}</button>
                            </div>
                        </div>

                        <crate::components::moderators::ModeratorsSection
                            moderators=mods.get()
                            attach_url=format!("/api/v1/rooms/{}/moderators/attach", room_id.get())
                            detach_url=format!("/api/v1/rooms/{}/moderators/detach", room_id.get())
                            can_manage=true
                            on_changed=move |_| {
                                let id = room_id.get_untracked();
                                leptos::task::spawn_local(async move {
                                    if let Ok(v) = api::get::<Value>(&format!("/api/v1/rooms/{id}/edit")).await {
                                        mods.set(
                                            v["room"]["moderators"]
                                                .as_array()
                                                .map(|a| a.iter().filter_map(|m| serde_json::from_value::<IdName>(m.clone()).ok()).collect())
                                                .unwrap_or_default(),
                                        );
                                    }
                                });
                            }
                            on_err=move |m| err.set(Some(m))/>
                    </Show>

                    <div class="flex justify-end">
                        <button type="button" class="rounded-lg border border-red-500/30 px-4 py-2 text-sm text-red-400 hover:bg-red-500/10"
                            on:click=move |ev| delete_room(ev)>
                            {t("Delete room")}
                        </button>
                    </div>
                </Show>
            </Show>
        </div>
    }
}
