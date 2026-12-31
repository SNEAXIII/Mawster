//! SQL of wars, their bans, placements, fight records and battlegroup readiness.

use chrono::{DateTime, Utc};
use sqlx::{PgConnection, PgExecutor};
use uuid::Uuid;

use crate::dto::war_dto::WarPlacementCreateRequest;
use crate::enums::game::{FightStatus, WarStatus};
use crate::models::champion_model::Champion;
use crate::models::season_model::Season;
use crate::models::war_model::{Fighter, Placement, War};

pub struct ActiveWar {
    pub id: Uuid,
    pub opponent_name: String,
}

pub async fn active_of_alliance(
    executor: impl PgExecutor<'_>,
    alliance_id: Uuid,
) -> sqlx::Result<Option<ActiveWar>> {
    sqlx::query_as!(
        ActiveWar,
        r"
        SELECT
            id,
            opponent_name
        FROM war
        WHERE alliance_id = $1 AND status = 'ACTIVE'
        ORDER BY ctid
        LIMIT 1
        ",
        alliance_id
    )
    .fetch_optional(executor)
    .await
}

pub async fn bg_ready(
    executor: impl PgExecutor<'_>,
    war_id: Uuid,
    battlegroup: i32,
) -> sqlx::Result<bool> {
    sqlx::query_scalar!(
        r#"
        SELECT
            EXISTS(
                SELECT 1 FROM war_ready_battlegroup
                WHERE war_id = $1 AND battlegroup = $2
            ) AS "value!"
        "#,
        war_id,
        battlegroup
    )
    .fetch_one(executor)
    .await
}

/// The columns of a war; its bans and season come from other tables.
struct WarRow {
    id: Uuid,
    alliance_id: Uuid,
    season_id: Option<Uuid>,
    opponent_name: String,
    status: WarStatus,
    created_by_id: Uuid,
    win: Option<bool>,
    opponent_deaths: Option<i32>,
    elo_change: Option<i32>,
    tier: Option<i32>,
    snapshotted_at: Option<DateTime<Utc>>,
    created_at: DateTime<Utc>,
}

impl From<WarRow> for War {
    fn from(row: WarRow) -> Self {
        Self {
            id: row.id,
            alliance_id: row.alliance_id,
            season_id: row.season_id,
            opponent_name: row.opponent_name,
            status: row.status,
            created_by_id: row.created_by_id,
            win: row.win,
            opponent_deaths: row.opponent_deaths,
            elo_change: row.elo_change,
            tier: row.tier,
            snapshotted_at: row.snapshotted_at,
            created_at: row.created_at,
            bans: Vec::new(),
            season: None,
        }
    }
}

pub async fn find(executor: impl PgExecutor<'_>, id: Uuid) -> sqlx::Result<Option<War>> {
    let row = sqlx::query_as!(
        WarRow,
        r"
        SELECT
            id,
            alliance_id,
            season_id,
            opponent_name,
            status,
            created_by_id,
            win,
            opponent_deaths,
            elo_change,
            tier,
            snapshotted_at,
            created_at
        FROM war
        WHERE id = $1
        ",
        id
    )
    .fetch_optional(executor)
    .await?;
    Ok(row.map(War::from))
}

/// Newest first, without bans nor season.
pub async fn wars_of_alliance(
    executor: impl PgExecutor<'_>,
    alliance_id: Uuid,
) -> sqlx::Result<Vec<War>> {
    let rows = sqlx::query_as!(
        WarRow,
        r"
        SELECT
            id,
            alliance_id,
            season_id,
            opponent_name,
            status,
            created_by_id,
            win,
            opponent_deaths,
            elo_change,
            tier,
            snapshotted_at,
            created_at
        FROM war
        WHERE alliance_id = $1
        ORDER BY created_at DESC
        ",
        alliance_id
    )
    .fetch_all(executor)
    .await?;
    Ok(rows.into_iter().map(War::from).collect())
}

pub async fn bans(executor: impl PgExecutor<'_>, war_id: Uuid) -> sqlx::Result<Vec<Uuid>> {
    sqlx::query_scalar!(
        r"
        SELECT champion_id FROM war_ban
        WHERE war_id = $1
        ORDER BY ctid
        ",
        war_id
    )
    .fetch_all(executor)
    .await
}

