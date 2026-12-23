//! SQL of game accounts and their masteries.

use chrono::{DateTime, Utc};
use sqlx::PgExecutor;
use uuid::Uuid;

use crate::game_account_columns;
use crate::models::game_account_model::{GameAccount, Mastery};

/// The owner, deleted accounts included.
pub async fn owner_of(executor: impl PgExecutor<'_>, game_account_id: Uuid) -> sqlx::Result<Option<Uuid>> {
    sqlx::query_scalar("SELECT user_id FROM game_account WHERE id = $1").bind(game_account_id).fetch_optional(executor).await
}

/// Deleted accounts included.
pub async fn find(executor: impl PgExecutor<'_>, id: Uuid) -> sqlx::Result<Option<GameAccount>> {
    sqlx::query_as(concat!("SELECT ", game_account_columns!(), " FROM game_account WHERE id = $1"))
        .bind(id)
        .fetch_optional(executor)
        .await
}

pub async fn live_of_user(executor: impl PgExecutor<'_>, user_id: Uuid) -> sqlx::Result<Vec<GameAccount>> {
    sqlx::query_as(concat!(
        "SELECT ", game_account_columns!(), " FROM game_account WHERE user_id = $1 AND deleted_at IS NULL ORDER BY created_at, id"
    ))
    .bind(user_id)
    .fetch_all(executor)
    .await
}

/// `deleted_at` of the user's accounts that still hold a slot (live, or deleted after `cutoff`), locked.
pub async fn lock_slots(executor: impl PgExecutor<'_>, user_id: Uuid, cutoff: DateTime<Utc>) -> sqlx::Result<Vec<Option<DateTime<Utc>>>> {
    sqlx::query_scalar(
        "SELECT deleted_at FROM game_account WHERE user_id = $1 \
         AND (deleted_at IS NULL OR deleted_at > $2) FOR UPDATE",
    )
    .bind(user_id)
    .bind(cutoff)
    .fetch_all(executor)
    .await
}

pub async fn insert(executor: impl PgExecutor<'_>, user_id: Uuid, game_pseudo: &str, is_primary: bool) -> sqlx::Result<GameAccount> {
    sqlx::query_as(concat!(
        "INSERT INTO game_account (id, user_id, game_pseudo, is_primary, created_at) VALUES ($1, $2, $3, $4, now()) RETURNING ",
        game_account_columns!()
    ))
    .bind(Uuid::now_v7())
    .bind(user_id)
    .bind(game_pseudo)
    .bind(is_primary)
    .fetch_one(executor)
    .await
}

/// Clears the flag on the user's deleted accounts too.
pub async fn unset_other_primaries(executor: impl PgExecutor<'_>, user_id: Uuid, primary_id: Uuid) -> sqlx::Result<()> {
    sqlx::query("UPDATE game_account SET is_primary = false WHERE user_id = $1 AND id <> $2 AND is_primary")
        .bind(user_id)
        .bind(primary_id)
        .execute(executor)
        .await?;
    Ok(())
}

/// A live account with its alliance's tag and name.
#[derive(sqlx::FromRow)]
pub struct AccountWithAlliance {
    #[sqlx(flatten)]
    pub account: GameAccount,
    pub tag: Option<String>,
    pub name: Option<String>,
}

pub async fn live_with_alliance(executor: impl PgExecutor<'_>, user_id: Uuid) -> sqlx::Result<Vec<AccountWithAlliance>> {
    sqlx::query_as(
        "SELECT g.id, g.user_id, g.alliance_id, g.alliance_group, g.game_pseudo, g.is_primary, \
                g.created_at, g.deleted_at, a.tag, a.name \
         FROM game_account g LEFT JOIN alliance a ON a.id = g.alliance_id \
         WHERE g.user_id = $1 AND g.deleted_at IS NULL \
         ORDER BY g.is_primary DESC, g.created_at, g.id",
    )
    .bind(user_id)
    .fetch_all(executor)
    .await
}

pub async fn deleted_since(executor: impl PgExecutor<'_>, user_id: Uuid, cutoff: DateTime<Utc>) -> sqlx::Result<Vec<GameAccount>> {
    sqlx::query_as(concat!(
        "SELECT ", game_account_columns!(), " FROM game_account WHERE user_id = $1 AND deleted_at IS NOT NULL \
         AND deleted_at > $2 ORDER BY deleted_at DESC"
    ))
    .bind(user_id)
    .bind(cutoff)
    .fetch_all(executor)
    .await
}

