//! SQL of game accounts and their masteries.

use chrono::{DateTime, Utc};
use sqlx::PgExecutor;
use uuid::Uuid;

use crate::models::game_account_model::{GameAccount, Mastery};

/// The owner, deleted accounts included.
pub async fn owner_of(
    executor: impl PgExecutor<'_>,
    game_account_id: Uuid,
) -> sqlx::Result<Option<Uuid>> {
    sqlx::query_scalar!(
        r"
        SELECT user_id FROM game_account
        WHERE id = $1
        ",
        game_account_id
    )
    .fetch_optional(executor)
    .await
}

/// Deleted accounts included.
pub async fn find(executor: impl PgExecutor<'_>, id: Uuid) -> sqlx::Result<Option<GameAccount>> {
    sqlx::query_as!(
        GameAccount,
        r"
        SELECT
            id,
            user_id,
            alliance_id,
            alliance_group,
            game_pseudo,
            is_primary,
            created_at,
            deleted_at
        FROM game_account
        WHERE id = $1
        ",
        id
    )
    .fetch_optional(executor)
    .await
}

/// Live accounts of a user (no particular order).
pub async fn live_of_user(
    executor: impl PgExecutor<'_>,
    user_id: Uuid,
) -> sqlx::Result<Vec<GameAccount>> {
    sqlx::query_as!(
        GameAccount,
        r"
        SELECT
            id,
            user_id,
            alliance_id,
            alliance_group,
            game_pseudo,
            is_primary,
            created_at,
            deleted_at
        FROM game_account
        WHERE user_id = $1 AND deleted_at IS NULL
        ORDER BY created_at, id
        ",
        user_id
    )
    .fetch_all(executor)
    .await
}

/// `deleted_at` of the user's accounts that still hold a slot (live, or deleted after `cutoff`), locked.
pub async fn lock_slots(
    executor: impl PgExecutor<'_>,
    user_id: Uuid,
    cutoff: DateTime<Utc>,
) -> sqlx::Result<Vec<Option<DateTime<Utc>>>> {
    sqlx::query_scalar!(
        r"
        SELECT deleted_at
        FROM game_account
        WHERE user_id = $1 AND (deleted_at IS NULL OR deleted_at > $2) FOR UPDATE
        ",
        user_id,
        cutoff
    )
    .fetch_all(executor)
    .await
}

pub async fn insert(
    executor: impl PgExecutor<'_>,
    user_id: Uuid,
    game_pseudo: &str,
    is_primary: bool,
) -> sqlx::Result<GameAccount> {
    sqlx::query_as!(
        GameAccount,
        r"
        INSERT INTO
            game_account (id, user_id, game_pseudo, is_primary, created_at)
        VALUES ($1, $2, $3, $4, now()) RETURNING
            id,
            user_id,
            alliance_id,
            alliance_group,
            game_pseudo,
            is_primary,
            created_at,
            deleted_at
        ",
        Uuid::now_v7(),
        user_id,
        game_pseudo,
        is_primary
    )
    .fetch_one(executor)
    .await
}

/// Clears the flag on the user's deleted accounts too.
pub async fn unset_other_primaries(
    executor: impl PgExecutor<'_>,
    user_id: Uuid,
    primary_id: Uuid,
) -> sqlx::Result<()> {
    sqlx::query!(
        r"
        UPDATE game_account SET is_primary = false
        WHERE user_id = $1 AND id <> $2 AND is_primary
        ",
        user_id,
        primary_id
    )
    .execute(executor)
    .await?;
    Ok(())
}

/// A live account with its alliance's tag and name.
pub struct AccountWithAlliance {
    pub account: GameAccount,
    pub tag: Option<String>,
    pub name: Option<String>,
}

pub async fn live_with_alliance(
    executor: impl PgExecutor<'_>,
    user_id: Uuid,
) -> sqlx::Result<Vec<AccountWithAlliance>> {
    let rows = sqlx::query!(
        r#"
        SELECT
            g.id,
            g.user_id,
            g.alliance_id,
            g.alliance_group,
            g.game_pseudo,
            g.is_primary,
            g.created_at,
            g.deleted_at,
            a.tag AS "tag?",
            a.name AS "name?"
        FROM game_account g
        LEFT JOIN alliance a ON a.id = g.alliance_id
        WHERE g.user_id = $1 AND g.deleted_at IS NULL
        ORDER BY g.is_primary DESC, g.created_at, g.id
        "#,
        user_id
    )
    .fetch_all(executor)
    .await?;
    Ok(rows
        .into_iter()
        .map(|r| AccountWithAlliance {
            account: GameAccount {
                id: r.id,
                user_id: r.user_id,
                alliance_id: r.alliance_id,
                alliance_group: r.alliance_group,
                game_pseudo: r.game_pseudo,
                is_primary: r.is_primary,
                created_at: r.created_at,
                deleted_at: r.deleted_at,
            },
            tag: r.tag,
            name: r.name,
        })
        .collect())
}

pub async fn deleted_since(
    executor: impl PgExecutor<'_>,
    user_id: Uuid,
    cutoff: DateTime<Utc>,
) -> sqlx::Result<Vec<GameAccount>> {
    sqlx::query_as!(
        GameAccount,
        r"
        SELECT
            id,
            user_id,
            alliance_id,
            alliance_group,
            game_pseudo,
            is_primary,
            created_at,
            deleted_at
        FROM game_account
        WHERE user_id = $1 AND deleted_at IS NOT NULL AND deleted_at > $2
        ORDER BY deleted_at DESC
        ",
        user_id,
        cutoff
    )
    .fetch_all(executor)
    .await
}

