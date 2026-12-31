//! Ascension requests: a player asks admins to mark a champion ascendable.

use sqlx::PgPool;
use uuid::Uuid;

use crate::repositories::{ascension_repository, champion_repository};
use crate::services::champion_service;
use crate::shared::error::{ApiResult, conflict, not_found};

pub use crate::dto::ascension_dto::AscensionRequestResponse;

const REQUEST_NOT_FOUND: &str = "Ascension request not found";

pub async fn requested_champion_ids(pool: &PgPool) -> ApiResult<Vec<Uuid>> {
    Ok(ascension_repository::requested_champion_ids(pool).await?)
}

pub async fn create(pool: &PgPool, champion_id: Uuid, requester: Uuid) -> ApiResult<()> {
    let champion = champion_service::get(pool, champion_id).await?;
    if champion.is_ascendable {
        return Err(conflict("Champion is already ascendable"));
    }
    // ponytail: no mute check yet (Python's own ponytail), nor any ping to the admins.
    Ok(ascension_repository::insert(pool, champion_id, requester).await?)
}

pub async fn pending(pool: &PgPool) -> ApiResult<Vec<AscensionRequestResponse>> {
    Ok(ascension_repository::pending(pool).await?)
}

async fn get_requested_champion_id(pool: &PgPool, request_id: Uuid) -> ApiResult<Uuid> {
    ascension_repository::find_requested_champion_id(pool, request_id)
        .await?
        .ok_or_else(|| not_found(REQUEST_NOT_FOUND))
}

pub async fn accept(pool: &PgPool, request_id: Uuid) -> ApiResult<()> {
    let champion_id = get_requested_champion_id(pool, request_id).await?;
    let mut transaction = pool.begin().await?;
    champion_repository::set_ascendable(&mut *transaction, champion_id).await?;
    champion_repository::remove_resolved_ascension_requests(&mut *transaction).await?;
    transaction.commit().await?;
    Ok(())
}

pub async fn refuse(pool: &PgPool, request_id: Uuid) -> ApiResult<()> {
    if !ascension_repository::delete(pool, request_id).await? {
        return Err(not_found(REQUEST_NOT_FOUND));
    }
    Ok(())
}
