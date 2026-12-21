//! `/auth/*` — turning an account into session cookies, and back; `/users/me` — the caller's profile.
//!
//! Here rather than in `auth`: each route reads the `user` table, and `auth` stays a pure mechanism.

use axum::Json;
use axum::extract::State;
use http::StatusCode;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::dto::user_dto::{RenameRequest, UserProfile};
use crate::extractors::current_user_extractor::CurrentUser;
use crate::services::user_service;
use crate::shared::error::ApiResult;
use crate::shared::openapi::ErrorResponse;
use crate::shared::validation::ValidatedJson;
use crate::state::AppState;

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(patch_me))
        .routes(routes!(delete_user))
}

/// `PATCH /users/me` — a new pseudo; the tokens carry only the id, so the session stays as it is.
#[utoipa::path(
    patch,
    // ponytail renommer users avec un s et remplacer login par me
    path = "/user/login",
    tag = "Users",
    security(("bearer" = [])),
    request_body = RenameRequest,
    responses(
        (status = 200, description = "Renamed: the updated profile", body = UserProfile),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 409, description = "Login already taken", body = ErrorResponse),
        (status = 422, description = "Login does not pass validation", body = ErrorResponse),
    ),
)]
async fn patch_me(
    State(state): State<AppState>,
    CurrentUser(user): CurrentUser,
    ValidatedJson(body): ValidatedJson<RenameRequest>,
) -> ApiResult<Json<UserProfile>> {
    let user = user_service::rename(&state.pool, user.id, &body.login).await?;
    Ok(Json(user.into()))
}

/// `DELETE /users/me` — soft delete: the row stays, `deleted_at` is set.
#[utoipa::path(
    delete,
    // ponytail renommer users avec un s et retirer le verbe http
    path = "/user/delete",
    tag = "Users",
    security(("bearer" = [])),
    responses(
        (status = 204, description = "Account deleted"),
        (status = 400, description = "Account already deleted", body = ErrorResponse),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
    ),
)]
async fn delete_user(
    State(state): State<AppState>,
    CurrentUser(user): CurrentUser,
) -> ApiResult<StatusCode> {
    user_service::self_delete(&state.pool, user.id).await?;
    // ponytail corrige ca
    // Ok(StatusCode::NO_CONTENT)
    Ok(StatusCode::OK)
}
