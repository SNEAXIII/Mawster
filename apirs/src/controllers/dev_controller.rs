//! `/dev/*`: test helpers, mounted only outside prod (`dev_controller.py`).

use axum::extract::State;
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Form, Json as AxumJson, Router};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sqlx::postgres::PgConnectOptions;
use uuid::Uuid;
use validator::Validate;

use crate::dto::user_dto::UserProfile;
use crate::services::dev_service::{self as service, BulkFillWarAttackersRequest, PromoteRequest, SetupUserSpec};
use crate::repositories::user_repository;
use crate::services::user_service;
use crate::shared::error::{ApiResult, not_found};
use crate::shared::extract::{Json, ValidList};
use crate::state::AppState;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/dev/session", post(session))
        .route("/dev/users", get(users))
        .route("/dev/login", post(login))
        .route("/dev/token", post(token))
        .route("/dev/login-by-pseudo", post(login_by_pseudo))
        .route("/dev/truncate", post(truncate))
        .route("/dev/fixtures", post(fixtures))
        .route("/dev/force-join-alliance", post(force_join))
        .route("/dev/promote", post(promote))
        .route("/dev/batch-setup", post(batch_setup))
        .route("/dev/env-info", get(env_info))
        .route("/dev/masteries", post(create_mastery))
        .route("/dev/bulk-fill-war-attackers", post(bulk_fill))
        .route("/dev/log-marker", post(log_marker))
}

type JsonResult = ApiResult<AxumJson<Value>>;

#[derive(Debug, Deserialize, Validate)]
struct TokenBody {
    token: String,
}

#[derive(Debug, Deserialize, Validate)]
struct DevLoginRequest {
    user_id: Uuid,
}

#[derive(Debug, Deserialize, Validate)]
struct DevLoginByPseudoRequest {
    game_pseudo: String,
}

#[derive(Debug, Deserialize)]
struct TokenForm {
    username: String,
}

#[derive(Debug, Deserialize, Validate)]
struct DevJoinAllianceRequest {
    game_account_id: Uuid,
    alliance_id: Uuid,
}

#[derive(Debug, Deserialize, Validate)]
struct DevCreateMasteryRequest {
    name: String,
    max_value: i32,
    order: i32,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "lowercase")]
enum MarkerEvent {
    Start,
    End,
}

#[derive(Debug, Deserialize, Validate)]
struct LogMarkerRequest {
    event: MarkerEvent,
    title: String,
    #[serde(default)]
    passed: Option<bool>,
}

#[derive(Debug, Serialize)]
struct LoginResponse {
    token_type: &'static str,
    access_token: String,
    refresh_token: String,
}

fn tokens(state: &AppState, user: &crate::models::user_model::User) -> ApiResult<AxumJson<LoginResponse>> {
    Ok(AxumJson(LoginResponse {
        token_type: "bearer",
        access_token: state.jwt_codec.access_token(user.id, user.role)?,
        refresh_token: state.jwt_codec.refresh_token(user.id)?,
    }))
}

/// Python's `decode_jwt` takes either token type: it only needs the `user_id`.
async fn session(State(s): State<AppState>, Json(body): Json<TokenBody>) -> ApiResult<AxumJson<UserProfile>> {
    let user_id = match s.jwt_codec.decode_access(&body.token) {
        Ok(claims) => claims.sub,
        Err(_) => s.jwt_codec.decode_refresh(&body.token)?.sub,
    };
    Ok(AxumJson(UserProfile::from(user_service::load_active(&s.pool, user_id).await?)))
}

async fn users(State(s): State<AppState>) -> ApiResult<AxumJson<Vec<Value>>> {
    Ok(AxumJson(service::list_users(&s.pool).await?))
}

async fn login(State(s): State<AppState>, Json(body): Json<DevLoginRequest>) -> ApiResult<AxumJson<LoginResponse>> {
    let user = user_service::load_active(&s.pool, body.user_id).await?;
    tracing::warn!(user = user.login, "DEV LOGIN");
    tokens(&s, &user)
}

