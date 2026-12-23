//! SQL of alliances.

use sqlx::PgExecutor;
use uuid::Uuid;

/// Deleted alliances included.
pub async fn exists(executor: impl PgExecutor<'_>, id: Uuid) -> sqlx::Result<bool> {
    sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM alliance WHERE id = $1)").bind(id).fetch_one(executor).await
}
