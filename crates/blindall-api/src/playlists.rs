use crate::auth::CurrentUser;
use crate::state::AppState;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Json};
use blindall_db::PlaylistRow;
use blindall_db::playlists::{PlaylistRepo, TrackFilters};
use blindall_game::store::GameStore;
use serde::Deserialize;
use serde_json::{Value, json};

fn err(status: StatusCode, msg: &str) -> axum::response::Response {
    (status, Json(json!({ "error": msg }))).into_response()
}

async fn editable(
    repo: &PlaylistRepo,
    id: i64,
    user: &CurrentUser,
) -> Result<PlaylistRow, axum::response::Response> {
    let p = repo
        .find(id)
        .await
        .map_err(|_| err(StatusCode::INTERNAL_SERVER_ERROR, "db_error"))?
        .ok_or_else(|| err(StatusCode::NOT_FOUND, "playlist_not_found"))?;
    if !repo.can_edit(&p, user.id(), user.0.is_administrator).await {
        return Err(err(StatusCode::FORBIDDEN, "unauthorized"));
    }
    Ok(p)
}

async fn owned(
    repo: &PlaylistRepo,
    id: i64,
    user: &CurrentUser,
) -> Result<PlaylistRow, axum::response::Response> {
    let p = repo
        .find(id)
        .await
        .map_err(|_| err(StatusCode::INTERNAL_SERVER_ERROR, "db_error"))?
        .ok_or_else(|| err(StatusCode::NOT_FOUND, "playlist_not_found"))?;
    if p.user_id != user.id() && !user.0.is_administrator {
        return Err(err(StatusCode::FORBIDDEN, "unauthorized"));
    }
    Ok(p)
}

#[derive(Deserialize)]
pub struct IndexParams {
    scope: Option<String>,
}

pub async fn index(
    State(state): State<AppState>,
    user: CurrentUser,
    Query(q): Query<IndexParams>,
) -> impl IntoResponse {
    if let Some(r) = crate::rooms::require_not_guest(&user.0) {
        return r;
    }
    if q.scope.as_deref() == Some("public") {
        return match state.playlists.list_public().await {
            Ok(rows) => Json(json!({
                "playlists": rows.iter().map(|(id, name, tracks_count)| json!({
                    "id": id, "name": name, "tracks_count": tracks_count,
                })).collect::<Vec<_>>()
            }))
            .into_response(),
            Err(e) => {
                tracing::error!(error = %e, "playlists.index(public) failed");
                err(StatusCode::INTERNAL_SERVER_ERROR, "db_error")
            }
        };
    }
    match state
        .playlists
        .list_for_user(user.id(), user.0.is_administrator)
        .await
    {
        Ok(playlists) => Json(json!({ "playlists": playlists })).into_response(),
        Err(e) => {
            tracing::error!(error = %e, "playlists.index failed");
            err(StatusCode::INTERNAL_SERVER_ERROR, "db_error")
        }
    }
}

pub async fn show(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(id): Path<i64>,
) -> impl IntoResponse {
    if let Some(r) = crate::rooms::require_not_guest(&user.0) {
        return r;
    }
    let p = match state
        .playlists
        .find(id)
        .await
        .map_err(|_| err(StatusCode::INTERNAL_SERVER_ERROR, "db_error"))
    {
        Ok(Some(p)) => p,
        Ok(None) => return err(StatusCode::NOT_FOUND, "playlist_not_found"),
        Err(r) => return r,
    };
    let can_edit = state
        .playlists
        .can_edit(&p, user.id(), user.0.is_administrator)
        .await;
    // PHP `edit()` aborts 403, this JSON feeds the edit page only, so a
    // non-editor must not read private playlist metadata (room slugs…).
    if !can_edit {
        return err(StatusCode::FORBIDDEN, "unauthorized");
    }
    let owned = p.user_id == user.id() || user.0.is_administrator;
    let moderators = state.playlists.moderators(id).await.unwrap_or_default();
    let rooms = state
        .playlists
        .rooms_for_playlist(id)
        .await
        .unwrap_or_default();
    let difficulties = state
        .playlists
        .difficulty_counts(id)
        .await
        .unwrap_or_default();
    let total_tracks = state.playlists.track_count(id).await.unwrap_or(0);
    Json(json!({
        "playlist": {
            "id": p.id,
            "name": p.name,
            "description": p.description,
            "user_id": p.user_id,
            "is_public": p.is_public,
            "moderators": moderators.iter().map(|m| json!({
                "id": m.id, "name": m.name,
            })).collect::<Vec<_>>(),
            "rooms": rooms.iter().map(|(rid, slug, name)| json!({
                "id": rid, "slug": slug, "name": name,
            })).collect::<Vec<_>>(),
            "difficulties": difficulties.iter().map(|(d, c)| json!({
                "dificulty": d, "count": c,
            })).collect::<Vec<_>>(),
            "total_tracks": total_tracks,
        },
        "can_edit": can_edit,
        "owned": owned,
    }))
    .into_response()
}

