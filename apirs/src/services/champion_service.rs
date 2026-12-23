//! The champion catalog: listing with filters, admin toggles, bulk load.

use sqlx::PgPool;
use uuid::Uuid;

use crate::dto::champion_dto::{
    CHAMPION_CLASSES, ChampionListQuery, ChampionLoadRequest, ChampionPaginatedResponse, ChampionResponse,
};
use crate::models::champion_model::Champion;
use crate::repositories::champion_repository::{self as repo, ChampionFlag};
use crate::shared::error::{ApiResult, not_found};

pub const CHAMPION_NOT_FOUND: &str = "Champion introuvable";

pub async fn find<'e>(executor: impl sqlx::PgExecutor<'e>, id: Uuid) -> sqlx::Result<Option<Champion>> {
    repo::find(executor, id).await
}

pub async fn get(pool: &PgPool, id: Uuid) -> ApiResult<Champion> {
    find(pool, id).await?.ok_or_else(|| not_found(CHAMPION_NOT_FOUND))
}

pub async fn list(pool: &PgPool, query: &ChampionListQuery) -> ApiResult<ChampionPaginatedResponse> {
    let total = repo::count(pool, query).await?;
    let rows = repo::page(pool, query).await?;
    Ok(ChampionPaginatedResponse {
        champions: rows
            .into_iter()
            .map(|row| ChampionResponse::new(row.champion, (row.saga_attacker, row.saga_defender)))
            .collect(),
        total_champions: total,
        total_pages: (total + query.size - 1) / query.size,
        current_page: query.page,
    })
}

pub async fn update_alias(pool: &PgPool, id: Uuid, alias: Option<&str>) -> ApiResult<()> {
    get(pool, id).await?;
    Ok(repo::set_alias(pool, id, alias).await?)
}

async fn toggle(pool: &PgPool, id: Uuid, flag: ChampionFlag) -> ApiResult<bool> {
    get(pool, id).await?;
    Ok(repo::toggle(pool, id, flag).await?)
}

pub async fn toggle_ascendable(pool: &PgPool, id: Uuid) -> ApiResult<bool> {
    let value = toggle(pool, id, ChampionFlag::Ascendable).await?;
    if value {
        remove_resolved_ascension_requests(pool).await?;
    }
    Ok(value)
}

pub async fn toggle_seven_stars(pool: &PgPool, id: Uuid) -> ApiResult<bool> {
    toggle(pool, id, ChampionFlag::SevenStars).await
}

pub async fn toggle_prefight(pool: &PgPool, id: Uuid) -> ApiResult<bool> {
    toggle(pool, id, ChampionFlag::Prefight).await
}

/// Drop every ascension request whose champion is now ascendable.
pub async fn remove_resolved_ascension_requests<'e>(executor: impl sqlx::PgExecutor<'e>) -> sqlx::Result<()> {
    repo::remove_resolved_ascension_requests(executor).await
}

pub struct LoadResult {
    pub created: i64,
    pub updated: i64,
    pub skipped: i64,
}

/// Upsert by name; an unknown class is skipped.
pub async fn load(pool: &PgPool, items: &[ChampionLoadRequest]) -> ApiResult<LoadResult> {
    let mut result = LoadResult { created: 0, updated: 0, skipped: 0 };
    let mut tx = pool.begin().await?;
    for item in items {
        if !CHAMPION_CLASSES.contains(&item.champion_class.as_str()) {
            result.skipped += 1;
            continue;
        }
        if let Some(id) = repo::id_by_name(&mut *tx, &item.name).await? {
            repo::update_from_load(&mut *tx, id, item).await?;
            result.updated += 1;
        } else {
            repo::insert_from_load(&mut *tx, item).await?;
            result.created += 1;
        }
    }
    repo::remove_resolved_ascension_requests(&mut *tx).await?;
    tx.commit().await?;
    Ok(result)
}

pub async fn delete(pool: &PgPool, id: Uuid) -> ApiResult<()> {
    get(pool, id).await?;
    let mut tx = pool.begin().await?;
    // The ORM cascade on `saga_roles`; any roster entry still pointing here fails the delete.
    repo::delete_saga_roles(&mut *tx, id).await?;
    repo::delete(&mut *tx, id).await?;
    tx.commit().await?;
    Ok(())
}
