//! The roster of a whole alliance.

use sqlx::PgPool;
use uuid::Uuid;

use crate::dto::alliance_dto::{AllianceRosterEntryResponse, RosterFilters};
use crate::repositories::alliance_roster_repository;
use crate::services::roster_service;
use crate::shared::error::ApiResult;

/// Every matching champion instance of the alliance, by champion name.
pub async fn roster(
    pool: &PgPool,
    alliance_id: Uuid,
    filters: &RosterFilters,
) -> ApiResult<Vec<AllianceRosterEntryResponse>> {
    let saga = roster_service::current_saga(pool).await?;
    let mut rows = alliance_roster_repository::entries(pool, alliance_id, filters, &saga).await?;
    for row in &mut rows {
        let (is_saga_attacker, is_saga_defender) =
            saga.get(&row.champion_id).copied().unwrap_or_default();
        row.is_saga_attacker = is_saga_attacker;
        row.is_saga_defender = is_saga_defender;
    }
    Ok(rows)
}
