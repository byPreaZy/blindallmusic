use blindall_api::levels::LevelDispatcher;
use blindall_game::GameManager;
use sqlx::PgPool;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

const SWEEP_INTERVAL: std::time::Duration = std::time::Duration::from_secs(3600);

pub fn spawn(
    pool: PgPool,
    manager: GameManager,
    storage_root: PathBuf,
    levels: Arc<LevelDispatcher>,
    notifications: blindall_db::NotificationRepo,
    push: Option<blindall_api::push::PushSender>,
) {
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(SWEEP_INTERVAL);
        loop {
            tick.tick().await;
            sweep_once(&pool, &manager, &storage_root, &levels, &notifications).await;
            if let Some(p) = &push {
                p.send_daily_reminders().await;
            }
        }
    });
}

async fn sweep_once(
    pool: &PgPool,
    manager: &GameManager,
    storage_root: &Path,
    levels: &LevelDispatcher,
    notifications: &blindall_db::NotificationRepo,
) {
    let live = manager.live_room_ids().await;
    match blindall_db::maintenance::reset_stuck_rounds(pool, &live).await {
        Ok(n) if n > 0 => tracing::info!(rooms = n, "sweeper: reset stuck rounds"),
        Err(e) => tracing::warn!(error = %e, "sweeper: reset_stuck_rounds failed"),
        _ => {}
    }
    match blindall_db::maintenance::purge_old_messages(pool).await {
        Ok(n) if n > 0 => tracing::info!(deleted = n, "sweeper: purged old messages"),
        Err(e) => tracing::warn!(error = %e, "sweeper: purge_old_messages failed"),
        _ => {}
    }
    match blindall_db::maintenance::delete_scoreless_rounds(pool).await {
        Ok(n) if n > 0 => tracing::info!(deleted = n, "sweeper: deleted scoreless rounds"),
        Err(e) => tracing::warn!(error = %e, "sweeper: delete_scoreless_rounds failed"),
        _ => {}
    }
    match blindall_db::maintenance::delete_empty_playlists(pool).await {
        Ok(n) if n > 0 => tracing::info!(deleted = n, "sweeper: deleted empty playlists"),
        Err(e) => tracing::warn!(error = %e, "sweeper: delete_empty_playlists failed"),
        _ => {}
    }
    match blindall_db::maintenance::dead_room_ids(pool).await {
        Ok(rooms) => {
            for (id, photo_path) in &rooms {
                if let Some(p) = photo_path {
                    delete_stored_file(storage_root, p).await;
                }
                if let Err(e) = blindall_db::maintenance::purge_dead_room(pool, *id).await {
                    tracing::warn!(error = %e, room = id, "sweeper: purge_dead_room failed");
                }
            }
            if !rooms.is_empty() {
                tracing::info!(deleted = rooms.len(), "sweeper: force-deleted rooms");
            }
        }
        Err(e) => tracing::warn!(error = %e, "sweeper: dead_room_ids failed"),
    }
    match blindall_db::maintenance::purge_old_funnel_events(pool).await {
        Ok(n) if n > 0 => tracing::info!(deleted = n, "sweeper: purged old funnel events"),
        Err(e) => tracing::warn!(error = %e, "sweeper: purge_old_funnel_events failed"),
        _ => {}
    }
    match blindall_db::maintenance::purge_expired_guests(pool).await {
        Ok(n) if n > 0 => tracing::info!(deleted = n, "sweeper: purged expired guests"),
        Err(e) => tracing::warn!(error = %e, "sweeper: purge_expired_guests failed"),
        _ => {}
    }
    match blindall_db::SeasonRepo::new(pool.clone())
        .ensure_current(notifications)
        .await
    {
        Ok((_, rewarded)) => {
            for uid in rewarded {
                levels.dispatch(uid, blindall_db::LevelTrigger::Score);
            }
        }
        Err(e) => tracing::warn!(error = %e, "sweeper: season ensure_current failed"),
    }
    let admin = blindall_db::AdminRepo::new(pool.clone());
    match admin.metrics().await {
        Ok(m) => {
            if let Err(e) = admin.record_snapshot(&m).await {
                tracing::warn!(error = %e, "sweeper: metric snapshot failed");
            }
        }
        Err(e) => tracing::warn!(error = %e, "sweeper: metrics failed"),
    }
}

async fn delete_stored_file(storage_root: &Path, path: &str) {
    let rel = Path::new(path);
    if rel.components().any(|c| {
        matches!(
            c,
            Component::ParentDir | Component::RootDir | Component::Prefix(_)
        )
    }) {
        return;
    }
    let _ = tokio::fs::remove_file(storage_root.join(rel)).await;
}
