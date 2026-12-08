//! One-shot batch: fills tracks.popularity (normalized 0-100) for the
//! existing catalog by asking each provider for its raw popularity.
//! Deezer exposes a public per-track endpoint; spotify requires OAuth
//! so its tracks are skipped here (fresh imports already store it).
//!
//! Usage: cargo run -p blindall-server --bin backfill_popularity
//! Resumable: rows already filled are skipped, safe to re-run.

use blindall_db::playlists::normalize_popularity;
use blindall_providers::deezer::DeezerClient;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()),
        )
        .init();

    let database_url = std::env::var("DATABASE_URL")
        .unwrap_or_else(|_| "postgres://postgres:postgres@127.0.0.1:5432/postgres".into());
    let pool = blindall_db::connect(&database_url).await?;

    let deezer = DeezerClient::new();
    let mut updated = 0u64;
    let mut missing = 0u64;

    loop {
        // Re-select each round so re-runs resume where they stopped.
        let rows: Vec<(i64, String)> = sqlx::query_as(
            "SELECT id, provider_id FROM tracks \
             WHERE provider = 'deezer' AND popularity = 0 \
             ORDER BY id LIMIT 50",
        )
        .fetch_all(&pool)
        .await?;
        if rows.is_empty() {
            break;
        }
        for (track_id, provider_id) in rows {
            match deezer.track_rank(&provider_id).await {
                Ok(Some(rank)) => {
                    let norm = normalize_popularity("deezer", rank);
                    sqlx::query("UPDATE tracks SET popularity = $1 WHERE id = $2")
                        .bind(norm.max(1)) // filled-but-zero would loop forever
                        .bind(track_id)
                        .execute(&pool)
                        .await?;
                    updated += 1;
                }
                Ok(None) => {
                    // Track deleted or unreadable upstream: mark with 1 so
                    // re-runs don't hammer a dead id forever, it stays
                    // bottom-weighted either way.
                    sqlx::query("UPDATE tracks SET popularity = 1 WHERE id = $1")
                        .bind(track_id)
                        .execute(&pool)
                        .await?;
                    missing += 1;
                }
                Err(e) => {
                    tracing::warn!(track_id, error = %e.message, "deezer lookup failed, stopping batch");
                    break;
                }
            }
            // Deezer rate limit is opaque but tight: stay well under it.
            tokio::time::sleep(std::time::Duration::from_millis(120)).await;
        }
    }

    tracing::info!(updated, missing, "popularity backfill done");
    println!("done: {updated} updated, {missing} missing upstream");
    Ok(())
}
