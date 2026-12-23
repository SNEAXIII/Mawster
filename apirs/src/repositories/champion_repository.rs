//! SQL of the champion catalogue.

use sqlx::PgExecutor;
use uuid::Uuid;

pub async fn set_ascendable(executor: impl PgExecutor<'_>, champion_id: Uuid) -> sqlx::Result<()> {
    sqlx::query("UPDATE champion SET is_ascendable = true WHERE id = $1").bind(champion_id).execute(executor).await?;
    Ok(())
}
