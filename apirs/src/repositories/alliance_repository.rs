//! SQL of alliances.

use sqlx::PgExecutor;
use uuid::Uuid;

/// Deleted alliances included.
pub async fn exists(executor: impl PgExecutor<'_>, id: Uuid) -> sqlx::Result<bool> {
    sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM alliance WHERE id = $1)").bind(id).fetch_one(executor).await
}

pub async fn exists_live(executor: impl PgExecutor<'_>, id: Uuid) -> sqlx::Result<bool> {
    sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM alliance WHERE id = $1 AND deleted_at IS NULL)").bind(id).fetch_one(executor).await
}

pub async fn elo(executor: impl PgExecutor<'_>, id: Uuid) -> sqlx::Result<Option<i32>> {
    sqlx::query_scalar("SELECT elo FROM alliance WHERE id = $1").bind(id).fetch_optional(executor).await
}
