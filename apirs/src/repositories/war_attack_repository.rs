//! SQL of war attacks: attackers, assists, boosts, KOs, synergies and prefights.

use chrono::{DateTime, Utc};
use sqlx::PgExecutor;
use uuid::Uuid;

use crate::models::game_account_model::AccountPseudo;

use crate::dto::war_dto::WarBoostUpdateRequest;
use crate::enums::game::{AttackPreference, FightStatus, SeasonFormat};

/// A node a player takes part in.
pub struct AccountNode {
    pub game_account_id: Uuid,
    pub node_number: i32,
}

pub async fn attacked_nodes(
    executor: impl PgExecutor<'_>,
    war_id: Uuid,
    battlegroup: i32,
) -> sqlx::Result<Vec<AccountNode>> {
    sqlx::query_as!(
        AccountNode,
        r"
        SELECT
            cu.game_account_id,
            p.node_number
        FROM war_defense_placement p
        JOIN champion_user cu ON cu.id = p.attacker_champion_user_id
        WHERE p.war_id = $1 AND p.battlegroup = $2
        ",
        war_id,
        battlegroup
    )
    .fetch_all(executor)
    .await
}

/// Nodes each player attacks, assists or sends a prefight to.
pub async fn provided_nodes(
    executor: impl PgExecutor<'_>,
    war_id: Uuid,
    battlegroup: i32,
) -> sqlx::Result<Vec<AccountNode>> {
    sqlx::query_as!(
        AccountNode,
        r#"
        SELECT
            cu.game_account_id AS "game_account_id!",
            p.node_number AS "node_number!"
        FROM war_defense_placement p
        JOIN
            champion_user cu
            ON cu.id IN (p.attacker_champion_user_id, p.assist_champion_user_id)
        WHERE p.war_id = $1 AND p.battlegroup = $2
        UNION
        SELECT
            game_account_id,
            target_node_number
        FROM war_prefight_attacker
        WHERE war_id = $1 AND battlegroup = $2
        "#,
        war_id,
        battlegroup
    )
    .fetch_all(executor)
    .await
}

pub struct Attack {
    pub game_account_id: Uuid,
    pub attacker_champion_user_id: Uuid,
    pub node_number: i32,
}

pub async fn attacks(
    executor: impl PgExecutor<'_>,
    war_id: Uuid,
    bg: i32,
) -> sqlx::Result<Vec<Attack>> {
    sqlx::query_as!(
        Attack,
        r#"
        SELECT
            cu.game_account_id,
            p.attacker_champion_user_id AS "attacker_champion_user_id!",
            p.node_number
        FROM war_defense_placement p
        JOIN champion_user cu ON cu.id = p.attacker_champion_user_id
        WHERE p.war_id = $1 AND p.battlegroup = $2
        "#,
        war_id,
        bg
    )
    .fetch_all(executor)
    .await
}

pub async fn synergy_slots(
    executor: impl PgExecutor<'_>,
    war_id: Uuid,
    bg: i32,
) -> sqlx::Result<Vec<Slot>> {
    sqlx::query_as!(
        Slot,
        r#"
        SELECT
            game_account_id,
            COALESCE(champion_user_id, champion_id) AS "slot!"
        FROM war_synergy_attacker
        WHERE war_id = $1 AND battlegroup = $2
        "#,
        war_id,
        bg
    )
    .fetch_all(executor)
    .await
}

pub struct Slot {
    pub game_account_id: Uuid,
    /// The copy, or the champion when none was recorded.
    pub slot: Uuid,
}

pub async fn prefight_slots(
    executor: impl PgExecutor<'_>,
    war_id: Uuid,
    bg: i32,
) -> sqlx::Result<Vec<Slot>> {
    sqlx::query_as!(
        Slot,
        r#"
        SELECT
            game_account_id,
            COALESCE(champion_user_id, champion_id) AS "slot!"
        FROM war_prefight_attacker
        WHERE war_id = $1 AND battlegroup = $2
        "#,
        war_id,
        bg
    )
    .fetch_all(executor)
    .await
}

