//! `/ascension-requests` (players) and `/admin/ascension-requests` (admins, audited).

use axum::extract::State;
use axum::routing::{delete, get, post};
use axum::{Json, Router};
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

#[derive(Debug, Deserialize, Serialize, Validate)]
pub struct AscensionRequestCreate {
    pub champion_id: Uuid,
}

pub fn router(a: &Audit) -> Router<AppState> {
    Router::new()
        .route("/ascension-requests/champion-ids", get(champion_ids))
        .route("/ascension-requests", post(create))
        .route("/admin/ascension-requests", audit::<NoBody>(a, get(pending)))
        .route("/admin/ascension-requests/{request_id}/accept", audit::<NoBody>(a, post(accept)))
        .route("/admin/ascension-requests/{request_id}", audit::<NoBody>(a, delete(refuse)))
}

async fn champion_ids(CurrentUser(_): CurrentUser, State(state): State<AppState>) -> ApiResult<Json<Vec<Uuid>>> {
    Ok(Json(service::requested_champion_ids(&state.pool).await?))
}

async fn create(
    CurrentUser(user): CurrentUser,
    State(state): State<AppState>,
    extract::Json(body): extract::Json<AscensionRequestCreate>,
) -> ApiResult<StatusCode> {
    service::create(&state.pool, body.champion_id, user.id).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn pending(AdminUser(_): AdminUser, State(state): State<AppState>) -> ApiResult<Json<Vec<AscensionRequestResponse>>> {
    Ok(Json(service::pending(&state.pool).await?))
}

async fn accept(AdminUser(_): AdminUser, State(state): State<AppState>, Path(request_id): Path<Uuid>) -> ApiResult<StatusCode> {
    service::accept(&state.pool, request_id).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn refuse(AdminUser(_): AdminUser, State(state): State<AppState>, Path(request_id): Path<Uuid>) -> ApiResult<StatusCode> {
    service::refuse(&state.pool, request_id).await?;
    Ok(StatusCode::NO_CONTENT)
}
