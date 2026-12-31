//! Visitors: players who see an alliance without being in it.

use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use crate::dto::alliance_dto::AllianceVisitorResponse;
use crate::repositories::{alliance_repository, visitor_repository};
use crate::shared::error::{ApiResult, conflict, not_found};

pub const MAX_VISITORS_PER_ALLIANCE: i64 = 10;

/// ponytail: Python counts without a lock, so two concurrent acceptances can pass its cap.
pub async fn assert_can_become_visitor(
    transaction: &mut PgConnection,
    alliance_id: Uuid,
    game_account_id: Uuid,
) -> ApiResult<()> {
    alliance_repository::lock(&mut *transaction, alliance_id).await?;
    if visitor_repository::is_visitor(&mut *transaction, alliance_id, game_account_id).await? {
        return Err(conflict(
            "This game account is already visiting this alliance",
        ));
    }
    let count = visitor_repository::count(transaction, alliance_id).await?;
    if count >= MAX_VISITORS_PER_ALLIANCE {
        return Err(conflict(format!(
            "This alliance already has {MAX_VISITORS_PER_ALLIANCE} visitors (maximum reached)"
        )));
    }
    Ok(())
}

pub async fn visitors(pool: &PgPool, alliance_id: Uuid) -> ApiResult<Vec<AllianceVisitorResponse>> {
    Ok(visitor_repository::of_alliance(pool, alliance_id).await?)
}

pub async fn remove_visitor(
    pool: &PgPool,
    alliance_id: Uuid,
    game_account_id: Uuid,
) -> ApiResult<()> {
    let deleted = visitor_repository::delete_one(pool, alliance_id, game_account_id).await?;
    if !deleted {
        return Err(not_found("This game account is not visiting this alliance"));
    }
    Ok(())
}
