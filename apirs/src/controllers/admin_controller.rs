//! `/admin/users`, `/admin/wars`, `/admin/logins`, `/admin/audit-entries`, `/admin/vision` — all audited.

use crate::shared::openapi::{ErrorResponse, MessageResponse, Tagged, ValidationErrorResponse};
use utoipa_axum::routes;
use utoipa_axum::router::{OpenApiRouter, UtoipaMethodRouterExt};
use axum::Json;
use axum::extract::State;
use uuid::Uuid;

use crate::controllers::champion_controller::audit;
use crate::extractors::admin_extractor::{AdminUser, SuperAdminUser};
use crate::services::admin_service::{
    self as service, AllianceSnapshotStatResponse, AuditFiltersResponse, AuditQuery, ForceSnapshotResponse,
    LoginStatsQuery, LoginStatsResponse, PaginatedAuditEntries, PurgeQuery, PurgeResponse, UserAdminViewAllUsers,
    UsersQuery,
};
use crate::shared::audit::{Audit, NoBody};
use crate::shared::error::ApiResult;
use crate::shared::extract::{Path, Query};
use crate::services::vision_stats_service::{
    self as vision, ImportsQuery, PaginatedVisionImports, PaginatedVisionUserStats, StatsQuery,
    UsersQuery as VisionUsersQuery, VisionStatsResponse,
};
use crate::state::AppState;

const TAG: &str = "Admin";

pub fn router(a: &Audit) -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(users).map(|r| audit::<NoBody>(a, r)))
        .routes(routes!(disable).map(|r| audit::<NoBody>(a, r)))
        .routes(routes!(enable).map(|r| audit::<NoBody>(a, r)))
        .routes(routes!(delete_user).map(|r| audit::<NoBody>(a, r)))
        .routes(routes!(promote).map(|r| audit::<NoBody>(a, r)))
        .routes(routes!(demote).map(|r| audit::<NoBody>(a, r)))
        .routes(routes!(force_snapshot).map(|r| audit::<NoBody>(a, r)))
        .routes(routes!(snapshot_stats).map(|r| audit::<NoBody>(a, r)))
        .routes(routes!(login_stats).map(|r| audit::<NoBody>(a, r)))
        .routes(routes!(audit_entries).map(|r| audit::<NoBody>(a, r)))
        .routes(routes!(purge).map(|r| audit::<NoBody>(a, r)))
        .routes(routes!(audit_filters).map(|r| audit::<NoBody>(a, r)))
        .routes(routes!(vision_stats).map(|r| audit::<NoBody>(a, r)))
        .routes(routes!(vision_users).map(|r| audit::<NoBody>(a, r)))
        .routes(routes!(vision_imports).map(|r| audit::<NoBody>(a, r)))
        .tagged(TAG)
}

fn message(text: &str) -> Json<MessageResponse> {
    Json(MessageResponse::new(text))
}

#[utoipa::path(
    get,
    path = "/admin/users",
    params(UsersQuery),
    responses(
        (status = 200, description = "One page of users", body = UserAdminViewAllUsers),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Not an admin", body = ErrorResponse),
        (status = 422, description = "Invalid query", body = ValidationErrorResponse),
    ),
)]
async fn users(_admin: AdminUser, State(s): State<AppState>, Query(q): Query<UsersQuery>) -> ApiResult<Json<UserAdminViewAllUsers>> {
    Ok(Json(service::users(&s.pool, &q).await?))
}

#[utoipa::path(
    patch,
    path = "/admin/users/disable/{user_uuid_to_disable}",
    params(("user_uuid_to_disable" = Uuid, Path)),
    responses(
        (status = 200, description = "Disabled", body = MessageResponse),
        (status = 400, description = "Unknown, deleted or protected target, or already in that state", body = ErrorResponse),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Not an admin", body = ErrorResponse),
    ),
)]
async fn disable(_admin: AdminUser, State(s): State<AppState>, Path(id): Path<Uuid>) -> ApiResult<Json<MessageResponse>> {
    service::disable(&s.pool, id).await?;
    Ok(message("Le compte cible a bien été désactivé"))
}

