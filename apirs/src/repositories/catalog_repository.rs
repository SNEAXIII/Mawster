//! SQL of the public counters.

use sqlx::PgExecutor;

/// `join_fight_context`: a record with its placement, war and attacker's roster entry, fought only.
const FIGHT_CONTEXT: &str = "FROM war_fight_record f \
    JOIN war_defense_placement p ON f.war_defense_placement_id = p.id \
    JOIN war w ON p.war_id = w.id \
    JOIN champion_user cu ON p.attacker_champion_user_id = cu.id \
    WHERE p.fight_status <> 'NOT_DONE'";

/// Alliances that recorded a war over the last 30 days.
pub async fn active_alliances(executor: impl PgExecutor<'_>) -> sqlx::Result<i64> {
    sqlx::query_scalar("SELECT count(DISTINCT alliance_id) FROM war WHERE created_at >= now() - interval '30 days'")
        .fetch_one(executor)
        .await
}

pub async fn participating_players(executor: impl PgExecutor<'_>) -> sqlx::Result<i64> {
    sqlx::query_scalar(sqlx::AssertSqlSafe(format!("SELECT count(DISTINCT cu.game_account_id) {FIGHT_CONTEXT}")))
        .fetch_one(executor)
        .await
}

pub async fn knowledge_base_fights(executor: impl PgExecutor<'_>) -> sqlx::Result<i64> {
    sqlx::query_scalar(sqlx::AssertSqlSafe(format!("SELECT count(f.id) {FIGHT_CONTEXT}"))).fetch_one(executor).await
}

pub async fn wars_recorded(executor: impl PgExecutor<'_>) -> sqlx::Result<i64> {
    sqlx::query_scalar("SELECT count(id) FROM war").fetch_one(executor).await
}