pub async fn latest_ended_season(executor: impl PgExecutor<'_>) -> sqlx::Result<Option<Season>> {
    sqlx::query_as!(
        Season,
        r"
        SELECT
            id,
            number,
            status,
            format
        FROM season
        WHERE status = 'ENDED'
        ORDER BY number DESC
        LIMIT 1
        "
    )
    .fetch_optional(executor)
    .await
}

pub async fn pseudo(executor: impl PgExecutor<'_>, game_account_id: Uuid) -> sqlx::Result<String> {
    sqlx::query_scalar!(
        r"
        SELECT game_pseudo FROM game_account
        WHERE id = $1
        ",
        game_account_id
    )
    .fetch_one(executor)
    .await
}

/// The bans of several wars, in the order they were entered.
pub async fn banned_champions(
    executor: impl PgExecutor<'_>,
    war_ids: &[Uuid],
) -> sqlx::Result<Vec<(Uuid, Champion)>> {
    let rows = sqlx::query!(
        r"
        SELECT
            b.war_id,
            c.id,
            c.name,
            c.champion_class,
            c.image_url,
            c.is_7_stars_available,
            c.is_ascendable,
            c.has_prefight,
            c.alias
        FROM war_ban b
        JOIN champion c ON c.id = b.champion_id
        WHERE b.war_id = ANY($1)
        ORDER BY b.ctid
        ",
        war_ids
    )
    .fetch_all(executor)
    .await?;
    let bans = rows.into_iter().map(|row| {
        let champion = Champion {
            id: row.id,
            name: row.name,
            champion_class: row.champion_class,
            image_url: row.image_url,
            is_7_stars_available: row.is_7_stars_available,
            is_ascendable: row.is_ascendable,
            has_prefight: row.has_prefight,
            alias: row.alias,
        };
        (row.war_id, champion)
    });
    Ok(bans.collect())
}

pub async fn has_active(executor: impl PgExecutor<'_>, alliance_id: Uuid) -> sqlx::Result<bool> {
    sqlx::query_scalar!(
        r#"
        SELECT
            EXISTS(
                SELECT 1 FROM war
                WHERE alliance_id = $1 AND status = 'ACTIVE'
            ) AS "value!"
        "#,
        alliance_id
    )
    .fetch_one(executor)
    .await
}

/// An active war.
pub async fn insert(
    executor: impl PgExecutor<'_>,
    id: Uuid,
    alliance_id: Uuid,
    season_id: Option<Uuid>,
    opponent_name: &str,
    created_by: Uuid,
) -> sqlx::Result<()> {
    sqlx::query!(
        r"
        INSERT INTO
            war (
                id,
                created_at,
                alliance_id,
                season_id,
                opponent_name,
                status,
                created_by_id
            )
        VALUES ($1, now(), $2, $3, $4, 'ACTIVE', $5)
        ",
        id,
        alliance_id,
        season_id,
        opponent_name,
        created_by
    )
    .execute(executor)
    .await?;
    Ok(())
}

pub async fn insert_bans(
    transaction: &mut PgConnection,
    war_id: Uuid,
    bans: &[Uuid],
) -> sqlx::Result<()> {
    for champion_id in bans {
        sqlx::query!(
            "INSERT INTO war_ban (id, war_id, champion_id) VALUES ($1, $2, $3)",
            Uuid::now_v7(),
            war_id,
            champion_id
        )
        .execute(&mut *transaction)
        .await?;
    }
    Ok(())
}

pub async fn set_opponent(
    executor: impl PgExecutor<'_>,
    id: Uuid,
    opponent_name: &str,
) -> sqlx::Result<()> {
    sqlx::query!(
        r"
        UPDATE war SET opponent_name = $2
        WHERE id = $1
        ",
        id,
        opponent_name
    )
    .execute(executor)
    .await?;
    Ok(())
}

pub async fn delete_bans(executor: impl PgExecutor<'_>, war_id: Uuid) -> sqlx::Result<()> {
    sqlx::query!(
        r"
        DELETE FROM war_ban
        WHERE war_id = $1
        ",
        war_id
    )
    .execute(executor)
    .await?;
    Ok(())
}

