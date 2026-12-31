//! `/catalog/*` and `/stats/public`: what anyone may read, signed in or not.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;
use validator::Validate;

use crate::dto::champion_dto::ChampionResponse;
use crate::enums::game::SeasonStatus;
use crate::repositories::season_repository;
use crate::repositories::{catalog_repository, champion_repository};
use crate::services::season_service;
use crate::shared::error::ApiResult;

#[derive(Debug, Deserialize, Validate, IntoParams, utoipa::ToSchema)]
pub struct CatalogQuery {
    /// Season whose saga roles to show; the current season when absent.
    pub season_number: Option<i32>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct CatalogSeasonResponse {
    pub number: i32,
    pub status: SeasonStatus,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct CatalogResponse {
    /// The season the saga roles come from; `null` when there is none.
    pub season_number: Option<i32>,
    pub champions: Vec<ChampionResponse>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PublicStatsResponse {
    /// Alliances that recorded a war over the last 30 days.
    pub active_alliances: i64,
    pub participating_players: i64,
    pub knowledge_base_fights: i64,
    pub wars_recorded: i64,
}

/// Every champion, with the saga roles of the chosen season, else the current one (none: all false).
pub async fn public_catalog(
    pool: &PgPool,
    season_number: Option<i32>,
) -> ApiResult<CatalogResponse> {
    let season = match season_number {
        Some(number) => Some(season_service::by_number(pool, number).await?),
        None => season_service::current(pool).await?,
    };
    let saga: HashMap<Uuid, (bool, bool)> = match &season {
        Some(season) => season_service::saga_roles(pool, season.id)
            .await?
            .into_iter()
            .map(|r| (r.champion_id, (r.is_saga_attacker, r.is_saga_defender)))
            .collect(),
        None => HashMap::new(),
    };
    let champions: Vec<ChampionResponse> = champion_repository::all_by_name(pool)
        .await?
        .into_iter()
        .map(|c| {
            let roles = saga.get(&c.id).copied().unwrap_or_default();
            ChampionResponse::new(c, roles)
        })
        .collect();
    Ok(CatalogResponse {
        season_number: season.map(|s| s.number),
        champions,
    })
}

pub async fn regular_seasons(pool: &PgPool) -> sqlx::Result<Vec<CatalogSeasonResponse>> {
    Ok(season_repository::regular(pool)
        .await?
        .into_iter()
        .map(|s| CatalogSeasonResponse {
            number: s.number,
            status: s.status,
        })
        .collect())
}

pub async fn public_stats(pool: &PgPool) -> sqlx::Result<PublicStatsResponse> {
    Ok(PublicStatsResponse {
        active_alliances: catalog_repository::active_alliances(pool).await?,
        participating_players: catalog_repository::participating_players(pool).await?,
        knowledge_base_fights: catalog_repository::knowledge_base_fights(pool).await?,
        wars_recorded: catalog_repository::wars_recorded(pool).await?,
    })
}