#[derive(Deserialize)]
pub struct CreateBody {
    name: String,
}

pub async fn store(
    State(state): State<AppState>,
    user: CurrentUser,
    Json(body): Json<CreateBody>,
) -> impl IntoResponse {
    if let Some(r) = crate::rooms::require_not_guest(&user.0) {
        return r;
    }
    let name = body.name.trim();
    if name.is_empty() || name.chars().count() > 50 {
        return err(StatusCode::UNPROCESSABLE_ENTITY, "invalid_name");
    }
    // PHP: 'name' => required|max:50|unique:playlists + Reserved rule.
    if crate::auth_session::validate_name(name, &[]).is_err() {
        return err(StatusCode::UNPROCESSABLE_ENTITY, "validation.reserved");
    }
    if state
        .playlists
        .name_taken(name, None)
        .await
        .unwrap_or(false)
    {
        return err(
            StatusCode::UNPROCESSABLE_ENTITY,
            "The name has already been taken.",
        );
    }
    if crate::limits::plan_is_free(&state, user.id(), user.0.is_administrator).await {
        let used = state
            .playlists
            .count_owned_by(user.id())
            .await
            .unwrap_or(0);
        if used >= crate::limits::FREE_MAX_PLAYLISTS {
            return (
                StatusCode::UNPROCESSABLE_ENTITY,
                Json(json!({
                    "error": "playlist_limit",
                    "message": "Free plan allows 3 playlists. Upgrade to Plus for unlimited playlists.",
                })),
            )
                .into_response();
        }
    }
    match state.playlists.create(user.id(), name).await {
        Ok(id) => {
            state
                .levels
                .dispatch(user.id(), blindall_db::LevelTrigger::PlaylistsCount);
            (StatusCode::CREATED, Json(json!({ "id": id }))).into_response()
        }
        Err(e) => {
            tracing::error!(error = %e, "playlists.store failed");
            err(StatusCode::INTERNAL_SERVER_ERROR, "db_error")
        }
    }
}

#[derive(Deserialize)]
pub struct UpdateBody {
    name: String,
    description: Option<String>,
    user_id: i64,
}

pub async fn update(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(id): Path<i64>,
    Json(body): Json<UpdateBody>,
) -> impl IntoResponse {
    if let Some(r) = crate::rooms::require_not_guest(&user.0) {
        return r;
    }
    let p = match owned(&state.playlists, id, &user).await {
        Ok(p) => p,
        Err(r) => return r,
    };
    if body.name.trim().is_empty() || body.name.chars().count() > 50 {
        return err(StatusCode::UNPROCESSABLE_ENTITY, "invalid_name");
    }
    if crate::auth_session::validate_name(body.name.trim(), &[]).is_err() {
        return err(StatusCode::UNPROCESSABLE_ENTITY, "validation.reserved");
    }
    if state
        .playlists
        .name_taken(body.name.trim(), Some(p.id))
        .await
        .unwrap_or(false)
    {
        return err(
            StatusCode::UNPROCESSABLE_ENTITY,
            "The name has already been taken.",
        );
    }
    if !state.rooms.user_exists(body.user_id).await.unwrap_or(false) {
        return err(
            StatusCode::UNPROCESSABLE_ENTITY,
            "The selected user id is invalid.",
        );
    }
    match state
        .playlists
        .update(
            p.id,
            body.name.trim(),
            body.description.as_deref(),
            body.user_id,
        )
        .await
    {
        Ok(()) => Json(json!({ "ok": true })).into_response(),
        Err(e) => {
            tracing::error!(error = %e, "playlists.update failed");
            err(StatusCode::INTERNAL_SERVER_ERROR, "db_error")
        }
    }
}

pub async fn destroy(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(id): Path<i64>,
) -> impl IntoResponse {
    if let Some(r) = crate::rooms::require_not_guest(&user.0) {
        return r;
    }
    let p = match owned(&state.playlists, id, &user).await {
        Ok(p) => p,
        Err(r) => return r,
    };
    if p.is_public && state.playlists.has_rooms(p.id).await {
        return err(
            StatusCode::CONFLICT,
            "Impossible to delete a playlist that is public and associated to a room",
        );
    }
    match state.playlists.delete(p.id).await {
        Ok(()) => Json(json!({ "ok": true })).into_response(),
        Err(e) => {
            tracing::error!(error = %e, "playlists.destroy failed");
            err(StatusCode::INTERNAL_SERVER_ERROR, "db_error")
        }
    }
}