/// Roster entries on the battlegroup's active defense plan.
pub async fn defender_ids(
    executor: impl PgExecutor<'_>,
    alliance_id: Uuid,
    format: SeasonFormat,
    bg: i32,
) -> sqlx::Result<Vec<Uuid>> {
    sqlx::query_scalar!(
        r#"
        SELECT n.champion_user_id AS "champion_user_id!"
        FROM defense_plan_node n
        JOIN defense_active_plan a ON a.plan_id = n.plan_id
        WHERE
            a.alliance_id = $1
            AND a.format = $2
            AND a.battlegroup = $3
            AND n.champion_user_id IS NOT NULL
        "#,
        alliance_id,
        format,
        bg
    )
    .fetch_all(executor)
    .await
}

/// A roster copy with its player's alliance slot and its champion's prefight ability.
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct RosterCopy {
    pub id: Uuid,
    pub champion_id: Uuid,
    pub game_account_id: Uuid,
    pub user_id: Uuid,
    pub alliance_id: Option<Uuid>,
    pub alliance_group: Option<i32>,
    pub has_prefight: bool,
}

pub async fn copy(executor: impl PgExecutor<'_>, id: Uuid) -> sqlx::Result<Option<RosterCopy>> {
    sqlx::query_as!(
        RosterCopy,
        r"
        SELECT
            cu.id,
            cu.champion_id,
            cu.game_account_id,
            g.user_id,
            g.alliance_id,
            g.alliance_group,
            c.has_prefight
        FROM champion_user cu
        JOIN game_account g ON g.id = cu.game_account_id
        JOIN champion c ON c.id = cu.champion_id
        WHERE cu.id = $1
        ",
        id
    )
    .fetch_optional(executor)
    .await
}

/// The account's copies of a champion.
pub async fn copies_of(
    executor: impl PgExecutor<'_>,
    account: Uuid,
    champion_id: Uuid,
) -> sqlx::Result<Vec<Uuid>> {
    sqlx::query_scalar!(
        r"
        SELECT id FROM champion_user
        WHERE game_account_id = $1 AND champion_id = $2
        ",
        account,
        champion_id
    )
    .fetch_all(executor)
    .await
}

pub async fn bg_members(
    executor: impl PgExecutor<'_>,
    alliance_id: Uuid,
    bg: i32,
    only: Option<Uuid>,
) -> sqlx::Result<Vec<AccountPseudo>> {
    sqlx::query_as!(
        AccountPseudo,
        r"
        SELECT
            id,
            game_pseudo
        FROM game_account
        WHERE alliance_id = $1 AND alliance_group = $2 AND ($3::uuid IS NULL OR id = $3)
        ORDER BY ctid
        ",
        alliance_id,
        bg,
        only
    )
    .fetch_all(executor)
    .await
}

/// A member's roster copy as the attacker picker shows it.
#[derive(sqlx::FromRow)]
pub struct AttackerCopy {
    pub id: Uuid,
    pub game_account_id: Uuid,
    pub champion_id: Uuid,
    pub name: String,
    pub alias: Option<String>,
    pub champion_class: String,
    pub image_url: Option<String>,
    pub stars: i32,
    pub rank: i32,
    pub ascension: i32,
    pub signature: i32,
    pub attack_preference: AttackPreference,
}

pub async fn attacker_copies(
    executor: impl PgExecutor<'_>,
    ids: &[Uuid],
) -> sqlx::Result<Vec<AttackerCopy>> {
    sqlx::query_as!(
        AttackerCopy,
        r"
        SELECT
            cu.id,
            cu.game_account_id,
            cu.champion_id,
            c.name,
            c.alias,
            c.champion_class,
            c.image_url,
            cu.stars,
            cu.rank,
            cu.ascension,
            cu.signature,
            cu.attack_preference
        FROM champion_user cu
        JOIN champion c ON c.id = cu.champion_id
        WHERE cu.game_account_id = ANY($1)
        ORDER BY cu.ctid
        ",
        ids
    )
    .fetch_all(executor)
    .await
}