/// Newest first.
pub async fn active_id(
    executor: impl PgExecutor<'_>,
    alliance_id: Uuid,
) -> sqlx::Result<Option<Uuid>> {
    sqlx::query_scalar!(
        r"
        SELECT id FROM war
        WHERE alliance_id = $1 AND status = 'ACTIVE' LIMIT 1
        ",
        alliance_id
    )
    .fetch_optional(executor)
    .await
}

pub async fn set_opponent_deaths(
    executor: impl PgExecutor<'_>,
    id: Uuid,
    deaths: Option<i32>,
) -> sqlx::Result<()> {
    sqlx::query!(
        r"
        UPDATE war SET opponent_deaths = $2
        WHERE id = $1
        ",
        id,
        deaths
    )
    .execute(executor)
    .await?;
    Ok(())
}

pub struct EloTier {
    pub elo: i32,
    pub tier: i32,
}

pub async fn alliance_elo_tier(
    executor: impl PgExecutor<'_>,
    alliance_id: Uuid,
) -> sqlx::Result<EloTier> {
    sqlx::query_as!(
        EloTier,
        r"
        SELECT
            elo,
            tier
        FROM alliance
        WHERE id = $1
        ",
        alliance_id
    )
    .fetch_one(executor)
    .await
}

pub async fn set_elo_change(
    executor: impl PgExecutor<'_>,
    id: Uuid,
    change: i32,
) -> sqlx::Result<()> {
    sqlx::query!(
        r"
        UPDATE war SET elo_change = $2
        WHERE id = $1
        ",
        id,
        change
    )
    .execute(executor)
    .await?;
    Ok(())
}

/// Ended, with its result and the alliance's tier at that moment.
pub async fn close(
    executor: impl PgExecutor<'_>,
    id: Uuid,
    win: bool,
    opponent_deaths: Option<i32>,
    tier: i32,
) -> sqlx::Result<()> {
    sqlx::query!(
        r"
        UPDATE war SET status = 'ENDED', win = $2, opponent_deaths = $3, tier = $4
        WHERE id = $1
        ",
        id,
        win,
        opponent_deaths,
        tier
    )
    .execute(executor)
    .await?;
    Ok(())
}

/// Placements with an attacker whose fight was not flagged as not done.
pub async fn fought_placements(
    executor: impl PgExecutor<'_>,
    war_id: Uuid,
) -> sqlx::Result<Vec<Uuid>> {
    sqlx::query_scalar!(
        r"
        SELECT id
        FROM war_defense_placement
        WHERE
            war_id = $1
            AND attacker_champion_user_id IS NOT NULL
            AND fight_status <> 'NOT_DONE'
        ORDER BY ctid
        ",
        war_id
    )
    .fetch_all(executor)
    .await
}

pub async fn mark_snapshotted(executor: impl PgExecutor<'_>, id: Uuid) -> sqlx::Result<()> {
    sqlx::query!(
        r"
        UPDATE war SET snapshotted_at = now()
        WHERE id = $1
        ",
        id
    )
    .execute(executor)
    .await?;
    Ok(())
}

/// Freeze the placement's fight as a knowledge-base record and attach the node's note to it.
pub async fn create_record(transaction: &mut PgConnection, placement_id: Uuid) -> sqlx::Result<()> {
    let record_id = Uuid::now_v7();
    sqlx::query!(
        r"
        INSERT INTO
            war_fight_record (id, created_at, war_defense_placement_id, rank, ascension)
        SELECT
            $1,
            now(),
            p.id,
            cu.rank,
            cu.ascension
        FROM war_defense_placement p
        JOIN champion_user cu ON cu.id = p.attacker_champion_user_id
        WHERE p.id = $2
        ",
        record_id,
        placement_id
    )
    .execute(&mut *transaction)
    .await?;
    sqlx::query!(
        r"
        UPDATE war_fight_note n SET war_fight_record_id = $1
        FROM war_defense_placement p
        WHERE p.id = $2 AND n.id = (
            SELECT n2.id FROM war_fight_note n2
            WHERE
                n2.war_id = p.war_id
                AND n2.battlegroup = p.battlegroup
                AND n2.node_number = p.node_number
            ORDER BY n2.ctid LIMIT 1
        )
        ",
        record_id,
        placement_id
    )
    .execute(&mut *transaction)
    .await?;
    Ok(())
}

