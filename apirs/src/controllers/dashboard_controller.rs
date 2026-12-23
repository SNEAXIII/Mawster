//! `GET /me/dashboard`.

use axum::extract::State;
use axum::routing::get;
use axum::{Json, Router};
use serde_json::Value;

use crate::extractors::current_user_extractor::CurrentUser;
use crate::services::dashboard_service::{self as service, DashboardQuery};
use crate::shared::error::ApiResult;
use crate::shared::extract::Query;
use crate::state::AppState;

pub fn router() -> Router<AppState> {
    Router::new().route("/me/dashboard", get(dashboard))
}

async fn dashboard(CurrentUser(u): CurrentUser, State(s): State<AppState>, Query(q): Query<DashboardQuery>) -> ApiResult<Json<Value>> {
    Ok(Json(service::dashboard(&s.pool, u.id, q.game_account_id).await?))
}