/// A battlegroup member's copy of a prefight champion not banned in the war.
#[derive(sqlx::FromRow)]
pub struct PrefightCopy {
    pub id: Uuid,
    pub game_account_id: Uuid,
    pub game_pseudo: String,
    pub champion_id: Uuid,
    pub name: String,
    pub champion_class: String,
    pub alias: Option<String>,
    pub image_url: Option<String>,
    pub stars: i32,
    pub rank: i32,
    pub ascension: i32,
    pub attack_preference: AttackPreference,
}

pub async fn prefight_copies(
    executor: impl PgExecutor<'_>,
    alliance_id: Uuid,
    bg: i32,
    banned: &[Uuid],
) -> sqlx::Result<Vec<PrefightCopy>> {
    sqlx::query_as!(
        PrefightCopy,
        r"
        SELECT
            cu.id,
            cu.game_account_id,
            g.game_pseudo,
            cu.champion_id,
            c.name,
            c.champion_class,
            c.alias,
            c.image_url,
            cu.stars,
            cu.rank,
            cu.ascension,
            cu.attack_preference
        FROM champion_user cu
        JOIN game_account g ON g.id = cu.game_account_id
        JOIN champion c ON c.id = cu.champion_id
        WHERE
            g.alliance_id = $1
            AND g.alliance_group = $2
            AND c.has_prefight
            AND NOT (cu.champion_id = ANY($3))
        ORDER BY cu.ctid
        ",
        alliance_id,
        bg,
        banned
    )
    .fetch_all(executor)
    .await
}

pub async fn set_attacker(
    executor: impl PgExecutor<'_>,
    placement_id: Uuid,
    cu_id: Uuid,
) -> sqlx::Result<()> {
    sqlx::query!(
        r"
        UPDATE war_defense_placement SET attacker_champion_user_id = $2
        WHERE id = $1
        ",
        placement_id,
        cu_id
    )
    .execute(executor)
    .await?;
    Ok(())
}

/// No attacker, no assist, no KO, no boost.
pub async fn clear_attack(executor: impl PgExecutor<'_>, placement_id: Uuid) -> sqlx::Result<()> {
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
        WHERE id = $1
        ",
        placement_id
    )
    .execute(executor)
    .await?;
    Ok(())
}

pub async fn set_boosts(
    executor: impl PgExecutor<'_>,
    placement_id: Uuid,
    body: &WarBoostUpdateRequest,
) -> sqlx::Result<()> {
    sqlx::query!(
        r"
        UPDATE war_defense_placement SET
            war_boost = $2,
            has_defense_boost = $3,
            has_power_boost = $4,
            has_specials_boost = $5
        WHERE id = $1
        ",
        placement_id,
        body.war_boost,
        body.has_defense_boost,
        body.has_power_boost,
        body.has_specials_boost
    )
    .execute(executor)
    .await?;
    Ok(())
}

pub async fn set_ko(
    executor: impl PgExecutor<'_>,
    placement_id: Uuid,
    ko: i32,
) -> sqlx::Result<()> {
    sqlx::query!(
        r"
        UPDATE war_defense_placement SET ko_count = $2
        WHERE id = $1
        ",
        placement_id,
        ko
    )
    .execute(executor)
    .await?;
    Ok(())
}

pub async fn set_assist_ko(
    executor: impl PgExecutor<'_>,
    placement_id: Uuid,
    ko: i32,
) -> sqlx::Result<()> {
    sqlx::query!(
        r"
        UPDATE war_defense_placement SET assist_ko_count = $2
        WHERE id = $1
        ",
        placement_id,
        ko
    )
    .execute(executor)
    .await?;
    Ok(())
}

