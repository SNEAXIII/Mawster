//! `/admin/seasons` (admins, audited) and `/seasons` (members).

use crate::shared::openapi::{ErrorResponse, ValidationErrorResponse, Tagged};
use utoipa_axum::routes;
use utoipa_axum::router::{OpenApiRouter, UtoipaMethodRouterExt};
use axum::Json;
use axum::extract::State;
use http::StatusCode;
use uuid::Uuid;

use crate::controllers::champion_controller::audit;
use crate::extractors::admin_extractor::AdminUser;
use crate::extractors::current_user_extractor::CurrentUser;
use crate::services::season_service::{self, SagaRoleResponse, SagaRoleUpsertRequest, SeasonCreateRequest, SeasonResponse};
use crate::shared::audit::{Audit, Dto, NoBody};
use crate::shared::error::ApiResult;
use crate::shared::extract::{Json as Body, Path};
use crate::state::AppState;

const TAG: &str = "Seasons";

pub fn router(audit_log: &Audit) -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(create).map(|r| audit::<Dto<SeasonCreateRequest>>(audit_log, r)))
        .routes(routes!(list).map(|r| audit::<NoBody>(audit_log, r)))
        .routes(routes!(open).map(|r| audit::<NoBody>(audit_log, r)))
        .routes(routes!(revert).map(|r| audit::<NoBody>(audit_log, r)))
        .routes(routes!(close).map(|r| audit::<NoBody>(audit_log, r)))
        .routes(routes!(saga).map(|r| audit::<NoBody>(audit_log, r)))
        .routes(routes!(upsert_saga).map(|r| audit::<Dto<SagaRoleUpsertRequest>>(audit_log, r)))
        .routes(routes!(list_public))
        .routes(routes!(current))
        .tagged(TAG)
}

#[utoipa::path(
    post,
    path = "/admin/seasons",
    request_body = SeasonCreateRequest,
    responses(
        (status = 201, description = "Season created", body = SeasonResponse),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Not an admin", body = ErrorResponse),
        (status = 409, description = "Number taken, or another season is current", body = ErrorResponse),
        (status = 422, description = "Invalid body", body = ValidationErrorResponse),
    ),
)]
async fn create(_admin: AdminUser, State(state): State<AppState>, Body(body): Body<SeasonCreateRequest>) -> ApiResult<(StatusCode, Json<SeasonResponse>)> {
    Ok((StatusCode::CREATED, Json(season_service::create(&state.pool, body.number, body.format).await?.into())))
}

#[utoipa::path(
    get,
    path = "/admin/seasons",
    responses(
        (status = 200, description = "Every season", body = Vec<SeasonResponse>),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Not an admin", body = ErrorResponse),
    ),
)]
async fn list(_admin: AdminUser, State(state): State<AppState>) -> ApiResult<Json<Vec<SeasonResponse>>> {
    Ok(Json(season_service::all(&state.pool).await?.into_iter().map(Into::into).collect()))
}

/// Make the season the active one.
#[utoipa::path(
    patch,
    path = "/admin/seasons/{season_id}/open",
    responses(
        (status = 200, description = "Season opened", body = SeasonResponse),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Not an admin", body = ErrorResponse),
        (status = 404, description = "Unknown season", body = ErrorResponse),
        (status = 409, description = "Another season is current", body = ErrorResponse),
    ),
)]
async fn open(_admin: AdminUser, State(state): State<AppState>, Path(id): Path<Uuid>) -> ApiResult<Json<SeasonResponse>> {
    Ok(Json(season_service::open(&state.pool, id).await?.into()))
}

/// Move a closed season back to pre-season.
#[utoipa::path(
    patch,
    path = "/admin/seasons/{season_id}/revert",
    responses(
        (status = 200, description = "Season reverted", body = SeasonResponse),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Not an admin", body = ErrorResponse),
        (status = 404, description = "Unknown season", body = ErrorResponse),
        (status = 409, description = "Season not closed, or another season is current", body = ErrorResponse),
    ),
)]
async fn revert(_admin: AdminUser, State(state): State<AppState>, Path(id): Path<Uuid>) -> ApiResult<Json<SeasonResponse>> {
    Ok(Json(season_service::revert(&state.pool, id).await?.into()))
}

#[utoipa::path(
    patch,
    path = "/admin/seasons/{season_id}/close",
    responses(
        (status = 200, description = "Season closed", body = SeasonResponse),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Not an admin", body = ErrorResponse),
        (status = 404, description = "Unknown season", body = ErrorResponse),
    ),
)]
async fn close(_admin: AdminUser, State(state): State<AppState>, Path(id): Path<Uuid>) -> ApiResult<Json<SeasonResponse>> {
    Ok(Json(season_service::close(&state.pool, id).await?.into()))
}

/// Saga roles set for the season.
#[utoipa::path(
    get,
    path = "/admin/seasons/{season_id}/saga",
    responses(
        (status = 200, description = "Saga roles", body = Vec<SagaRoleResponse>),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Not an admin", body = ErrorResponse),
    ),
)]
async fn saga(_admin: AdminUser, State(state): State<AppState>, Path(id): Path<Uuid>) -> ApiResult<Json<Vec<SagaRoleResponse>>> {
    Ok(Json(season_service::saga_roles(&state.pool, id).await?))
}

/// Set a champion's saga roles; an unknown season or champion is a 500, as in Python.
#[utoipa::path(
    put,
    path = "/admin/seasons/{season_id}/saga/{champion_id}",
    request_body = SagaRoleUpsertRequest,
    responses(
        (status = 200, description = "Saga role", body = SagaRoleResponse),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Not an admin", body = ErrorResponse),
        (status = 422, description = "Invalid body", body = ValidationErrorResponse),
    ),
)]
async fn upsert_saga(
    _admin: AdminUser,
    State(state): State<AppState>,
    Path((season_id, champion_id)): Path<(Uuid, Uuid)>,
    Body(body): Body<SagaRoleUpsertRequest>,
) -> ApiResult<Json<SagaRoleResponse>> {
    Ok(Json(season_service::upsert_saga_role(&state.pool, season_id, champion_id, &body).await?))
}

/// Every season, for members and visitors of an alliance.
#[utoipa::path(
    get,
    path = "/seasons",
    responses(
        (status = 200, description = "Every season", body = Vec<SeasonResponse>),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Caller is in no alliance", body = ErrorResponse),
    ),
)]
async fn list_public(CurrentUser(user): CurrentUser, State(state): State<AppState>) -> ApiResult<Json<Vec<SeasonResponse>>> {
    season_service::guard_user_in_alliance(&state.pool, user.id).await?;
    Ok(Json(season_service::all(&state.pool).await?.into_iter().map(Into::into).collect()))
}

#[utoipa::path(
    get,
    path = "/seasons/current",
    responses(
        (status = 200, description = "The current season, or null", body = Option<SeasonResponse>),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
    ),
)]
async fn current(_user: CurrentUser, State(state): State<AppState>) -> ApiResult<Json<Option<SeasonResponse>>> {
    Ok(Json(season_service::current(&state.pool).await?.map(Into::into)))
}
