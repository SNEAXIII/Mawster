//! SQL of game accounts.

use sqlx::PgExecutor;
use uuid::Uuid;

/// The owner, deleted accounts included.
pub async fn owner_of(executor: impl PgExecutor<'_>, game_account_id: Uuid) -> sqlx::Result<Option<Uuid>> {
    sqlx::query_scalar("SELECT user_id FROM game_account WHERE id = $1").bind(game_account_id).fetch_optional(executor).await
}
