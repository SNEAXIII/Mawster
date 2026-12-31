//! SQL of the public counters.

use sqlx::PgExecutor;

/// Alliances that recorded a war over the last 30 days.
pub async fn active_alliances(executor: impl PgExecutor<'_>) -> sqlx::Result<i64> {
    sqlx::query_scalar!(
        r#"
        SELECT count(DISTINCT alliance_id) AS "value!"
        FROM war
        WHERE created_at >= now() - interval '30 days'
        "#
    )
    .fetch_one(executor)
    .await
}

pub async fn participating_players(executor: impl PgExecutor<'_>) -> sqlx::Result<i64> {
    sqlx::query_scalar!(
        r#"
        SELECT count(DISTINCT cu.game_account_id) AS "value!"
        FROM war_fight_record f
        JOIN war_defense_placement p ON f.war_defense_placement_id = p.id
        JOIN war w ON p.war_id = w.id
        JOIN champion_user cu ON p.attacker_champion_user_id = cu.id
        WHERE p.fight_status <> 'NOT_DONE'
        "#
    )
    .fetch_one(executor)
    .await
}

pub async fn knowledge_base_fights(executor: impl PgExecutor<'_>) -> sqlx::Result<i64> {
    sqlx::query_scalar!(
        r#"
        SELECT count(f.id) AS "value!"
        FROM war_fight_record f
        JOIN war_defense_placement p ON f.war_defense_placement_id = p.id
        JOIN war w ON p.war_id = w.id
        JOIN champion_user cu ON p.attacker_champion_user_id = cu.id
        WHERE p.fight_status <> 'NOT_DONE'
        "#
    )
    .fetch_one(executor)
    .await
}

pub async fn wars_recorded(executor: impl PgExecutor<'_>) -> sqlx::Result<i64> {
    sqlx::query_scalar!(r#"SELECT count(id) AS "value!" FROM war"#)
        .fetch_one(executor)
        .await
}