/// Tracks-manager query params, Laravel `PlaylistController::edit`
/// (`Track::scopeFilter`). PHP reads `sortable[field]`/`sortable[direction]`
/// as a nested array; the bracketed names are matched literally here.
/// Value params stay strings so a junk value degrades to "no filter"
/// instead of a 400, PHP coerces rather than rejects too.
#[derive(Deserialize)]
pub struct TracksParams {
    page: Option<i64>,
    per_page: Option<i64>,
    /// Laravel name for the page size (`Request::get('paginate') ?? 10`);
    /// `per_page` is kept for existing clients.
    paginate: Option<i64>,
    search: Option<String>,
    difficulty: Option<String>,
    provider: Option<String>,
    #[serde(rename = "minUpvotes")]
    min_upvotes: Option<String>,
    #[serde(rename = "minDownvotes")]
    min_downvotes: Option<String>,
    #[serde(rename = "downvoteReason")]
    downvote_reason: Option<String>,
    #[serde(rename = "sortable[field]")]
    sortable_field: Option<String>,
    #[serde(rename = "sortable[direction]")]
    sortable_direction: Option<String>,
}

pub async fn tracks(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(id): Path<i64>,
    Query(q): Query<TracksParams>,
) -> impl IntoResponse {
    if let Some(r) = crate::rooms::require_not_guest(&user.0) {
        return r;
    }
    if let Err(r) = editable(&state.playlists, id, &user).await {
        return r;
    }
    let page = q.page.unwrap_or(1).max(1);
    let per = q.paginate.or(q.per_page).unwrap_or(10).clamp(1, 100);
    // PHP `when()` skips empty strings, treat blank params as absent.
    let text = |v: Option<String>| v.map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    let num = |v: Option<String>| text(v).and_then(|s| s.parse::<i64>().ok());
    let filters = TrackFilters {
        search: text(q.search),
        difficulty: num(q.difficulty),
        provider: text(q.provider),
        min_upvotes: num(q.min_upvotes),
        min_downvotes: num(q.min_downvotes),
        downvote_reason: text(q.downvote_reason),
        sort_field: text(q.sortable_field),
        sort_direction: text(q.sortable_direction),
    };
    match state.playlists.tracks_page(id, page, per, &filters).await {
        Ok((tracks, total)) => Json(json!({
            "data": tracks,
            "total": total,
            "page": page,
            "per_page": per,
        }))
        .into_response(),
        Err(e) => {
            tracing::error!(error = %e, "playlists.tracks failed");
            err(StatusCode::INTERNAL_SERVER_ERROR, "db_error")
        }
    }
}

/// Remote URLs stored on tracks are probed server-side (`probe_audio`) and
/// broadcast to every player, restrict to http(s) and refuse literal
/// private/loopback IPs.
fn valid_remote_url(u: &str) -> bool {
    let Ok(url) = url::Url::parse(u) else {
        return false;
    };
    if !matches!(url.scheme(), "http" | "https") {
        return false;
    }
    match url.host() {
        Some(url::Host::Ipv4(ip)) => {
            !(ip.is_private() || ip.is_loopback() || ip.is_link_local() || ip.is_unspecified())
        }
        Some(url::Host::Ipv6(ip)) => !(ip.is_loopback() || ip.is_unspecified()),
        Some(url::Host::Domain(_)) => true,
        None => false,
    }
}

#[derive(Deserialize)]
pub struct StoreTrackBody {
    provider: String,
    provider_id: String,
    provider_url: String,
    artist_name: String,
    track_name: String,
    preview_url: String,
    artwork_url: String,
    #[serde(default)]
    provider_popularity: i64,
}

