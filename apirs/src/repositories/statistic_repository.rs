//! SQL of the alliance and player statistics.

use sqlx::PgExecutor;
use uuid::Uuid;

use crate::dto::statistic_dto::{
    ChampionUsage, ChampionUsageQuery, PlayerSeasonOption, PlayerSeasonStatsResponse,
};
use crate::enums::game::FightStatus;

/// Each not-done fight counts as a fight carrying this many KOs in the ratio.
pub const NOT_FOUGHT_KOS: i32 = 3;

const NORMAL: &str = "(p.fight_status <> 'NOT_DONE' AND NOT p.is_planning_error)";
const NOT_DONE: &str = "(p.fight_status = 'NOT_DONE' AND NOT p.is_planning_error)";

/// `ratio_percent`: 100 with no fight at all, rounded to one decimal.
fn ratio_sql(kos: &str, fights: &str, not_fought: &str) -> String {
    format!(
        "ROUND(  COALESCE((1 - ({kos} + {NOT_FOUGHT_KOS} * {not_fought})::numeric / NULLIF(({fights} + {not_fought})::numeric, 0)) * 100, 100), 1)::float8"
    )
}

/// `champion_usage_statement`: fights and KOs per champion used, or faced.
/// `conditions` binds `$1..`; returns SQL selecting champion_id, champion_name, image_url, fight_count, total_kos.
fn champion_usage_sql(
    conditions: &str,
    deathless: Option<bool>,
    perspective: &str,
    defender_includes_assists: bool,
) -> String {
    let defender = perspective == "defender";
    let (group, kos) = if defender {
        ("p.champion_id", "(p.ko_count + p.assist_ko_count)")
    } else {
        (
            "cu.champion_id",
            "(CASE WHEN cu.id = p.assist_champion_user_id THEN p.assist_ko_count ELSE p.ko_count END)",
        )
    };
    let fighter = if !defender || defender_includes_assists {
        "(p.attacker_champion_user_id = cu.id OR p.assist_champion_user_id = cu.id)"
    } else {
        "p.attacker_champion_user_id = cu.id"
    };
    let deathless = if deathless == Some(true) {
        format!(" AND {kos} = 0")
    } else {
        String::new()
    };
    format!(
        "SELECT {group} AS champion_id, c.name AS champion_name, c.image_url, count(r.id)::int AS fight_count, SUM({kos})::int AS total_kos \
         FROM war_fight_record r JOIN war_defense_placement p ON p.id = r.war_defense_placement_id JOIN war w ON w.id = p.war_id \
         JOIN champion_user cu ON {fighter} JOIN champion c ON c.id = {group} JOIN game_account g ON g.id = cu.game_account_id \
         WHERE p.fight_status <> 'NOT_DONE' AND {conditions}{deathless} GROUP BY {group}, c.name, c.image_url ORDER BY count(r.id) DESC"
    )
}

/// Per-player totals over a season's ended wars, `war_id` narrowing to one war.
pub async fn season_player_stats(
    executor: impl PgExecutor<'_>,
    season: Uuid,
    alliance_id: Uuid,
    war_id: Option<Uuid>,
) -> sqlx::Result<Vec<PlayerSeasonStatsResponse>> {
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
    sqlx::query_as(sqlx::AssertSqlSafe(sql))
        .bind(season)
        .bind(alliance_id)
        .bind(war_id)
        .fetch_all(executor)
        .await
}

pub async fn alliance_champion_usage(
    executor: impl PgExecutor<'_>,
    alliance_id: Uuid,
    season: Uuid,
    query: &ChampionUsageQuery,
) -> sqlx::Result<Vec<ChampionUsage>> {
    let conditions = "w.alliance_id = $1 AND w.season_id = $2 AND ($3::uuid IS NULL OR cu.game_account_id = $3) \
        AND ($4::uuid IS NULL OR w.id = $4) AND ($5::int IS NULL OR g.alliance_group = $5)";
    let sql = champion_usage_sql(conditions, query.deathless, &query.perspective, false);
    sqlx::query_as(sqlx::AssertSqlSafe(sql))
        .bind(alliance_id)
        .bind(season)
        .bind(query.game_account_id)
        .bind(query.war_id)
        .bind(query.alliance_group)
        .fetch_all(executor)
        .await
}

