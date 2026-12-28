//! Game accounts: a user's in-game identities, soft-deleted and restorable for a week.

use chrono::{DateTime, Duration, Utc};
use http::StatusCode;
use sqlx::{PgExecutor, PgPool};
use uuid::Uuid;

use crate::dto::game_account_dto::{
    DeletedGameAccountResponse, GameAccountMasteryResponse, GameAccountResponse, MasteryUpsertItem,
};
use crate::models::game_account_model::GameAccount;
use crate::repositories::game_account_repository;
use crate::shared::error::{ApiError, ApiResult, bad_request, conflict, forbidden, http_error, not_found};

pub const MAX_GAME_ACCOUNTS_PER_USER: i64 = 10;
pub const RESTORE_WINDOW_DAYS: i64 = 7;

pub const GAME_ACCOUNT_NOT_FOUND: &str = "Game account not found";
pub const NOT_YOUR_GAME_ACCOUNT: &str = "Not your game account";

fn restore_cutoff() -> DateTime<Utc> {
    Utc::now() - Duration::days(RESTORE_WINDOW_DAYS)
}

pub fn restorable_until(account: &GameAccount) -> Option<DateTime<Utc>> {
    account
        .deleted_at
        .map(|deleted_at| deleted_at + Duration::days(RESTORE_WINDOW_DAYS))
}

/// Deleted accounts read as missing unless `include_deleted`.
pub async fn find<'e>(
    executor: impl PgExecutor<'e>,
    id: Uuid,
    include_deleted: bool,
) -> sqlx::Result<Option<GameAccount>> {
    let account = game_account_repository::find(executor, id).await?;
    Ok(account.filter(|account| include_deleted || account.deleted_at.is_none()))
}

/// The caller's own account, else 404 / 403 as every `/game-accounts/{id}` route answers.
pub async fn find_owned(
    pool: &PgPool,
    id: Uuid,
    user_id: Uuid,
    include_deleted: bool,
) -> ApiResult<GameAccount> {
    let account = find(pool, id, include_deleted)
        .await?
        .ok_or_else(|| not_found(GAME_ACCOUNT_NOT_FOUND))?;
    if account.user_id != user_id {
        return Err(forbidden(NOT_YOUR_GAME_ACCOUNT));
    }
    Ok(account)
}

/// Live accounts of a user (no particular order).
pub async fn live_accounts<'e>(
    executor: impl PgExecutor<'e>,
    user_id: Uuid,
) -> sqlx::Result<Vec<GameAccount>> {
    game_account_repository::live_of_user(executor, user_id).await
}

pub async fn create(
    pool: &PgPool,
    user_id: Uuid,
    game_pseudo: &str,
    mut is_primary: bool,
) -> ApiResult<GameAccountResponse> {
    let mut transaction = pool.begin().await?;
    // A deleted account keeps its slot while it can still be restored.
    let existing = game_account_repository::lock_slots(&mut *transaction, user_id, restore_cutoff()).await?;
    if i64::try_from(existing.len()).unwrap_or(i64::MAX) >= MAX_GAME_ACCOUNTS_PER_USER {
        return Err(bad_request(format!(
            "Maximum {MAX_GAME_ACCOUNTS_PER_USER} game accounts allowed per user"
        )));
    }
    if !existing.iter().any(Option::is_none) {
        is_primary = true;
    }
    let account = game_account_repository::insert(&mut *transaction, user_id, game_pseudo, is_primary).await?;
    if is_primary {
        unset_other_primaries(&mut *transaction, user_id, account.id).await?;
    }
    transaction.commit().await?;
    Ok(GameAccountResponse::new(account, None))
}

async fn unset_other_primaries<'e>(executor: impl PgExecutor<'e>, user_id: Uuid, primary_id: Uuid) -> sqlx::Result<()> {
    // ponytail: Python also clears the flag on the user's *deleted* accounts; harmless, kept.
    game_account_repository::unset_other_primaries(executor, user_id, primary_id).await
}

/// Live accounts, primary first, each with its alliance's tag and name.
pub async fn list_mine(pool: &PgPool, user_id: Uuid) -> ApiResult<Vec<GameAccountResponse>> {
    // ponytail: Python orders by is_primary only; the tie-break is the heap order Postgres gives it.
    let rows = game_account_repository::live_with_alliance(pool, user_id).await?;
    Ok(rows
        .into_iter()
        .map(|row| {
            let alliance = row.tag.zip(row.name);
            GameAccountResponse::new(row.account, alliance)
        })
        .collect())
}

pub async fn list_restorable(
    pool: &PgPool,
    user_id: Uuid,
) -> ApiResult<Vec<DeletedGameAccountResponse>> {
    let accounts = game_account_repository::deleted_since(pool, user_id, restore_cutoff()).await?;
    Ok(accounts
        .into_iter()
        .map(|account| DeletedGameAccountResponse {
            restorable_until: restorable_until(&account),
            id: account.id,
            game_pseudo: account.game_pseudo,
            created_at: account.created_at,
            deleted_at: account.deleted_at,
        })
        .collect())
}

