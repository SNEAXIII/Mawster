//! `/dev/*`: test helpers, mounted only outside prod (`dev_controller.py`).

use axum::extract::State;
use axum::http::StatusCode;
use axum::{Form, Json as AxumJson};
use serde::Deserialize;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;
use uuid::Uuid;
use validator::Validate;

use crate::dto::user_dto::UserProfile;
use crate::services::dev_service::{
    self, BatchSetupResponse, BulkFillResponse, BulkFillWarAttackersRequest, DevActionResponse,
    DevLoginResponse, DevMasteryResponse, DevUserResponse, EnvInfoResponse, MarkerEvent, PromoteRequest,
    SetupUserSpec,
};
use crate::services::user_service;
use crate::shared::error::ApiResult;
use crate::shared::extract::{Json, ValidList};
use crate::shared::openapi::{ErrorResponse, MessageResponse, OkResponse, Tagged, ValidationErrorResponse};
use crate::state::AppState;

const TAG: &str = "Dev";

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(session))
        .routes(routes!(users))
        .routes(routes!(login))
        .routes(routes!(token))
        .routes(routes!(login_by_pseudo))
        .routes(routes!(truncate))
        .routes(routes!(fixtures))
        .routes(routes!(force_join))
        .routes(routes!(promote))
        .routes(routes!(batch_setup))
        .routes(routes!(env_info))
        .routes(routes!(create_mastery))
        .routes(routes!(bulk_fill))
        .routes(routes!(log_marker))
        .tagged(TAG)
}

#[derive(Debug, Deserialize, Validate, utoipa::ToSchema)]
struct TokenBody {
    /// An access or a refresh token.
    token: String,
}

#[derive(Debug, Deserialize, Validate, utoipa::ToSchema)]
struct DevLoginRequest {
    user_id: Uuid,
}

#[derive(Debug, Deserialize, Validate, utoipa::ToSchema)]
struct DevLoginByPseudoRequest {
    game_pseudo: String,
}

/// OAuth2 password form, as Swagger's "Authorize" sends it; only `username` is read.
#[derive(Debug, Deserialize, utoipa::ToSchema)]
struct TokenForm {
    /// A game pseudo, else a user login.
    username: String,
}

#[derive(Debug, Deserialize, Validate, utoipa::ToSchema)]
struct DevJoinAllianceRequest {
    game_account_id: Uuid,
    alliance_id: Uuid,
}

#[derive(Debug, Deserialize, Validate, utoipa::ToSchema)]
struct DevCreateMasteryRequest {
    name: String,
    max_value: i32,
    order: i32,
}

#[derive(Debug, Deserialize, Validate, utoipa::ToSchema)]
struct LogMarkerRequest {
    event: MarkerEvent,
    title: String,
    #[serde(default)]
    passed: Option<bool>,
}

/// The profile behind a token, whichever its type.
#[utoipa::path(
    post,
    path = "/dev/session",
    security(()),
    request_body = TokenBody,
    responses(
        (status = 200, description = "Profile", body = UserProfile),
        (status = 401, description = "Invalid token, or unknown or unavailable account", body = ErrorResponse),
        (status = 422, description = "Invalid body", body = ValidationErrorResponse),
    ),
)]
async fn session(State(state): State<AppState>, Json(body): Json<TokenBody>) -> ApiResult<AxumJson<UserProfile>> {
    Ok(AxumJson(UserProfile::from(dev_service::session_user(&state.pool, &state.jwt_codec, &body.token).await?)))
}

/// Every user, for the dev-login picker.
#[utoipa::path(
    get,
    path = "/dev/users",
    security(()),
    responses((status = 200, description = "Users", body = Vec<DevUserResponse>)),
)]
async fn users(State(state): State<AppState>) -> ApiResult<AxumJson<Vec<DevUserResponse>>> {
    Ok(AxumJson(dev_service::list_users(&state.pool).await?))
}

