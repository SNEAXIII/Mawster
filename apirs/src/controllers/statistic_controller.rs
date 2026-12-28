//! `/statistics/*`.

use axum::Json;
use axum::extract::State;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;
use uuid::Uuid;

use crate::extractors::current_user_extractor::CurrentUser;
use crate::services::player_stats_service::{
    self, PlayerSeasonOption, PlayerStatsQuery, PlayerStatsResponse, PlayerUsageQuery,
};
use crate::services::statistic_service::{
    self, ChampionUsage, ChampionUsageQuery, PlayerSeasonStatsResponse, SeasonQuery, SeasonStatsQuery,
    SeasonWarStatsResponse,
};
use crate::shared::error::ApiResult;
use crate::shared::extract::{Path, Query};
use crate::shared::openapi::{ErrorResponse, Tagged, ValidationErrorResponse};
use crate::state::AppState;

const TAG: &str = "Statistics";

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(current_season))
        .routes(routes!(season_wars))
        .routes(routes!(champion_usage))
        .routes(routes!(player_stats))
        .routes(routes!(player_usage))
        .routes(routes!(player_seasons))
        .tagged(TAG)
}

/// Per-player totals over a season's ended wars (the current season by default).
#[utoipa::path(
    get,
    path = "/statistics/current_season/{alliance_id}",
    params(SeasonStatsQuery),
    responses(
        (status = 200, description = "One row per player; empty without a season", body = Vec<PlayerSeasonStatsResponse>),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 404, description = "Unknown alliance, or caller not a member or visitor", body = ErrorResponse),
        (status = 422, description = "Invalid query", body = ValidationErrorResponse),
    ),
)]
async fn current_season(
    CurrentUser(user): CurrentUser,
    State(state): State<AppState>,
    Path(alliance_id): Path<Uuid>,
    Query(query): Query<SeasonStatsQuery>,
) -> ApiResult<Json<Vec<PlayerSeasonStatsResponse>>> {
    Ok(Json(statistic_service::season_statistics(&state.pool, user.id, alliance_id, &query).await?))
}

/// Deaths per war and battlegroup over a season.
#[utoipa::path(
    get,
    path = "/statistics/season-wars/{alliance_id}",
    params(SeasonQuery),
    responses(
        (status = 200, description = "Wars in order; empty without a season", body = Vec<SeasonWarStatsResponse>),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Caller not a member or visitor", body = ErrorResponse),
        (status = 404, description = "Unknown alliance", body = ErrorResponse),
        (status = 422, description = "Invalid query", body = ValidationErrorResponse),
    ),
)]
async fn season_wars(
    CurrentUser(user): CurrentUser,
    State(state): State<AppState>,
    Path(alliance_id): Path<Uuid>,
    Query(query): Query<SeasonQuery>,
) -> ApiResult<Json<Vec<SeasonWarStatsResponse>>> {
    Ok(Json(statistic_service::season_wars(&state.pool, user.id, alliance_id, query.season_id).await?))
}

/// Fights and KOs per champion used (or faced, `perspective=defender`).
#[utoipa::path(
    get,
    path = "/statistics/champion-usage/{alliance_id}",
    params(ChampionUsageQuery),
    responses(
        (status = 200, description = "Champions, most used first", body = Vec<ChampionUsage>),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Caller not a member or visitor", body = ErrorResponse),
        (status = 404, description = "Unknown alliance", body = ErrorResponse),
        (status = 422, description = "Invalid query", body = ValidationErrorResponse),
    ),
)]
async fn champion_usage(
    CurrentUser(user): CurrentUser,
    State(state): State<AppState>,
    Path(alliance_id): Path<Uuid>,
    Query(query): Query<ChampionUsageQuery>,
) -> ApiResult<Json<Vec<ChampionUsage>>> {
    Ok(Json(statistic_service::champion_usage(&state.pool, user.id, alliance_id, &query).await?))
}

/// One of the caller's accounts, across alliances.
#[utoipa::path(
    get,
    path = "/statistics/player/{game_account_id}",
    params(PlayerStatsQuery),
    responses(
        (status = 200, description = "Card, ratio evolution and alliances", body = PlayerStatsResponse),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 404, description = "Unknown account, or not the caller's", body = ErrorResponse),
        (status = 422, description = "Invalid query", body = ValidationErrorResponse),
    ),
)]
async fn player_stats(
    CurrentUser(user): CurrentUser,
    State(state): State<AppState>,
    Path(game_account_id): Path<Uuid>,
    Query(query): Query<PlayerStatsQuery>,
) -> ApiResult<Json<PlayerStatsResponse>> {
    Ok(Json(player_stats_service::stats(&state.pool, user.id, game_account_id, query.season_id).await?))
}

#[utoipa::path(
    get,
    path = "/statistics/player/{game_account_id}/champion-usage",
    params(PlayerUsageQuery),
    responses(
        (status = 200, description = "Champions, most used first", body = Vec<ChampionUsage>),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 404, description = "Unknown account, or not the caller's", body = ErrorResponse),
        (status = 422, description = "Invalid query", body = ValidationErrorResponse),
    ),
)]
async fn player_usage(
    CurrentUser(user): CurrentUser,
    State(state): State<AppState>,
    Path(game_account_id): Path<Uuid>,
    Query(query): Query<PlayerUsageQuery>,
) -> ApiResult<Json<Vec<ChampionUsage>>> {
    Ok(Json(player_stats_service::champion_usage(&state.pool, user.id, game_account_id, &query).await?))
}

/// Seasons the account fought in, for the season picker.
#[utoipa::path(
    get,
    path = "/statistics/player/{game_account_id}/seasons",
    responses(
        (status = 200, description = "Seasons, newest first", body = Vec<PlayerSeasonOption>),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 404, description = "Unknown account, or not the caller's", body = ErrorResponse),
    ),
)]
async fn player_seasons(
    CurrentUser(user): CurrentUser,
    State(state): State<AppState>,
    Path(game_account_id): Path<Uuid>,
) -> ApiResult<Json<Vec<PlayerSeasonOption>>> {
    Ok(Json(player_stats_service::seasons(&state.pool, user.id, game_account_id).await?))
}
