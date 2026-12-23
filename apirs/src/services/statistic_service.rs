//! `/statistics/*` for an alliance: season ratios, champion usage, war deaths.

use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use uuid::Uuid;
use validator::Validate;

use crate::services::access_service::{ALLIANCE_NOT_FOUND, is_visitor};
use crate::shared::error::{ApiResult, forbidden, not_found};

/// Each not-done fight counts as a fight carrying this many KOs in the ratio.
pub const NOT_FOUGHT_KOS: i32 = 3;

pub const NORMAL: &str = "(p.fight_status <> 'NOT_DONE' AND NOT p.is_planning_error)";
pub const NOT_DONE: &str = "(p.fight_status = 'NOT_DONE' AND NOT p.is_planning_error)";

/// `ratio_percent`: 100 with no fight at all, rounded to one decimal.
pub fn ratio_sql(kos: &str, fights: &str, not_fought: &str) -> String {
    format!(
        "ROUND(COALESCE((1 - ({kos} + {NOT_FOUGHT_KOS} * {not_fought})::numeric / NULLIF(({fights} + {not_fought})::numeric, 0)) * 100, 100), 1)::float8"
    )
}

/// `SeasonService.get_display_season`'s id unless one is given.
pub async fn resolve_season(pool: &PgPool, season_id: Option<Uuid>) -> sqlx::Result<Option<Uuid>> {
    if season_id.is_some() {
        return Ok(season_id);
    }
    Ok(crate::services::war_service::display_season(pool).await?.map(|s| s.id))
}

async fn alliance_exists(pool: &PgPool, id: Uuid) -> sqlx::Result<bool> {
    sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM alliance WHERE id = $1)").bind(id).fetch_one(pool).await
}

#[derive(Debug, Deserialize, Validate, utoipa::IntoParams)]
pub struct SeasonStatsQuery {
    pub season_id: Option<Uuid>,
    pub war_id: Option<Uuid>,
}

#[derive(Debug, sqlx::FromRow, serde::Serialize, utoipa::ToSchema)]
pub struct PlayerSeasonStatsResponse {
    pub id: Uuid,
    pub game_pseudo: String,
    pub alliance_group: Option<i32>,
    pub total_kos: i32,
    pub total_fights: f64,
    pub total_fights_weighted: f64,
    pub total_assists: i32,
    pub total_times_helped: i32,
    pub total_miniboss: i32,
    pub total_boss: i32,
    pub total_not_fought: i32,
    pub ratio: f64,
    pub wars_participated: i32,
    pub avg_fights_per_war: Option<f64>,
    pub avg_boss_miniboss_per_war: Option<f64>,
    pub is_current_member: bool,
}