pub async fn store_track(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(id): Path<i64>,
    Json(b): Json<StoreTrackBody>,
) -> impl IntoResponse {
    if let Some(r) = crate::rooms::require_not_guest(&user.0) {
        return r;
    }
    let p = match editable(&state.playlists, id, &user).await {
        Ok(p) => p,
        Err(r) => return r,
    };
    let ok = !b.provider.is_empty()
        && b.provider.len() <= 50
        && !b.provider_id.is_empty()
        && b.provider_id.len() <= 255
        && !b.provider_url.is_empty()
        && b.provider_url.len() <= 255
        && !b.artist_name.is_empty()
        && b.artist_name.len() <= 255
        && !b.track_name.is_empty()
        && b.track_name.len() <= 255
        && !b.preview_url.is_empty()
        && b.preview_url.len() <= 2048
        && !b.artwork_url.is_empty()
        && b.artwork_url.len() <= 2048
        && valid_remote_url(&b.provider_url)
        && valid_remote_url(&b.preview_url)
        && valid_remote_url(&b.artwork_url);
    if !ok {
        return err(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    }
    let max_tracks = crate::limits::owner_is_limited(&state, p.user_id)
        .await
        .then_some(crate::limits::FREE_MAX_TRACKS_PER_PLAYLIST);
    match state
        .playlists
        .upsert_track(
            id,
            user.id(),
            &b.provider,
            &b.provider_id,
            &b.provider_url,
            &b.preview_url,
            &b.artwork_url,
            &b.artist_name,
            &b.track_name,
            max_tracks,
            b.provider_popularity,
        )
        .await
    {
        Ok(track_id) => {
            let message = format!(
                "Le titre {} de {} a été ajouté par {}.",
                b.track_name, b.artist_name, user.0.name
            );
            state
                .store
                .post_discord_to_rooms(id, &message, 3066993)
                .await;
            (StatusCode::CREATED, Json(json!({ "id": track_id }))).into_response()
        }
        Err(blindall_db::playlists::TrackUpsertError::Limit) => (
            StatusCode::UNPROCESSABLE_ENTITY,
            Json(json!({
                "error": "track_limit",
                "message": "Free plan allows 50 tracks per playlist. Upgrade to Plus for unlimited tracks.",
            })),
        )
            .into_response(),
        Err(e) => {
            tracing::error!(error = %e, "playlists.store_track failed");
            err(StatusCode::INTERNAL_SERVER_ERROR, "db_error")
        }
    }
}

#[derive(Deserialize)]
pub struct UpdateTrackBody {
    dificulty: Option<i64>,
    hint: Option<String>,
}

pub async fn update_track(
    State(state): State<AppState>,
    user: CurrentUser,
    Path((id, track_id)): Path<(i64, i64)>,
    Json(b): Json<UpdateTrackBody>,
) -> impl IntoResponse {
    if let Some(r) = crate::rooms::require_not_guest(&user.0) {
        return r;
    }
    if let Err(r) = editable(&state.playlists, id, &user).await {
        return r;
    }
    if !state.playlists.track_belongs_to(id, track_id).await {
        return err(StatusCode::NOT_FOUND, "track_not_found");
    }
    if let Some(d) = b.dificulty {
        if !(0..=5).contains(&d) {
            return err(StatusCode::UNPROCESSABLE_ENTITY, "invalid_dificulty");
        }
    }
    if b.hint.as_ref().map(|h| h.len() > 255).unwrap_or(false) {
        return err(StatusCode::UNPROCESSABLE_ENTITY, "invalid_hint");
    }
    match state
        .playlists
        .update_track_meta(track_id, b.dificulty, b.hint.as_deref())
        .await
    {
        Ok(()) => Json(json!({ "ok": true })).into_response(),
        Err(e) => {
            tracing::error!(error = %e, "playlists.update_track failed");
            err(StatusCode::INTERNAL_SERVER_ERROR, "db_error")
        }
    }
}

pub async fn delete_track(
    State(state): State<AppState>,
    user: CurrentUser,
    Path((id, track_id)): Path<(i64, i64)>,
) -> impl IntoResponse {
    if let Some(r) = crate::rooms::require_not_guest(&user.0) {
        return r;
    }
    if let Err(r) = editable(&state.playlists, id, &user).await {
        return r;
    }
    if !state.playlists.track_belongs_to(id, track_id).await {
        return err(StatusCode::NOT_FOUND, "track_not_found");
    }
    match state
        .store
        .delete_track(track_id, Some(user.0.name.clone()))
        .await
    {
        Ok(notified) => {
            for n in notified {
                crate::users::push_notification(
                    &state,
                    n.user_id,
                    "App\\Notifications\\TrackDeleted",
                    &n.notification_id,
                    n.data,
                )
                .await;
            }
            Json(json!({ "ok": true })).into_response()
        }
        Err(e) => {
            tracing::error!(error = %e, "playlists.delete_track failed");
            err(StatusCode::INTERNAL_SERVER_ERROR, "db_error")
        }
    }
}

pub async fn clear_tracks(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(id): Path<i64>,
) -> impl IntoResponse {
    if let Some(r) = crate::rooms::require_not_guest(&user.0) {
        return r;
    }
    if let Err(r) = editable(&state.playlists, id, &user).await {
        return r;
    }
    let ids = match state.playlists.track_ids(id).await {
        Ok(ids) => ids,
        Err(e) => {
            tracing::error!(error = %e, "playlists.track_ids failed");
            return err(StatusCode::INTERNAL_SERVER_ERROR, "db_error");
        }
    };
    for track_id in ids {
        match state
            .store
            .delete_track(track_id, Some(user.0.name.clone()))
            .await
        {
            Ok(notified) => {
                for n in notified {
                    crate::users::push_notification(
                        &state,
                        n.user_id,
                        "App\\Notifications\\TrackDeleted",
                        &n.notification_id,
                        n.data,
                    )
                    .await;
                }
            }
            Err(e) => {
                tracing::error!(error = %e, track_id, "playlists.clear_tracks failed");
            }
        }
    }
    Json(json!({ "ok": true })).into_response()
}

#[derive(Deserialize)]
pub struct SearchParams {
    term: Option<String>,
    providers: Option<String>,
}

pub async fn search_tracks(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(id): Path<i64>,
    Query(q): Query<SearchParams>,
) -> impl IntoResponse {
    if let Some(r) = crate::rooms::require_not_guest(&user.0) {
        return r;
    }
    if let Err(r) = editable(&state.playlists, id, &user).await {
        return r;
    }
    let term = q.term.unwrap_or_default();
    let providers: Vec<&str> = q
        .providers
        .as_deref()
        .unwrap_or_default()
        .split(',')
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .collect();
    if term.trim().is_empty() || providers.is_empty() {
        return Json(json!({ "tracks": [], "errors": [] })).into_response();
    }

    let is_mod = state.auth.is_public_moderator(user.id()).await;
    let remote: Vec<&str> = providers
        .iter()
        .copied()
        .filter(|p| *p != "local")
        .collect();
    let (mut results, errors) = state.providers.search(&term, &remote, is_mod).await;
    if providers.contains(&"local") {
        // Uploaded Blinest tracks, same ProviderTrack shape so the UI
        // treats them like any provider result.
        if let Ok(rows) = state.local_tracks.search(&term).await {
            let app_url = state.app_url.trim_end_matches('/');
            results.extend(rows.iter().map(|(lid, artist, track, artwork)| {
                let url = format!("{app_url}/api/v1/local-tracks/{lid}/audio");
                blindall_providers::ProviderTrack {
                    provider: "local".to_string(),
                    provider_id: lid.to_string(),
                    provider_url: Some(url.clone()),
                    provider_popularity: 0,
                    artist_name: Some(artist.clone()),
                    track_name: track.clone(),
                    album_name: None,
                    preview_url: Some(url),
                    release_date: None,
                    artwork_url: Some(state.storage.url(artwork)),
                }
            }));
        }
    }

    let mut tracks = Vec::with_capacity(results.len());
    for t in &results {
        let added = state
            .playlists
            .provider_track_id(id, &t.provider, &t.provider_id)
            .await
            .ok()
            .flatten();
        let mut v = serde_json::to_value(t).unwrap_or_default();
        v["added"] = added.map(Value::from).unwrap_or(Value::Null);
        tracks.push(v);
    }
    Json(json!({ "tracks": tracks, "errors": errors })).into_response()
}

pub async fn answer_types(State(state): State<AppState>) -> impl IntoResponse {
    match state.playlists.answer_types().await {
        Ok(types) => Json(json!({
            "answer_types": types.iter().map(|(id, name)| json!({"id": id, "name": name}))
                .collect::<Vec<_>>()
        }))
        .into_response(),
        Err(e) => {
            tracing::error!(error = %e, "answer_types failed");
            err(StatusCode::INTERNAL_SERVER_ERROR, "db_error")
        }
    }
}

async fn editable_track(
    state: &AppState,
    track_id: i64,
    user: &CurrentUser,
) -> Result<i64, axum::response::Response> {
    let playlist_id = state
        .playlists
        .track_playlist_id(track_id)
        .await
        .map_err(|_| err(StatusCode::INTERNAL_SERVER_ERROR, "db_error"))?
        .ok_or_else(|| err(StatusCode::NOT_FOUND, "track_not_found"))?;
    editable(&state.playlists, playlist_id, user)
        .await
        .map(|_| playlist_id)
}

#[derive(Deserialize)]
pub struct AnswerBody {
    pub answer_type_id: i64,
    pub value: String,
    pub score: Option<f64>,
    pub aliases: Option<Vec<String>>,
}

pub(crate) fn validate_answer(
    b: &AnswerBody,
) -> Result<Option<Vec<String>>, axum::response::Response> {
    let value_len = b.value.trim().len();
    if value_len == 0 || value_len > 255 {
        return Err(err(StatusCode::UNPROCESSABLE_ENTITY, "invalid_value"));
    }
    let score = b.score.unwrap_or(0.5);
    if !(0.0..=99.0).contains(&score) {
        return Err(err(StatusCode::UNPROCESSABLE_ENTITY, "invalid_score"));
    }
    let mut seen = std::collections::HashSet::new();
    let aliases: Vec<String> = b
        .aliases
        .clone()
        .unwrap_or_default()
        .into_iter()
        .map(|a| a.trim().to_string())
        .filter(|a| !a.is_empty() && seen.insert(a.clone()))
        .take(20)
        .collect();
    Ok(if aliases.is_empty() {
        None
    } else {
        Some(aliases)
    })
}

pub async fn store_answer(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(track_id): Path<i64>,
    Json(b): Json<AnswerBody>,
) -> impl IntoResponse {
    if let Some(r) = crate::rooms::require_not_guest(&user.0) {
        return r;
    }
    if let Err(r) = editable_track(&state, track_id, &user).await {
        return r;
    }
    let known: Vec<i64> = state
        .playlists
        .answer_types()
        .await
        .unwrap_or_default()
        .into_iter()
        .map(|(id, _)| id)
        .collect();
    if !known.contains(&b.answer_type_id) {
        return err(StatusCode::UNPROCESSABLE_ENTITY, "invalid_answer_type");
    }
    let aliases = match validate_answer(&b) {
        Ok(a) => a,
        Err(r) => return r,
    };
    match state
        .playlists
        .create_answer(
            track_id,
            b.answer_type_id,
            b.value.trim(),
            b.score.unwrap_or(0.5),
            aliases,
        )
        .await
    {
        Ok(id) => (StatusCode::CREATED, Json(json!({ "id": id }))).into_response(),
        Err(e) => {
            tracing::error!(error = %e, "answers.store failed");
            err(StatusCode::INTERNAL_SERVER_ERROR, "db_error")
        }
    }
}

pub async fn update_answer(
    State(state): State<AppState>,
    user: CurrentUser,
    Path((track_id, answer_id)): Path<(i64, i64)>,
    Json(b): Json<AnswerBody>,
) -> impl IntoResponse {
    if let Some(r) = crate::rooms::require_not_guest(&user.0) {
        return r;
    }
    if let Err(r) = editable_track(&state, track_id, &user).await {
        return r;
    }
    if !state.playlists.answer_belongs_to(track_id, answer_id).await {
        return err(StatusCode::NOT_FOUND, "answer_not_found");
    }
    let known: Vec<i64> = state
        .playlists
        .answer_types()
        .await
        .unwrap_or_default()
        .into_iter()
        .map(|(id, _)| id)
        .collect();
    if !known.contains(&b.answer_type_id) {
        return err(StatusCode::UNPROCESSABLE_ENTITY, "invalid_answer_type");
    }
    let aliases = match validate_answer(&b) {
        Ok(a) => a,
        Err(r) => return r,
    };
    match state
        .playlists
        .update_answer(
            answer_id,
            b.answer_type_id,
            b.value.trim(),
            b.score.unwrap_or(0.5),
            aliases,
        )
        .await
    {
        Ok(()) => Json(json!({ "ok": true })).into_response(),
        Err(e) => {
            tracing::error!(error = %e, "answers.update failed");
            err(StatusCode::INTERNAL_SERVER_ERROR, "db_error")
        }
    }
}

pub async fn delete_answer(
    State(state): State<AppState>,
    user: CurrentUser,
    Path((track_id, answer_id)): Path<(i64, i64)>,
) -> impl IntoResponse {
    if let Some(r) = crate::rooms::require_not_guest(&user.0) {
        return r;
    }
    if let Err(r) = editable_track(&state, track_id, &user).await {
        return r;
    }
    if !state.playlists.answer_belongs_to(track_id, answer_id).await {
        return err(StatusCode::NOT_FOUND, "answer_not_found");
    }
    match state.playlists.delete_answer(answer_id).await {
        Ok(()) => Json(json!({ "ok": true })).into_response(),
        Err(e) => {
            tracing::error!(error = %e, "answers.destroy failed");
            err(StatusCode::INTERNAL_SERVER_ERROR, "db_error")
        }
    }
}

#[derive(Deserialize)]
pub struct ProviderPlaylistBody {
    provider: String,
    playlist_id: String,
}

pub async fn find_provider_playlist(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(id): Path<i64>,
    Json(b): Json<ProviderPlaylistBody>,
) -> impl IntoResponse {
    if let Some(r) = crate::rooms::require_not_guest(&user.0) {
        return r;
    }
    if let Err(r) = editable(&state.playlists, id, &user).await {
        return r;
    }
    if b.provider != "blindall"
        && (b.playlist_id.trim().is_empty()
            || !b
                .playlist_id
                .trim()
                .chars()
                .all(|c| c.is_ascii_alphanumeric()))
    {
        // PHP 'playlist_id' => alpha_num, keeps the id safe to interpolate
        // into provider API URLs.
        return err(StatusCode::UNPROCESSABLE_ENTITY, "invalid_playlist_id");
    }
    if b.provider == "blindall" {
        let count = state
            .playlists
            .upvoted_track_ids(user.id())
            .await
            .unwrap_or_default()
            .len();
        return Json(json!({
            "playlist": {
                "id": Value::Null,
                "name": format!("{} likes", user.0.name),
                "description": "Tous les titres que tu as liké sur Blind'All Music",
                "tracks_count": count,
                "image": user.0.photo_path,
            }
        }))
        .into_response();
    }
    match state
        .providers
        .find_playlist(&b.provider, &b.playlist_id)
        .await
    {
        Ok(playlist) => Json(json!({ "playlist": playlist })).into_response(),
        Err(e) => (
            StatusCode::from_u16(e.status_code).unwrap_or(StatusCode::BAD_GATEWAY),
            Json(json!({ "error": e.message })),
        )
            .into_response(),
    }
}

pub async fn import_provider_playlist(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(id): Path<i64>,
    Json(b): Json<ProviderPlaylistBody>,
) -> impl IntoResponse {
    if let Some(r) = crate::rooms::require_not_guest(&user.0) {
        return r;
    }
    let p = match editable(&state.playlists, id, &user).await {
        Ok(p) => p,
        Err(r) => return r,
    };
    if b.provider != "blindall"
        && (b.playlist_id.trim().is_empty()
            || !b
                .playlist_id
                .trim()
                .chars()
                .all(|c| c.is_ascii_alphanumeric()))
    {
        return err(StatusCode::UNPROCESSABLE_ENTITY, "invalid_playlist_id");
    }
    let max_tracks = crate::limits::owner_is_limited(&state, p.user_id)
        .await
        .then_some(crate::limits::FREE_MAX_TRACKS_PER_PLAYLIST);
    let mut imported = 0u64;
    if b.provider == "blindall" {
        let ids = state
            .playlists
            .upvoted_track_ids(user.id())
            .await
            .unwrap_or_default();
        let mut added = 0i64;
        let start_count = if max_tracks.is_some() {
            state.playlists.track_count(id).await.unwrap_or(0)
        } else {
            0
        };
        for tid in ids {
            if let Some(cap) = max_tracks {
                if start_count + added >= cap {
                    break;
                }
            }
            if let Ok(Some(_)) = state
                .playlists
                .duplicate_track(id, user.id(), tid, max_tracks)
                .await
            {
                added += 1;
                imported += 1;
            }
        }
    } else {
        let tracks = match state
            .providers
            .playlist_tracks(&b.provider, &b.playlist_id)
            .await
        {
            Ok(t) => t,
            Err(e) => {
                return (
                    StatusCode::from_u16(e.status_code).unwrap_or(StatusCode::BAD_GATEWAY),
                    Json(json!({ "error": e.message })),
                )
                    .into_response();
            }
        };
        for t in tracks {
            let (Some(preview), Some(artwork)) = (t.preview_url, t.artwork_url) else {
                continue;
            };
            let provider_url = t.provider_url.unwrap_or_default();
            let artist = t.artist_name.unwrap_or_default();
            if artist.is_empty() || t.track_name.is_empty() || provider_url.is_empty() {
                continue;
            }
            // PHP parity (ProcessImportTrack::doesntExist → skip): re-imports
            // never overwrite answers fixed by hand, new tracks only.
            if state
                .playlists
                .track_exists(id, &t.provider, &t.provider_id)
                .await
                .unwrap_or(false)
            {
                continue;
            }
            match state
                .playlists
                .upsert_track(
                    id,
                    user.id(),
                    &t.provider,
                    &t.provider_id,
                    &provider_url,
                    &preview,
                    &artwork,
                    &artist,
                    &t.track_name,
                    max_tracks,
                    t.provider_popularity,
                )
                .await
            {
                Ok(_) => imported += 1,
                Err(blindall_db::playlists::TrackUpsertError::Limit) => break,
                Err(blindall_db::playlists::TrackUpsertError::Db(_)) => {}
            }
        }
    }
    Json(json!({ "imported": imported })).into_response()
}

// ---- moderators (owner/admin only, `PlaylistModeratorController`) -----------

#[derive(Deserialize)]
pub struct ModeratorBody {
    user_id: i64,
}

async fn load_owned_playlist(
    state: &AppState,
    id: i64,
    user: &CurrentUser,
) -> Result<PlaylistRow, axum::response::Response> {
    let Some(p) = state.playlists.find(id).await.ok().flatten() else {
        return Err(err(StatusCode::NOT_FOUND, "not_found"));
    };
    if p.user_id != user.0.id && !user.0.is_administrator {
        return Err(err(StatusCode::FORBIDDEN, "unauthorized"));
    }
    Ok(p)
}

pub async fn attach_playlist_moderator(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    user: CurrentUser,
    Json(body): Json<ModeratorBody>,
) -> axum::response::Response {
    if let Some(r) = crate::rooms::require_not_guest(&user.0) {
        return r;
    }
    if let Err(e) = load_owned_playlist(&state, id, &user).await {
        return e;
    }
    if !state.rooms.user_exists(body.user_id).await.unwrap_or(false) {
        return err(
            StatusCode::UNPROCESSABLE_ENTITY,
            "The selected user id is invalid.",
        );
    }
    match state.playlists.attach_moderator(id, body.user_id).await {
        Ok(()) => Json(json!({"ok": true})).into_response(),
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

pub async fn detach_playlist_moderator(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    user: CurrentUser,
    Json(body): Json<ModeratorBody>,
) -> axum::response::Response {
    if let Some(r) = crate::rooms::require_not_guest(&user.0) {
        return r;
    }
    if let Err(e) = load_owned_playlist(&state, id, &user).await {
        return e;
    }
    match state.playlists.detach_moderator(id, body.user_id).await {
        Ok(()) => Json(json!({"ok": true})).into_response(),
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

// ---- CSV export (`PlaylistCsvExportService::download`) -------------------------

fn csv_escape(s: &str) -> String {
    if s.contains(';') || s.contains('"') || s.contains('\n') || s.contains('\r') {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

pub async fn export(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    user: CurrentUser,
) -> axum::response::Response {
    if let Some(r) = crate::rooms::require_not_guest(&user.0) {
        return r;
    }
    let Some(p) = state.playlists.find(id).await.ok().flatten() else {
        return err(StatusCode::NOT_FOUND, "not_found");
    };
    if !state
        .playlists
        .can_edit(&p, user.id(), user.0.is_administrator)
        .await
    {
        return err(StatusCode::FORBIDDEN, "unauthorized");
    }

    let types = state.playlists.answer_types().await.unwrap_or_default();
    let tracks = state.playlists.export_tracks(id).await.unwrap_or_default();

    let mut out = String::from("\u{feff}");
    let mut headings: Vec<String> = types.iter().map(|(_, n)| n.clone()).collect();
    headings.extend(
        [
            "Origine",
            "Lien",
            "Difficulté",
            "Vote +",
            "Vote -",
            "Ajouté le",
        ]
        .iter()
        .map(|s| s.to_string()),
    );
    out.push_str(
        &headings
            .iter()
            .map(|h| csv_escape(h))
            .collect::<Vec<_>>()
            .join(";"),
    );
    out.push('\n');

    for t in &tracks {
        let mut cols: Vec<String> = Vec::new();
        for (type_id, _) in &types {
            let vals: Vec<&str> = t
                .answers
                .iter()
                .filter(|a| a.answer_type_id == type_id.to_string())
                .map(|a| a.value.as_str())
                .collect();
            cols.push(csv_escape(&vals.join(", ")));
        }
        cols.push(csv_escape(&t.provider));
        cols.push(csv_escape(t.provider_url.as_deref().unwrap_or("")));
        cols.push(t.dificulty.map(|d| d.to_string()).unwrap_or_default());
        cols.push(t.up_votes.to_string());
        cols.push(t.down_votes.to_string());
        cols.push(
            t.created_at
                .map(|c| c.format("%d/%m/%y %H:%M").to_string())
                .unwrap_or_default(),
        );
        out.push_str(&cols.join(";"));
        out.push('\n');
    }

    let filename = format!("{}.csv", blindall_core::sanitize::str_slug(&p.name, '-'));
    (
        [
            (
                axum::http::header::CONTENT_TYPE,
                "text/csv; charset=utf-8".to_string(),
            ),
            (
                axum::http::header::CONTENT_DISPOSITION,
                format!("attachment; filename=\"{filename}\""),
            ),
        ],
        out,
    )
        .into_response()
}

#[cfg(test)]
mod tests {
    use super::TracksParams;
    use axum::extract::Query;

    /// Laravel sends `sortable[field]`/`sortable[direction]` (PHP nested
    /// array syntax); percent-decoded keys must hit the renamed fields.
    #[test]
    fn tracks_params_deserialize_laravel_names() {
        let uri: http::Uri = "http://x/?page=2&search=abc&difficulty=1&provider=deezer&minUpvotes=10&minDownvotes=5&downvoteReason=sound_quality&sortable%5Bfield%5D=votes&sortable%5Bdirection%5D=asc&paginate=25"
            .parse()
            .unwrap();
        let Query(q) = Query::<TracksParams>::try_from_uri(&uri).unwrap();
        assert_eq!(q.page, Some(2));
        assert_eq!(q.search.as_deref(), Some("abc"));
        assert_eq!(q.difficulty.as_deref(), Some("1"));
        assert_eq!(q.provider.as_deref(), Some("deezer"));
        assert_eq!(q.min_upvotes.as_deref(), Some("10"));
        assert_eq!(q.min_downvotes.as_deref(), Some("5"));
        assert_eq!(q.downvote_reason.as_deref(), Some("sound_quality"));
        assert_eq!(q.sortable_field.as_deref(), Some("votes"));
        assert_eq!(q.sortable_direction.as_deref(), Some("asc"));
        assert_eq!(q.paginate, Some(25));
    }
}