async fn token(State(s): State<AppState>, Form(form): Form<TokenForm>) -> ApiResult<AxumJson<LoginResponse>> {
    let user = match service::owner_of_pseudo(&s.pool, &form.username).await? {
        Some(owner) => user_service::load_active(&s.pool, owner).await?,
        // ponytail: a user found by login skips the validity check a pseudo goes through, as in Python.
        None => user_repository::find_by_login(&s.pool, &form.username)
            .await?
            .ok_or_else(|| not_found("No game account or user found"))?,
    };
    tokens(&s, &user)
}

async fn login_by_pseudo(State(s): State<AppState>, Json(body): Json<DevLoginByPseudoRequest>) -> ApiResult<AxumJson<LoginResponse>> {
    let owner = service::owner_of_pseudo(&s.pool, &body.game_pseudo)
        .await?
        .ok_or_else(|| not_found("Game account not found"))?;
    tokens(&s, &user_service::load_active(&s.pool, owner).await?)
}

async fn truncate(State(s): State<AppState>) -> JsonResult {
    service::empty_all_tables(&s.pool).await?;
    Ok(AxumJson(json!({ "message": "All tables truncated" })))
}

/// ponytail: Python runs every `api/fixtures/*.py`; apirs has none to run and only empties the tables.
async fn fixtures(State(s): State<AppState>) -> JsonResult {
    service::empty_all_tables(&s.pool).await?;
    Ok(AxumJson(json!({ "message": "Fixtures loaded", "results": {} })))
}

async fn force_join(State(s): State<AppState>, Json(body): Json<DevJoinAllianceRequest>) -> JsonResult {
    Ok(AxumJson(service::force_join(&s.pool, body.game_account_id, body.alliance_id).await?))
}

async fn promote(State(s): State<AppState>, Json(body): Json<PromoteRequest>) -> JsonResult {
    Ok(AxumJson(service::promote(&s.pool, &body).await?))
}

async fn batch_setup(State(s): State<AppState>, Json(ValidList(specs)): Json<ValidList<SetupUserSpec>>) -> JsonResult {
    Ok(AxumJson(service::batch_setup(&s.pool, &s.jwt_codec, &specs).await?))
}

async fn env_info(State(s): State<AppState>) -> JsonResult {
    let db: PgConnectOptions = s.config.database_url.parse().map_err(anyhow::Error::from)?;
    Ok(AxumJson(json!({
        "mode": std::env::var("MODE").unwrap_or_else(|_| "dev".to_owned()),
        "api_port": s.config.bind_addr.port(),
        "db_host": db.get_host(),
        "db_port": db.get_port(),
        "db_name": db.get_database().unwrap_or_default(),
        "db_user": db.get_username(),
    })))
}

async fn create_mastery(State(s): State<AppState>, Json(body): Json<DevCreateMasteryRequest>) -> ApiResult<(StatusCode, AxumJson<Value>)> {
    let mastery = service::create_mastery(&s.pool, &body.name, body.max_value, body.order).await?;
    Ok((StatusCode::CREATED, AxumJson(mastery)))
}

async fn bulk_fill(State(s): State<AppState>, Json(body): Json<BulkFillWarAttackersRequest>) -> JsonResult {
    Ok(AxumJson(service::bulk_fill_war_attackers(&s.pool, &body).await?))
}

const MAX_LOG_TITLE: usize = 200;

/// Collapse whitespace runs, drop C0/DEL/C1 control characters, cap the length.
fn printable_title(title: &str) -> String {
    let collapsed = title.split_whitespace().collect::<Vec<_>>().join(" ");
    collapsed
        .chars()
        .filter(|c| !matches!(u32::from(*c), 0..=31 | 127..=159))
        .take(MAX_LOG_TITLE)
        .collect()
}

async fn log_marker(Json(body): Json<LogMarkerRequest>) -> JsonResult {
    let title = printable_title(&body.title);
    match body.event {
        MarkerEvent::Start => tracing::info!("===TEST_START=== {title}"),
        MarkerEvent::End => {
            let state = if body.passed == Some(true) { "PASS" } else { "FAIL" };
            tracing::info!("===TEST_END=== {title} {state}");
        }
    }
    Ok(AxumJson(json!({ "ok": true })))
}
