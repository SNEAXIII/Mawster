//! `/fight-records`, `/alliances/{id}/fight-records/import`, `/alliances/{id}/ranking-history`.

use axum::extract::State;
use axum::routing::{get, post};
use axum::{Json, Router};
use http::StatusCode;
use serde::Deserialize;
use serde_json::Value;
use uuid::Uuid;
use validator::Validate;

use crate::extractors::current_user_extractor::CurrentUser;
use crate::services::fight_record_service::{self as service, FightRecordImportRequest, FightRecordsQuery};
use crate::shared::error::{ApiResult, forbidden};
use crate::shared::extract::{Json as Body, Path, Query};
use crate::state::AppState;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/fight-records", get(list))
        .route("/alliances/{alliance_id}/fight-records/import", post(import))
        .route("/alliances/{alliance_id}/ranking-history", get(ranking))
}

async fn list(CurrentUser(u): CurrentUser, State(s): State<AppState>, Query(q): Query<FightRecordsQuery>) -> ApiResult<Json<Value>> {
    let ids = service::accessible_alliance_ids(&s.pool, u.id).await?;
    if ids.is_empty() {
        return Err(forbidden("User must belong to or visit an alliance"));
    }
    Ok(Json(service::list(&s.pool, &ids, &q).await?))
}

async fn import(CurrentUser(u): CurrentUser, State(s): State<AppState>, Path(alliance_id): Path<Uuid>, Body(b): Body<FightRecordImportRequest>) -> ApiResult<(StatusCode, Json<Value>)> {
    Ok((StatusCode::CREATED, Json(service::import(&s.pool, alliance_id, u.id, &b.rows).await?)))
}

#[derive(Debug, Deserialize, Validate)]
struct SeasonQuery {
    season_id: Option<Uuid>,
}

async fn ranking(CurrentUser(u): CurrentUser, State(s): State<AppState>, Path(alliance_id): Path<Uuid>, Query(q): Query<SeasonQuery>) -> ApiResult<Json<Value>> {
    Ok(Json(service::ranking_history(&s.pool, u.id, alliance_id, q.season_id).await?))
}
