//! `/statistics/*` rows read straight from SQL.

use uuid::Uuid;

use crate::enums::game::SeasonStatus;

#[derive(Debug, sqlx::FromRow, serde::Serialize, utoipa::ToSchema)]
pub struct PlayerSeasonStatsResponse {
    pub id: Uuid,
    pub game_pseudo: String,
    pub alliance_group: Option<i32>,
    pub total_kos: i32,
    pub total_fights: f64,
    pub total_fights_weighted: f64,
    pub total_assists: i32,
    pub total_times_helped: i32,
    pub total_miniboss: i32,
    pub total_boss: i32,
    pub total_not_fought: i32,
    pub ratio: f64,
    pub wars_participated: i32,
    pub avg_fights_per_war: Option<f64>,
    pub avg_boss_miniboss_per_war: Option<f64>,
    pub is_current_member: bool,
}

#[derive(Debug, sqlx::FromRow, serde::Serialize, utoipa::ToSchema)]
#[schema(as = ChampionUsageResponse)]
pub struct ChampionUsage {
    pub champion_id: Uuid,
    pub champion_name: String,
    pub fight_count: i32,
    pub total_kos: i32,
    pub image_url: Option<String>,
}

#[derive(Debug, sqlx::FromRow, serde::Serialize, utoipa::ToSchema)]
pub struct PlayerSeasonOption {
    pub season_id: Uuid,
    pub number: i32,
    pub status: SeasonStatus,
}
