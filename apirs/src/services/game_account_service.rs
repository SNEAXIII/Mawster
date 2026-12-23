//! Game accounts: a user's in-game identities, soft-deleted and restorable for a week.

use chrono::{DateTime, Duration, Utc};
use http::StatusCode;
use sqlx::{PgExecutor, PgPool};
use uuid::Uuid;

use crate::dto::game_account_dto::{
    DeletedGameAccountResponse, GameAccountMasteryResponse, GameAccountResponse, MasteryUpsertItem,
};
use crate::models::game_account_model::{GameAccount, Mastery};
use crate::shared::error::{ApiError, ApiResult, bad_request, conflict, forbidden, http_error, not_found};

pub const MAX_GAME_ACCOUNTS_PER_USER: i64 = 10;
pub const RESTORE_WINDOW_DAYS: i64 = 7;

pub const GAME_ACCOUNT_NOT_FOUND: &str = "Game account not found";
pub const NOT_YOUR_GAME_ACCOUNT: &str = "Not your game account";

/// Every `game_account` column, in `GameAccount`'s order: a literal, for `concat!`.
#[macro_export]
macro_rules! game_account_columns {
    () => {
        "id, user_id, alliance_id, alliance_group, game_pseudo, is_primary, created_at, deleted_at"
    };
}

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
    let account = sqlx::query_as::<_, GameAccount>(concat!("SELECT ", game_account_columns!(), " FROM game_account WHERE id = $1"))
    .bind(id)
    .fetch_optional(executor)
    .await?;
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
    sqlx::query_as::<_, GameAccount>(concat!("SELECT ", game_account_columns!(), " FROM game_account WHERE user_id = $1 AND deleted_at IS NULL \
         ORDER BY created_at, id"))
    .bind(user_id)
    .fetch_all(executor)
    .await
}

pub async fn create(
    pool: &PgPool,
    user_id: Uuid,
    game_pseudo: &str,
    mut is_primary: bool,
) -> ApiResult<GameAccountResponse> {
    let mut tx = pool.begin().await?;
    // A deleted account keeps its slot while it can still be restored.
    let existing: Vec<(Option<DateTime<Utc>>,)> = sqlx::query_as(
        "SELECT deleted_at FROM game_account WHERE user_id = $1 \
         AND (deleted_at IS NULL OR deleted_at > $2) FOR UPDATE",
    )
    .bind(user_id)
    .bind(restore_cutoff())
    .fetch_all(&mut *tx)
    .await?;
    if i64::try_from(existing.len()).unwrap_or(i64::MAX) >= MAX_GAME_ACCOUNTS_PER_USER {
        return Err(bad_request(format!(
            "Maximum {MAX_GAME_ACCOUNTS_PER_USER} game accounts allowed per user"
        )));
    }
    if !existing.iter().any(|(deleted_at,)| deleted_at.is_none()) {
        is_primary = true;
    }
    let account = sqlx::query_as::<_, GameAccount>(concat!("INSERT INTO game_account (id, user_id, game_pseudo, is_primary, created_at) \
         VALUES ($1, $2, $3, $4, now()) RETURNING ", game_account_columns!(), ""))
    .bind(Uuid::now_v7())
    .bind(user_id)
    .bind(game_pseudo)
    .bind(is_primary)
    .fetch_one(&mut *tx)
    .await?;
    if is_primary {
        unset_other_primaries(&mut *tx, user_id, account.id).await?;
    }
    tx.commit().await?;
    Ok(GameAccountResponse::new(account, None))
}

async fn unset_other_primaries<'e>(
    executor: impl PgExecutor<'e>,
    user_id: Uuid,
    primary_id: Uuid,
) -> sqlx::Result<()> {
    // ponytail: Python also clears the flag on the user's *deleted* accounts; harmless, kept.
    sqlx::query(
        "UPDATE game_account SET is_primary = false \
         WHERE user_id = $1 AND id <> $2 AND is_primary",
    )
    .bind(user_id)
    .bind(primary_id)
    .execute(executor)
    .await?;
    Ok(())
}

/// Live accounts, primary first, each with its alliance's tag and name.
pub async fn list_mine(pool: &PgPool, user_id: Uuid) -> ApiResult<Vec<GameAccountResponse>> {
    #[derive(sqlx::FromRow)]
    struct Row {
        #[sqlx(flatten)]
        account: GameAccount,
        tag: Option<String>,
        name: Option<String>,
    }
    // ponytail: Python orders by is_primary only; the tie-break is the heap order Postgres gives it.
    let rows = sqlx::query_as::<_, Row>(
        "SELECT g.id, g.user_id, g.alliance_id, g.alliance_group, g.game_pseudo, g.is_primary, \
                g.created_at, g.deleted_at, a.tag, a.name \
         FROM game_account g LEFT JOIN alliance a ON a.id = g.alliance_id \
         WHERE g.user_id = $1 AND g.deleted_at IS NULL \
         ORDER BY g.is_primary DESC, g.created_at, g.id",
    )
    .bind(user_id)
    .fetch_all(pool)
    .await?;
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
    let accounts = sqlx::query_as::<_, GameAccount>(concat!("SELECT ", game_account_columns!(), " FROM game_account WHERE user_id = $1 AND deleted_at IS NOT NULL \
         AND deleted_at > $2 ORDER BY deleted_at DESC"))
    .bind(user_id)
    .bind(restore_cutoff())
    .fetch_all(pool)
    .await?;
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
    let mut tx = pool.begin().await?;
    // ponytail: unsetting is_primary on the only primary leaves the user with none.
    let updated = sqlx::query_as::<_, GameAccount>(concat!("UPDATE game_account SET game_pseudo = $2, is_primary = $3 WHERE id = $1 RETURNING ", game_account_columns!(), ""))
    .bind(account.id)
    .bind(game_pseudo)
    .bind(is_primary)
    .fetch_one(&mut *tx)
    .await?;
    if is_primary {
        unset_other_primaries(&mut *tx, account.user_id, account.id).await?;
    }
    tx.commit().await?;
    Ok(updated)
}

