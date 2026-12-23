//! `/statistics/*`.

use axum::extract::State;
use axum::routing::get;
use axum::{Json, Router};
use serde_json::Value;
use uuid::Uuid;

use crate::extractors::current_user_extractor::CurrentUser;
use crate::services::player_stats_service::{self as player, PlayerStatsQuery, PlayerUsageQuery};
use crate::services::statistic_service::{self as service, ChampionUsageQuery, SeasonQuery, SeasonStatsQuery};
use crate::shared::error::ApiResult;
use crate::shared::extract::{Path, Query};
use crate::state::AppState;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/statistics/current_season/{alliance_id}", get(current_season))
        .route("/statistics/season-wars/{alliance_id}", get(season_wars))
        .route("/statistics/champion-usage/{alliance_id}", get(champion_usage))
        .route("/statistics/player/{game_account_id}", get(player_stats))
        .route("/statistics/player/{game_account_id}/champion-usage", get(player_usage))
        .route("/statistics/player/{game_account_id}/seasons", get(player_seasons))
}

type JsonResult = ApiResult<Json<Value>>;

async fn current_season(CurrentUser(u): CurrentUser, State(s): State<AppState>, Path(id): Path<Uuid>, Query(q): Query<SeasonStatsQuery>) -> JsonResult {
    Ok(Json(service::season_statistics(&s.pool, u.id, id, &q).await?))
}

async fn season_wars(CurrentUser(u): CurrentUser, State(s): State<AppState>, Path(id): Path<Uuid>, Query(q): Query<SeasonQuery>) -> JsonResult {
    Ok(Json(service::season_wars(&s.pool, u.id, id, q.season_id).await?))
}

async fn champion_usage(CurrentUser(u): CurrentUser, State(s): State<AppState>, Path(id): Path<Uuid>, Query(q): Query<ChampionUsageQuery>) -> JsonResult {
    Ok(Json(service::champion_usage(&s.pool, u.id, id, &q).await?))
}

async fn player_stats(CurrentUser(u): CurrentUser, State(s): State<AppState>, Path(id): Path<Uuid>, Query(q): Query<PlayerStatsQuery>) -> JsonResult {
    Ok(Json(player::stats(&s.pool, u.id, id, q.season_id).await?))
}

async fn player_usage(CurrentUser(u): CurrentUser, State(s): State<AppState>, Path(id): Path<Uuid>, Query(q): Query<PlayerUsageQuery>) -> JsonResult {
    Ok(Json(player::champion_usage(&s.pool, u.id, id, &q).await?))
}

async fn player_seasons(CurrentUser(u): CurrentUser, State(s): State<AppState>, Path(id): Path<Uuid>) -> JsonResult {
    Ok(Json(player::seasons(&s.pool, u.id, id).await?))
}