pub async fn update(
    pool: &PgPool,
    account: &GameAccount,
    game_pseudo: &str,
    is_primary: bool,
) -> ApiResult<GameAccount> {
    let mut transaction = pool.begin().await?;
    // ponytail: unsetting is_primary on the only primary leaves the user with none.
    let updated = game_account_repository::update(&mut *transaction, account.id, game_pseudo, is_primary).await?;
    if is_primary {
        unset_other_primaries(&mut *transaction, account.user_id, account.id).await?;
    }
    transaction.commit().await?;
    Ok(updated)
}

/// Give the primary flag to the oldest live account, unless one already has it.
async fn promote_next_primary(
    transaction: &mut sqlx::PgConnection,
    user_id: Uuid,
) -> sqlx::Result<()> {
    let accounts = live_accounts(&mut *transaction, user_id).await?;
    if let Some(first) = accounts.first()
        && !accounts.iter().any(|account| account.is_primary)
    {
        game_account_repository::set_primary(&mut *transaction, first.id).await?;
    }
    Ok(())
}

pub async fn delete(pool: &PgPool, account: &GameAccount) -> ApiResult<()> {
    if account.deleted_at.is_some() {
        return Err(conflict("Game account is already deleted"));
    }
    let mut transaction = pool.begin().await?;
    if game_account_repository::owns_live_alliance(&mut *transaction, account.id).await? {
        return Err(conflict("Cannot delete a game account that owns an alliance"));
    }
    if account.alliance_id.is_some() {
        return Err(conflict("Leave your alliance before deleting this game account"));
    }
    if game_account_repository::visits_any_alliance(&mut *transaction, account.id).await? {
        return Err(conflict(
            "Leave the alliances you visit before deleting this game account",
        ));
    }
    game_account_repository::delete_pending_invitations(&mut *transaction, account.id).await?;
    game_account_repository::soft_delete(&mut *transaction, account.id).await?;
    promote_next_primary(&mut transaction, account.user_id).await?;
    transaction.commit().await?;
    Ok(())
}

pub async fn restore(pool: &PgPool, account: &GameAccount) -> ApiResult<GameAccountResponse> {
    if account.deleted_at.is_none() {
        return Err(conflict("Game account is not deleted"));
    }
    if restorable_until(account).is_none_or(|deadline| deadline <= Utc::now()) {
        return Err(http_error(
            StatusCode::GONE,
            "The restore window has expired, this game account is lost",
        ));
    }
    let mut transaction = pool.begin().await?;
    game_account_repository::undelete(&mut *transaction, account.id).await?;
    promote_next_primary(&mut transaction, account.user_id).await?;
    let restored = find(&mut *transaction, account.id, false)
        .await?
        .ok_or_else(|| not_found(GAME_ACCOUNT_NOT_FOUND))?;
    transaction.commit().await?;
    Ok(GameAccountResponse::new(restored, None))
}

pub async fn masteries<'e>(
    executor: impl PgExecutor<'e>,
    game_account_id: Uuid,
) -> sqlx::Result<Vec<GameAccountMasteryResponse>> {
    let rows = game_account_repository::mastery_levels(executor, game_account_id).await?;
    Ok(rows
        .into_iter()
        .map(|row| GameAccountMasteryResponse {
            id: row.level_id,
            mastery_id: row.mastery.id,
            mastery_name: row.mastery.name,
            mastery_max_value: row.mastery.max_value,
            mastery_order: row.mastery.order,
            unlocked: row.unlocked.unwrap_or(0),
            attack: row.attack.unwrap_or(0),
            defense: row.defense.unwrap_or(0),
        })
        .collect())
}

pub async fn upsert_masteries(
    pool: &PgPool,
    game_account_id: Uuid,
    items: &[MasteryUpsertItem],
) -> ApiResult<Vec<GameAccountMasteryResponse>> {
    let mut transaction = pool.begin().await?;
    for item in items {
        let mastery = game_account_repository::find_mastery(&mut *transaction, item.mastery_id)
            .await?
            .ok_or_else(|| not_found("Mastery not found."))?;
        let rule = |message: &str| {
            ApiError::Detail(StatusCode::UNPROCESSABLE_ENTITY, message.into())
        };
        if item.unlocked > i64::from(mastery.max_value) {
            return Err(rule("Unlocked value exceeds mastery max_value."));
        }
        if item.attack > item.unlocked {
            return Err(rule("Attack value exceeds unlocked value."));
        }
        if item.defense > item.unlocked {
            return Err(rule("Defense value exceeds unlocked value."));
        }
        let levels = (
            i32::try_from(item.unlocked).unwrap_or(i32::MAX),
            i32::try_from(item.attack).unwrap_or(i32::MAX),
            i32::try_from(item.defense).unwrap_or(i32::MAX),
        );
        game_account_repository::upsert_mastery_level(&mut *transaction, game_account_id, item.mastery_id, levels).await?;
    }
    let result = masteries(&mut *transaction, game_account_id).await?;
    transaction.commit().await?;
    Ok(result)
}
