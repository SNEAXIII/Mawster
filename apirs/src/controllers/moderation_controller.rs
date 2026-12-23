//! War notes, note reports, `/admin` moderation (audited) and `/me/moderation`.

use axum::extract::State;
use axum::routing::{get, post, put};
use axum::{Json, Router};
use http::StatusCode;
use serde_json::{Value, json};
use uuid::Uuid;

use crate::controllers::champion_controller::audit;
use crate::controllers::war_controller::WarDep;
use crate::extractors::admin_extractor::AdminUser;
use crate::extractors::current_user_extractor::CurrentUser;
use crate::services::access_service::{self, Rank};
use crate::services::moderation_service::{
    self as service, MuteCreateRequest, MuteResponse, MutesQuery, NoteReportCreateRequest, ReportResolveRequest,
    ReportsQuery, WarFightNoteUpsertRequest, WarnCreateRequest, WarnResponse, WarnsQuery,
};
use crate::shared::audit::{Audit, Dto, NoBody};
use crate::shared::error::ApiResult;
use crate::shared::extract::{Json as Body, Path, Query, battlegroup};
use crate::state::AppState;

pub fn router(a: &Audit) -> Router<AppState> {
    Router::new()
        .route("/alliances/{alliance_id}/wars/{war_id}/nodes/{battlegroup}/{node_number}/note", put(upsert_note).delete(delete_note))
        .route("/notes/{note_id}/report", post(report))
        .route("/admin/note-reports", audit::<NoBody>(a, get(list_reports)))
        .route("/admin/note-reports/{report_id}/resolve", audit::<Dto<ReportResolveRequest>>(a, post(resolve)))
        .route("/admin/notes/{note_id}/revisions", audit::<NoBody>(a, get(revisions)))
        .route(
            "/admin/users/{user_id}/mute",
            audit::<Dto<MuteCreateRequest>>(a, post(mute)).merge(audit::<NoBody>(a, axum::routing::delete(lift_mute))),
        )
        .route("/admin/users/{user_id}/warn", audit::<Dto<WarnCreateRequest>>(a, post(warn)))
        .route("/admin/mutes", audit::<NoBody>(a, get(mutes)))
        .route("/admin/warns", audit::<NoBody>(a, get(warns)))
        .route("/me/moderation", get(me))
}

type NotePath = Path<(Uuid, Uuid, i32, i32)>;

async fn upsert_note(CurrentUser(u): CurrentUser, WarDep(war): WarDep, State(s): State<AppState>, Path((alliance_id, _, bg, node)): NotePath, Body(b): Body<WarFightNoteUpsertRequest>) -> ApiResult<Json<Value>> {
    let bg = battlegroup(bg)?;
    let account = access_service::require_rank_account(&s.pool, alliance_id, u.id, Rank::Officer).await?;
    Ok(Json(service::upsert_note(&s.pool, &war, bg, node, &b.content, account.id, u.id).await?))
}

async fn delete_note(CurrentUser(u): CurrentUser, WarDep(war): WarDep, State(s): State<AppState>, Path((alliance_id, _, bg, node)): NotePath) -> ApiResult<StatusCode> {
    let bg = battlegroup(bg)?;
    access_service::require_rank_account(&s.pool, alliance_id, u.id, Rank::Officer).await?;
    service::delete_note(&s.pool, &war, bg, node, u.id).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn report(CurrentUser(u): CurrentUser, State(s): State<AppState>, Path(note_id): Path<Uuid>, Body(b): Body<NoteReportCreateRequest>) -> ApiResult<(StatusCode, Json<Value>)> {
    Ok((StatusCode::CREATED, Json(service::report_note(&s.pool, note_id, u.id, b.reason.as_deref()).await?)))
}

async fn list_reports(AdminUser(_): AdminUser, State(s): State<AppState>, Query(q): Query<ReportsQuery>) -> ApiResult<Json<Value>> {
    Ok(Json(service::list_reports(&s.pool, &q).await?))
}

async fn resolve(AdminUser(admin): AdminUser, State(s): State<AppState>, Path(id): Path<Uuid>, Body(b): Body<ReportResolveRequest>) -> ApiResult<Json<Value>> {
    service::resolve_report(&s.pool, id, admin.id, &b.action).await?;
    Ok(Json(json!({ "ok": true })))
}

async fn revisions(AdminUser(_): AdminUser, State(s): State<AppState>, Path(id): Path<Uuid>) -> ApiResult<Json<Value>> {
    Ok(Json(service::revisions(&s.pool, id).await?))
}

async fn mute(AdminUser(admin): AdminUser, State(s): State<AppState>, Path(user_id): Path<Uuid>, Body(b): Body<MuteCreateRequest>) -> ApiResult<Json<MuteResponse>> {
    Ok(Json(service::mute(&s.pool, user_id, admin.id, &b).await?))
}

async fn lift_mute(AdminUser(admin): AdminUser, State(s): State<AppState>, Path(user_id): Path<Uuid>) -> ApiResult<Json<Value>> {
    service::lift_mute(&s.pool, user_id, admin.id).await?;
    Ok(Json(json!({ "ok": true })))
}

async fn warn(AdminUser(admin): AdminUser, State(s): State<AppState>, Path(user_id): Path<Uuid>, Body(b): Body<WarnCreateRequest>) -> ApiResult<Json<WarnResponse>> {
    Ok(Json(service::warn(&s.pool, user_id, admin.id, &b.reason).await?))
}

async fn mutes(AdminUser(_): AdminUser, State(s): State<AppState>, Query(q): Query<MutesQuery>) -> ApiResult<Json<Vec<MuteResponse>>> {
    Ok(Json(service::mutes(&s.pool, q.active_only).await?))
}

async fn warns(AdminUser(_): AdminUser, State(s): State<AppState>, Query(q): Query<WarnsQuery>) -> ApiResult<Json<Vec<WarnResponse>>> {
    Ok(Json(service::warns(&s.pool, q.user_id).await?))
}

async fn me(CurrentUser(u): CurrentUser, State(s): State<AppState>) -> ApiResult<Json<Value>> {
    Ok(Json(service::my_moderation(&s.pool, u.id).await?))
}
