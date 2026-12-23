//! `/ascension-requests` (players) and `/admin/ascension-requests` (admins, audited).

use crate::shared::openapi::{ErrorResponse, ValidationErrorResponse, Tagged};
use utoipa_axum::routes;
use utoipa_axum::router::{OpenApiRouter, UtoipaMethodRouterExt};
use axum::Json;
use axum::extract::State;
use http::StatusCode;
use serde::{Deserialize, Serialize};
use uuid::Uuid;
use validator::Validate;

use crate::controllers::champion_controller::audit;
use crate::extractors::admin_extractor::AdminUser;
use crate::extractors::current_user_extractor::CurrentUser;
use crate::services::ascension_service::{self as service, AscensionRequestResponse};
use crate::shared::audit::{Audit, NoBody};
use crate::shared::error::ApiResult;
use crate::shared::extract::{self, Path};
use crate::state::AppState;

#[derive(Debug, Deserialize, Serialize, Validate, utoipa::ToSchema)]
pub struct AscensionRequestCreate {
    pub champion_id: Uuid,
}

const TAG: &str = "Ascension";

pub fn router(a: &Audit) -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(champion_ids))
        .routes(routes!(create))
        .routes(routes!(pending).map(|r| audit::<NoBody>(a, r)))
        .routes(routes!(accept).map(|r| audit::<NoBody>(a, r)))
        .routes(routes!(refuse).map(|r| audit::<NoBody>(a, r)))
        .tagged(TAG)
}

/// Champions with a pending ascension request.
#[utoipa::path(
    get,
    path = "/ascension-requests/champion-ids",
    responses(
        (status = 200, description = "Champion ids", body = Vec<Uuid>),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
    ),
)]
async fn champion_ids(_user: CurrentUser, State(state): State<AppState>) -> ApiResult<Json<Vec<Uuid>>> {
    Ok(Json(service::requested_champion_ids(&state.pool).await?))
}

/// Ask the admins to make a champion ascendable.
#[utoipa::path(
    post,
    path = "/ascension-requests",
    request_body = AscensionRequestCreate,
    responses(
        (status = 204, description = "Request recorded"),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 404, description = "Unknown champion", body = ErrorResponse),
        (status = 409, description = "Champion is already ascendable", body = ErrorResponse),
        (status = 422, description = "Invalid body", body = ValidationErrorResponse),
    ),
)]
async fn create(
    CurrentUser(user): CurrentUser,
    State(state): State<AppState>,
    extract::Json(body): extract::Json<AscensionRequestCreate>,
) -> ApiResult<StatusCode> {
    service::create(&state.pool, body.champion_id, user.id).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    get,
    path = "/admin/ascension-requests",
    responses(
        (status = 200, description = "Pending requests", body = Vec<AscensionRequestResponse>),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Not an admin", body = ErrorResponse),
    ),
)]
async fn pending(_admin: AdminUser, State(state): State<AppState>) -> ApiResult<Json<Vec<AscensionRequestResponse>>> {
    Ok(Json(service::pending(&state.pool).await?))
}

/// Make the champion ascendable and close its requests.
#[utoipa::path(
    post,
    path = "/admin/ascension-requests/{request_id}/accept",
    params(("request_id" = Uuid, Path)),
    responses(
        (status = 204, description = "Accepted"),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Not an admin", body = ErrorResponse),
        (status = 404, description = "Unknown request", body = ErrorResponse),
    ),
)]
async fn accept(_admin: AdminUser, State(state): State<AppState>, Path(request_id): Path<Uuid>) -> ApiResult<StatusCode> {
    service::accept(&state.pool, request_id).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Drop the champion's requests.
#[utoipa::path(
    delete,
    path = "/admin/ascension-requests/{request_id}",
    params(("request_id" = Uuid, Path)),
    responses(
        (status = 204, description = "Refused"),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Not an admin", body = ErrorResponse),
        (status = 404, description = "Unknown request", body = ErrorResponse),
    ),
)]
async fn refuse(_admin: AdminUser, State(state): State<AppState>, Path(request_id): Path<Uuid>) -> ApiResult<StatusCode> {
    service::refuse(&state.pool, request_id).await?;
    Ok(StatusCode::NO_CONTENT)
}