pub async fn season_statistics(pool: &PgPool, user_id: Uuid, alliance_id: Uuid, q: &SeasonStatsQuery) -> ApiResult<Vec<PlayerSeasonStatsResponse>> {
    // ponytail: an outsider gets a 404 here but a 403 "Forbidden" on the two other alliance stats.
    if !alliance_exists(pool, alliance_id).await? || !is_visitor(pool, user_id, alliance_id).await? {
        return Err(not_found(ALLIANCE_NOT_FOUND));
    }
    let Some(season) = resolve_season(pool, q.season_id).await? else {
        return Ok(vec![]);
    };
    let scope = "w.season_id = $1 AND w.alliance_id = $2 AND w.status = 'ENDED' AND ($3::uuid IS NULL OR w.id = $3)";
    let kos = "(COALESCE(att.total_kos, 0) + COALESCE(ast.assist_kos, 0))";
    let fights = "(COALESCE(att.attack_fights, 0) + COALESCE(ast.assist_normal_fights, 0))";
    let not_fought = "COALESCE(att.total_not_fought, 0)";
    let sql = format!(
        "WITH ast AS (SELECT cu.game_account_id, count(p.id) AS total_assists, (count(p.id) * 0.5)::float8 AS assist_fights, \
           SUM(CASE WHEN {NORMAL} THEN p.assist_ko_count ELSE 0 END)::int AS assist_kos, \
           SUM(CASE WHEN {NORMAL} THEN 1.0 ELSE 0 END)::float8 AS assist_normal_fights \
           FROM champion_user cu JOIN war_defense_placement p ON p.assist_champion_user_id = cu.id JOIN war w ON w.id = p.war_id \
           WHERE {scope} GROUP BY cu.game_account_id), \
         att AS (SELECT g.id AS game_account_id, SUM(CASE WHEN {NORMAL} THEN p.ko_count ELSE 0 END)::int AS total_kos, \
           SUM(CASE WHEN {NORMAL} THEN 1.0 ELSE 0 END)::float8 AS attack_fights, \
           SUM(CASE WHEN {NORMAL} AND p.assist_champion_user_id IS NOT NULL THEN 0.5 WHEN {NORMAL} THEN 1.0 ELSE 0 END)::float8 AS attack_weighted_fights, \
           SUM(CASE WHEN {NORMAL} AND p.node_number BETWEEN 37 AND 49 THEN 1 ELSE 0 END)::int AS total_miniboss, \
           SUM(CASE WHEN {NORMAL} AND p.node_number = 50 THEN 1 ELSE 0 END)::int AS total_boss, \
           SUM(CASE WHEN {NOT_DONE} THEN 1 ELSE 0 END)::int AS total_not_fought, \
           SUM(CASE WHEN {NORMAL} AND p.assist_champion_user_id IS NOT NULL THEN 1 ELSE 0 END)::int AS total_times_helped \
           FROM game_account g JOIN champion_user cu ON cu.game_account_id = g.id \
           JOIN war_defense_placement p ON p.attacker_champion_user_id = cu.id JOIN war w ON w.id = p.war_id \
           WHERE {scope} GROUP BY g.id), \
         pairs AS (SELECT g.id AS game_account_id, w.id AS war_id FROM game_account g JOIN champion_user cu ON cu.game_account_id = g.id \
           JOIN war_defense_placement p ON p.attacker_champion_user_id = cu.id JOIN war w ON w.id = p.war_id WHERE {scope} \
           UNION SELECT cu.game_account_id, w.id FROM champion_user cu JOIN war_defense_placement p ON p.assist_champion_user_id = cu.id \
           JOIN war w ON w.id = p.war_id WHERE {scope}), \
         wars AS (SELECT game_account_id, count(war_id) AS wars_participated FROM pairs GROUP BY game_account_id) \
         SELECT g.id, g.game_pseudo, g.alliance_group, {kos}::int AS total_kos, {fights}::float8 AS total_fights, \
           (COALESCE(att.attack_weighted_fights, 0) + COALESCE(ast.assist_fights, 0))::float8 AS total_fights_weighted, \
           COALESCE(ast.total_assists, 0)::int AS total_assists, COALESCE(att.total_times_helped, 0)::int AS total_times_helped, \
           COALESCE(att.total_miniboss, 0)::int AS total_miniboss, COALESCE(att.total_boss, 0)::int AS total_boss, \
           {not_fought}::int AS total_not_fought, {ratio} AS ratio, wars.wars_participated::int AS wars_participated, \
           ({fights} / NULLIF(wars.wars_participated, 0))::float8 AS avg_fights_per_war, \
           ((COALESCE(att.total_miniboss, 0) + COALESCE(att.total_boss, 0))::float8 / NULLIF(wars.wars_participated, 0))::float8 AS avg_boss_miniboss_per_war, \
           (g.alliance_id IS NOT DISTINCT FROM $2) AS is_current_member \
         FROM game_account g JOIN wars ON wars.game_account_id = g.id \
         LEFT JOIN att ON att.game_account_id = g.id LEFT JOIN ast ON ast.game_account_id = g.id",
        ratio = ratio_sql(kos, fights, not_fought),
    );
    Ok(sqlx::query_as(sqlx::AssertSqlSafe(sql)).bind(season).bind(alliance_id).bind(q.war_id).fetch_all(pool).await?)
}

async fn assert_visible(pool: &PgPool, user_id: Uuid, alliance_id: Uuid) -> ApiResult<()> {
    if !alliance_exists(pool, alliance_id).await? {
        return Err(not_found(ALLIANCE_NOT_FOUND));
    }
    if !is_visitor(pool, user_id, alliance_id).await? {
        return Err(forbidden("Forbidden"));
    }
    Ok(())
}

#[derive(Debug, Deserialize, Validate, utoipa::IntoParams)]
pub struct ChampionUsageQuery {
    pub game_account_id: Option<Uuid>,
    pub war_id: Option<Uuid>,
    pub alliance_group: Option<i32>,
    #[serde(default, deserialize_with = "crate::shared::extract::py_bool::option")]
    pub deathless: Option<bool>,
    #[serde(default = "attacker")]
    #[validate(regex(path = *PERSPECTIVE_RE))]
    pub perspective: String,
    pub season_id: Option<Uuid>,
}

pub fn attacker() -> String {
    "attacker".into()
}

pub static PERSPECTIVE_RE: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
    #[allow(clippy::unwrap_used)]
    regex::Regex::new("^(attacker|defender)$").unwrap()
});

