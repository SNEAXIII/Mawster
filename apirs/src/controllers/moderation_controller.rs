//! War notes, note reports, `/admin` moderation (audited) and `/me/moderation`.

use crate::shared::openapi::{ErrorResponse, OkResponse, Tagged, ValidationErrorResponse};
use utoipa_axum::routes;
use utoipa_axum::router::{OpenApiRouter, UtoipaMethodRouterExt};
use axum::Json;
use axum::extract::State;
use http::StatusCode;
use uuid::Uuid;

use crate::controllers::champion_controller::audit;
use crate::controllers::war_controller::WarDep;
use crate::extractors::admin_extractor::AdminUser;
use crate::extractors::current_user_extractor::CurrentUser;
use crate::services::access_service::{self, Rank};
use crate::services::moderation_service::{
    self as service, MuteCreateRequest, MuteResponse, MutesQuery, MyModerationResponse, NoteReportCreateRequest,
    NoteReportResponse, NoteRevisionResponse, PaginatedNoteReports, ReportResolveRequest, ReportsQuery,
    WarFightNoteResponse, WarFightNoteUpsertRequest, WarnCreateRequest, WarnResponse, WarnsQuery,
};
use crate::shared::audit::{Audit, Dto, NoBody};
use crate::shared::error::ApiResult;
use crate::shared::extract::{Json as Body, Path, Query, battlegroup};
use crate::state::AppState;

const TAG: &str = "Moderation";

pub fn router(a: &Audit) -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(upsert_note, delete_note))
        .routes(routes!(report))
        .routes(routes!(list_reports).map(|r| audit::<NoBody>(a, r)))
        .routes(routes!(resolve).map(|r| audit::<Dto<ReportResolveRequest>>(a, r)))
        .routes(routes!(revisions).map(|r| audit::<NoBody>(a, r)))
        .routes(routes!(mute).map(|r| audit::<Dto<MuteCreateRequest>>(a, r)))
        .routes(routes!(lift_mute).map(|r| audit::<NoBody>(a, r)))
        .routes(routes!(warn).map(|r| audit::<Dto<WarnCreateRequest>>(a, r)))
        .routes(routes!(mutes).map(|r| audit::<NoBody>(a, r)))
        .routes(routes!(warns).map(|r| audit::<NoBody>(a, r)))
        .routes(routes!(me))
        .tagged(TAG)
}

type NotePath = Path<(Uuid, Uuid, i32, i32)>;

/// Write or replace the fight note of a node; officers only.
#[utoipa::path(
    put,
    path = "/alliances/{alliance_id}/wars/{war_id}/nodes/{battlegroup}/{node_number}/note",
    params(("alliance_id" = Uuid, Path), ("war_id" = Uuid, Path), ("battlegroup" = i32, Path, description = "1 to 3"), ("node_number" = i32, Path)),
    request_body = WarFightNoteUpsertRequest,
    responses(
        (status = 200, description = "Note", body = WarFightNoteResponse),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Member below officer rank, or muted", body = ErrorResponse),
        (status = 404, description = "Unknown alliance or war, or no defender on this node", body = ErrorResponse),
        (status = 409, description = "War ended, or content unchanged", body = ErrorResponse),
        (status = 422, description = "Invalid body or battlegroup", body = ValidationErrorResponse),
    ),
)]
async fn upsert_note(CurrentUser(u): CurrentUser, WarDep(war): WarDep, State(s): State<AppState>, Path((alliance_id, _war_id, bg, node)): NotePath, Body(b): Body<WarFightNoteUpsertRequest>) -> ApiResult<Json<WarFightNoteResponse>> {
    let bg = battlegroup(bg)?;
    let account = access_service::require_rank_account(&s.pool, alliance_id, u.id, Rank::Officer).await?;
    Ok(Json(service::upsert_note(&s.pool, &war, bg, node, &b.content, account.id, u.id).await?))
}