/// The placement's record, its note detached first.
pub async fn drop_node_record(
    transaction: &mut PgConnection,
    placement_id: Uuid,
) -> sqlx::Result<()> {
    let record: Option<Uuid> = sqlx::query_scalar!(
        r"
        SELECT id FROM war_fight_record
        WHERE war_defense_placement_id = $1
        ",
        placement_id
    )
    .fetch_optional(&mut *transaction)
    .await?;
    if let Some(record) = record {
        sqlx::query!(
            r"
            UPDATE war_fight_note SET war_fight_record_id = NULL
            WHERE war_fight_record_id = $1
            ",
            record
        )
        .execute(&mut *transaction)
        .await?;
        sqlx::query!(
            r"
            DELETE FROM war_fight_record
            WHERE id = $1
            ",
            record
        )
        .execute(&mut *transaction)
        .await?;
    }
    Ok(())
}

pub struct PlacementFight {
    pub war_id: Uuid,
    pub attacker_champion_user_id: Option<Uuid>,
    pub fight_status: FightStatus,
}

pub async fn placement_fight(
    executor: impl PgExecutor<'_>,
    placement_id: Uuid,
) -> sqlx::Result<PlacementFight> {
    sqlx::query_as!(
        PlacementFight,
        r"
        SELECT
            war_id,
            attacker_champion_user_id,
            fight_status
        FROM war_defense_placement
        WHERE id = $1
        ",
        placement_id
    )
    .fetch_one(executor)
    .await
}

pub async fn snapshotted_at(
    executor: impl PgExecutor<'_>,
    id: Uuid,
) -> sqlx::Result<Option<Option<DateTime<Utc>>>> {
    sqlx::query_scalar!(
        r"
        SELECT snapshotted_at FROM war
        WHERE id = $1
        ",
        id
    )
    .fetch_optional(executor)
    .await
}

pub async fn has_record(executor: impl PgExecutor<'_>, placement_id: Uuid) -> sqlx::Result<bool> {
    sqlx::query_scalar!(
        r#"
        SELECT
            EXISTS(
                SELECT 1 FROM war_fight_record
                WHERE war_defense_placement_id = $1
            ) AS "value!"
        "#,
        placement_id
    )
    .fetch_one(executor)
    .await
}

/// The record takes the attacker's current rank and ascension again.
pub async fn refreeze_record(
    executor: impl PgExecutor<'_>,
    placement_id: Uuid,
) -> sqlx::Result<()> {
    sqlx::query!(
        r"
        UPDATE war_fight_record r SET rank = cu.rank, ascension = cu.ascension
        FROM war_defense_placement p
        JOIN champion_user cu ON cu.id = p.attacker_champion_user_id
        WHERE p.id = $1 AND r.war_defense_placement_id = p.id
        ",
        placement_id
    )
    .execute(executor)
    .await?;
    Ok(())
}

pub async fn find_placement(
    executor: impl PgExecutor<'_>,
    war_id: Uuid,
    battlegroup: i32,
    node: i32,
) -> sqlx::Result<Option<Placement>> {
    sqlx::query_as!(
        Placement,
        r"
        SELECT
            p.id,
            p.war_id,
            p.battlegroup,
            p.node_number,
            p.champion_id,
            p.stars,
            p.rank,
            p.ascension,
            p.placed_by_id,
            p.created_at,
            p.attacker_champion_user_id,
            p.assist_champion_user_id,
            p.ko_count,
            p.assist_ko_count,
            p.war_boost,
            p.has_defense_boost,
            p.has_power_boost,
            p.has_specials_boost,
            p.is_planning_error,
            p.fight_status
        FROM war_defense_placement p
        WHERE p.war_id = $1 AND p.battlegroup = $2 AND p.node_number = $3
        ",
        war_id,
        battlegroup,
        node
    )
    .fetch_optional(executor)
    .await
}

