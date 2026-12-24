//! `/fight-records`, `/alliances/{id}/fight-records/import`, `/alliances/{id}/ranking-history`.

use axum::Json;
use axum::extract::State;
use http::StatusCode;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;
use uuid::Uuid;

use crate::extractors::current_user_extractor::CurrentUser;
use crate::services::fight_record_service::{
    self as service, FightRecordImportRequest, FightRecordImportResponse, FightRecordsQuery,
    PaginatedFightRecordsResponse, RankingHistoryResponse,
};
use crate::services::statistic_service::SeasonQuery;
use crate::shared::error::ApiResult;
use crate::shared::extract::{Json as Body, Path, Query};
use crate::shared::openapi::{ErrorResponse, Tagged, ValidationErrorResponse};
use crate::state::AppState;

const TAG: &str = "Fight records";

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(list))
        .routes(routes!(import))
        .routes(routes!(ranking))
        .tagged(TAG)
}

/// The knowledge base: past fights, filterable and paginated.
#[utoipa::path(
    get,
    path = "/fight-records",
    params(FightRecordsQuery),
    responses(
        (status = 200, description = "One page of fights", body = PaginatedFightRecordsResponse),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Caller in no alliance", body = ErrorResponse),
        (status = 422, description = "Invalid query", body = ValidationErrorResponse),
    ),
)]
async fn list(
    CurrentUser(u): CurrentUser,
    State(s): State<AppState>,
    Query(q): Query<FightRecordsQuery>,
) -> ApiResult<Json<PaginatedFightRecordsResponse>> {
    Ok(Json(service::list(&s.pool, u.id, &q).await?))
}

/// Import fights from outside the app; duplicates are skipped.
#[utoipa::path(
    post,
    path = "/alliances/{alliance_id}/fight-records/import",
    params(("alliance_id" = Uuid, Path)),
    request_body = FightRecordImportRequest,
    responses(
        (status = 201, description = "Import summary", body = FightRecordImportResponse),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Member below officer rank", body = ErrorResponse),
        (status = 404, description = "Unknown alliance, or caller not in it", body = ErrorResponse),
        (status = 422, description = "Invalid body, or KO count out of range", body = ValidationErrorResponse),
    ),
)]
async fn import(
    CurrentUser(u): CurrentUser,
    State(s): State<AppState>,
    Path(alliance_id): Path<Uuid>,
    Body(b): Body<FightRecordImportRequest>,
) -> ApiResult<(StatusCode, Json<FightRecordImportResponse>)> {
    Ok((StatusCode::CREATED, Json(service::import(&s.pool, alliance_id, u.id, &b.rows).await?)))
}

/// Elo after each ended war of a season (the displayed one by default).
#[utoipa::path(
    get,
    path = "/alliances/{alliance_id}/ranking-history",
    params(("alliance_id" = Uuid, Path), SeasonQuery),
    responses(
        (status = 200, description = "Ranking history", body = RankingHistoryResponse),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 404, description = "Unknown alliance or season, or caller not in it", body = ErrorResponse),
        (status = 422, description = "Invalid query", body = ValidationErrorResponse),
    ),
)]
async fn ranking(
    CurrentUser(u): CurrentUser,
    State(s): State<AppState>,
    Path(alliance_id): Path<Uuid>,
    Query(q): Query<SeasonQuery>,
) -> ApiResult<Json<RankingHistoryResponse>> {
    Ok(Json(service::ranking_history(&s.pool, u.id, alliance_id, q.season_id).await?))
}
