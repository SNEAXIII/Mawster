//! `/statistics/*` rows read straight from SQL.

use serde::Deserialize;
use uuid::Uuid;
use validator::Validate;

use crate::enums::game::SeasonStatus;
use crate::shared::extract::py_bool;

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

#[derive(Debug, serde::Serialize, utoipa::ToSchema)]
pub struct PlayerSeasonAllianceResponse {
    pub name: String,
    pub tag: String,
}

#[derive(Debug, Deserialize, Validate, utoipa::IntoParams)]
pub struct ChampionUsageQuery {
    pub game_account_id: Option<Uuid>,
    pub war_id: Option<Uuid>,
    pub alliance_group: Option<i32>,
    #[serde(default, deserialize_with = "py_bool::option")]
    pub deathless: Option<bool>,
    #[serde(default = "attacker")]
    #[validate(regex(path = *PERSPECTIVE_RE))]
    pub perspective: String,
    pub season_id: Option<Uuid>,
}

pub fn attacker() -> String {
    "attacker".into()
}

pub static PERSPECTIVE_RE: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
    #[allow(clippy::unwrap_used)]
    regex::Regex::new("^(attacker|defender)$").unwrap()
});
