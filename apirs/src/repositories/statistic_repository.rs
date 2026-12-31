//! SQL of the alliance and player statistics.

use sqlx::PgExecutor;
use uuid::Uuid;

use crate::dto::statistic_dto::{
    ChampionUsage, ChampionUsageQuery, PlayerSeasonAllianceResponse, PlayerSeasonOption,
    PlayerSeasonStatsResponse,
};
use crate::enums::game::FightStatus;

/// The KOs a fight not done costs in the ratio: `ratio_percent` (migration 0003) applies it.
pub const NOT_FOUGHT_KOS: i32 = 3;

/// Per-player totals over a season's ended wars, `war_id` narrowing to one war.
pub async fn season_player_stats(
    executor: impl PgExecutor<'_>,
    season: Uuid,
    alliance_id: Uuid,
    war_id: Option<Uuid>,
) -> sqlx::Result<Vec<PlayerSeasonStatsResponse>> {
    sqlx::query_as!(
        PlayerSeasonStatsResponse,
        r#"
        WITH totals AS (
            SELECT
                f.game_account_id,
                count(DISTINCT f.war_id) AS wars,
                coalesce(sum(f.ko_count) FILTER (WHERE f.is_normal), 0) AS kos,
                count(*) FILTER (WHERE f.is_normal) AS fights,
                sum(
                    CASE
                        WHEN
                            f.is_assist OR (f.is_normal AND f.was_helped)
                            THEN 0.5
                        WHEN f.is_normal THEN 1 ELSE 0
                    END
                ) AS weighted_fights,
                count(*) FILTER (WHERE f.is_assist) AS assists,
                count(*) FILTER (WHERE f.is_normal AND f.was_helped) AS times_helped,
                count(*) FILTER (
                    WHERE f.is_normal
                    AND NOT f.is_assist
                    AND f.node_number BETWEEN 37 AND 49
                ) AS miniboss,
                count(*) FILTER (
                    WHERE f.is_normal AND NOT f.is_assist AND f.node_number = 50
                ) AS boss,
                count(*) FILTER (
                    WHERE f.is_not_done AND NOT f.is_planning_error AND NOT f.is_assist
                ) AS not_done
            FROM player_fight f JOIN war w ON w.id = f.war_id
            WHERE
                w.season_id = $1
                AND w.alliance_id = $2
                AND w.status = 'ENDED'
                AND ($3::uuid IS NULL OR w.id = $3)
            GROUP BY f.game_account_id
        )

        SELECT
            g.id,
            g.game_pseudo,
            g.alliance_group,
            t.kos::int AS "total_kos!",
            t.fights::float8 AS "total_fights!",
            t.weighted_fights::float8 AS "total_fights_weighted!",
            t.assists::int AS "total_assists!",
            t.times_helped::int AS "total_times_helped!",
            t.miniboss::int AS "total_miniboss!",
            t.boss::int AS "total_boss!",
            t.not_done::int AS "total_not_fought!",
            ratio_percent(t.kos, t.fights, t.not_done) AS "ratio!",
            t.wars::int AS "wars_participated!",
            t.fights::float8 / t.wars AS avg_fights_per_war,
            (t.miniboss + t.boss)::float8 / t.wars AS avg_boss_miniboss_per_war,
            (g.alliance_id IS NOT DISTINCT FROM $2) AS "is_current_member!"
        FROM totals t JOIN game_account g ON g.id = t.game_account_id
        "#,
        season,
        alliance_id,
        war_id
    )
    .fetch_all(executor)
    .await
}

