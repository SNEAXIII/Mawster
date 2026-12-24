//! `/catalog/*` and `/stats/public`: unauthenticated reads.

use axum::Json;
use axum::extract::State;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::services::catalog_service::{
    self as service, CatalogQuery, CatalogResponse, CatalogSeasonResponse, PublicStatsResponse,
};
use crate::shared::error::ApiResult;
use crate::shared::extract::Query;
use crate::shared::openapi::{ErrorResponse, ValidationErrorResponse, Tagged};
use crate::state::AppState;

const TAG: &str = "Catalog";

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(champions))
        .routes(routes!(seasons))
        .routes(routes!(public_stats))
        .tagged(TAG)
}

/// Every champion with its saga roles, for the public catalog.
#[utoipa::path(
    get,
    path = "/catalog/champions",
    security(()),
    params(CatalogQuery),
    responses(
        (status = 200, description = "Champions ordered by name", body = CatalogResponse),
        (status = 404, description = "Unknown season number", body = ErrorResponse),
        (status = 422, description = "Invalid query", body = ValidationErrorResponse),
    ),
)]
async fn champions(State(s): State<AppState>, Query(q): Query<CatalogQuery>) -> ApiResult<Json<CatalogResponse>> {
    Ok(Json(service::public_catalog(&s.pool, q.season_number).await?))
}

/// Regular seasons, newest first.
#[utoipa::path(
    get,
    path = "/catalog/seasons",
    security(()),
    responses((status = 200, description = "Regular seasons", body = Vec<CatalogSeasonResponse>)),
)]
async fn seasons(State(s): State<AppState>) -> ApiResult<Json<Vec<CatalogSeasonResponse>>> {
    Ok(Json(service::regular_seasons(&s.pool).await?))
}

/// Landing-page counters.
#[utoipa::path(
    get,
    path = "/stats/public",
    security(()),
    responses((status = 200, description = "Public counters", body = PublicStatsResponse)),
)]
async fn public_stats(State(s): State<AppState>) -> ApiResult<Json<PublicStatsResponse>> {
    Ok(Json(service::public_stats(&s.pool).await?))
}