pub async fn update(executor: impl PgExecutor<'_>, id: Uuid, game_pseudo: &str, is_primary: bool) -> sqlx::Result<GameAccount> {
    sqlx::query_as(concat!(
        "UPDATE game_account SET game_pseudo = $2, is_primary = $3 WHERE id = $1 RETURNING ",
        game_account_columns!()
    ))
    .bind(id)
    .bind(game_pseudo)
    .bind(is_primary)
    .fetch_one(executor)
    .await
}

pub async fn set_primary(executor: impl PgExecutor<'_>, id: Uuid) -> sqlx::Result<()> {
    sqlx::query("UPDATE game_account SET is_primary = true WHERE id = $1").bind(id).execute(executor).await?;
    Ok(())
}

pub async fn owns_live_alliance(executor: impl PgExecutor<'_>, id: Uuid) -> sqlx::Result<bool> {
    sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM alliance WHERE owner_id = $1 AND deleted_at IS NULL)")
        .bind(id)
        .fetch_one(executor)
        .await
}

pub async fn visits_any_alliance(executor: impl PgExecutor<'_>, id: Uuid) -> sqlx::Result<bool> {
    sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM alliance_visitor WHERE game_account_id = $1)").bind(id).fetch_one(executor).await
}

/// Pending invitations to or from the account.
pub async fn delete_pending_invitations(executor: impl PgExecutor<'_>, id: Uuid) -> sqlx::Result<()> {
    sqlx::query(
        "DELETE FROM alliance_invitation WHERE status = 'PENDING' \
         AND (game_account_id = $1 OR invited_by_game_account_id = $1)",
    )
    .bind(id)
    .execute(executor)
    .await?;
    Ok(())
}

pub async fn soft_delete(executor: impl PgExecutor<'_>, id: Uuid) -> sqlx::Result<()> {
    sqlx::query("UPDATE game_account SET deleted_at = now(), is_primary = false WHERE id = $1").bind(id).execute(executor).await?;
    Ok(())
}

pub async fn undelete(executor: impl PgExecutor<'_>, id: Uuid) -> sqlx::Result<()> {
    sqlx::query("UPDATE game_account SET deleted_at = NULL WHERE id = $1").bind(id).execute(executor).await?;
    Ok(())
}

/// Every mastery with the account's levels, `None` where it has no row.
#[derive(sqlx::FromRow)]
pub struct MasteryLevels {
    #[sqlx(flatten)]
    pub mastery: Mastery,
    pub level_id: Option<Uuid>,
    pub unlocked: Option<i32>,
    pub attack: Option<i32>,
    pub defense: Option<i32>,
}

pub async fn mastery_levels(executor: impl PgExecutor<'_>, game_account_id: Uuid) -> sqlx::Result<Vec<MasteryLevels>> {
    sqlx::query_as(
        r#"SELECT m.id, m.name, m.max_value, m."order", g.id AS level_id, g.unlocked, g.attack, g.defense
           FROM mastery m
           LEFT JOIN game_account_mastery g ON g.mastery_id = m.id AND g.game_account_id = $1
           ORDER BY m."order""#,
    )
    .bind(game_account_id)
    .fetch_all(executor)
    .await
}

pub async fn find_mastery(executor: impl PgExecutor<'_>, id: Uuid) -> sqlx::Result<Option<Mastery>> {
    sqlx::query_as(r#"SELECT id, name, max_value, "order" FROM mastery WHERE id = $1"#).bind(id).fetch_optional(executor).await
}

pub async fn upsert_mastery_level(
    executor: impl PgExecutor<'_>,
    game_account_id: Uuid,
    mastery_id: Uuid,
    (unlocked, attack, defense): (i32, i32, i32),
) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO game_account_mastery (id, game_account_id, mastery_id, unlocked, attack, defense) \
         VALUES ($1, $2, $3, $4, $5, $6) \
         ON CONFLICT (game_account_id, mastery_id) \
         DO UPDATE SET unlocked = EXCLUDED.unlocked, attack = EXCLUDED.attack, defense = EXCLUDED.defense",
    )
    .bind(Uuid::now_v7())
    .bind(game_account_id)
    .bind(mastery_id)
    .bind(unlocked)
    .bind(attack)
    .bind(defense)
    .execute(executor)
    .await?;
    Ok(())
}
