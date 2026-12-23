//! `/catalog/*` and `/stats/public`: what anyone may read, signed in or not.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use uuid::Uuid;
use utoipa::{IntoParams, ToSchema};
use validator::Validate;

use crate::champion_columns;
use crate::dto::champion_dto::ChampionResponse;
use crate::enums::game::SeasonStatus;
use crate::models::champion_model::Champion;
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
pub async fn public_catalog(pool: &PgPool, season_number: Option<i32>) -> ApiResult<CatalogResponse> {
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
    let champions: Vec<Champion> = sqlx::query_as(concat!("SELECT ", champion_columns!("c"), " FROM champion c ORDER BY c.name"))
        .fetch_all(pool)
        .await?;
    let champions: Vec<ChampionResponse> = champions
        .into_iter()
        .map(|c| {
            let roles = saga.get(&c.id).copied().unwrap_or_default();
            ChampionResponse::new(c, roles)
        })
        .collect();
    Ok(CatalogResponse { season_number: season.map(|s| s.number), champions })
}

pub async fn regular_seasons(pool: &PgPool) -> sqlx::Result<Vec<CatalogSeasonResponse>> {
    Ok(season_service::regular_seasons(pool)
        .await?
        .into_iter()
        .map(|s| CatalogSeasonResponse { number: s.number, status: s.status })
        .collect())
}

/// `join_fight_context`: a record with its placement, war and attacker's roster entry, fought only.
const FIGHT_CONTEXT: &str = "FROM war_fight_record f \
    JOIN war_defense_placement p ON f.war_defense_placement_id = p.id \
    JOIN war w ON p.war_id = w.id \
    JOIN champion_user cu ON p.attacker_champion_user_id = cu.id \
    WHERE p.fight_status <> 'NOT_DONE'";

pub async fn public_stats(pool: &PgPool) -> sqlx::Result<PublicStatsResponse> {
    let active_alliances: i64 = sqlx::query_scalar(
        "SELECT count(DISTINCT alliance_id) FROM war WHERE created_at >= now() - interval '30 days'",
    )
    .fetch_one(pool)
    .await?;
    let participating_players: i64 =
        sqlx::query_scalar(sqlx::AssertSqlSafe(format!("SELECT count(DISTINCT cu.game_account_id) {FIGHT_CONTEXT}")))
            .fetch_one(pool)
            .await?;
    let knowledge_base_fights: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!("SELECT count(f.id) {FIGHT_CONTEXT}")))
        .fetch_one(pool)
        .await?;
    let wars_recorded: i64 = sqlx::query_scalar("SELECT count(id) FROM war").fetch_one(pool).await?;
    Ok(PublicStatsResponse { active_alliances, participating_players, knowledge_base_fights, wars_recorded })
}
