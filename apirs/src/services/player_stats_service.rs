//! `/statistics/player/{game_account_id}*`: one account's own stats, across alliances.

use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use uuid::Uuid;
use validator::Validate;

use crate::enums::game::{FightStatus, SeasonStatus};
use crate::services::statistic_service::{ChampionUsage, NORMAL, NOT_DONE, PERSPECTIVE_RE, attacker, champion_usage_sql, ratio_sql};
use crate::shared::error::{ApiResult, not_found};

/// Only the owner sees an account's stats (deleted accounts included, as Python's `session.get`).
async fn assert_can_view(pool: &PgPool, user_id: Uuid, game_account_id: Uuid) -> ApiResult<()> {
    let owner: Option<Uuid> = sqlx::query_scalar("SELECT user_id FROM game_account WHERE id = $1").bind(game_account_id).fetch_optional(pool).await?;
    if owner != Some(user_id) {
        return Err(not_found("Game account not found"));
    }
    Ok(())
}

#[derive(Debug, sqlx::FromRow, Serialize, utoipa::ToSchema)]
pub struct PlayerSeasonOption {
    pub season_id: Uuid,
    pub number: i32,
    pub status: SeasonStatus,
}

/// Seasons the account fought in, newest first.
pub async fn seasons(pool: &PgPool, user_id: Uuid, game_account_id: Uuid) -> ApiResult<Vec<PlayerSeasonOption>> {
    assert_can_view(pool, user_id, game_account_id).await?;
    Ok(sqlx::query_as(
        "SELECT s.id AS season_id, s.number, s.status FROM season s WHERE s.id IN ( \
           SELECT w.season_id FROM war w JOIN war_defense_placement p ON p.war_id = w.id \
           JOIN champion_user cu ON cu.id = p.attacker_champion_user_id OR cu.id = p.assist_champion_user_id \
           WHERE cu.game_account_id = $1 AND w.status = 'ENDED') ORDER BY s.number DESC",
    )
    .bind(game_account_id).fetch_all(pool).await?)
}

#[derive(Debug, Deserialize, Validate, utoipa::IntoParams)]
pub struct PlayerStatsQuery {
    pub season_id: Option<Uuid>,
}

/// Attacker fights and assists, each at weight 1; not-fought is attacker-only.
fn fights_cte() -> String {
    let scope = "cu.game_account_id = $1 AND w.status = 'ENDED' AND ($2::uuid IS NULL OR w.season_id = $2)";
    format!(
        "fights AS (SELECT w.id AS war_id, CASE WHEN {NORMAL} THEN p.ko_count ELSE 0 END AS kos, \
           CASE WHEN {NORMAL} THEN 1.0 ELSE 0 END AS fights, CASE WHEN {NOT_DONE} THEN 1 ELSE 0 END AS not_fought \
           FROM war_defense_placement p JOIN war w ON w.id = p.war_id JOIN champion_user cu ON cu.id = p.attacker_champion_user_id WHERE {scope} \
         UNION ALL SELECT w.id, CASE WHEN {NORMAL} THEN p.assist_ko_count ELSE 0 END, CASE WHEN {NORMAL} THEN 1.0 ELSE 0 END, 0 \
           FROM war_defense_placement p JOIN war w ON w.id = p.war_id JOIN champion_user cu ON cu.id = p.assist_champion_user_id WHERE {scope}), \
         pairs AS (SELECT DISTINCT war_id FROM fights)"
    )
}

#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct PlayerStatsCardResponse {
    pub ratio: f64,
    pub total_kos: i64,
    pub total_not_fought: i64,
    pub total_fights: f64,
    pub total_assists: i64,
    pub wars_participated: i64,
    /// Latest fights in a row without a KO, across every season.
    pub win_streak: i64,
}

#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct RatioEvolutionPoint {
    pub label: String,
    pub ratio: f64,
    pub fights: f64,
}

#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct PlayerSeasonAllianceResponse {
    pub name: String,
    pub tag: String,
}

#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct PlayerStatsResponse {
    pub card: PlayerStatsCardResponse,
    /// By war inside a season, else by season.
    pub evolution: Vec<RatioEvolutionPoint>,
    pub alliances: Vec<PlayerSeasonAllianceResponse>,
}

