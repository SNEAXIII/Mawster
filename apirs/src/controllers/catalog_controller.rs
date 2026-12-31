//! `/catalog/*` and `/stats/public`: unauthenticated reads.

use axum::Json;
use axum::extract::State;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::services::catalog_service::{
    self, CatalogQuery, CatalogResponse, CatalogSeasonResponse, PublicStatsResponse,
};
use crate::shared::error::ApiResult;
use crate::shared::extract::Query;
use crate::shared::openapi::{ErrorResponse, Tagged, ValidationErrorResponse};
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
async fn champions(
    State(state): State<AppState>,
    Query(query): Query<CatalogQuery>,
) -> ApiResult<Json<CatalogResponse>> {
    Ok(Json(
        catalog_service::public_catalog(&state.pool, query.season_number).await?,
    ))
}

/// Regular seasons, newest first.
#[utoipa::path(
    get,
    path = "/catalog/seasons",
    security(()),
    responses((status = 200, description = "Regular seasons", body = Vec<CatalogSeasonResponse>)),
)]
async fn seasons(State(state): State<AppState>) -> ApiResult<Json<Vec<CatalogSeasonResponse>>> {
    Ok(Json(catalog_service::regular_seasons(&state.pool).await?))
}

/// Landing-page counters.
#[utoipa::path(
    get,
    path = "/stats/public",
    security(()),
    responses((status = 200, description = "Public counters", body = PublicStatsResponse)),
)]
async fn public_stats(State(state): State<AppState>) -> ApiResult<Json<PublicStatsResponse>> {
    Ok(Json(catalog_service::public_stats(&state.pool).await?))
}
