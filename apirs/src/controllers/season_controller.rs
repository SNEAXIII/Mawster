//! `/admin/seasons` (admins, audited) and `/seasons` (members).

use axum::extract::State;
use axum::routing::{get, patch, put};
use axum::{Json, Router};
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

pub fn router(a: &Audit) -> Router<AppState> {
    Router::new()
        .route("/admin/seasons", audit::<Dto<SeasonCreateRequest>>(a, axum::routing::post(create)).merge(audit::<NoBody>(a, get(list))))
        .route("/admin/seasons/{season_id}/open", audit::<NoBody>(a, patch(open)))
        .route("/admin/seasons/{season_id}/revert", audit::<NoBody>(a, patch(revert)))
        .route("/admin/seasons/{season_id}/close", audit::<NoBody>(a, patch(close)))
        .route("/admin/seasons/{season_id}/saga", audit::<NoBody>(a, get(saga)))
        .route("/admin/seasons/{season_id}/saga/{champion_id}", audit::<Dto<SagaRoleUpsertRequest>>(a, put(upsert_saga)))
        .route("/seasons", get(list_public))
        .route("/seasons/current", get(current))
}

async fn create(AdminUser(_): AdminUser, State(s): State<AppState>, Body(body): Body<SeasonCreateRequest>) -> ApiResult<(StatusCode, Json<SeasonResponse>)> {
    Ok((StatusCode::CREATED, Json(service::create(&s.pool, body.number, body.format).await?.into())))
}

async fn list(AdminUser(_): AdminUser, State(s): State<AppState>) -> ApiResult<Json<Vec<SeasonResponse>>> {
    Ok(Json(service::all(&s.pool).await?.into_iter().map(Into::into).collect()))
}

async fn open(AdminUser(_): AdminUser, State(s): State<AppState>, Path(id): Path<Uuid>) -> ApiResult<Json<SeasonResponse>> {
    Ok(Json(service::open(&s.pool, id).await?.into()))
}

async fn revert(AdminUser(_): AdminUser, State(s): State<AppState>, Path(id): Path<Uuid>) -> ApiResult<Json<SeasonResponse>> {
    Ok(Json(service::revert(&s.pool, id).await?.into()))
}

async fn close(AdminUser(_): AdminUser, State(s): State<AppState>, Path(id): Path<Uuid>) -> ApiResult<Json<SeasonResponse>> {
    Ok(Json(service::close(&s.pool, id).await?.into()))
}

async fn saga(AdminUser(_): AdminUser, State(s): State<AppState>, Path(id): Path<Uuid>) -> ApiResult<Json<Vec<SagaRoleResponse>>> {
    Ok(Json(service::saga_roles(&s.pool, id).await?))
}

async fn upsert_saga(
    AdminUser(_): AdminUser,
    State(s): State<AppState>,
    Path((season_id, champion_id)): Path<(Uuid, Uuid)>,
    Body(body): Body<SagaRoleUpsertRequest>,
) -> ApiResult<Json<SagaRoleResponse>> {
    Ok(Json(service::upsert_saga_role(&s.pool, season_id, champion_id, &body).await?))
}

async fn list_public(CurrentUser(user): CurrentUser, State(s): State<AppState>) -> ApiResult<Json<Vec<SeasonResponse>>> {
    service::assert_user_in_alliance(&s.pool, user.id).await?;
    Ok(Json(service::all(&s.pool).await?.into_iter().map(Into::into).collect()))
}

async fn current(CurrentUser(_): CurrentUser, State(s): State<AppState>) -> ApiResult<Json<Option<SeasonResponse>>> {
    Ok(Json(service::current(&s.pool).await?.map(Into::into)))
}