/// `champion_usage_statement`: fights and KOs per champion used, or faced.
/// `conditions` binds `$1..`; returns SQL selecting champion_id, champion_name, image_url, fight_count, total_kos.
pub fn champion_usage_sql(conditions: &str, deathless: Option<bool>, perspective: &str, defender_includes_assists: bool) -> String {
    let defender = perspective == "defender";
    let (group, kos) = if defender {
        ("p.champion_id", "(p.ko_count + p.assist_ko_count)")
    } else {
        ("cu.champion_id", "(CASE WHEN cu.id = p.assist_champion_user_id THEN p.assist_ko_count ELSE p.ko_count END)")
    };
    let fighter = if !defender || defender_includes_assists {
        "(p.attacker_champion_user_id = cu.id OR p.assist_champion_user_id = cu.id)"
    } else {
        "p.attacker_champion_user_id = cu.id"
    };
    let deathless = if deathless == Some(true) { format!(" AND {kos} = 0") } else { String::new() };
    format!(
        "SELECT {group} AS champion_id, c.name AS champion_name, c.image_url, count(r.id)::int AS fight_count, SUM({kos})::int AS total_kos \
         FROM war_fight_record r JOIN war_defense_placement p ON p.id = r.war_defense_placement_id JOIN war w ON w.id = p.war_id \
         JOIN champion_user cu ON {fighter} JOIN champion c ON c.id = {group} JOIN game_account g ON g.id = cu.game_account_id \
         WHERE p.fight_status <> 'NOT_DONE' AND {conditions}{deathless} GROUP BY {group}, c.name, c.image_url ORDER BY count(r.id) DESC"
    )
}

#[derive(Debug, sqlx::FromRow, serde::Serialize, utoipa::ToSchema)]
#[schema(as = ChampionUsageResponse)]
pub struct ChampionUsage {
    pub champion_id: Uuid,
    pub champion_name: String,
    pub fight_count: i32,
    pub total_kos: i32,
    pub image_url: Option<String>,
}

pub async fn champion_usage(pool: &PgPool, user_id: Uuid, alliance_id: Uuid, q: &ChampionUsageQuery) -> ApiResult<Vec<ChampionUsage>> {
    assert_visible(pool, user_id, alliance_id).await?;
    let Some(season) = resolve_season(pool, q.season_id).await? else {
        return Ok(vec![]);
    };
    let conditions = "w.alliance_id = $1 AND w.season_id = $2 AND ($3::uuid IS NULL OR cu.game_account_id = $3) \
        AND ($4::uuid IS NULL OR w.id = $4) AND ($5::int IS NULL OR g.alliance_group = $5)";
    let sql = champion_usage_sql(conditions, q.deathless, &q.perspective, false);
    Ok(sqlx::query_as(sqlx::AssertSqlSafe(sql))
        .bind(alliance_id).bind(season).bind(q.game_account_id).bind(q.war_id).bind(q.alliance_group)
        .fetch_all(pool).await?)
}

#[derive(Debug, Deserialize, Validate, utoipa::IntoParams)]
pub struct SeasonQuery {
    pub season_id: Option<Uuid>,
}

#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct WarBattlegroupDeaths {
    pub battlegroup: i32,
    pub deaths: i32,
}

/// Totals and averages stay out: the table derives them from these rows.
#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct SeasonWarStatsResponse {
    pub war_id: Uuid,
    pub war_number: usize,
    pub opponent_name: String,
    pub win: Option<bool>,
    pub opponent_deaths: Option<i32>,
    pub total_deaths: i64,
    pub battlegroups: Vec<WarBattlegroupDeaths>,
}

/// Deaths per war and battlegroup; planning errors stay in: it is the real death count.
pub async fn season_wars(pool: &PgPool, user_id: Uuid, alliance_id: Uuid, season_id: Option<Uuid>) -> ApiResult<Vec<SeasonWarStatsResponse>> {
    assert_visible(pool, user_id, alliance_id).await?;
    let Some(season) = resolve_season(pool, season_id).await? else {
        return Ok(vec![]);
    };
    let rows: Vec<(Uuid, String, Option<bool>, Option<i32>, Option<i32>, i32)> = sqlx::query_as(
        "SELECT w.id, w.opponent_name, w.win, w.opponent_deaths, p.battlegroup, COALESCE(SUM(p.ko_count + p.assist_ko_count), 0)::int \
         FROM war w LEFT JOIN war_defense_placement p ON p.war_id = w.id WHERE w.alliance_id = $1 AND w.season_id = $2 AND w.status = 'ENDED' \
         GROUP BY w.id, w.opponent_name, w.win, w.opponent_deaths, w.created_at, p.battlegroup ORDER BY w.created_at ASC, p.battlegroup ASC",
    )
    .bind(alliance_id).bind(season).fetch_all(pool).await?;
    let mut wars: Vec<SeasonWarStatsResponse> = Vec::new();
    for (id, opponent_name, win, opponent_deaths, bg, deaths) in rows {
        if !wars.iter().any(|w| w.war_id == id) {
            let war_number = wars.len() + 1;
            wars.push(SeasonWarStatsResponse {
                war_id: id, war_number, opponent_name, win, opponent_deaths, total_deaths: 0, battlegroups: vec![],
            });
        }
        let Some(battlegroup) = bg else { continue };
        if let Some(war) = wars.iter_mut().find(|w| w.war_id == id) {
            war.battlegroups.push(WarBattlegroupDeaths { battlegroup, deaths });
            war.total_deaths += i64::from(deaths);
        }
    }
    Ok(wars)
}