pub async fn set_fight_status(
    executor: impl PgExecutor<'_>,
    placement_id: Uuid,
    status: FightStatus,
) -> sqlx::Result<()> {
    sqlx::query!(
        r"
        UPDATE war_defense_placement SET fight_status = $2
        WHERE id = $1
        ",
        placement_id,
        status
    )
    .execute(executor)
    .await?;
    Ok(())
}

pub async fn toggle_planning_error(
    executor: impl PgExecutor<'_>,
    placement_id: Uuid,
) -> sqlx::Result<()> {
    sqlx::query!(
        r"
        UPDATE war_defense_placement SET is_planning_error = NOT is_planning_error
        WHERE id = $1
        ",
        placement_id
    )
    .execute(executor)
    .await?;
    Ok(())
}

/// The account owning a roster copy.
pub async fn copy_owner(executor: impl PgExecutor<'_>, cu_id: Uuid) -> sqlx::Result<Option<Uuid>> {
    sqlx::query_scalar!(
        r"
        SELECT game_account_id FROM champion_user
        WHERE id = $1
        ",
        cu_id
    )
    .fetch_optional(executor)
    .await
}

/// A new assistor starts at zero KO; the same one keeps its count.
pub async fn set_assist(
    executor: impl PgExecutor<'_>,
    placement_id: Uuid,
    cu_id: Uuid,
) -> sqlx::Result<()> {
    sqlx::query!(
        r"
        UPDATE war_defense_placement SET
            assist_ko_count
            = CASE
                WHEN assist_champion_user_id IS DISTINCT FROM $2 THEN 0 ELSE
                    assist_ko_count
            END,
            assist_champion_user_id = $2
        WHERE id = $1
        ",
        placement_id,
        cu_id
    )
    .execute(executor)
    .await?;
    Ok(())
}

pub async fn clear_assist(executor: impl PgExecutor<'_>, placement_id: Uuid) -> sqlx::Result<()> {
    sqlx::query!(
        r"
        UPDATE war_defense_placement SET
            assist_champion_user_id = NULL, assist_ko_count = 0
        WHERE id = $1
        ",
        placement_id
    )
    .execute(executor)
    .await?;
    Ok(())
}

/// A synergy provider or a prefight, with its player, champion and roster copy.
#[derive(Debug, sqlx::FromRow)]
pub struct Entry {
    pub id: Uuid,
    pub war_id: Uuid,
    pub battlegroup: i32,
    pub game_account_id: Uuid,
    pub game_pseudo: String,
    pub champion_user_id: Option<Uuid>,
    pub champion_id: Uuid,
    pub champion_name: String,
    pub champion_class: String,
    pub image_url: Option<String>,
    pub stars: Option<i32>,
    pub rank: Option<i32>,
    pub ascension: Option<i32>,
    pub created_at: DateTime<Utc>,
    pub target_champion_user_id: Option<Uuid>,
    pub target_champion_name: Option<String>,
    pub target_node_number: Option<i32>,
}

pub struct OwnedCopy {
    pub id: Uuid,
    pub game_account_id: Uuid,
    pub champion_id: Uuid,
}

pub async fn copies_among(
    executor: impl PgExecutor<'_>,
    accounts: &[Uuid],
    champions: &[Uuid],
) -> sqlx::Result<Vec<OwnedCopy>> {
    sqlx::query_as!(
        OwnedCopy,
        r"
        SELECT
            id,
            game_account_id,
            champion_id
        FROM champion_user
        WHERE game_account_id = ANY($1) AND champion_id = ANY($2)
        ORDER BY ctid
        ",
        accounts,
        champions
    )
    .fetch_all(executor)
    .await
}