pub async fn fighters(executor: impl PgExecutor<'_>, ids: &[Uuid]) -> sqlx::Result<Vec<Fighter>> {
    sqlx::query_as!(
        Fighter,
        r"
        SELECT
            cu.id AS cu_id,
            cu.champion_id,
            cu.game_account_id,
            g.game_pseudo AS pseudo,
            g.alliance_id,
            g.alliance_group,
            c.name AS champion_name,
            c.champion_class,
            c.image_url,
            cu.stars,
            cu.rank,
            cu.ascension,
            cu.attack_preference
        FROM champion_user cu
        JOIN game_account g ON g.id = cu.game_account_id
        JOIN champion c ON c.id = cu.champion_id
        WHERE cu.id = ANY($1)
        ",
        ids
    )
    .fetch_all(executor)
    .await
}

pub async fn champions(executor: impl PgExecutor<'_>, ids: &[Uuid]) -> sqlx::Result<Vec<Champion>> {
    sqlx::query_as!(
        Champion,
        r"
        SELECT
            c.id,
            c.name,
            c.champion_class,
            c.image_url,
            c.is_7_stars_available,
            c.is_ascendable,
            c.has_prefight,
            c.alias
        FROM champion c
        WHERE c.id = ANY($1)
        ",
        ids
    )
    .fetch_all(executor)
    .await
}

pub async fn placement(executor: impl PgExecutor<'_>, id: Uuid) -> sqlx::Result<Placement> {
    sqlx::query_as!(
        Placement,
        r"
        SELECT
            p.id,
            p.war_id,
            p.battlegroup,
            p.node_number,
            p.champion_id,
            p.stars,
            p.rank,
            p.ascension,
            p.placed_by_id,
            p.created_at,
            p.attacker_champion_user_id,
            p.assist_champion_user_id,
            p.ko_count,
            p.assist_ko_count,
            p.war_boost,
            p.has_defense_boost,
            p.has_power_boost,
            p.has_specials_boost,
            p.is_planning_error,
            p.fight_status
        FROM war_defense_placement p
        WHERE p.id = $1
        ",
        id
    )
    .fetch_one(executor)
    .await
}

/// Heap order.
pub async fn placements_of_bg(
    executor: impl PgExecutor<'_>,
    war_id: Uuid,
    battlegroup: i32,
) -> sqlx::Result<Vec<Placement>> {
    sqlx::query_as!(
        Placement,
        r"
        SELECT
            p.id,
            p.war_id,
            p.battlegroup,
            p.node_number,
            p.champion_id,
            p.stars,
            p.rank,
            p.ascension,
            p.placed_by_id,
            p.created_at,
            p.attacker_champion_user_id,
            p.assist_champion_user_id,
            p.ko_count,
            p.assist_ko_count,
            p.war_boost,
            p.has_defense_boost,
            p.has_power_boost,
            p.has_specials_boost,
            p.is_planning_error,
            p.fight_status
        FROM war_defense_placement p
        WHERE p.war_id = $1 AND p.battlegroup = $2
        ORDER BY p.ctid
        ",
        war_id,
        battlegroup
    )
    .fetch_all(executor)
    .await
}

pub struct NoteSummary {
    pub id: Uuid,
    pub node_number: i32,
    pub content: String,
    pub reports: i64,
}

pub async fn bg_notes(
    executor: impl PgExecutor<'_>,
    war_id: Uuid,
    battlegroup: i32,
) -> sqlx::Result<Vec<NoteSummary>> {
    sqlx::query_as!(
        NoteSummary,
        r#"
        SELECT
            n.id,
            n.node_number,
            n.content,
            (
                SELECT count(*) FROM note_report r
                WHERE r.note_id = n.id AND r.status = 'PENDING'
            ) AS "reports!"
        FROM war_fight_note n
        WHERE n.war_id = $1 AND n.battlegroup = $2 AND n.deleted_at IS NULL
        ORDER BY n.ctid
        "#,
        war_id,
        battlegroup
    )
    .fetch_all(executor)
    .await
}

pub struct BattlegroupProgress {
    pub battlegroup: i32,
    pub fought: i64,
    pub kos: i64,
}

