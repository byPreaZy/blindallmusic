use crate::auth::OptionalUser;
use crate::state::AppState;
use axum::Json;
use axum::extract::{Query, State};
use axum::http::StatusCode;
use blindall_db::CatalogRoom;
use serde::Deserialize;
use serde_json::{Value, json};

const PER_PAGE: usize = 16;

#[derive(Deserialize)]
pub struct HomeQuery {
    tab: Option<String>,
    search: Option<String>,
    #[serde(default, deserialize_with = "de_cat_ids")]
    category_ids: Vec<i64>,
    category_id: Option<i64>,
    page: Option<usize>,
}

fn de_cat_ids<'de, D>(d: D) -> Result<Vec<i64>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum OneOrMany {
        One(i64),
        Many(Vec<i64>),
        Str(String),
    }
    Ok(match Option::<OneOrMany>::deserialize(d)? {
        Some(OneOrMany::One(v)) => vec![v],
        Some(OneOrMany::Many(v)) => v,
        Some(OneOrMany::Str(s)) => s
            .split(',')
            .filter_map(|x| x.trim().parse::<i64>().ok())
            .collect(),
        None => vec![],
    })
}

fn room_json(r: &CatalogRoom, storage: &std::sync::Arc<dyn crate::storage::Storage>) -> Value {
    let photo = r.photo_path.as_ref().map(|p| {
        if p.starts_with("http") {
            p.clone()
        } else {
            storage.url(p)
        }
    });
    json!({
        "id": r.id,
        "name": r.name,
        "slug": r.slug,
        "description": r.description,
        "photo": photo,
        "photo_path": r.photo_path,
        "color": r.color,
        "is_public": r.is_public,
        "is_autostart": r.is_autostart,
        "is_playing": r.is_playing,
        "is_password_protected": r.has_password,
        "tracks_by_round": r.tracks_by_round,
        "current_track_index": r.current_track_index,
        "subscriptions": r.subscriptions,
        "user_count": r.subscriptions,
        "rounds_count": r.rounds_count,
        "tracks_count": r.tracks_count,
        "difficulty": r.difficulty,
        "category": r.category_id.map(|id| json!({
            "id": id,
            "name": r.category_name,
        })),
        "owner": r.owner_name.as_ref().map(|n| json!({
            "id": r.user_id,
            "name": n,
            "photo": r.owner_photo_path.as_ref().map(|p| storage.url(p)),
        })),
    })
}

fn popularity_key(r: &CatalogRoom) -> (i64, i64, i64, i64) {
    (r.subscriptions, r.is_playing as i64, r.rounds_count, r.id)
}

