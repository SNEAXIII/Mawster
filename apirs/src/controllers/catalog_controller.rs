//! `/catalog/*` and `/stats/public`: unauthenticated reads.

use axum::extract::State;
use axum::routing::get;
use axum::{Json, Router};
use serde_json::Value;

use crate::services::catalog_service::{self as service, CatalogQuery, CatalogSeasonResponse};
use crate::shared::error::ApiResult;
use crate::shared::extract::Query;
use crate::state::AppState;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/catalog/champions", get(champions))
        .route("/catalog/seasons", get(seasons))
        .route("/stats/public", get(public_stats))
}

async fn champions(State(s): State<AppState>, Query(q): Query<CatalogQuery>) -> ApiResult<Json<Value>> {
    Ok(Json(service::public_catalog(&s.pool, q.season_number).await?))
}

async fn seasons(State(s): State<AppState>) -> ApiResult<Json<Vec<CatalogSeasonResponse>>> {
    Ok(Json(service::regular_seasons(&s.pool).await?))
}

async fn public_stats(State(s): State<AppState>) -> ApiResult<Json<Value>> {
    Ok(Json(service::public_stats(&s.pool).await?))
}