/// Give the primary flag to the oldest live account, unless one already has it.
async fn promote_next_primary(
    tx: &mut sqlx::PgConnection,
    user_id: Uuid,
) -> sqlx::Result<()> {
    let accounts = live_accounts(&mut *tx, user_id).await?;
    if let Some(first) = accounts.first()
        && !accounts.iter().any(|account| account.is_primary)
    {
        sqlx::query("UPDATE game_account SET is_primary = true WHERE id = $1")
            .bind(first.id)
            .execute(&mut *tx)
            .await?;
    }
    Ok(())
}

pub async fn delete(pool: &PgPool, account: &GameAccount) -> ApiResult<()> {
    if account.deleted_at.is_some() {
        return Err(conflict("Game account is already deleted"));
    }
    let mut tx = pool.begin().await?;
    let owns: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM alliance WHERE owner_id = $1 AND deleted_at IS NULL)",
    )
    .bind(account.id)
    .fetch_one(&mut *tx)
    .await?;
    if owns {
        return Err(conflict("Cannot delete a game account that owns an alliance"));
    }
    if account.alliance_id.is_some() {
        return Err(conflict("Leave your alliance before deleting this game account"));
    }
    let visits: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM alliance_visitor WHERE game_account_id = $1)",
    )
    .bind(account.id)
    .fetch_one(&mut *tx)
    .await?;
    if visits {
        return Err(conflict(
            "Leave the alliances you visit before deleting this game account",
        ));
    }
    sqlx::query(
        "DELETE FROM alliance_invitation WHERE status = 'PENDING' \
         AND (game_account_id = $1 OR invited_by_game_account_id = $1)",
    )
    .bind(account.id)
    .execute(&mut *tx)
    .await?;
    sqlx::query("UPDATE game_account SET deleted_at = now(), is_primary = false WHERE id = $1")
        .bind(account.id)
        .execute(&mut *tx)
        .await?;
    promote_next_primary(&mut tx, account.user_id).await?;
    tx.commit().await?;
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
    let mut tx = pool.begin().await?;
    sqlx::query("UPDATE game_account SET deleted_at = NULL WHERE id = $1")
        .bind(account.id)
        .execute(&mut *tx)
        .await?;
    promote_next_primary(&mut tx, account.user_id).await?;
    let restored = find(&mut *tx, account.id, false)
        .await?
        .ok_or_else(|| not_found(GAME_ACCOUNT_NOT_FOUND))?;
    tx.commit().await?;
    Ok(GameAccountResponse::new(restored, None))
}

pub async fn masteries<'e>(
    executor: impl PgExecutor<'e>,
    game_account_id: Uuid,
) -> sqlx::Result<Vec<GameAccountMasteryResponse>> {
    #[derive(sqlx::FromRow)]
    struct Row {
        #[sqlx(flatten)]
        mastery: Mastery,
        row_id: Option<Uuid>,
        unlocked: Option<i32>,
        attack: Option<i32>,
        defense: Option<i32>,
    }
    let rows = sqlx::query_as::<_, Row>(
        r#"SELECT m.id, m.name, m.max_value, m."order", g.id AS row_id, g.unlocked, g.attack, g.defense
           FROM mastery m
           LEFT JOIN game_account_mastery g ON g.mastery_id = m.id AND g.game_account_id = $1
           ORDER BY m."order""#,
    )
    .bind(game_account_id)
    .fetch_all(executor)
    .await?;
    Ok(rows
        .into_iter()
        .map(|row| GameAccountMasteryResponse {
            id: row.row_id,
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
    let mut tx = pool.begin().await?;
    for item in items {
        let mastery = sqlx::query_as::<_, Mastery>(
            r#"SELECT id, name, max_value, "order" FROM mastery WHERE id = $1"#,
        )
        .bind(item.mastery_id)
        .fetch_optional(&mut *tx)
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
        sqlx::query(
            "INSERT INTO game_account_mastery (id, game_account_id, mastery_id, unlocked, attack, defense) \
             VALUES ($1, $2, $3, $4, $5, $6) \
             ON CONFLICT (game_account_id, mastery_id) \
             DO UPDATE SET unlocked = EXCLUDED.unlocked, attack = EXCLUDED.attack, defense = EXCLUDED.defense",
        )
        .bind(Uuid::now_v7())
        .bind(game_account_id)
        .bind(item.mastery_id)
        .bind(i32::try_from(item.unlocked).unwrap_or(i32::MAX))
        .bind(i32::try_from(item.attack).unwrap_or(i32::MAX))
        .bind(i32::try_from(item.defense).unwrap_or(i32::MAX))
        .execute(&mut *tx)
        .await?;
    }
    let result = masteries(&mut *tx, game_account_id).await?;
    tx.commit().await?;
    Ok(result)
}
