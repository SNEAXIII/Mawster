//! `/catalog/*` and `/stats/public`: what anyone may read, signed in or not.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;
use validator::Validate;

use crate::champion_columns;
use crate::dto::champion_dto::ChampionResponse;
use crate::enums::game::SeasonStatus;
use crate::models::champion_model::Champion;
use crate::services::season_service;
use crate::shared::error::ApiResult;

#[derive(Debug, Deserialize, Validate)]
pub struct CatalogQuery {
    pub season_number: Option<i32>,
}

#[derive(Debug, Serialize)]
pub struct CatalogSeasonResponse {
    pub number: i32,
    pub status: SeasonStatus,
}

/// Every champion, with the saga roles of the chosen season, else the current one (none: all false).
pub async fn public_catalog(pool: &PgPool, season_number: Option<i32>) -> ApiResult<Value> {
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
    Ok(json!({ "season_number": season.map(|s| s.number), "champions": champions }))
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

pub async fn public_stats(pool: &PgPool) -> sqlx::Result<Value> {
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
    Ok(json!({
        "active_alliances": active_alliances,
        "participating_players": participating_players,
        "knowledge_base_fights": knowledge_base_fights,
        "wars_recorded": wars_recorded,
    }))
}
