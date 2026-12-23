//! `/admin/users`, `/admin/wars`, `/admin/logins`, `/admin/audit-entries`, `/admin/vision` — all audited.

use axum::extract::State;
use axum::routing::{delete, get, patch, post};
use axum::{Json, Router};
use serde_json::{Value, json};
use uuid::Uuid;

use crate::controllers::champion_controller::audit;
use crate::extractors::admin_extractor::{AdminUser, SuperAdminUser};
use crate::services::admin_service::{self as service, AuditQuery, LoginStatsQuery, PurgeQuery, UsersQuery};
use crate::shared::audit::{Audit, NoBody};
use crate::shared::error::ApiResult;
use crate::shared::extract::{Path, Query};
use crate::services::vision_stats_service::{self as vision, ImportsQuery, StatsQuery, UsersQuery as VisionUsersQuery};
use crate::state::AppState;

pub fn router(a: &Audit) -> Router<AppState> {
    Router::new()
        .route("/admin/users", audit::<NoBody>(a, get(users)))
        .route("/admin/users/disable/{user_uuid_to_disable}", audit::<NoBody>(a, patch(disable)))
        .route("/admin/users/enable/{user_uuid_to_enable}", audit::<NoBody>(a, patch(enable)))
        .route("/admin/users/delete/{user_uuid_to_delete}", audit::<NoBody>(a, delete(delete_user)))
        .route("/admin/users/promote/{user_uuid_to_promote}", audit::<NoBody>(a, patch(promote)))
        .route("/admin/users/demote/{user_uuid_to_demote}", audit::<NoBody>(a, patch(demote)))
        .route("/admin/wars/force-snapshot", audit::<NoBody>(a, post(force_snapshot)))
        .route("/admin/wars/snapshot-stats", audit::<NoBody>(a, get(snapshot_stats)))
        .route("/admin/logins/stats", audit::<NoBody>(a, get(login_stats)))
        .route("/admin/audit-entries", audit::<NoBody>(a, get(audit_entries).delete(purge)))
        .route("/admin/audit-entries/filters", audit::<NoBody>(a, get(audit_filters)))
        .route("/admin/vision/stats", audit::<NoBody>(a, get(vision_stats)))
        .route("/admin/vision/users", audit::<NoBody>(a, get(vision_users)))
        .route("/admin/vision/imports", audit::<NoBody>(a, get(vision_imports)))
}

type JsonResult = ApiResult<Json<Value>>;

fn message(text: &str) -> Json<Value> {
    Json(json!({ "message": text }))
}

async fn users(AdminUser(_): AdminUser, State(s): State<AppState>, Query(q): Query<UsersQuery>) -> JsonResult {
    Ok(Json(service::users(&s.pool, &q).await?))
}

async fn disable(AdminUser(_): AdminUser, State(s): State<AppState>, Path(id): Path<Uuid>) -> JsonResult {
    service::disable(&s.pool, id).await?;
    Ok(message("Le compte cible a bien été désactivé"))
}

async fn enable(AdminUser(_): AdminUser, State(s): State<AppState>, Path(id): Path<Uuid>) -> JsonResult {
    service::enable(&s.pool, id).await?;
    Ok(message("Le compte cible a bien été activé"))
}

async fn delete_user(AdminUser(_): AdminUser, State(s): State<AppState>, Path(id): Path<Uuid>) -> JsonResult {
    service::delete(&s.pool, id).await?;
    Ok(message("Le compte cible a bien été supprimé"))
}

async fn promote(SuperAdminUser(_): SuperAdminUser, State(s): State<AppState>, Path(id): Path<Uuid>) -> JsonResult {
    service::promote(&s.pool, id).await?;
    Ok(message("Le compte cible a bien été promu"))
}

async fn demote(SuperAdminUser(_): SuperAdminUser, State(s): State<AppState>, Path(id): Path<Uuid>) -> JsonResult {
    service::demote(&s.pool, id).await?;
    Ok(message("Le compte cible a bien été rétrogradé"))
}

async fn force_snapshot(AdminUser(_): AdminUser, State(s): State<AppState>) -> JsonResult {
    Ok(Json(service::force_snapshot(&s.pool).await?))
}

async fn snapshot_stats(AdminUser(_): AdminUser, State(s): State<AppState>) -> JsonResult {
    Ok(Json(service::snapshot_stats(&s.pool).await?))
}

async fn login_stats(AdminUser(_): AdminUser, State(s): State<AppState>, Query(q): Query<LoginStatsQuery>) -> JsonResult {
    Ok(Json(service::login_stats(&s.pool, &q).await?))
}

async fn audit_entries(SuperAdminUser(_): SuperAdminUser, State(s): State<AppState>, Query(q): Query<AuditQuery>) -> JsonResult {
    Ok(Json(service::audit_entries(&s.pool, &q).await?))
}

async fn audit_filters(SuperAdminUser(_): SuperAdminUser, State(s): State<AppState>) -> JsonResult {
    Ok(Json(service::audit_filters(&s.pool).await?))
}

async fn purge(SuperAdminUser(_): SuperAdminUser, State(s): State<AppState>, Query(q): Query<PurgeQuery>) -> JsonResult {
    Ok(Json(service::purge(&s.pool, &q).await?))
}

async fn vision_stats(AdminUser(_): AdminUser, State(s): State<AppState>, Query(q): Query<StatsQuery>) -> JsonResult {
    Ok(Json(vision::stats(&s.pool, q.days).await?))
}

async fn vision_users(AdminUser(_): AdminUser, State(s): State<AppState>, Query(q): Query<VisionUsersQuery>) -> JsonResult {
    Ok(Json(vision::user_stats(&s.pool, &q).await?))
}

async fn vision_imports(AdminUser(_): AdminUser, State(s): State<AppState>, Query(q): Query<ImportsQuery>) -> JsonResult {
    Ok(Json(vision::recent_imports(&s.pool, &q).await?))
}
