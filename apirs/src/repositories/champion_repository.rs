//! SQL of the champion catalogue.

use sqlx::PgExecutor;
use uuid::Uuid;

use crate::champion_columns;
use crate::models::champion_model::Champion;

pub async fn set_ascendable(executor: impl PgExecutor<'_>, champion_id: Uuid) -> sqlx::Result<()> {
    sqlx::query("UPDATE champion SET is_ascendable = true WHERE id = $1").bind(champion_id).execute(executor).await?;
    Ok(())
}

/// Every champion, by name.
pub async fn all_by_name(executor: impl PgExecutor<'_>) -> sqlx::Result<Vec<Champion>> {
    sqlx::query_as(concat!("SELECT ", champion_columns!("c"), " FROM champion c ORDER BY c.name")).fetch_all(executor).await
}