/// Tokens for any user, without OAuth.
#[utoipa::path(
    post,
    path = "/dev/login",
    security(()),
    request_body = DevLoginRequest,
    responses(
        (status = 200, description = "Tokens", body = DevLoginResponse),
        (status = 401, description = "Unknown or unavailable account", body = ErrorResponse),
        (status = 422, description = "Invalid body", body = ValidationErrorResponse),
    ),
)]
async fn login(State(state): State<AppState>, Json(body): Json<DevLoginRequest>) -> ApiResult<AxumJson<DevLoginResponse>> {
    let user = user_service::load_active(&state.pool, body.user_id).await?;
    tracing::warn!(user = user.login, "DEV LOGIN");
    Ok(AxumJson(dev_service::tokens(&state.jwt_codec, &user)?))
}

#[utoipa::path(
    post,
    path = "/dev/token",
    security(()),
    request_body(content = TokenForm, content_type = "application/x-www-form-urlencoded"),
    responses(
        (status = 200, description = "Tokens", body = DevLoginResponse),
        (status = 401, description = "Unavailable account", body = ErrorResponse),
        (status = 404, description = "No game account or user with that name", body = ErrorResponse),
    ),
)]
async fn token(State(state): State<AppState>, Form(form): Form<TokenForm>) -> ApiResult<AxumJson<DevLoginResponse>> {
    let user = dev_service::user_for_username(&state.pool, &form.username).await?;
    Ok(AxumJson(dev_service::tokens(&state.jwt_codec, &user)?))
}

#[utoipa::path(
    post,
    path = "/dev/login-by-pseudo",
    security(()),
    request_body = DevLoginByPseudoRequest,
    responses(
        (status = 200, description = "Tokens of the pseudo's owner", body = DevLoginResponse),
        (status = 401, description = "Unavailable account", body = ErrorResponse),
        (status = 404, description = "Unknown pseudo", body = ErrorResponse),
        (status = 422, description = "Invalid body", body = ValidationErrorResponse),
    ),
)]
async fn login_by_pseudo(
    State(state): State<AppState>,
    Json(body): Json<DevLoginByPseudoRequest>,
) -> ApiResult<AxumJson<DevLoginResponse>> {
    let user = dev_service::user_for_pseudo(&state.pool, &body.game_pseudo).await?;
    Ok(AxumJson(dev_service::tokens(&state.jwt_codec, &user)?))
}

/// Empty every table.
#[utoipa::path(
    post,
    path = "/dev/truncate",
    security(()),
    responses((status = 200, description = "Tables emptied", body = MessageResponse)),
)]
async fn truncate(State(state): State<AppState>) -> ApiResult<AxumJson<MessageResponse>> {
    dev_service::empty_all_tables(&state.pool).await?;
    Ok(AxumJson(MessageResponse::new("All tables truncated")))
}

#[derive(Debug, serde::Serialize, utoipa::ToSchema)]
struct FixturesResponse {
    message: String,
    #[schema(value_type = Object)]
    results: serde_json::Map<String, serde_json::Value>,
}

/// ponytail: Python runs every `api/fixtures/*.py`; apirs has none to run and only empties the tables.
#[utoipa::path(
    post,
    path = "/dev/fixtures",
    security(()),
    responses((status = 200, description = "Tables emptied, `results` always empty", body = FixturesResponse)),
)]
async fn fixtures(State(state): State<AppState>) -> ApiResult<AxumJson<FixturesResponse>> {
    dev_service::empty_all_tables(&state.pool).await?;
    Ok(AxumJson(FixturesResponse { message: "Fixtures loaded".into(), results: serde_json::Map::new() }))
}

/// Put an account in an alliance, bypassing invitations.
#[utoipa::path(
    post,
    path = "/dev/force-join-alliance",
    security(()),
    request_body = DevJoinAllianceRequest,
    responses(
        (status = 200, description = "Joined; an unknown alliance is a 500, as in Python", body = DevActionResponse),
        (status = 404, description = "Unknown account", body = ErrorResponse),
        (status = 422, description = "Invalid body", body = ValidationErrorResponse),
    ),
)]
async fn force_join(State(state): State<AppState>, Json(body): Json<DevJoinAllianceRequest>) -> ApiResult<AxumJson<DevActionResponse>> {
    Ok(AxumJson(dev_service::force_join(&state.pool, body.game_account_id, body.alliance_id).await?))
}