pub async fn index(
    State(state): State<AppState>,
    headers: axum::http::HeaderMap,
    axum::extract::ConnectInfo(addr): axum::extract::ConnectInfo<std::net::SocketAddr>,
    Query(q): Query<HomeQuery>,
    user: OptionalUser,
) -> Result<Json<Value>, StatusCode> {
    let ip = crate::auth_session::client_ip(&headers, &addr.ip().to_string());
    if state.auth.is_ip_banned(&ip).await {
        return Err(StatusCode::FORBIDDEN);
    }
    if let Some(u) = &user.0 {
        if state.moderation.is_banned(u.id).await.unwrap_or(false) {
            return Err(StatusCode::FORBIDDEN);
        }
    }
    let tab = q.tab.as_deref().unwrap_or("official");
    let logged_in = user.0.as_ref().is_some_and(|u| !u.is_guest);
    let tab = match tab {
        "community" | "official" | "minigames" => tab,
        "mine" | "favorites" if logged_in => tab,
        _ => "official",
    };

    let category_ids: Vec<i64> = if !q.category_ids.is_empty() {
        q.category_ids.clone()
    } else {
        q.category_id.into_iter().collect()
    };

    let storage = state.storage.clone();
    let now = chrono::Utc::now().timestamp();

    if let Some(search) = q.search.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        let mut rooms = state.home.search_rooms(search).await.unwrap_or_default();
        let ids: Vec<i64> = rooms.iter().map(|r| r.id).collect();
        if let Ok(counts) = state.presence.member_counts(&ids, now).await {
            let counts: std::collections::HashMap<i64, i64> = counts.into_iter().collect();
            for r in &mut rooms {
                r.subscriptions = counts.get(&r.id).copied().unwrap_or(0);
            }
        }
        if let Ok(idx) = state.home.live_track_indices(&ids).await {
            for r in &mut rooms {
                r.current_track_index = idx.get(&r.id).copied().unwrap_or(0);
            }
        }
        let data: Vec<Value> = rooms.iter().map(|r| room_json(r, &storage)).collect();
        return Ok(Json(json!({
            "filters": { "search": search },
            "search_result": data,
        })));
    }

    // --- catalog rows ---------------------------------------------------
    let mut rooms: Vec<CatalogRoom> = match tab {
        "community" => state.home.catalog_rooms(false).await.unwrap_or_default(),
        "favorites" => state
            .home
            .bookmarked_rooms(user.0.as_ref().map(|u| u.id).unwrap_or(0))
            .await
            .unwrap_or_default(),
        "mine" => state
            .home
            .moderated_private_rooms(user.0.as_ref().map(|u| u.id).unwrap_or(0))
            .await
            .unwrap_or_default(),
        _ => state.home.catalog_rooms(true).await.unwrap_or_default(),
    };

    let ids: Vec<i64> = rooms.iter().map(|r| r.id).collect();
    if let Ok(counts) = state.presence.member_counts(&ids, now).await {
        let counts: std::collections::HashMap<i64, i64> = counts.into_iter().collect();
        for r in &mut rooms {
            r.subscriptions = counts.get(&r.id).copied().unwrap_or(0);
        }
    }
    if let Ok(idx) = state.home.live_track_indices(&ids).await {
        for r in &mut rooms {
            r.current_track_index = idx.get(&r.id).copied().unwrap_or(0);
        }
    }
    if matches!(tab, "community" | "mine") {
        if let Ok(tc) = state.home.tracks_counts(&ids).await {
            for r in &mut rooms {
                r.tracks_count = tc.get(&r.id).copied();
            }
        }
    }

    rooms.sort_by(|a, b| popularity_key(b).cmp(&popularity_key(a)));

    if !category_ids.is_empty() {
        rooms.retain(|r| r.category_id.is_some_and(|c| category_ids.contains(&c)));
    } else if tab == "official" {
        rooms.retain(|r| {
            !r.category_id
                .is_some_and(|c| state.hidden_category_ids.contains(&c))
        });
    }

    // Rooms sharing a variant_group are difficulty variants of the same
    // theme: collapse them into one card before pagination so counts stay
    // honest. The representative is the most active room of the group
    // (sort above), the others ride along as variants for the picker modal.
    let mut groups: Vec<(CatalogRoom, Vec<CatalogRoom>)> = Vec::new();
    let mut seen_groups: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    for r in rooms.into_iter() {
        if let Some(g) = r.variant_group.clone().filter(|g| !g.is_empty()) {
            if let Some(&idx) = seen_groups.get(&g) {
                groups[idx].1.push(r);
                continue;
            }
            seen_groups.insert(g, groups.len());
            groups.push((r, vec![]));
        } else {
            groups.push((r, vec![]));
        }
    }
    // --- pagination ------------------------------------------------------
    let total = groups.len();
    let page = q.page.unwrap_or(1).max(1);
    let last_page = total.div_ceil(PER_PAGE).max(1);
    let data: Vec<Value> = groups
        .into_iter()
        .skip((page - 1) * PER_PAGE)
        .take(PER_PAGE)
        .map(|(r, variants)| {
            // The card shows the whole group's live audience, each variant
            // row in the modal keeps its own count.
            let group_total: i64 = r.subscriptions
                + variants.iter().map(|v| v.subscriptions).sum::<i64>();
            let mut j = room_json(&r, &storage);
            if !variants.is_empty() {
                // Canonical order for the picker: easy, normal, hard, with
                // the representative inserted at its own difficulty slot.
                let rank = |d: Option<&str>| match d {
                    Some("easy") => 0,
                    Some("hard") => 2,
                    _ => 1,
                };
                let mut all: Vec<&CatalogRoom> = vec![&r];
                all.extend(variants.iter());
                all.sort_by_key(|v| rank(v.difficulty.as_deref()));
                j["variants"] = json!(all
                    .iter()
                    .map(|v| json!({
                        "id": v.id,
                        "slug": v.slug,
                        "difficulty": v.difficulty,
                        "subscriptions": v.subscriptions,
                        "is_playing": v.is_playing,
                    }))
                    .collect::<Vec<_>>());
                j["subscriptions"] = json!(group_total);
                j["user_count"] = json!(group_total);
            }
            j
        })
        .collect();

    // --- sidebar props ----------------------------------------------------
    let (public_categories, community_categories, weekly_top_users, featured) = tokio::join!(
        state.home.categories_with_room_counts(true),
        state.home.categories_with_room_counts(false),
        state.home.weekly_top_users(),
        state.home.featured_rooms(),
    );

    let featured_rooms: Vec<Value> = match featured {
        Ok(mut fr) => {
            let ids: Vec<i64> = fr.iter().map(|r| r.id).collect();
            if let Ok(counts) = state.presence.member_counts(&ids, now).await {
                let counts: std::collections::HashMap<i64, i64> = counts.into_iter().collect();
                for r in &mut fr {
                    r.subscriptions = counts.get(&r.id).copied().unwrap_or(0);
                }
            }
            fr.iter().map(|r| room_json(r, &storage)).collect()
        }
        Err(_) => vec![],
    };

    let mut counts = json!({"official": 0, "community": 0});
    for (key, is_public) in [("official", true), ("community", false)] {
        if let Ok(all) = state.home.catalog_rooms(is_public).await {
            let ids: Vec<i64> = all.iter().map(|r| r.id).collect();
            if let Ok(per_room) = state.presence.member_counts(&ids, now).await {
                counts[key] = json!(per_room.iter().map(|(_, n)| *n).sum::<i64>());
            }
        }
    }

    let mut minigame_items: Vec<Value> = vec![];
    if tab == "minigames" {
        minigame_items = crate::minigames::games_list(&state, user.0.as_ref().map(|u| u.id)).await;
    }
    let catalog_items = if tab == "minigames" {
        let posters = state.minigames.random_artworks(18).await;
        json!({"data": minigame_items, "posters": posters, "total": minigame_items.len(), "current_page": 1, "last_page": 1})
    } else {
        json!({
            "data": data,
            "total": total,
            "current_page": page,
            "last_page": last_page,
            "per_page": PER_PAGE,
        })
    };

    Ok(Json(json!({
        "catalog": tab,
        "catalog_category_ids": category_ids,
        "catalog_items": catalog_items,
        "public_categories": public_categories.unwrap_or_default(),
        "community_categories": community_categories.unwrap_or_default(),
        "catalog_tab_player_counts": counts,
        "weekly_top_users": weekly_top_users.unwrap_or_default(),
        "featured_rooms": featured_rooms,
    })))
}
