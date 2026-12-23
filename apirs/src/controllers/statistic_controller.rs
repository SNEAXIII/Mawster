//! `/statistics/*`.

use axum::Json;
use axum::extract::State;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;
use uuid::Uuid;

use crate::extractors::current_user_extractor::CurrentUser;
use crate::services::player_stats_service::{
    self as player, PlayerSeasonOption, PlayerStatsQuery, PlayerStatsResponse, PlayerUsageQuery,
};
use crate::services::statistic_service::{
    self as service, ChampionUsage, ChampionUsageQuery, PlayerSeasonStatsResponse, SeasonQuery, SeasonStatsQuery,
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
    params(("alliance_id" = Uuid, Path), SeasonStatsQuery),
    responses(
        (status = 200, description = "One row per player; empty without a season", body = Vec<PlayerSeasonStatsResponse>),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 404, description = "Unknown alliance, or caller not a member or visitor", body = ErrorResponse),
        (status = 422, description = "Invalid query", body = ValidationErrorResponse),
    ),
)]
async fn current_season(
    CurrentUser(u): CurrentUser,
    State(s): State<AppState>,
    Path(alliance_id): Path<Uuid>,
    Query(q): Query<SeasonStatsQuery>,
) -> ApiResult<Json<Vec<PlayerSeasonStatsResponse>>> {
    Ok(Json(service::season_statistics(&s.pool, u.id, alliance_id, &q).await?))
}

/// Deaths per war and battlegroup over a season.
#[utoipa::path(
    get,
    path = "/statistics/season-wars/{alliance_id}",
    params(("alliance_id" = Uuid, Path), SeasonQuery),
    responses(
        (status = 200, description = "Wars in order; empty without a season", body = Vec<SeasonWarStatsResponse>),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Caller not a member or visitor", body = ErrorResponse),
        (status = 404, description = "Unknown alliance", body = ErrorResponse),
        (status = 422, description = "Invalid query", body = ValidationErrorResponse),
    ),
)]
async fn season_wars(
    CurrentUser(u): CurrentUser,
    State(s): State<AppState>,
    Path(alliance_id): Path<Uuid>,
    Query(q): Query<SeasonQuery>,
) -> ApiResult<Json<Vec<SeasonWarStatsResponse>>> {
    Ok(Json(service::season_wars(&s.pool, u.id, alliance_id, q.season_id).await?))
}

/// Fights and KOs per champion used (or faced, `perspective=defender`).
#[utoipa::path(
    get,
    path = "/statistics/champion-usage/{alliance_id}",
    params(("alliance_id" = Uuid, Path), ChampionUsageQuery),
    responses(
        (status = 200, description = "Champions, most used first", body = Vec<ChampionUsage>),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Caller not a member or visitor", body = ErrorResponse),
        (status = 404, description = "Unknown alliance", body = ErrorResponse),
        (status = 422, description = "Invalid query", body = ValidationErrorResponse),
    ),
)]
async fn champion_usage(
    CurrentUser(u): CurrentUser,
    State(s): State<AppState>,
    Path(alliance_id): Path<Uuid>,
    Query(q): Query<ChampionUsageQuery>,
) -> ApiResult<Json<Vec<ChampionUsage>>> {
    Ok(Json(service::champion_usage(&s.pool, u.id, alliance_id, &q).await?))
}

/// One of the caller's accounts, across alliances.
#[utoipa::path(
    get,
    path = "/statistics/player/{game_account_id}",
    params(("game_account_id" = Uuid, Path), PlayerStatsQuery),
    responses(
        (status = 200, description = "Card, ratio evolution and alliances", body = PlayerStatsResponse),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 404, description = "Unknown account, or not the caller's", body = ErrorResponse),
        (status = 422, description = "Invalid query", body = ValidationErrorResponse),
    ),
)]
async fn player_stats(
    CurrentUser(u): CurrentUser,
    State(s): State<AppState>,
    Path(game_account_id): Path<Uuid>,
    Query(q): Query<PlayerStatsQuery>,
) -> ApiResult<Json<PlayerStatsResponse>> {
    Ok(Json(player::stats(&s.pool, u.id, game_account_id, q.season_id).await?))
}

#[utoipa::path(
    get,
    path = "/statistics/player/{game_account_id}/champion-usage",
    params(("game_account_id" = Uuid, Path), PlayerUsageQuery),
    responses(
        (status = 200, description = "Champions, most used first", body = Vec<ChampionUsage>),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 404, description = "Unknown account, or not the caller's", body = ErrorResponse),
        (status = 422, description = "Invalid query", body = ValidationErrorResponse),
    ),
)]
async fn player_usage(
    CurrentUser(u): CurrentUser,
    State(s): State<AppState>,
    Path(game_account_id): Path<Uuid>,
    Query(q): Query<PlayerUsageQuery>,
) -> ApiResult<Json<Vec<ChampionUsage>>> {
    Ok(Json(player::champion_usage(&s.pool, u.id, game_account_id, &q).await?))
}

/// Seasons the account fought in, for the season picker.
#[utoipa::path(
    get,
    path = "/statistics/player/{game_account_id}/seasons",
    params(("game_account_id" = Uuid, Path)),
    responses(
        (status = 200, description = "Seasons, newest first", body = Vec<PlayerSeasonOption>),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 404, description = "Unknown account, or not the caller's", body = ErrorResponse),
    ),
)]
async fn player_seasons(
    CurrentUser(u): CurrentUser,
    State(s): State<AppState>,
    Path(game_account_id): Path<Uuid>,
) -> ApiResult<Json<Vec<PlayerSeasonOption>>> {
    Ok(Json(player::seasons(&s.pool, u.id, game_account_id).await?))
}
