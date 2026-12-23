//! Who may see what across alliances: the checks several domains share.

use sqlx::PgPool;
use uuid::Uuid;

use crate::models::game_account_model::GameAccount;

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