pub async fn synergies(
    executor: impl PgExecutor<'_>,
    war_id: Uuid,
    bg: i32,
) -> sqlx::Result<Vec<Entry>> {
    sqlx::query_as!(
        Entry,
        r#"
        SELECT
            s.id,
            s.war_id,
            s.battlegroup,
            s.game_account_id,
            g.game_pseudo,
            s.champion_user_id,
            s.champion_id,
            c.name AS champion_name,
            c.champion_class,
            c.image_url,
            cu.stars AS "stars?",
            cu.rank AS "rank?",
            cu.ascension AS "ascension?",
            s.created_at,
            s.target_champion_user_id AS "target_champion_user_id?",
            tc.name AS "target_champion_name?",
            NULL::int AS "target_node_number?"
        FROM war_synergy_attacker s
        JOIN game_account g ON g.id = s.game_account_id
        JOIN champion c ON c.id = s.champion_id
        LEFT JOIN champion_user cu ON cu.id = s.champion_user_id
        JOIN champion_user t ON t.id = s.target_champion_user_id
        JOIN champion tc ON tc.id = t.champion_id
        WHERE s.war_id = $1 AND s.battlegroup = $2
        ORDER BY s.ctid
        "#,
        war_id,
        bg
    )
    .fetch_all(executor)
    .await
}

pub async fn prefights(
    executor: impl PgExecutor<'_>,
    war_id: Uuid,
    bg: i32,
) -> sqlx::Result<Vec<Entry>> {
    sqlx::query_as!(
        Entry,
        r#"
        SELECT
            s.id,
            s.war_id,
            s.battlegroup,
            s.game_account_id,
            g.game_pseudo,
            s.champion_user_id,
            s.champion_id,
            c.name AS champion_name,
            c.champion_class,
            c.image_url,
            cu.stars AS "stars?",
            cu.rank AS "rank?",
            cu.ascension AS "ascension?",
            s.created_at,
            NULL::uuid AS "target_champion_user_id?",
            NULL::text AS "target_champion_name?",
            s.target_node_number AS "target_node_number?"
        FROM war_prefight_attacker s
        JOIN game_account g ON g.id = s.game_account_id
        JOIN champion c ON c.id = s.champion_id
        LEFT JOIN champion_user cu ON cu.id = s.champion_user_id
        WHERE s.war_id = $1 AND s.battlegroup = $2
        ORDER BY s.ctid
        "#,
        war_id,
        bg
    )
    .fetch_all(executor)
    .await
}

/// Zero or one row.
pub async fn synergy(executor: impl PgExecutor<'_>, id: Uuid) -> sqlx::Result<Vec<Entry>> {
    sqlx::query_as!(
        Entry,
        r#"
        SELECT
            s.id,
            s.war_id,
            s.battlegroup,
            s.game_account_id,
            g.game_pseudo,
            s.champion_user_id,
            s.champion_id,
            c.name AS champion_name,
            c.champion_class,
            c.image_url,
            cu.stars AS "stars?",
            cu.rank AS "rank?",
            cu.ascension AS "ascension?",
            s.created_at,
            s.target_champion_user_id AS "target_champion_user_id?",
            tc.name AS "target_champion_name?",
            NULL::int AS "target_node_number?"
        FROM war_synergy_attacker s
        JOIN game_account g ON g.id = s.game_account_id
        JOIN champion c ON c.id = s.champion_id
        LEFT JOIN champion_user cu ON cu.id = s.champion_user_id
        JOIN champion_user t ON t.id = s.target_champion_user_id
        JOIN champion tc ON tc.id = t.champion_id
        WHERE s.id = $1
        "#,
        id
    )
    .fetch_all(executor)
    .await
}

