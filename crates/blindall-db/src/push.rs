use sqlx::Row;
use sqlx::postgres::PgPool;

#[derive(Clone)]
pub struct PushRepo {
    pool: PgPool,
}

pub struct PushSubscriptionRow {
    pub id: i64,
    pub endpoint: String,
    pub p256dh: String,
    pub auth: String,
}

impl PushRepo {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// Subscribe (or refresh) a browser endpoint. The endpoint is the
    /// natural unique key: a resubscribe on the same browser simply updates
    /// the keys and re-links the row to the current user (a shared computer
    /// can hand an endpoint from one account to another).
    pub async fn upsert(
        &self,
        user_id: i64,
        endpoint: &str,
        p256dh: &str,
        auth: &str,
        user_agent: &str,
    ) -> Result<(), sqlx::Error> {
        sqlx::query(
            "INSERT INTO push_subscriptions (user_id, endpoint, p256dh, auth, user_agent) \
             VALUES ($1, $2, $3, $4, $5) \
             ON CONFLICT (endpoint) DO UPDATE SET user_id = EXCLUDED.user_id, \
               p256dh = EXCLUDED.p256dh, auth = EXCLUDED.auth, \
               user_agent = EXCLUDED.user_agent, updated_at = now()",
        )
        .bind(user_id)
        .bind(endpoint)
        .bind(p256dh)
        .bind(auth)
        .bind(user_agent)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// User-initiated unsubscribe, scoped so one user cannot delete the
    /// subscription of another by guessing an endpoint.
    pub async fn delete_for_user(&self, user_id: i64, endpoint: &str) -> Result<(), sqlx::Error> {
        sqlx::query("DELETE FROM push_subscriptions WHERE user_id = $1 AND endpoint = $2")
            .bind(user_id)
            .bind(endpoint)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    /// Dead-endpoint cleanup after the push service answers 404/410.
    pub async fn delete_endpoint(&self, endpoint: &str) -> Result<(), sqlx::Error> {
        sqlx::query("DELETE FROM push_subscriptions WHERE endpoint = $1")
            .bind(endpoint)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    /// Subscriptions eligible for today's reminder: not already notified
    /// today, and the user has not answered any daily question today (any
    /// game type, one answer is enough, same bar as the streak).
    pub async fn due_for_reminder(
        &self,
        today: chrono::NaiveDate,
    ) -> Result<Vec<PushSubscriptionRow>, sqlx::Error> {
        let rows = sqlx::query(
            "SELECT s.id, s.endpoint, s.p256dh, s.auth \
             FROM push_subscriptions s \
             WHERE (s.last_notified_on IS NULL OR s.last_notified_on < $1) \
               AND NOT EXISTS ( \
                 SELECT 1 FROM minigame_daily_scores d \
                 WHERE d.user_id = s.user_id AND d.day = $1 \
               ) \
             LIMIT 500",
        )
        .bind(today)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .iter()
            .map(|r| PushSubscriptionRow {
                id: r.get("id"),
                endpoint: r.get("endpoint"),
                p256dh: r.get("p256dh"),
                auth: r.get("auth"),
            })
            .collect())
    }

    pub async fn mark_notified(&self, id: i64, today: chrono::NaiveDate) -> Result<(), sqlx::Error> {
        sqlx::query("UPDATE push_subscriptions SET last_notified_on = $2 WHERE id = $1")
            .bind(id)
            .bind(today)
            .execute(&self.pool)
            .await?;
        Ok(())
    }
}
