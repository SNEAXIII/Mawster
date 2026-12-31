//! `/statistics/player/{game_account_id}*`: one account's own stats, across alliances.

use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use uuid::Uuid;
use validator::Validate;

use crate::dto::statistic_dto::PlayerSeasonAllianceResponse;
use crate::enums::game::FightStatus;
use crate::repositories::{game_account_repository, statistic_repository};
use crate::services::statistic_service::{ChampionUsage, PERSPECTIVE_RE, attacker};
use crate::shared::error::{ApiResult, not_found};
use crate::shared::extract::py_bool;

/// Only the owner sees an account's stats (deleted accounts included, as Python's `session.get`).
async fn guard_can_view(pool: &PgPool, user_id: Uuid, game_account_id: Uuid) -> ApiResult<()> {
    let owner = game_account_repository::owner_of(pool, game_account_id).await?;
    if owner != Some(user_id) {
        return Err(not_found("Game account not found"));
    }
    Ok(())
}

pub use crate::dto::statistic_dto::PlayerSeasonOption;

/// Seasons the account fought in, newest first.
pub async fn seasons(
    pool: &PgPool,
    user_id: Uuid,
    game_account_id: Uuid,
) -> ApiResult<Vec<PlayerSeasonOption>> {
    guard_can_view(pool, user_id, game_account_id).await?;
    Ok(statistic_repository::seasons_of_account(pool, game_account_id).await?)
}

#[derive(Debug, Deserialize, Validate, utoipa::IntoParams)]
pub struct PlayerStatsQuery {
    pub season_id: Option<Uuid>,
}

#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct PlayerStatsCardResponse {
    pub ratio: f64,
    pub total_kos: i64,
    pub total_not_fought: i64,
    pub total_fights: f64,
    pub total_assists: i64,
    pub wars_participated: i64,
    /// Latest fights in a row without a KO, across every season.
    pub win_streak: i64,
}

#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct RatioEvolutionPoint {
    pub label: String,
    pub ratio: f64,
    pub fights: f64,
}

#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct PlayerStatsResponse {
    pub card: PlayerStatsCardResponse,
    /// By war inside a season, else by season.
    pub evolution: Vec<RatioEvolutionPoint>,
    pub alliances: Vec<PlayerSeasonAllianceResponse>,
}

pub async fn stats(
    pool: &PgPool,
    user_id: Uuid,
    game_account_id: Uuid,
    season_id: Option<Uuid>,
) -> ApiResult<PlayerStatsResponse> {
    guard_can_view(pool, user_id, game_account_id).await?;
    let card = statistic_repository::player_card(pool, game_account_id, season_id).await?;
    let assists = statistic_repository::player_assists(pool, game_account_id, season_id).await?;
    let evolution = match season_id {
        Some(season) => {
            statistic_repository::evolution_by_war(pool, game_account_id, season).await?
        }
        None => statistic_repository::evolution_by_season(pool, game_account_id).await?,
    };
    let alliances =
        statistic_repository::player_alliances(pool, game_account_id, season_id).await?;
    Ok(PlayerStatsResponse {
        card: PlayerStatsCardResponse {
            ratio: card.ratio,
            total_kos: card.kos,
            total_not_fought: card.not_done,
            total_fights: card.fights,
            total_assists: assists,
            wars_participated: card.wars,
            win_streak: win_streak(pool, game_account_id).await?,
        },
        evolution: evolution
            .into_iter()
            .map(|point| RatioEvolutionPoint {
                label: point.label,
                ratio: point.ratio,
                fights: point.fights,
            })
            .collect(),
        alliances,
    })
}

/// Latest fights in a row without a KO, across every season; an assist counts only when it took a KO.
async fn win_streak(pool: &PgPool, game_account_id: Uuid) -> sqlx::Result<i64> {
    let rows = statistic_repository::streak_fights(pool, game_account_id).await?;
    let mut streak = 0;
    for fight in rows {
        if fight.ko_count > 0 || fight.status == FightStatus::NotDone {
            break;
        }
        streak += 1;
    }
    Ok(streak)
}

#[derive(Debug, Deserialize, Validate, utoipa::IntoParams)]
pub struct PlayerUsageQuery {
    pub season_id: Option<Uuid>,
    #[serde(default, deserialize_with = "py_bool::option")]
    pub deathless: Option<bool>,
    #[serde(default = "attacker")]
    #[validate(regex(path = *PERSPECTIVE_RE))]
    pub perspective: String,
}

pub async fn champion_usage(
    pool: &PgPool,
    user_id: Uuid,
    game_account_id: Uuid,
    query: &PlayerUsageQuery,
) -> ApiResult<Vec<ChampionUsage>> {
    guard_can_view(pool, user_id, game_account_id).await?;
    Ok(statistic_repository::player_champion_usage(
        pool,
        game_account_id,
        query.season_id,
        query.deathless,
        &query.perspective,
    )
    .await?)
}