#[utoipa::path(
    delete,
    path = "/alliances/{alliance_id}/wars/{war_id}/nodes/{battlegroup}/{node_number}/note",
    params(("alliance_id" = Uuid, Path), ("war_id" = Uuid, Path), ("battlegroup" = i32, Path, description = "1 to 3"), ("node_number" = i32, Path)),
    responses(
        (status = 204, description = "Note deleted"),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Member below officer rank, or muted", body = ErrorResponse),
        (status = 404, description = "Unknown alliance or war, or no note on this node", body = ErrorResponse),
        (status = 409, description = "War ended", body = ErrorResponse),
        (status = 422, description = "Battlegroup out of range", body = ValidationErrorResponse),
    ),
)]
async fn delete_note(CurrentUser(u): CurrentUser, WarDep(war): WarDep, State(s): State<AppState>, Path((alliance_id, _war_id, bg, node)): NotePath) -> ApiResult<StatusCode> {
    let bg = battlegroup(bg)?;
    access_service::require_rank_account(&s.pool, alliance_id, u.id, Rank::Officer).await?;
    service::delete_note(&s.pool, &war, bg, node, u.id).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Flag a note for the admins.
#[utoipa::path(
    post,
    path = "/notes/{note_id}/report",
    params(("note_id" = Uuid, Path)),
    request_body = NoteReportCreateRequest,
    responses(
        (status = 201, description = "Report", body = NoteReportResponse),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Caller muted, without account, or not in the alliance", body = ErrorResponse),
        (status = 404, description = "Unknown note", body = ErrorResponse),
        (status = 409, description = "Already reported, or reviewed since its last edit", body = ErrorResponse),
        (status = 422, description = "Invalid body", body = ValidationErrorResponse),
    ),
)]
async fn report(CurrentUser(u): CurrentUser, State(s): State<AppState>, Path(note_id): Path<Uuid>, Body(b): Body<NoteReportCreateRequest>) -> ApiResult<(StatusCode, Json<NoteReportResponse>)> {
    Ok((StatusCode::CREATED, Json(service::report_note(&s.pool, note_id, u.id, b.reason.as_deref()).await?)))
}

#[utoipa::path(
    get,
    path = "/admin/note-reports",
    params(ReportsQuery),
    responses(
        (status = 200, description = "One page of reports", body = PaginatedNoteReports),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Not an admin", body = ErrorResponse),
        (status = 422, description = "Invalid query", body = ValidationErrorResponse),
    ),
)]
async fn list_reports(_admin: AdminUser, State(s): State<AppState>, Query(q): Query<ReportsQuery>) -> ApiResult<Json<PaginatedNoteReports>> {
    Ok(Json(service::list_reports(&s.pool, &q).await?))
}

/// `delete` the note, or `dismiss` the reports and whitelist it until its next edit.
#[utoipa::path(
    post,
    path = "/admin/note-reports/{report_id}/resolve",
    params(("report_id" = Uuid, Path)),
    request_body = ReportResolveRequest,
    responses(
        (status = 200, description = "Resolved", body = OkResponse),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Not an admin", body = ErrorResponse),
        (status = 404, description = "Unknown report", body = ErrorResponse),
        (status = 422, description = "Invalid body", body = ValidationErrorResponse),
    ),
)]
async fn resolve(AdminUser(admin): AdminUser, State(s): State<AppState>, Path(id): Path<Uuid>, Body(b): Body<ReportResolveRequest>) -> ApiResult<Json<OkResponse>> {
    service::resolve_report(&s.pool, id, admin.id, &b.action).await?;
    Ok(Json(OkResponse::new()))
}

/// Edit history of a reported note, newest first.
#[utoipa::path(
    get,
    path = "/admin/notes/{note_id}/revisions",
    params(("note_id" = Uuid, Path)),
    responses(
        (status = 200, description = "Revisions", body = Vec<NoteRevisionResponse>),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Not an admin", body = ErrorResponse),
        (status = 404, description = "Unknown or never reported note", body = ErrorResponse),
    ),
)]
async fn revisions(_admin: AdminUser, State(s): State<AppState>, Path(id): Path<Uuid>) -> ApiResult<Json<Vec<NoteRevisionResponse>>> {
    Ok(Json(service::revisions(&s.pool, id).await?))
}