#[utoipa::path(
    post,
    path = "/dev/promote",
    security(()),
    request_body = PromoteRequest,
    responses(
        (status = 200, description = "Role set", body = DevActionResponse),
        (status = 404, description = "Unknown user", body = ErrorResponse),
        (status = 422, description = "Invalid body", body = ValidationErrorResponse),
    ),
)]
async fn promote(State(state): State<AppState>, Json(body): Json<PromoteRequest>) -> ApiResult<AxumJson<DevActionResponse>> {
    Ok(AxumJson(dev_service::promote(&state.pool, &body).await?))
}

/// Users, accounts, alliances, champions, seasons, rosters and wars in one call.
#[utoipa::path(
    post,
    path = "/dev/batch-setup",
    security(()),
    request_body = Vec<SetupUserSpec>,
    responses(
        (status = 200, description = "What was created", body = BatchSetupResponse),
        (status = 401, description = "Empty Discord token", body = ErrorResponse),
        (status = 409, description = "Account disabled or deleted", body = ErrorResponse),
        (status = 422, description = "Invalid body", body = ValidationErrorResponse),
    ),
)]
async fn batch_setup(
    State(state): State<AppState>,
    Json(ValidList(specs)): Json<ValidList<SetupUserSpec>>,
) -> ApiResult<AxumJson<BatchSetupResponse>> {
    Ok(AxumJson(dev_service::batch_setup(&state.pool, &state.jwt_codec, &specs).await?))
}

#[utoipa::path(
    get,
    path = "/dev/env-info",
    security(()),
    responses((status = 200, description = "Port and database", body = EnvInfoResponse)),
)]
async fn env_info(State(state): State<AppState>) -> ApiResult<AxumJson<EnvInfoResponse>> {
    Ok(AxumJson(dev_service::env_info(&state.config)?))
}

#[utoipa::path(
    post,
    path = "/dev/masteries",
    security(()),
    request_body = DevCreateMasteryRequest,
    responses(
        (status = 201, description = "Mastery", body = DevMasteryResponse),
        (status = 422, description = "Invalid body", body = ValidationErrorResponse),
    ),
)]
async fn create_mastery(
    State(state): State<AppState>,
    Json(body): Json<DevCreateMasteryRequest>,
) -> ApiResult<(StatusCode, AxumJson<DevMasteryResponse>)> {
    let mastery = dev_service::create_mastery(&state.pool, &body.name, body.max_value, body.order).await?;
    Ok((StatusCode::CREATED, AxumJson(mastery)))
}

/// A dummy attacker on nodes 1..=count, bypassing the war rules.
#[utoipa::path(
    post,
    path = "/dev/bulk-fill-war-attackers",
    security(()),
    request_body = BulkFillWarAttackersRequest,
    responses(
        (status = 200, description = "Nodes filled", body = BulkFillResponse),
        (status = 404, description = "No champion to use", body = ErrorResponse),
        (status = 422, description = "Invalid body", body = ValidationErrorResponse),
    ),
)]
async fn bulk_fill(
    State(state): State<AppState>,
    Json(body): Json<BulkFillWarAttackersRequest>,
) -> ApiResult<AxumJson<BulkFillResponse>> {
    Ok(AxumJson(dev_service::bulk_fill_war_attackers(&state.pool, &body).await?))
}

/// A test start or end line in the server log.
#[utoipa::path(
    post,
    path = "/dev/log-marker",
    security(()),
    request_body = LogMarkerRequest,
    responses(
        (status = 200, description = "Logged", body = OkResponse),
        (status = 422, description = "Invalid body", body = ValidationErrorResponse),
    ),
)]
async fn log_marker(Json(body): Json<LogMarkerRequest>) -> AxumJson<OkResponse> {
    dev_service::log_marker(&body.event, &body.title, body.passed);
    AxumJson(OkResponse::new())
}
