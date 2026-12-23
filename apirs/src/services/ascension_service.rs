//! Ascension requests: a player asks admins to mark a champion ascendable.

use serde::Serialize;
use sqlx::PgPool;
use uuid::Uuid;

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
    Ok(sqlx::query_scalar("SELECT champion_id FROM ascension_request")
        .fetch_all(pool)
        .await?)
}

pub async fn create(pool: &PgPool, champion_id: Uuid, requester: Uuid) -> ApiResult<()> {
    let champion = champion_service::get(pool, champion_id).await?;
    if champion.is_ascendable {
        return Err(conflict("Champion is already ascendable"));
    }
    // ponytail: no mute check yet (Python's own ponytail), nor any ping to the admins.
    // Already requested, concurrently or not: the first requester stays.
    sqlx::query(
        "INSERT INTO ascension_request (id, created_at, champion_id, requester_user_id) \
         VALUES ($1, now(), $2, $3) ON CONFLICT DO NOTHING",
    )
    .bind(Uuid::now_v7())
    .bind(champion_id)
    .bind(requester)
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn pending(pool: &PgPool) -> ApiResult<Vec<AscensionRequestResponse>> {
    Ok(sqlx::query_as(
        r#"SELECT r.id, c.name AS champion_name, c.image_url, u.login AS requester_login
           FROM ascension_request r
           JOIN champion c ON c.id = r.champion_id
           JOIN "user" u ON u.id = r.requester_user_id
           ORDER BY r.created_at, r.id"#,
    )
    .fetch_all(pool)
    .await?)
}

async fn champion_of(pool: &PgPool, request_id: Uuid) -> ApiResult<Uuid> {
    sqlx::query_scalar("SELECT champion_id FROM ascension_request WHERE id = $1")
        .bind(request_id)
        .fetch_optional(pool)
        .await?
        .ok_or_else(|| not_found("Ascension request not found"))
}

pub async fn accept(pool: &PgPool, request_id: Uuid) -> ApiResult<()> {
    let champion_id = champion_of(pool, request_id).await?;
    let mut tx = pool.begin().await?;
    sqlx::query("UPDATE champion SET is_ascendable = true WHERE id = $1")
        .bind(champion_id)
        .execute(&mut *tx)
        .await?;
    champion_service::remove_resolved_ascension_requests(&mut *tx).await?;
    tx.commit().await?;
    Ok(())
}

pub async fn refuse(pool: &PgPool, request_id: Uuid) -> ApiResult<()> {
    champion_of(pool, request_id).await?;
    sqlx::query("DELETE FROM ascension_request WHERE id = $1")
        .bind(request_id)
        .execute(pool)
        .await?;
    Ok(())
}
