//! `/auth/*` — turning an account into session cookies, and back; `/users/me` — the caller's profile.
//!
//! Here rather than in `auth`: each route reads the `user` table, and `auth` stays a pure mechanism.

use std::sync::Arc;
use std::time::Duration;

use axum::Json;
use axum::extract::State;
use axum::http::HeaderMap;
use axum::http::header::SET_COOKIE;
use axum::response::{AppendHeaders, IntoResponse, Response};
use http::StatusCode;
use serde_json::json;
use tower_governor::GovernorLayer;
use tower_governor::governor::GovernorConfigBuilder;
use tower_governor::key_extractor::SmartIpKeyExtractor;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::auth::AuthError;
use crate::auth::cookie::{self, REFRESH_COOKIE};
use crate::dto::user_dto::{
    DevLoginRequest, ProviderCodeRequest, ProviderLink, ProvidersResponse, RenameRequest,
    UserProfile,
};
use crate::extractors::current_user_extractor::CurrentUser;
use crate::models::user_model::User;
use crate::services::oauth_service::{self, Provider};
use crate::services::user_service;
use crate::shared::error::ApiResult;
use crate::shared::openapi::ErrorResponse;
use crate::shared::validation::ValidatedJson;
use crate::state::AppState;

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new().routes(routes!(patch_me))
}

/// `PATCH /users/me` — a new pseudo; the tokens carry only the id, so the session stays as it is.
#[utoipa::path(
    patch,
    path = "/users/me",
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