pub struct WarDeathsRow {
    pub id: Uuid,
    pub opponent_name: String,
    pub win: Option<bool>,
    pub opponent_deaths: Option<i32>,
    pub battlegroup: Option<i32>,
    pub deaths: i32,
}

pub async fn season_war_deaths(
    executor: impl PgExecutor<'_>,
    alliance_id: Uuid,
    season: Uuid,
) -> sqlx::Result<Vec<WarDeathsRow>> {
    sqlx::query_as!(
        WarDeathsRow,
        r#"
        SELECT
            w.id,
            w.opponent_name,
            w.win,
            w.opponent_deaths,
            p.battlegroup AS "battlegroup?",
            COALESCE(SUM(p.ko_count + p.assist_ko_count), 0)::int AS "deaths!"
        FROM war w
        LEFT JOIN war_defense_placement p ON p.war_id = w.id
        WHERE w.alliance_id = $1 AND w.season_id = $2 AND w.status = 'ENDED'
        GROUP BY
            w.id, w.opponent_name, w.win, w.opponent_deaths, w.created_at, p.battlegroup
        ORDER BY w.created_at ASC, p.battlegroup ASC
        "#,
        alliance_id,
        season
    )
    .fetch_all(executor)
    .await
}

// ─── One player ───────────────────────────────────────────────

pub async fn seasons_of_account(
    executor: impl PgExecutor<'_>,
    game_account_id: Uuid,
) -> sqlx::Result<Vec<PlayerSeasonOption>> {
    sqlx::query_as!(
        PlayerSeasonOption,
        r"
        SELECT
            s.id AS season_id,
            s.number,
            s.status
        FROM season s
        WHERE
            s.id IN (
                SELECT w.season_id
                FROM war w
                JOIN war_defense_placement p ON p.war_id = w.id
                JOIN
                    champion_user cu
                    ON
                        cu.id = p.attacker_champion_user_id
                        OR cu.id = p.assist_champion_user_id
                WHERE cu.game_account_id = $1 AND w.status = 'ENDED'
            )
        ORDER BY s.number DESC
        ",
        game_account_id
    )
    .fetch_all(executor)
    .await
}

/// Attacker fights and assists, each at weight 1; not-fought is attacker-only.
fn fights_cte() -> String {
    let scope =
        "cu.game_account_id = $1 AND w.status = 'ENDED' AND ($2::uuid IS NULL OR w.season_id = $2)";
    format!(
        "fights AS (SELECT w.id AS war_id, CASE WHEN {NORMAL} THEN p.ko_count ELSE 0 END AS kos, \
           CASE WHEN {NORMAL} THEN 1.0 ELSE 0 END AS fights, CASE WHEN {NOT_DONE} THEN 1 ELSE 0 END AS not_fought \
           FROM war_defense_placement p JOIN war w ON w.id = p.war_id JOIN champion_user cu ON cu.id = p.attacker_champion_user_id WHERE {scope} \
         UNION ALL SELECT w.id, CASE WHEN {NORMAL} THEN p.assist_ko_count ELSE 0 END, CASE WHEN {NORMAL} THEN 1.0 ELSE 0 END, 0 \
           FROM war_defense_placement p JOIN war w ON w.id = p.war_id JOIN champion_user cu ON cu.id = p.assist_champion_user_id WHERE {scope}), \
         pairs AS (SELECT DISTINCT war_id FROM fights)"
    )
}

/// `(kos, not fought, fights, ratio, wars)` of the account, `season_id` narrowing to one season.
pub type CardRow = (Option<i64>, Option<i64>, Option<f64>, Option<f64>, i64);

fn player_ratio() -> String {
    ratio_sql("SUM(f.kos)", "SUM(f.fights)", "SUM(f.not_fought)")
}

pub async fn player_card(
    executor: impl PgExecutor<'_>,
    game_account_id: Uuid,
    season_id: Option<Uuid>,
) -> sqlx::Result<CardRow> {
    let ratio = player_ratio();
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "WITH {} SELECT SUM(f.kos)::bigint, SUM(f.not_fought)::bigint, SUM(f.fights)::float8, {ratio}, (SELECT count(*) FROM pairs) FROM fights f",
        fights_cte()
    )))
    .bind(game_account_id).bind(season_id).fetch_one(executor).await
}