/// Fights and KOs per champion, used by the alliance or faced. A faced node counts once, both KOs included.
pub async fn alliance_champion_usage(
    executor: impl PgExecutor<'_>,
    alliance_id: Uuid,
    season: Uuid,
    query: &ChampionUsageQuery,
) -> sqlx::Result<Vec<ChampionUsage>> {
    sqlx::query_as!(
        ChampionUsage,
        r#"
        SELECT
            c.id AS champion_id,
            c.name AS champion_name,
            c.image_url,
            count(*)::int AS "fight_count!",
            sum(CASE WHEN $6 THEN f.node_ko_count ELSE f.ko_count END)::int
                AS "total_kos!"
        FROM player_fight f
        JOIN war_fight_record r ON r.war_defense_placement_id = f.placement_id
        JOIN war w ON w.id = f.war_id
        JOIN game_account g ON g.id = f.game_account_id
        JOIN
            champion c
            ON c.id = CASE WHEN $6 THEN f.defender_champion_id ELSE f.champion_id END
        WHERE
            NOT f.is_not_done
            AND w.alliance_id = $1
            AND w.season_id = $2
            AND ($3::uuid IS NULL OR f.game_account_id = $3)
            AND ($4::uuid IS NULL OR w.id = $4)
            AND ($5::int IS NULL OR g.alliance_group = $5)
            AND NOT ($6 AND f.is_assist)
            AND (NOT $7 OR CASE WHEN $6 THEN f.node_ko_count ELSE f.ko_count END = 0)
        GROUP BY c.id, c.name, c.image_url
        ORDER BY count(*) DESC
        "#,
        alliance_id,
        season,
        query.game_account_id,
        query.war_id,
        query.alliance_group,
        query.perspective == "defender",
        query.deathless == Some(true)
    )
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

/// One player's totals; an assist weighs 1, like an attack.
pub struct PlayerCard {
    pub kos: i64,
    pub not_done: i64,
    pub fights: f64,
    pub ratio: f64,
    pub wars: i64,
}

/// `season_id` narrows to one season.
pub async fn player_card(
    executor: impl PgExecutor<'_>,
    game_account_id: Uuid,
    season_id: Option<Uuid>,
) -> sqlx::Result<PlayerCard> {
    sqlx::query_as!(
        PlayerCard,
        r#"
        SELECT
            t.kos AS "kos!",
            t.not_done AS "not_done!",
            t.fights::float8 AS "fights!",
            ratio_percent(t.kos, t.fights, t.not_done) AS "ratio!",
            t.wars AS "wars!"
        FROM (
            SELECT
                coalesce(sum(f.ko_count) FILTER (WHERE f.is_normal), 0) AS kos,
                count(*) FILTER (
                    WHERE f.is_not_done AND NOT f.is_planning_error AND NOT f.is_assist
                ) AS not_done,
                count(*) FILTER (WHERE f.is_normal) AS fights,
                count(DISTINCT f.war_id) AS wars
            FROM player_fight f JOIN war w ON w.id = f.war_id
            WHERE
                f.game_account_id = $1
                AND w.status = 'ENDED'
                AND ($2::uuid IS NULL OR w.season_id = $2)
        ) t
        "#,
        game_account_id,
        season_id
    )
    .fetch_one(executor)
    .await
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

pub struct EvolutionPoint {
    pub label: String,
    pub ratio: f64,
    pub fights: f64,
}

/// One point per season, oldest first.
pub async fn evolution_by_season(
    executor: impl PgExecutor<'_>,
    game_account_id: Uuid,
) -> sqlx::Result<Vec<EvolutionPoint>> {
    sqlx::query_as!(
        EvolutionPoint,
        r#"
        SELECT
            'S' || t.number::text AS "label!",
            ratio_percent(t.kos, t.fights, t.not_done) AS "ratio!",
            t.fights::float8 AS "fights!"
        FROM (
            SELECT
                s.number,
                coalesce(sum(f.ko_count) FILTER (WHERE f.is_normal), 0) AS kos,
                count(*) FILTER (WHERE f.is_normal) AS fights,
                count(*) FILTER (
                    WHERE f.is_not_done AND NOT f.is_planning_error AND NOT f.is_assist
                ) AS not_done
            FROM player_fight f
            JOIN war w ON w.id = f.war_id
            JOIN season s ON s.id = w.season_id
            WHERE f.game_account_id = $1 AND w.status = 'ENDED'
            GROUP BY s.id, s.number
        ) t
        ORDER BY t.number
        "#,
        game_account_id
    )
    .fetch_all(executor)
    .await
}

/// One point per war of the season, oldest first.
pub async fn evolution_by_war(
    executor: impl PgExecutor<'_>,
    game_account_id: Uuid,
    season_id: Uuid,
) -> sqlx::Result<Vec<EvolutionPoint>> {
    sqlx::query_as!(
        EvolutionPoint,
        r#"
        SELECT
            t.opponent_name AS "label!",
            ratio_percent(t.kos, t.fights, t.not_done) AS "ratio!",
            t.fights::float8 AS "fights!"
        FROM (
            SELECT
                w.opponent_name,
                w.created_at,
                coalesce(sum(f.ko_count) FILTER (WHERE f.is_normal), 0) AS kos,
                count(*) FILTER (WHERE f.is_normal) AS fights,
                count(*) FILTER (
                    WHERE f.is_not_done AND NOT f.is_planning_error AND NOT f.is_assist
                ) AS not_done
            FROM player_fight f JOIN war w ON w.id = f.war_id
            WHERE f.game_account_id = $1 AND w.status = 'ENDED' AND w.season_id = $2
            GROUP BY w.id, w.opponent_name, w.created_at
        ) t
        ORDER BY t.created_at
        "#,
        game_account_id,
        season_id
    )
    .fetch_all(executor)
    .await
}

/// The alliances the account fought for.
pub async fn player_alliances(
    executor: impl PgExecutor<'_>,
    game_account_id: Uuid,
    season_id: Option<Uuid>,
) -> sqlx::Result<Vec<PlayerSeasonAllianceResponse>> {
    sqlx::query_as!(
        PlayerSeasonAllianceResponse,
        r"
        SELECT DISTINCT
            a.name,
            a.tag
        FROM player_fight f
        JOIN war w ON w.id = f.war_id
        JOIN alliance a ON a.id = w.alliance_id
        WHERE
            f.game_account_id = $1
            AND w.status = 'ENDED'
            AND ($2::uuid IS NULL OR w.season_id = $2)
        ",
        game_account_id,
        season_id
    )
    .fetch_all(executor)
    .await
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

/// Like the alliance's, but a node the player assisted counts as faced too, and planning errors are out.
pub async fn player_champion_usage(
    executor: impl PgExecutor<'_>,
    game_account_id: Uuid,
    season_id: Option<Uuid>,
    deathless: Option<bool>,
    perspective: &str,
) -> sqlx::Result<Vec<ChampionUsage>> {
    sqlx::query_as!(
        ChampionUsage,
        r#"
        SELECT
            c.id AS champion_id,
            c.name AS champion_name,
            c.image_url,
            count(*)::int AS "fight_count!",
            sum(CASE WHEN $3 THEN f.node_ko_count ELSE f.ko_count END)::int
                AS "total_kos!"
        FROM player_fight f
        JOIN war_fight_record r ON r.war_defense_placement_id = f.placement_id
        JOIN war w ON w.id = f.war_id
        JOIN
            champion c
            ON c.id = CASE WHEN $3 THEN f.defender_champion_id ELSE f.champion_id END
        WHERE
            f.is_normal
            AND f.game_account_id = $1
            AND ($2::uuid IS NULL OR w.season_id = $2)
            AND (NOT $4 OR CASE WHEN $3 THEN f.node_ko_count ELSE f.ko_count END = 0)
        GROUP BY c.id, c.name, c.image_url
        ORDER BY count(*) DESC
        "#,
        game_account_id,
        season_id,
        perspective == "defender",
        deathless == Some(true)
    )
    .fetch_all(executor)
    .await
}