pub async fn progress(
    executor: impl PgExecutor<'_>,
    war_id: Uuid,
) -> sqlx::Result<Vec<BattlegroupProgress>> {
    sqlx::query_as!(
        BattlegroupProgress,
        r#"
        SELECT
            battlegroup,
            COALESCE(
                SUM(CASE WHEN fight_status <> 'PENDING' THEN 1 ELSE 0 END), 0
            )::bigint AS "fought!",
            COALESCE(SUM(ko_count + assist_ko_count), 0)::bigint AS "kos!"
        FROM war_defense_placement
        WHERE war_id = $1
        GROUP BY battlegroup
        "#,
        war_id
    )
    .fetch_all(executor)
    .await
}

pub async fn mark_ready(
    executor: impl PgExecutor<'_>,
    war_id: Uuid,
    battlegroup: i32,
) -> sqlx::Result<()> {
    sqlx::query!(
        r"
        INSERT INTO war_ready_battlegroup (id, war_id, battlegroup)
        SELECT
            $1,
            $2,
            $3
        WHERE NOT EXISTS (
            SELECT 1 FROM war_ready_battlegroup
            WHERE war_id = $2 AND battlegroup = $3
        )
        ",
        Uuid::now_v7(),
        war_id,
        battlegroup
    )
    .execute(executor)
    .await?;
    Ok(())
}

pub async fn unmark_ready(
    executor: impl PgExecutor<'_>,
    war_id: Uuid,
    battlegroup: i32,
) -> sqlx::Result<()> {
    sqlx::query!(
        r"
        DELETE FROM war_ready_battlegroup
        WHERE war_id = $1 AND battlegroup = $2
        ",
        war_id,
        battlegroup
    )
    .execute(executor)
    .await?;
    Ok(())
}

/// Prefights aimed at the node and, when the attacker holds no other node, its synergy rows.
pub async fn cleanup_attacker_associations(
    transaction: &mut PgConnection,
    war_id: Uuid,
    battlegroup: i32,
    node: Option<i32>,
    attacker: Option<Uuid>,
) -> sqlx::Result<()> {
    if let Some(cu) = attacker {
        let still: bool = sqlx::query_scalar!(
            r#"
            SELECT
                EXISTS(
                    SELECT 1 FROM war_defense_placement
                    WHERE
                        war_id = $1 AND battlegroup = $2 AND attacker_champion_user_id = $3
                ) AS "value!"
            "#,
            war_id,
            battlegroup,
            cu
        )
        .fetch_one(&mut *transaction)
        .await?;
        if !still {
            sqlx::query!(
                r"
                DELETE FROM war_synergy_attacker
                WHERE
                    war_id = $1
                    AND battlegroup = $2
                    AND (champion_user_id = $3 OR target_champion_user_id = $3)
                ",
                war_id,
                battlegroup,
                cu
            )
            .execute(&mut *transaction)
            .await?;
        }
    }
    if let Some(node) = node {
        sqlx::query!(
            r"
            DELETE FROM war_prefight_attacker
            WHERE war_id = $1 AND battlegroup = $2 AND target_node_number = $3
            ",
            war_id,
            battlegroup,
            node
        )
        .execute(&mut *transaction)
        .await?;
    }
    Ok(())
}

/// Same champion on the node: new rarity, ascension and author.
pub async fn restate_defender(
    executor: impl PgExecutor<'_>,
    id: Uuid,
    body: &WarPlacementCreateRequest,
    placed_by: Uuid,
) -> sqlx::Result<()> {
    sqlx::query!(
        r"
        UPDATE war_defense_placement SET
            stars = $2, rank = $3, ascension = $4, placed_by_id = $5
        WHERE id = $1
        ",
        id,
        body.stars,
        body.rank,
        body.ascension,
        placed_by
    )
    .execute(executor)
    .await?;
    Ok(())
}

pub async fn delete_placement(executor: impl PgExecutor<'_>, id: Uuid) -> sqlx::Result<()> {
    sqlx::query!(
        r"
        DELETE FROM war_defense_placement
        WHERE id = $1
        ",
        id
    )
    .execute(executor)
    .await?;
    Ok(())
}