pub async fn player_assists(
    executor: impl PgExecutor<'_>,
    game_account_id: Uuid,
    season_id: Option<Uuid>,
) -> sqlx::Result<i64> {
    sqlx::query_scalar!(
        r#"
        SELECT count(p.id) AS "value!"
        FROM war_defense_placement p
        JOIN war w ON w.id = p.war_id
        JOIN champion_user cu ON cu.id = p.assist_champion_user_id
        WHERE
            cu.game_account_id = $1
            AND w.status = 'ENDED'
            AND ($2::uuid IS NULL OR w.season_id = $2)
        "#,
        game_account_id,
        season_id
    )
    .fetch_one(executor)
    .await
}

/// `(label, ratio, fights)`: by war inside a season, else by season.
pub async fn player_evolution(
    executor: impl PgExecutor<'_>,
    game_account_id: Uuid,
    season_id: Option<Uuid>,
) -> sqlx::Result<Vec<(String, Option<f64>, Option<f64>)>> {
    let ratio = player_ratio();
    let (label, group, order) = if season_id.is_some() {
        (
            "w.opponent_name",
            "w.id, w.opponent_name",
            "min(w.created_at)",
        )
    } else {
        ("'S' || s.number::text", "s.id, s.number", "s.number")
    };
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "WITH {} SELECT {label}, {ratio}, SUM(f.fights)::float8 FROM fights f JOIN war w ON w.id = f.war_id \
         JOIN season s ON s.id = w.season_id GROUP BY {group} ORDER BY {order} ASC",
        fights_cte()
    )))
    .bind(game_account_id).bind(season_id).fetch_all(executor).await
}

/// `(name, tag)` of the alliances the account fought for.
pub async fn player_alliances(
    executor: impl PgExecutor<'_>,
    game_account_id: Uuid,
    season_id: Option<Uuid>,
) -> sqlx::Result<Vec<(String, String)>> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "WITH {} SELECT a.name, a.tag FROM pairs JOIN war w ON w.id = pairs.war_id JOIN alliance a ON a.id = w.alliance_id GROUP BY a.name, a.tag",
        fights_cte()
    )))
    .bind(game_account_id).bind(season_id).fetch_all(executor).await
}

pub struct StreakFight {
    pub ko_count: i32,
    pub status: FightStatus,
}

/// Every fight of the account, latest first; an assist only when it took a KO.
pub async fn streak_fights(
    executor: impl PgExecutor<'_>,
    game_account_id: Uuid,
) -> sqlx::Result<Vec<StreakFight>> {
    sqlx::query_as!(
        StreakFight,
        r#"
        SELECT
            f.ko_count AS "ko_count!",
            f.status AS "status!: FightStatus"
        FROM (
            SELECT
                p.ko_count,
                p.fight_status AS status,
                w.created_at,
                w.id AS war_id,
                p.node_number
            FROM war_defense_placement p
            JOIN war w ON w.id = p.war_id
            JOIN champion_user cu ON cu.id = p.attacker_champion_user_id
            WHERE
                cu.game_account_id = $1
                AND w.status = 'ENDED'
                AND w.season_id IS NOT NULL
                AND NOT p.is_planning_error
            UNION ALL
            SELECT
                p.assist_ko_count,
                p.fight_status,
                w.created_at,
                w.id,
                p.node_number
            FROM war_defense_placement p
            JOIN war w ON w.id = p.war_id
            JOIN champion_user cu ON cu.id = p.assist_champion_user_id
            WHERE
                cu.game_account_id = $1
                AND w.status = 'ENDED'
                AND w.season_id IS NOT NULL
                AND NOT p.is_planning_error
                AND p.assist_ko_count > 0
        ) f
        ORDER BY f.created_at DESC, f.war_id DESC, f.node_number DESC
        "#,
        game_account_id
    )
    .fetch_all(executor)
    .await
}

pub async fn player_champion_usage(
    executor: impl PgExecutor<'_>,
    game_account_id: Uuid,
    season_id: Option<Uuid>,
    deathless: Option<bool>,
    perspective: &str,
) -> sqlx::Result<Vec<ChampionUsage>> {
    let conditions = "cu.game_account_id = $1 AND NOT p.is_planning_error AND ($2::uuid IS NULL OR w.season_id = $2)";
    let sql = champion_usage_sql(conditions, deathless, perspective, true);
    sqlx::query_as(sqlx::AssertSqlSafe(sql))
        .bind(game_account_id)
        .bind(season_id)
        .fetch_all(executor)
        .await
}
