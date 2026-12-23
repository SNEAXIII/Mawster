//! SQL of wars, their placements and battlegroup readiness.

use sqlx::PgExecutor;
use uuid::Uuid;

/// `(id, opponent_name)` of the alliance's active war.
pub async fn active_of_alliance(executor: impl PgExecutor<'_>, alliance_id: Uuid) -> sqlx::Result<Option<(Uuid, String)>> {
    sqlx::query_as("SELECT id, opponent_name FROM war WHERE alliance_id = $1 AND status = 'ACTIVE' ORDER BY ctid LIMIT 1")
        .bind(alliance_id)
        .fetch_optional(executor)
        .await
}

pub async fn bg_ready(executor: impl PgExecutor<'_>, war_id: Uuid, battlegroup: i32) -> sqlx::Result<bool> {
    sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM war_ready_battlegroup WHERE war_id = $1 AND battlegroup = $2)")
        .bind(war_id)
        .bind(battlegroup)
        .fetch_one(executor)
        .await
}