/// Mute a user; an active mute is lifted first. An unknown user is a 500, as in Python.
#[utoipa::path(
    post,
    path = "/admin/users/{user_id}/mute",
    params(("user_id" = Uuid, Path)),
    request_body = MuteCreateRequest,
    responses(
        (status = 200, description = "Mute", body = MuteResponse),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Not an admin", body = ErrorResponse),
        (status = 422, description = "Invalid body", body = ValidationErrorResponse),
    ),
)]
async fn mute(AdminUser(admin): AdminUser, State(s): State<AppState>, Path(user_id): Path<Uuid>, Body(b): Body<MuteCreateRequest>) -> ApiResult<Json<MuteResponse>> {
    Ok(Json(service::mute(&s.pool, user_id, admin.id, &b).await?))
}

/// Lift the active mute, if any.
#[utoipa::path(
    delete,
    path = "/admin/users/{user_id}/mute",
    params(("user_id" = Uuid, Path)),
    responses(
        (status = 200, description = "Mute lifted", body = OkResponse),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Not an admin", body = ErrorResponse),
    ),
)]
async fn lift_mute(AdminUser(admin): AdminUser, State(s): State<AppState>, Path(user_id): Path<Uuid>) -> ApiResult<Json<OkResponse>> {
    service::lift_mute(&s.pool, user_id, admin.id).await?;
    Ok(Json(OkResponse::new()))
}

/// An unknown user is a 500, as in Python.
#[utoipa::path(
    post,
    path = "/admin/users/{user_id}/warn",
    params(("user_id" = Uuid, Path)),
    request_body = WarnCreateRequest,
    responses(
        (status = 200, description = "Warning", body = WarnResponse),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Not an admin", body = ErrorResponse),
        (status = 422, description = "Invalid body", body = ValidationErrorResponse),
    ),
)]
async fn warn(AdminUser(admin): AdminUser, State(s): State<AppState>, Path(user_id): Path<Uuid>, Body(b): Body<WarnCreateRequest>) -> ApiResult<Json<WarnResponse>> {
    Ok(Json(service::warn(&s.pool, user_id, admin.id, &b.reason).await?))
}

#[utoipa::path(
    get,
    path = "/admin/mutes",
    params(MutesQuery),
    responses(
        (status = 200, description = "Mutes", body = Vec<MuteResponse>),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Not an admin", body = ErrorResponse),
        (status = 422, description = "Invalid query", body = ValidationErrorResponse),
    ),
)]
async fn mutes(_admin: AdminUser, State(s): State<AppState>, Query(q): Query<MutesQuery>) -> ApiResult<Json<Vec<MuteResponse>>> {
    Ok(Json(service::mutes(&s.pool, q.active_only).await?))
}

#[utoipa::path(
    get,
    path = "/admin/warns",
    params(WarnsQuery),
    responses(
        (status = 200, description = "Warnings", body = Vec<WarnResponse>),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Not an admin", body = ErrorResponse),
        (status = 422, description = "Invalid query", body = ValidationErrorResponse),
    ),
)]
async fn warns(_admin: AdminUser, State(s): State<AppState>, Query(q): Query<WarnsQuery>) -> ApiResult<Json<Vec<WarnResponse>>> {
    Ok(Json(service::warns(&s.pool, q.user_id).await?))
}

/// The caller's active mute and warnings.
#[utoipa::path(
    get,
    path = "/me/moderation",
    responses(
        (status = 200, description = "Moderation state", body = MyModerationResponse),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
    ),
)]
async fn me(CurrentUser(u): CurrentUser, State(s): State<AppState>) -> ApiResult<Json<MyModerationResponse>> {
    Ok(Json(service::my_moderation(&s.pool, u.id).await?))
}
