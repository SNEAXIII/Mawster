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
use crate::services::season_service::{self as service, SagaRoleResponse, SagaRoleUpsertRequest, SeasonCreateRequest, SeasonResponse};
use crate::shared::audit::{Audit, Dto, NoBody};
use crate::shared::error::ApiResult;
use crate::shared::extract::{Json as Body, Path};
use crate::state::AppState;

const TAG: &str = "Seasons";

pub fn router(a: &Audit) -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(create).map(|r| audit::<Dto<SeasonCreateRequest>>(a, r)))
        .routes(routes!(list).map(|r| audit::<NoBody>(a, r)))
        .routes(routes!(open).map(|r| audit::<NoBody>(a, r)))
        .routes(routes!(revert).map(|r| audit::<NoBody>(a, r)))
        .routes(routes!(close).map(|r| audit::<NoBody>(a, r)))
        .routes(routes!(saga).map(|r| audit::<NoBody>(a, r)))
        .routes(routes!(upsert_saga).map(|r| audit::<Dto<SagaRoleUpsertRequest>>(a, r)))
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
async fn create(_admin: AdminUser, State(s): State<AppState>, Body(body): Body<SeasonCreateRequest>) -> ApiResult<(StatusCode, Json<SeasonResponse>)> {
    Ok((StatusCode::CREATED, Json(service::create(&s.pool, body.number, body.format).await?.into())))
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
async fn list(_admin: AdminUser, State(s): State<AppState>) -> ApiResult<Json<Vec<SeasonResponse>>> {
    Ok(Json(service::all(&s.pool).await?.into_iter().map(Into::into).collect()))
}

/// Make the season the active one.
#[utoipa::path(
    patch,
    path = "/admin/seasons/{season_id}/open",
    params(("season_id" = Uuid, Path)),
    responses(
        (status = 200, description = "Season opened", body = SeasonResponse),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Not an admin", body = ErrorResponse),
        (status = 404, description = "Unknown season", body = ErrorResponse),
        (status = 409, description = "Another season is current", body = ErrorResponse),
    ),
)]
async fn open(_admin: AdminUser, State(s): State<AppState>, Path(id): Path<Uuid>) -> ApiResult<Json<SeasonResponse>> {
    Ok(Json(service::open(&s.pool, id).await?.into()))
}

/// Move a closed season back to pre-season.
#[utoipa::path(
    patch,
    path = "/admin/seasons/{season_id}/revert",
    params(("season_id" = Uuid, Path)),
    responses(
        (status = 200, description = "Season reverted", body = SeasonResponse),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Not an admin", body = ErrorResponse),
        (status = 404, description = "Unknown season", body = ErrorResponse),
        (status = 409, description = "Season not closed, or another season is current", body = ErrorResponse),
    ),
)]
async fn revert(_admin: AdminUser, State(s): State<AppState>, Path(id): Path<Uuid>) -> ApiResult<Json<SeasonResponse>> {
    Ok(Json(service::revert(&s.pool, id).await?.into()))
}

#[utoipa::path(
    patch,
    path = "/admin/seasons/{season_id}/close",
    params(("season_id" = Uuid, Path)),
    responses(
        (status = 200, description = "Season closed", body = SeasonResponse),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Not an admin", body = ErrorResponse),
        (status = 404, description = "Unknown season", body = ErrorResponse),
    ),
)]
async fn close(_admin: AdminUser, State(s): State<AppState>, Path(id): Path<Uuid>) -> ApiResult<Json<SeasonResponse>> {
    Ok(Json(service::close(&s.pool, id).await?.into()))
}

/// Saga roles set for the season.
#[utoipa::path(
    get,
    path = "/admin/seasons/{season_id}/saga",
    params(("season_id" = Uuid, Path)),
    responses(
        (status = 200, description = "Saga roles", body = Vec<SagaRoleResponse>),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Not an admin", body = ErrorResponse),
    ),
)]
async fn saga(_admin: AdminUser, State(s): State<AppState>, Path(id): Path<Uuid>) -> ApiResult<Json<Vec<SagaRoleResponse>>> {
    Ok(Json(service::saga_roles(&s.pool, id).await?))
}

/// Set a champion's saga roles; an unknown season or champion is a 500, as in Python.
#[utoipa::path(
    put,
    path = "/admin/seasons/{season_id}/saga/{champion_id}",
    params(("season_id" = Uuid, Path), ("champion_id" = Uuid, Path)),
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
    State(s): State<AppState>,
    Path((season_id, champion_id)): Path<(Uuid, Uuid)>,
    Body(body): Body<SagaRoleUpsertRequest>,
) -> ApiResult<Json<SagaRoleResponse>> {
    Ok(Json(service::upsert_saga_role(&s.pool, season_id, champion_id, &body).await?))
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
async fn list_public(CurrentUser(user): CurrentUser, State(s): State<AppState>) -> ApiResult<Json<Vec<SeasonResponse>>> {
    service::assert_user_in_alliance(&s.pool, user.id).await?;
    Ok(Json(service::all(&s.pool).await?.into_iter().map(Into::into).collect()))
}

#[utoipa::path(
    get,
    path = "/seasons/current",
    responses(
        (status = 200, description = "The current season, or null", body = Option<SeasonResponse>),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
    ),
)]
async fn current(_user: CurrentUser, State(s): State<AppState>) -> ApiResult<Json<Option<SeasonResponse>>> {
    Ok(Json(service::current(&s.pool).await?.map(Into::into)))
}
