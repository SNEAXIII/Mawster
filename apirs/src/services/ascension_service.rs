//! Ascension requests: a player asks admins to mark a champion ascendable.

use serde::Serialize;
use sqlx::PgPool;
use uuid::Uuid;

use crate::repositories::ascension_repository as repo;
use crate::services::champion_service;
use crate::shared::error::{ApiResult, conflict, not_found};

#[derive(Debug, Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct AscensionRequestResponse {
    pub id: Uuid,
    pub champion_name: String,
    pub image_url: Option<String>,
    pub requester_login: String,
}

pub async fn requested_champion_ids(pool: &PgPool) -> ApiResult<Vec<Uuid>> {
    Ok(repo::requested_champion_ids(pool.clone()).await?)
}

pub async fn create(pool: &PgPool, champion_id: Uuid, requester: Uuid) -> ApiResult<()> {
    let champion = champion_service::get(pool, champion_id).await?;
    if champion.is_ascendable {
        return Err(conflict("Champion is already ascendable"));
    }
    // ponytail: no mute check yet (Python's own ponytail), nor any ping to the admins.
    Ok(repo::insert(pool, champion_id, requester).await?)
}

pub async fn pending(pool: &PgPool) -> ApiResult<Vec<AscensionRequestResponse>> {
    Ok(repo::pending(pool).await?)
}

async fn champion_of(pool: &PgPool, request_id: Uuid) -> ApiResult<Uuid> {
    repo::champion_of(pool, request_id).await?.ok_or_else(|| not_found("Ascension request not found"))
}

pub async fn accept(pool: &PgPool, request_id: Uuid) -> ApiResult<()> {
    let champion_id = champion_of(pool, request_id).await?;
    let mut tx = pool.begin().await?;
    crate::repositories::champion_repository::set_ascendable(&mut *tx, champion_id).await?;
    champion_service::remove_resolved_ascension_requests(&mut *tx).await?;
    tx.commit().await?;
    Ok(())
}

pub async fn refuse(pool: &PgPool, request_id: Uuid) -> ApiResult<()> {
    champion_of(pool, request_id).await?;
    Ok(repo::delete(pool, request_id).await?)
}