pub async fn stats(pool: &PgPool, user_id: Uuid, game_account_id: Uuid, season_id: Option<Uuid>) -> ApiResult<PlayerStatsResponse> {
    assert_can_view(pool, user_id, game_account_id).await?;
    let ratio = ratio_sql("SUM(f.kos)", "SUM(f.fights)", "SUM(f.not_fought)");
    let card: (Option<i64>, Option<i64>, Option<f64>, Option<f64>, i64) = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "WITH {} SELECT SUM(f.kos)::bigint, SUM(f.not_fought)::bigint, SUM(f.fights)::float8, {ratio}, (SELECT count(*) FROM pairs) FROM fights f",
        fights_cte()
    )))
    .bind(game_account_id).bind(season_id).fetch_one(pool).await?;
    let assists: i64 = sqlx::query_scalar(
        "SELECT count(p.id) FROM war_defense_placement p JOIN war w ON w.id = p.war_id JOIN champion_user cu ON cu.id = p.assist_champion_user_id \
         WHERE cu.game_account_id = $1 AND w.status = 'ENDED' AND ($2::uuid IS NULL OR w.season_id = $2)",
    )
    .bind(game_account_id).bind(season_id).fetch_one(pool).await?;
    // By war inside a season, else by season.
    let (label, group, order) = if season_id.is_some() {
        ("w.opponent_name", "w.id, w.opponent_name", "min(w.created_at)")
    } else {
        ("'S' || s.number::text", "s.id, s.number", "s.number")
    };
    let evolution: Vec<(String, Option<f64>, Option<f64>)> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "WITH {} SELECT {label}, {ratio}, SUM(f.fights)::float8 FROM fights f JOIN war w ON w.id = f.war_id \
         JOIN season s ON s.id = w.season_id GROUP BY {group} ORDER BY {order} ASC",
        fights_cte()
    )))
    .bind(game_account_id).bind(season_id).fetch_all(pool).await?;
    let alliances: Vec<(String, String)> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "WITH {} SELECT a.name, a.tag FROM pairs JOIN war w ON w.id = pairs.war_id JOIN alliance a ON a.id = w.alliance_id GROUP BY a.name, a.tag",
        fights_cte()
    )))
    .bind(game_account_id).bind(season_id).fetch_all(pool).await?;
    Ok(PlayerStatsResponse {
        card: PlayerStatsCardResponse {
            ratio: card.3.unwrap_or(100.0),
            total_kos: card.0.unwrap_or(0),
            total_not_fought: card.1.unwrap_or(0),
            total_fights: card.2.unwrap_or(0.0),
            total_assists: assists,
            wars_participated: card.4,
            win_streak: win_streak(pool, game_account_id).await?,
        },
        evolution: evolution
            .into_iter()
            .map(|(label, r, f)| RatioEvolutionPoint { label, ratio: r.unwrap_or(100.0), fights: f.unwrap_or(0.0) })
            .collect(),
        alliances: alliances.into_iter().map(|(name, tag)| PlayerSeasonAllianceResponse { name, tag }).collect(),
    })
}

/// Latest fights in a row without a KO, across every season; an assist counts only when it took a KO.
async fn win_streak(pool: &PgPool, game_account_id: Uuid) -> sqlx::Result<i64> {
    let scope = "cu.game_account_id = $1 AND w.status = 'ENDED' AND w.season_id IS NOT NULL AND NOT p.is_planning_error";
    let rows: Vec<(i32, FightStatus)> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT ko, status FROM ( \
           SELECT p.ko_count AS ko, p.fight_status AS status, w.created_at, w.id AS war_id, p.node_number FROM war_defense_placement p \
           JOIN war w ON w.id = p.war_id JOIN champion_user cu ON cu.id = p.attacker_champion_user_id WHERE {scope} \
           UNION ALL SELECT p.assist_ko_count, p.fight_status, w.created_at, w.id, p.node_number FROM war_defense_placement p \
           JOIN war w ON w.id = p.war_id JOIN champion_user cu ON cu.id = p.assist_champion_user_id WHERE {scope} AND p.assist_ko_count > 0 \
         ) f ORDER BY created_at DESC, war_id DESC, node_number DESC"
    )))
    .bind(game_account_id).fetch_all(pool).await?;
    let mut streak = 0;
    for (ko, status) in rows {
        if ko > 0 || status == FightStatus::NotDone {
            break;
        }
        streak += 1;
    }
    Ok(streak)
}

#[derive(Debug, Deserialize, Validate, utoipa::IntoParams)]
pub struct PlayerUsageQuery {
    pub season_id: Option<Uuid>,
    #[serde(default, deserialize_with = "crate::shared::extract::py_bool::option")]
    pub deathless: Option<bool>,
    #[serde(default = "attacker")]
    #[validate(regex(path = *PERSPECTIVE_RE))]
    pub perspective: String,
}

pub async fn champion_usage(pool: &PgPool, user_id: Uuid, game_account_id: Uuid, q: &PlayerUsageQuery) -> ApiResult<Vec<ChampionUsage>> {
    assert_can_view(pool, user_id, game_account_id).await?;
    let conditions = "cu.game_account_id = $1 AND NOT p.is_planning_error AND ($2::uuid IS NULL OR w.season_id = $2)";
    let sql = champion_usage_sql(conditions, q.deathless, &q.perspective, true);
    Ok(sqlx::query_as(sqlx::AssertSqlSafe(sql)).bind(game_account_id).bind(q.season_id).fetch_all(pool).await?)
}