pub async fn update(
    executor: impl PgExecutor<'_>,
    id: Uuid,
    game_pseudo: &str,
    is_primary: bool,
) -> sqlx::Result<GameAccount> {
    sqlx::query_as!(
        GameAccount,
        r"
        UPDATE game_account SET game_pseudo = $2, is_primary = $3
        WHERE id = $1 RETURNING
            id,
            user_id,
            alliance_id,
            alliance_group,
            game_pseudo,
            is_primary,
            created_at,
            deleted_at
        ",
        id,
        game_pseudo,
        is_primary
    )
    .fetch_one(executor)
    .await
}

pub async fn set_primary(executor: impl PgExecutor<'_>, id: Uuid) -> sqlx::Result<()> {
    sqlx::query!(
        r"
        UPDATE game_account SET is_primary = true
        WHERE id = $1
        ",
        id
    )
    .execute(executor)
    .await?;
    Ok(())
}

pub async fn owns_live_alliance(executor: impl PgExecutor<'_>, id: Uuid) -> sqlx::Result<bool> {
    sqlx::query_scalar!(
        r#"
        SELECT
            EXISTS(
                SELECT 1 FROM alliance
                WHERE owner_id = $1 AND deleted_at IS NULL
            ) AS "value!"
        "#,
        id
    )
    .fetch_one(executor)
    .await
}

pub async fn visits_any_alliance(executor: impl PgExecutor<'_>, id: Uuid) -> sqlx::Result<bool> {
    sqlx::query_scalar!(
        r#"
        SELECT
            EXISTS(
                SELECT 1 FROM alliance_visitor
                WHERE game_account_id = $1
            ) AS "value!"
        "#,
        id
    )
    .fetch_one(executor)
    .await
}

/// Pending invitations to or from the account.
pub async fn delete_pending_invitations(
    executor: impl PgExecutor<'_>,
    id: Uuid,
) -> sqlx::Result<()> {
    sqlx::query!(
        r"
        DELETE FROM alliance_invitation
        WHERE
            status = 'PENDING'
            AND (game_account_id = $1 OR invited_by_game_account_id = $1)
        ",
        id
    )
    .execute(executor)
    .await?;
    Ok(())
}

pub async fn soft_delete(executor: impl PgExecutor<'_>, id: Uuid) -> sqlx::Result<()> {
    sqlx::query!(
        r"
        UPDATE game_account SET deleted_at = now(), is_primary = false
        WHERE id = $1
        ",
        id
    )
    .execute(executor)
    .await?;
    Ok(())
}

pub async fn undelete(executor: impl PgExecutor<'_>, id: Uuid) -> sqlx::Result<()> {
    sqlx::query!(
        r"
        UPDATE game_account SET deleted_at = NULL
        WHERE id = $1
        ",
        id
    )
    .execute(executor)
    .await?;
    Ok(())
}

/// Every mastery with the account's levels, `None` where it has no row.
pub struct MasteryLevels {
    pub mastery: Mastery,
    pub level_id: Option<Uuid>,
    pub unlocked: Option<i32>,
    pub attack: Option<i32>,
    pub defense: Option<i32>,
}

pub async fn mastery_levels(
    executor: impl PgExecutor<'_>,
    game_account_id: Uuid,
) -> sqlx::Result<Vec<MasteryLevels>> {
    let rows = sqlx::query!(
        r#"
        SELECT
            m.id,
            m.name,
            m.max_value,
            m."order",
            g.id AS "level_id?",
            g.unlocked AS "unlocked?",
            g.attack AS "attack?",
            g.defense AS "defense?"
        FROM mastery m
        LEFT JOIN
            game_account_mastery g
            ON g.mastery_id = m.id AND g.game_account_id = $1
        ORDER BY m."order"
        "#,
        game_account_id
    )
    .fetch_all(executor)
    .await?;
    Ok(rows
        .into_iter()
        .map(|r| MasteryLevels {
            mastery: Mastery {
                id: r.id,
                name: r.name,
                max_value: r.max_value,
                order: r.order,
            },
            level_id: r.level_id,
            unlocked: r.unlocked,
            attack: r.attack,
            defense: r.defense,
        })
        .collect())
}

pub async fn find_mastery(
    executor: impl PgExecutor<'_>,
    id: Uuid,
) -> sqlx::Result<Option<Mastery>> {
    sqlx::query_as!(
        Mastery,
        r#"
        SELECT
            id,
            name,
            max_value,
            "order"
        FROM mastery
        WHERE id = $1
        "#,
        id
    )
    .fetch_optional(executor)
    .await
}

pub async fn upsert_mastery_level(
    executor: impl PgExecutor<'_>,
    game_account_id: Uuid,
    mastery_id: Uuid,
    (unlocked, attack, defense): (i32, i32, i32),
) -> sqlx::Result<()> {
    sqlx::query!(
        r"
        INSERT INTO
            game_account_mastery (
                id, game_account_id, mastery_id, unlocked, attack, defense
            )
        VALUES ($1, $2, $3, $4, $5, $6) ON CONFLICT (
            game_account_id, mastery_id
        ) DO UPDATE
            SET
                unlocked = excluded.unlocked,
                attack = excluded.attack,
                defense = excluded.defense
        ",
        Uuid::now_v7(),
        game_account_id,
        mastery_id,
        unlocked,
        attack,
        defense
    )
    .execute(executor)
    .await?;
    Ok(())
}