/// Zero or one row.
pub async fn prefight(executor: impl PgExecutor<'_>, id: Uuid) -> sqlx::Result<Vec<Entry>> {
    sqlx::query_as!(
        Entry,
        r#"
        SELECT
            s.id,
            s.war_id,
            s.battlegroup,
            s.game_account_id,
            g.game_pseudo,
            s.champion_user_id,
            s.champion_id,
            c.name AS champion_name,
            c.champion_class,
            c.image_url,
            cu.stars AS "stars?",
            cu.rank AS "rank?",
            cu.ascension AS "ascension?",
            s.created_at,
            NULL::uuid AS "target_champion_user_id?",
            NULL::text AS "target_champion_name?",
            s.target_node_number AS "target_node_number?"
        FROM war_prefight_attacker s
        JOIN game_account g ON g.id = s.game_account_id
        JOIN champion c ON c.id = s.champion_id
        LEFT JOIN champion_user cu ON cu.id = s.champion_user_id
        WHERE s.id = $1
        "#,
        id
    )
    .fetch_all(executor)
    .await
}

pub async fn attacks_a_node(
    executor: impl PgExecutor<'_>,
    war_id: Uuid,
    bg: i32,
    cu_id: Uuid,
) -> sqlx::Result<bool> {
    sqlx::query_scalar!(
        r#"
        SELECT
            EXISTS(
                SELECT 1 FROM war_defense_placement
                WHERE
                    war_id = $1 AND battlegroup = $2 AND attacker_champion_user_id = $3
            ) AS "value!"
        "#,
        war_id,
        bg,
        cu_id
    )
    .fetch_one(executor)
    .await
}

pub async fn insert_synergy(
    executor: impl PgExecutor<'_>,
    id: Uuid,
    (war_id, bg): (Uuid, i32),
    account: Uuid,
    (champion_user_id, champion_id): (Option<Uuid>, Uuid),
    target: Uuid,
) -> sqlx::Result<()> {
    sqlx::query!(
        r"
        INSERT INTO
            war_synergy_attacker (
                id,
                created_at,
                war_id,
                battlegroup,
                game_account_id,
                champion_user_id,
                champion_id,
                target_champion_user_id
            )
        VALUES ($1, now(), $2, $3, $4, $5, $6, $7)
        ",
        id,
        war_id,
        bg,
        account,
        champion_user_id,
        champion_id,
        target
    )
    .execute(executor)
    .await?;
    Ok(())
}

/// True if the row was there.
pub async fn delete_synergy(
    executor: impl PgExecutor<'_>,
    id: Uuid,
    war_id: Uuid,
    bg: i32,
) -> sqlx::Result<bool> {
    sqlx::query!(
        r"
        DELETE FROM war_synergy_attacker
        WHERE id = $1 AND war_id = $2 AND battlegroup = $3
        ",
        id,
        war_id,
        bg
    )
    .execute(executor)
    .await
    .map(|r| r.rows_affected() > 0)
}

pub async fn insert_prefight(
    executor: impl PgExecutor<'_>,
    id: Uuid,
    (war_id, bg): (Uuid, i32),
    account: Uuid,
    (champion_user_id, champion_id): (Option<Uuid>, Uuid),
    target_node: i32,
) -> sqlx::Result<()> {
    sqlx::query!(
        r"
        INSERT INTO
            war_prefight_attacker (
                id,
                created_at,
                war_id,
                battlegroup,
                game_account_id,
                champion_user_id,
                champion_id,
                target_node_number
            )
        VALUES ($1, now(), $2, $3, $4, $5, $6, $7)
        ",
        id,
        war_id,
        bg,
        account,
        champion_user_id,
        champion_id,
        target_node
    )
    .execute(executor)
    .await?;
    Ok(())
}

/// True if the row was there.
pub async fn delete_prefight(
    executor: impl PgExecutor<'_>,
    id: Uuid,
    war_id: Uuid,
    bg: i32,
) -> sqlx::Result<bool> {
    sqlx::query!(
        r"
        DELETE FROM war_prefight_attacker
        WHERE id = $1 AND war_id = $2 AND battlegroup = $3
        ",
        id,
        war_id,
        bg
    )
    .execute(executor)
    .await
    .map(|r| r.rows_affected() > 0)
}
