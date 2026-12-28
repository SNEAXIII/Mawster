//! `GET /me/dashboard`.

use axum::Json;
use axum::extract::State;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::extractors::current_user_extractor::CurrentUser;
use crate::services::dashboard_service::{self, DashboardQuery, PlayerDashboardResponse};
use crate::shared::error::ApiResult;
use crate::shared::extract::Query;
use crate::shared::openapi::{ErrorResponse, ValidationErrorResponse, Tagged};
use crate::state::AppState;

const TAG: &str = "Dashboard";

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new().routes(routes!(dashboard))
        .tagged(TAG)
}

/// What one of the caller's accounts has to act on right now.
#[utoipa::path(
    get,
    path = "/me/dashboard",
    params(DashboardQuery),
    responses(
        (status = 200, description = "Dashboard", body = PlayerDashboardResponse),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 404, description = "Unknown account, or not the caller's", body = ErrorResponse),
        (status = 422, description = "Invalid query", body = ValidationErrorResponse),
    ),
)]
async fn dashboard(
    CurrentUser(user): CurrentUser,
    State(state): State<AppState>,
    Query(query): Query<DashboardQuery>,
) -> ApiResult<Json<PlayerDashboardResponse>> {
    Ok(Json(dashboard_service::dashboard(&state.pool, user.id, query.game_account_id).await?))
}