#[utoipa::path(
    patch,
    path = "/admin/users/enable/{user_uuid_to_enable}",
    params(("user_uuid_to_enable" = Uuid, Path)),
    responses(
        (status = 200, description = "Enabled", body = MessageResponse),
        (status = 400, description = "Unknown, deleted or protected target, or already in that state", body = ErrorResponse),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Not an admin", body = ErrorResponse),
    ),
)]
async fn enable(_admin: AdminUser, State(s): State<AppState>, Path(id): Path<Uuid>) -> ApiResult<Json<MessageResponse>> {
    service::enable(&s.pool, id).await?;
    Ok(message("Le compte cible a bien été activé"))
}

/// Soft delete.
#[utoipa::path(
    delete,
    path = "/admin/users/delete/{user_uuid_to_delete}",
    params(("user_uuid_to_delete" = Uuid, Path)),
    responses(
        (status = 200, description = "Deleted", body = MessageResponse),
        (status = 400, description = "Unknown, deleted or protected target, or already in that state", body = ErrorResponse),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Not an admin", body = ErrorResponse),
    ),
)]
async fn delete_user(_admin: AdminUser, State(s): State<AppState>, Path(id): Path<Uuid>) -> ApiResult<Json<MessageResponse>> {
    service::delete(&s.pool, id).await?;
    Ok(message("Le compte cible a bien été supprimé"))
}

/// Make a user an admin (and re-enable them).
#[utoipa::path(
    patch,
    path = "/admin/users/promote/{user_uuid_to_promote}",
    params(("user_uuid_to_promote" = Uuid, Path)),
    responses(
        (status = 200, description = "Promoted", body = MessageResponse),
        (status = 400, description = "Unknown, deleted or protected target, or already in that state", body = ErrorResponse),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Not a super admin", body = ErrorResponse),
    ),
)]
async fn promote(_admin: SuperAdminUser, State(s): State<AppState>, Path(id): Path<Uuid>) -> ApiResult<Json<MessageResponse>> {
    service::promote(&s.pool, id).await?;
    Ok(message("Le compte cible a bien été promu"))
}

#[utoipa::path(
    patch,
    path = "/admin/users/demote/{user_uuid_to_demote}",
    params(("user_uuid_to_demote" = Uuid, Path)),
    responses(
        (status = 200, description = "Demoted", body = MessageResponse),
        (status = 400, description = "Unknown, deleted or super admin target, or not an admin", body = ErrorResponse),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Not a super admin", body = ErrorResponse),
    ),
)]
async fn demote(_admin: SuperAdminUser, State(s): State<AppState>, Path(id): Path<Uuid>) -> ApiResult<Json<MessageResponse>> {
    service::demote(&s.pool, id).await?;
    Ok(message("Le compte cible a bien été rétrogradé"))
}

/// Snapshot every ended war not snapshotted yet.
#[utoipa::path(
    post,
    path = "/admin/wars/force-snapshot",
    responses(
        (status = 200, description = "Counts", body = ForceSnapshotResponse),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Not an admin", body = ErrorResponse),
    ),
)]
async fn force_snapshot(_admin: AdminUser, State(s): State<AppState>) -> ApiResult<Json<ForceSnapshotResponse>> {
    Ok(Json(service::force_snapshot(&s.pool).await?))
}

/// Snapshotted wars per live alliance.
#[utoipa::path(
    get,
    path = "/admin/wars/snapshot-stats",
    responses(
        (status = 200, description = "Per alliance", body = Vec<AllianceSnapshotStatResponse>),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Not an admin", body = ErrorResponse),
    ),
)]
async fn snapshot_stats(_admin: AdminUser, State(s): State<AppState>) -> ApiResult<Json<Vec<AllianceSnapshotStatResponse>>> {
    Ok(Json(service::snapshot_stats(&s.pool).await?))
}

