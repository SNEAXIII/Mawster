//! Who may see what across alliances: the checks several domains share.

use sqlx::PgPool;
use uuid::Uuid;

use crate::models::game_account_model::GameAccount;
use crate::services::game_account_service;
use crate::shared::error::{ApiError, ApiResult, forbidden, not_found};

/// Alliances the user takes part in: as a member through any live account, or as a visitor.
pub async fn viewer_alliance_ids(pool: &PgPool, user_id: Uuid) -> sqlx::Result<Vec<Uuid>> {
    sqlx::query_scalar(
        "SELECT alliance_id FROM game_account \
         WHERE user_id = $1 AND deleted_at IS NULL AND alliance_id IS NOT NULL \
         UNION \
         SELECT v.alliance_id FROM alliance_visitor v \
         JOIN game_account g ON g.id = v.game_account_id \
         WHERE g.user_id = $1 AND g.deleted_at IS NULL",
    )
    .bind(user_id)
    .fetch_all(pool)
    .await
}

/// True if the viewer shares an alliance context (member or visitor) with the target account.
pub async fn can_view_roster(
    pool: &PgPool,
    viewer_user_id: Uuid,
    target: &GameAccount,
) -> sqlx::Result<bool> {
    let ids = viewer_alliance_ids(pool, viewer_user_id).await?;
    if ids.is_empty() {
        return Ok(false);
    }
    if target.alliance_id.is_some_and(|id| ids.contains(&id)) {
        return Ok(true);
    }
    sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM alliance_visitor WHERE game_account_id = $1 AND alliance_id = ANY($2))",
    )
    .bind(target.id)
    .bind(&ids)
    .fetch_one(pool)
    .await
}

pub const ALLIANCE_NOT_FOUND: &str = "Alliance not found";
pub const NOT_ALLIANCE_MEMBER: &str = "You are not a member of this alliance";
pub const OWNER_OR_OFFICER_REQUIRED: &str =
    "Only the alliance owner or an officer can perform this action";
pub const STRATEGIST_REQUIRED: &str =
    "Only the alliance owner, an officer or a strategist can perform this action";
pub const OWNER_REQUIRED: &str = "Only the alliance owner can perform this action";

/// Which rank tables count, on top of owning the alliance.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rank {
    Owner,
    Officer,
    /// Owner, officer or strategist: who may place.
    Strategist,
}

/// True if a live account of the user owns the live alliance or holds a row in the rank tables.
pub async fn holds_rank(pool: &PgPool, user_id: Uuid, alliance_id: Uuid, rank: Rank) -> sqlx::Result<bool> {
    Ok(rank_account(pool, user_id, alliance_id, rank).await?.is_some())
}

/// The live account holding the rank, the owner first.
// ponytail: Python picks an arbitrary one (set order) when several accounts of the user qualify.
pub async fn rank_account(
    pool: &PgPool,
    user_id: Uuid,
    alliance_id: Uuid,
    rank: Rank,
) -> sqlx::Result<Option<Uuid>> {
    let officer = matches!(rank, Rank::Officer | Rank::Strategist);
    let strategist = rank == Rank::Strategist;
    sqlx::query_scalar(
        "SELECT g.id FROM game_account g JOIN alliance a ON a.id = $2 \
         WHERE g.user_id = $1 AND g.deleted_at IS NULL AND a.deleted_at IS NULL AND ( \
           a.owner_id = g.id \
           OR ($3 AND EXISTS(SELECT 1 FROM alliance_officer o WHERE o.alliance_id = $2 AND o.game_account_id = g.id)) \
           OR ($4 AND EXISTS(SELECT 1 FROM alliance_strategist s WHERE s.alliance_id = $2 AND s.game_account_id = g.id))) \
         ORDER BY (a.owner_id = g.id) DESC, g.created_at, g.id LIMIT 1",
    )
    .bind(user_id)
    .bind(alliance_id)
    .bind(officer)
    .bind(strategist)
    .fetch_optional(pool)
    .await
}

