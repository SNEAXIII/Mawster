use chrono::{DateTime, Utc};
use sqlx::PgExecutor;
use uuid::Uuid;

use crate::enums::game::SeasonFormat;

/// One fight the alliance recorded against the defender, in any other war.
#[derive(Debug, Clone)]
pub struct RecordedFight {
    pub champion_id: Uuid,
    pub champion_name: String,
    pub champion_alias: Option<String>,
    pub champion_class: String,
    pub image_url: Option<String>,

    pub war_id: Uuid,
    pub battlegroup: i32,
    pub node_number: i32,
    pub ko_count: i32,
    pub season_number: i32,
    pub tier: Option<i32>,
    pub created_at: DateTime<Utc>,

    pub attacker_id: Uuid,
    pub game_account_id: Uuid,
    pub attacker_stars: i32,
    pub attacker_rank: i32,
    pub attacker_ascension: i32,

    pub defender_stars: i32,
    pub defender_rank: i32,
    pub defender_ascension: i32,
}

/// The alliance's fights against the defender in its other wars of the same format, on every node.
// ponytail: like Python, not-done fights, planning errors and assisted fights are left out for now;
// weigh them in once their KOs can be attributed.
pub async fn recorded_fights(
    executor: impl PgExecutor<'_>,
    alliance_id: Uuid,
    war_id: Uuid,
    defender_id: Uuid,
    format: SeasonFormat,
) -> sqlx::Result<Vec<RecordedFight>> {
    sqlx::query_as!(
        RecordedFight,
        r#"
        SELECT
            c.id AS champion_id,
            c.name AS champion_name,
            c.alias AS champion_alias,
            c.champion_class,
            c.image_url,
            p.war_id,
            p.battlegroup,
            p.node_number,
            p.ko_count,
            s.number AS season_number,
            w.tier,
            f.created_at,
            cu.id AS attacker_id,
            cu.game_account_id,
            cu.stars AS attacker_stars,
            f.rank AS attacker_rank,
            f.ascension AS attacker_ascension,
            p.stars AS defender_stars,
            p.rank AS defender_rank,
            p.ascension AS defender_ascension
        FROM war_fight_record f
        JOIN war_defense_placement p ON p.id = f.war_defense_placement_id
        JOIN war w ON w.id = p.war_id
        JOIN season s ON s.id = w.season_id
        JOIN champion_user cu ON cu.id = p.attacker_champion_user_id
        JOIN champion c ON c.id = cu.champion_id
        WHERE
            w.alliance_id = $1
            AND w.id <> $2
            AND p.champion_id = $3
            AND s.format = $4
            AND p.fight_status <> 'NOT_DONE'
            AND NOT p.is_planning_error
            AND p.assist_champion_user_id IS NULL
        ORDER BY f.ctid
        "#,
        alliance_id,
        war_id,
        defender_id,
        format
    )
    .fetch_all(executor)
    .await
}

/// One fight brought in by an import: no player, tier or ranks.
#[derive(Debug, Clone)]
pub struct ImportedFight {
    pub champion_id: Uuid,
    pub champion_name: String,
    pub champion_alias: Option<String>,
    pub champion_class: String,
    pub image_url: Option<String>,
    pub node_number: i32,
    pub ko_count: i32,
    pub season_number: i32,
    pub created_at: DateTime<Utc>,
}

/// The alliance's imported fights against the defender, same format, on every node.
pub async fn imported_fights(
    executor: impl PgExecutor<'_>,
    alliance_id: Uuid,
    defender_id: Uuid,
    format: SeasonFormat,
) -> sqlx::Result<Vec<ImportedFight>> {
    sqlx::query_as!(
        ImportedFight,
        r#"
        SELECT
            c.id AS champion_id,
            c.name AS champion_name,
            c.alias AS champion_alias,
            c.champion_class,
            c.image_url,
            i.node_number,
            i.ko_count,
            s.number AS season_number,
            i.created_at
        FROM war_fight_record_import i
        JOIN champion c ON c.id = i.champion_id
        JOIN season s ON s.id = i.season_id
        WHERE
            i.alliance_id = $1
            AND i.defender_champion_id = $2
            AND s.format = $3
        ORDER BY i.ctid
        "#,
        alliance_id,
        defender_id,
        format
    )
    .fetch_all(executor)
    .await
}