/// Sign-ins and refreshes by month, weekday and hour, in the asked time zone.
#[utoipa::path(
    get,
    path = "/admin/logins/stats",
    params(LoginStatsQuery),
    responses(
        (status = 200, description = "Login buckets", body = LoginStatsResponse),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Not an admin", body = ErrorResponse),
        (status = 422, description = "Invalid query or unknown time zone", body = ValidationErrorResponse),
    ),
)]
async fn login_stats(_admin: AdminUser, State(s): State<AppState>, Query(q): Query<LoginStatsQuery>) -> ApiResult<Json<LoginStatsResponse>> {
    Ok(Json(service::login_stats(&s.pool, &q).await?))
}

#[utoipa::path(
    get,
    path = "/admin/audit-entries",
    params(AuditQuery),
    responses(
        (status = 200, description = "One page of entries", body = PaginatedAuditEntries),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Not a super admin", body = ErrorResponse),
        (status = 422, description = "Invalid query", body = ValidationErrorResponse),
    ),
)]
async fn audit_entries(_admin: SuperAdminUser, State(s): State<AppState>, Query(q): Query<AuditQuery>) -> ApiResult<Json<PaginatedAuditEntries>> {
    Ok(Json(service::audit_entries(&s.pool, &q).await?))
}

/// Audited routes by router, and the accounts that appear in the log.
#[utoipa::path(
    get,
    path = "/admin/audit-entries/filters",
    responses(
        (status = 200, description = "Filter values", body = AuditFiltersResponse),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Not a super admin", body = ErrorResponse),
    ),
)]
async fn audit_filters(_admin: SuperAdminUser, State(s): State<AppState>) -> ApiResult<Json<AuditFiltersResponse>> {
    Ok(Json(service::audit_filters(&s.pool).await?))
}

/// Delete one caller scope's entries older than `before`.
#[utoipa::path(
    delete,
    path = "/admin/audit-entries",
    params(PurgeQuery),
    responses(
        (status = 200, description = "Count deleted", body = PurgeResponse),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Not a super admin", body = ErrorResponse),
        (status = 422, description = "Invalid query", body = ValidationErrorResponse),
    ),
)]
async fn purge(_admin: SuperAdminUser, State(s): State<AppState>, Query(q): Query<PurgeQuery>) -> ApiResult<Json<PurgeResponse>> {
    Ok(Json(service::purge(&s.pool, &q).await?))
}

/// Usage and model quality over the last `days` (0: all time).
#[utoipa::path(
    get,
    path = "/admin/vision/stats",
    params(StatsQuery),
    responses(
        (status = 200, description = "Vision stats", body = VisionStatsResponse),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Not an admin", body = ErrorResponse),
        (status = 422, description = "Invalid query", body = ValidationErrorResponse),
    ),
)]
async fn vision_stats(_admin: AdminUser, State(s): State<AppState>, Query(q): Query<StatsQuery>) -> ApiResult<Json<VisionStatsResponse>> {
    Ok(Json(vision::stats(&s.pool, q.days).await?))
}

#[utoipa::path(
    get,
    path = "/admin/vision/users",
    params(VisionUsersQuery),
    responses(
        (status = 200, description = "One page of users", body = PaginatedVisionUserStats),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Not an admin", body = ErrorResponse),
        (status = 422, description = "Invalid query", body = ValidationErrorResponse),
    ),
)]
async fn vision_users(_admin: AdminUser, State(s): State<AppState>, Query(q): Query<VisionUsersQuery>) -> ApiResult<Json<PaginatedVisionUserStats>> {
    Ok(Json(vision::user_stats(&s.pool, &q).await?))
}

#[utoipa::path(
    get,
    path = "/admin/vision/imports",
    params(ImportsQuery),
    responses(
        (status = 200, description = "One page of imports", body = PaginatedVisionImports),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Not an admin", body = ErrorResponse),
        (status = 422, description = "Invalid query", body = ValidationErrorResponse),
    ),
)]
async fn vision_imports(_admin: AdminUser, State(s): State<AppState>, Query(q): Query<ImportsQuery>) -> ApiResult<Json<PaginatedVisionImports>> {
    Ok(Json(vision::recent_imports(&s.pool, &q).await?))
}