/// Any game account of the user in the alliance (deleted ones included, as Python).
pub async fn is_member(pool: &PgPool, user_id: Uuid, alliance_id: Uuid) -> sqlx::Result<bool> {
    sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM game_account WHERE user_id = $1 AND alliance_id = $2)")
        .bind(user_id)
        .bind(alliance_id)
        .fetch_one(pool)
        .await
}

/// The user's live account visiting the alliance.
pub async fn visitor_account(pool: &PgPool, alliance_id: Uuid, user_id: Uuid) -> sqlx::Result<Option<Uuid>> {
    sqlx::query_scalar(
        "SELECT g.id FROM game_account g JOIN alliance_visitor v ON v.game_account_id = g.id \
         WHERE v.alliance_id = $1 AND g.user_id = $2 AND g.deleted_at IS NULL \
         ORDER BY g.created_at, g.id LIMIT 1",
    )
    .bind(alliance_id)
    .bind(user_id)
    .fetch_optional(pool)
    .await
}

/// Member or visitor.
pub async fn is_visitor(pool: &PgPool, user_id: Uuid, alliance_id: Uuid) -> sqlx::Result<bool> {
    Ok(is_member(pool, user_id, alliance_id).await?
        || visitor_account(pool, alliance_id, user_id).await?.is_some())
}

/// 403 for someone who belongs to the alliance (member or visitor), 404 for anyone else.
pub async fn refuse_rank(pool: &PgPool, alliance_id: Uuid, user_id: Uuid, detail: &str) -> ApiError {
    match is_visitor(pool, user_id, alliance_id).await {
        Ok(true) => forbidden(detail),
        Ok(false) => not_found(ALLIANCE_NOT_FOUND),
        Err(error) => error.into(),
    }
}

const fn rank_message(rank: Rank) -> &'static str {
    match rank {
        Rank::Owner => OWNER_REQUIRED,
        Rank::Officer => OWNER_OR_OFFICER_REQUIRED,
        Rank::Strategist => STRATEGIST_REQUIRED,
    }
}

/// `require_owner` / `require_officer` / `require_strategist`.
pub async fn require_rank(pool: &PgPool, alliance_id: Uuid, user_id: Uuid, rank: Rank) -> ApiResult<()> {
    if holds_rank(pool, user_id, alliance_id, rank).await? {
        return Ok(());
    }
    Err(refuse_rank(pool, alliance_id, user_id, rank_message(rank)).await)
}

/// `require_officer_account` / `require_strategist_account`: the acting account, owner first.
/// 404 when the alliance does not exist (or is deleted), whoever asks.
pub async fn require_rank_account(
    pool: &PgPool,
    alliance_id: Uuid,
    user_id: Uuid,
    rank: Rank,
) -> ApiResult<GameAccount> {
    let exists: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM alliance WHERE id = $1 AND deleted_at IS NULL)")
        .bind(alliance_id)
        .fetch_one(pool)
        .await?;
    if !exists {
        return Err(not_found(ALLIANCE_NOT_FOUND));
    }
    // The privileged account must also be a member row of the alliance.
    let account = match rank_account(pool, user_id, alliance_id, rank).await? {
        Some(id) => game_account_service::find(pool, id, true)
            .await?
            .filter(|account| account.alliance_id == Some(alliance_id)),
        None => None,
    };
    match account {
        Some(account) => Ok(account),
        None => Err(refuse_rank(pool, alliance_id, user_id, rank_message(rank)).await),
    }
}

pub async fn require_member(pool: &PgPool, alliance_id: Uuid, user_id: Uuid) -> ApiResult<()> {
    if is_member(pool, user_id, alliance_id).await? {
        Ok(())
    } else {
        Err(forbidden(NOT_ALLIANCE_MEMBER))
    }
}

pub async fn require_visitor(pool: &PgPool, alliance_id: Uuid, user_id: Uuid) -> ApiResult<()> {
    if is_visitor(pool, user_id, alliance_id).await? {
        Ok(())
    } else {
        Err(forbidden(NOT_ALLIANCE_MEMBER))
    }
}