/// A fresh defender, no fight yet.
pub async fn insert_defender(
    executor: impl PgExecutor<'_>,
    id: Uuid,
    (war_id, battlegroup): (Uuid, i32),
    body: &WarPlacementCreateRequest,
    placed_by: Uuid,
) -> sqlx::Result<()> {
    sqlx::query!(
        r"
        INSERT INTO
            war_defense_placement (
                id,
                created_at,
                war_id,
                battlegroup,
                node_number,
                champion_id,
                stars,
                rank,
                ascension,
                placed_by_id,
                ko_count,
                assist_ko_count,
                has_defense_boost,
                has_power_boost,
                has_specials_boost,
                is_planning_error,
                fight_status
            )
        VALUES
            (
                $1,
                now(),
                $2,
                $3,
                $4,
                $5,
                $6,
                $7,
                $8,
                $9,
                0,
                0,
                false,
                false,
                false,
                false,
                'PENDING'
            )
        ",
        id,
        war_id,
        battlegroup,
        body.node_number,
        body.champion_id,
        body.stars,
        body.rank,
        body.ascension,
        placed_by
    )
    .execute(executor)
    .await?;
    Ok(())
}

/// Every defender of the battlegroup, with its synergies and prefights; how many defenders went.
pub async fn clear_bg(
    transaction: &mut PgConnection,
    war_id: Uuid,
    battlegroup: i32,
) -> sqlx::Result<u64> {
    let deleted = sqlx::query!(
        r"
        DELETE FROM war_defense_placement
        WHERE war_id = $1 AND battlegroup = $2
        ",
        war_id,
        battlegroup
    )
    .execute(&mut *transaction)
    .await?
    .rows_affected();
    sqlx::query!(
        r"
        DELETE FROM war_synergy_attacker
        WHERE war_id = $1 AND battlegroup = $2
        ",
        war_id,
        battlegroup
    )
    .execute(&mut *transaction)
    .await?;
    sqlx::query!(
        r"
        DELETE FROM war_prefight_attacker
        WHERE war_id = $1 AND battlegroup = $2
        ",
        war_id,
        battlegroup
    )
    .execute(&mut *transaction)
    .await?;
    Ok(deleted)
}

pub struct UnfinishedAttack {
    pub id: Uuid,
    pub node_number: i32,
    pub attacker_champion_user_id: Uuid,
}

pub async fn unfinished_attacks(
    executor: impl PgExecutor<'_>,
    war_id: Uuid,
    battlegroup: i32,
) -> sqlx::Result<Vec<UnfinishedAttack>> {
    sqlx::query_as!(
        UnfinishedAttack,
        r#"
        SELECT
            id,
            node_number,
            attacker_champion_user_id AS "attacker_champion_user_id!"
        FROM war_defense_placement
        WHERE
            war_id = $1
            AND battlegroup = $2
            AND attacker_champion_user_id IS NOT NULL
            AND fight_status <> 'COMPLETED'
        "#,
        war_id,
        battlegroup
    )
    .fetch_all(executor)
    .await
}

/// No attacker, no assist, no KO, no boost.
pub async fn detach_attacks(executor: impl PgExecutor<'_>, ids: &[Uuid]) -> sqlx::Result<()> {
    sqlx::query!(
        r"
        UPDATE war_defense_placement SET
            attacker_champion_user_id = NULL,
            assist_champion_user_id = NULL,
            ko_count = 0,
            assist_ko_count = 0,
            war_boost = NULL,
            has_defense_boost = FALSE,
            has_power_boost = FALSE,
            has_specials_boost = FALSE
        WHERE id = ANY($1)
        ",
        ids
    )
    .execute(executor)
    .await?;
    Ok(())
}

pub async fn delete_prefights_on(
    executor: impl PgExecutor<'_>,
    war_id: Uuid,
    battlegroup: i32,
    nodes: &[i32],
) -> sqlx::Result<()> {
    sqlx::query!(
        r"
        DELETE FROM war_prefight_attacker
        WHERE war_id = $1 AND battlegroup = $2 AND target_node_number = ANY($3)
        ",
        war_id,
        battlegroup,
        nodes
    )
    .execute(executor)
    .await?;
    Ok(())
}
