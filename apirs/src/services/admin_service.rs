//! Admin users, war snapshots, login stats and the audit tab.

use chrono::{DateTime, Datelike, Duration, Timelike, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;
use validator::Validate;

use crate::enums::game::LoginEventKind;
use crate::enums::role::Role;
use crate::repositories::admin_repository::{self, LoginEvent, UserTarget};
use crate::services::war_service;
use crate::shared::error::{ApiError, ApiResult, bad_request};

pub use crate::dto::admin_dto::{
    AllianceSnapshotStatResponse, AuditQuery, AuditResult, PurgeQuery, PurgeScope,
    UserAdminViewSingleUser, UsersQuery,
};

// ─── Users ─────────────────────────────────────────────────────

#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct UserAdminViewAllUsers {
    pub users: Vec<UserAdminViewSingleUser>,
    pub total_users: i64,
    pub total_pages: i64,
    pub current_page: i64,
}

pub async fn users(pool: &PgPool, query: &UsersQuery) -> ApiResult<UserAdminViewAllUsers> {
    let total = admin_repository::count_users(pool, query).await?;
    let users = admin_repository::users_page(pool, query).await?;
    Ok(UserAdminViewAllUsers {
        users,
        total_users: total,
        total_pages: (total + query.size - 1) / query.size,
        current_page: query.page,
    })
}

async fn target(
    pool: &PgPool,
    id: Uuid,
    require_disabled: Option<bool>,
    forbid_admin: bool,
) -> ApiResult<UserTarget> {
    let user = admin_repository::target(pool, id)
        .await?
        .ok_or_else(|| bad_request("Le compte cible n'existe pas"))?;
    if user.deleted_at.is_some() {
        return Err(bad_request("Le compte cible est supprimé"));
    }
    if user.role == Role::SuperAdmin {
        return Err(bad_request("Le compte cible est un super administrateur"));
    }
    if forbid_admin && user.role == Role::Admin {
        return Err(bad_request("Le compte cible est un administrateur"));
    }
    if require_disabled == Some(true) && user.disabled_at.is_none() {
        return Err(bad_request("Le compte cible est déjà activé"));
    }
    if require_disabled == Some(false) && user.disabled_at.is_some() {
        return Err(bad_request("Le compte cible est déjà désactivé"));
    }
    Ok(user)
}

pub async fn disable(pool: &PgPool, id: Uuid) -> ApiResult<()> {
    target(pool, id, Some(false), true).await?;
    admin_repository::disable(pool, id).await?;
    Ok(())
}

pub async fn enable(pool: &PgPool, id: Uuid) -> ApiResult<()> {
    target(pool, id, Some(true), false).await?;
    admin_repository::enable(pool, id).await?;
    Ok(())
}

pub async fn delete(pool: &PgPool, id: Uuid) -> ApiResult<()> {
    let deleted = admin_repository::deleted_at(pool, id).await?;
    match deleted {
        None => return Err(bad_request("Le compte cible n'existe pas")),
        Some(Some(_)) => return Err(bad_request("Le compte cible est déjà supprimé")),
        Some(None) => {}
    }
    target(pool, id, None, true).await?;
    admin_repository::soft_delete(pool, id).await?;
    Ok(())
}

pub async fn promote(pool: &PgPool, id: Uuid) -> ApiResult<()> {
    let user = target(pool, id, None, true).await?;
    // ponytail: unreachable, forbid_admin already refused an admin with "est un administrateur".
    if user.role == Role::Admin {
        return Err(bad_request("Le compte cible est déjà administrateur"));
    }
    admin_repository::make_admin(pool, id).await?;
    Ok(())
}

pub async fn demote(pool: &PgPool, id: Uuid) -> ApiResult<()> {
    let user = target(pool, id, None, false).await?;
    if user.role != Role::Admin {
        return Err(bad_request("Le compte cible n'est pas administrateur"));
    }
    admin_repository::make_user(pool, id).await?;
    Ok(())
}

// ─── War snapshots ─────────────────────────────────────────────

#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct ForceSnapshotResponse {
    pub snapshotted: i64,
    pub skipped: i64,
}

pub async fn force_snapshot(pool: &PgPool) -> ApiResult<ForceSnapshotResponse> {
    let wars = admin_repository::ended_wars(pool).await?;
    let (mut snapshotted, mut skipped) = (0_i64, 0_i64);
    for war in wars {
        if war.snapshotted_at.is_some() {
            skipped += 1;
        } else {
            war_service::snapshot(pool, war.id).await?;
            snapshotted += 1;
        }
    }
    Ok(ForceSnapshotResponse {
        snapshotted,
        skipped,
    })
}

pub async fn snapshot_stats(pool: &PgPool) -> ApiResult<Vec<AllianceSnapshotStatResponse>> {
    Ok(admin_repository::snapshot_stats(pool).await?)
}

// ─── Login stats ───────────────────────────────────────────────

#[derive(Debug, Deserialize, Validate, utoipa::IntoParams)]
pub struct LoginStatsQuery {
    #[serde(default = "year")]
    #[validate(range(min = 0, max = 365))]
    pub days: i64,
    #[serde(default = "utc")]
    pub tz: String,
    pub kind: Option<LoginEventKind>,
}

const fn year() -> i64 {
    365
}
fn utc() -> String {
    "UTC".into()
}

/// `VisionStatsService.window_start`: midnight UTC of the window's first day, None for all time.
pub fn window_start(days: i64) -> Option<DateTime<Utc>> {
    (days > 0)
        .then(|| {
            (Utc::now().date_naive() - Duration::days(days - 1))
                .and_hms_opt(0, 0, 0)
                .map(|d| d.and_utc())
        })
        .flatten()
}

/// `accounts` counts distinct accounts (reach), `events` the rows (activity).
#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct LoginBucket {
    pub accounts: usize,
    pub events: usize,
    pub logins: usize,
    pub refreshes: usize,
}

#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct LoginMonthStat {
    #[serde(flatten)]
    pub bucket: LoginBucket,
    /// `YYYY-MM`.
    pub month: String,
}

#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct LoginWeekdayStat {
    #[serde(flatten)]
    pub bucket: LoginBucket,
    /// 0 is Monday.
    pub weekday: u32,
}

#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct LoginHourStat {
    #[serde(flatten)]
    pub bucket: LoginBucket,
    pub hour: u32,
}

#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct LoginStatsResponse {
    pub total_accounts: usize,
    pub total_events: usize,
    pub total_logins: usize,
    pub total_refreshes: usize,
    pub by_month: Vec<LoginMonthStat>,
    pub by_weekday: Vec<LoginWeekdayStat>,
    pub by_hour: Vec<LoginHourStat>,
}

fn bucket(events: &[&LoginEvent]) -> LoginBucket {
    let logins = events
        .iter()
        .filter(|e| e.kind == LoginEventKind::Login)
        .count();
    let accounts: std::collections::HashSet<Uuid> = events.iter().map(|e| e.user_id).collect();
    LoginBucket {
        accounts: accounts.len(),
        events: events.len(),
        logins,
        refreshes: events.len() - logins,
    }
}

/// Buckets in the asked time zone; the zone is validated (and applied) by Postgres' IANA db.
pub async fn login_stats(pool: &PgPool, query: &LoginStatsQuery) -> ApiResult<LoginStatsResponse> {
    if !admin_repository::zone_is_known(pool, &query.tz).await {
        return Err(ApiError::Detail(
            http::StatusCode::UNPROCESSABLE_ENTITY,
            json!(format!("Unknown time zone: {}", query.tz)),
        ));
    }
    let start = window_start(query.days);
    let rows = admin_repository::login_events(pool, &query.tz, start, query.kind).await?;
    let first: Option<chrono::NaiveDateTime> = match start {
        Some(start) => Some(admin_repository::local_time(pool, start, &query.tz).await?),
        None => rows.iter().map(|r| r.local).min(),
    };
    let mut months = Vec::new();
    if let Some(first) = first {
        let now = admin_repository::local_now(pool, &query.tz).await?;
        let last = rows
            .iter()
            .map(|r| r.local)
            .chain([now])
            .max()
            .unwrap_or(now);
        let (mut y, mut m) = (first.year(), first.month());
        while (y, m) <= (last.year(), last.month()) {
            let key = format!("{y:04}-{m:02}");
            let group: Vec<_> = rows
                .iter()
                .filter(|r| r.local.year() == y && r.local.month() == m)
                .collect();
            months.push(LoginMonthStat {
                bucket: bucket(&group),
                month: key,
            });
            (y, m) = if m == 12 { (y + 1, 1) } else { (y, m + 1) };
        }
    }
    let by_weekday = (0..7u32)
        .map(|weekday| {
            let group: Vec<_> = rows
                .iter()
                .filter(|r| r.local.weekday().num_days_from_monday() == weekday)
                .collect();
            LoginWeekdayStat {
                bucket: bucket(&group),
                weekday,
            }
        })
        .collect();
    let by_hour = (0..24u32)
        .map(|hour| {
            let group: Vec<_> = rows.iter().filter(|r| r.local.hour() == hour).collect();
            LoginHourStat {
                bucket: bucket(&group),
                hour,
            }
        })
        .collect();
    let all: Vec<_> = rows.iter().collect();
    let totals = bucket(&all);
    Ok(LoginStatsResponse {
        total_accounts: totals.accounts,
        total_events: totals.events,
        total_logins: totals.logins,
        total_refreshes: totals.refreshes,
        by_month: months,
        by_weekday,
        by_hour,
    })
}

// ─── Audit tab ─────────────────────────────────────────────────

/// `_audited_endpoints`, frozen from `api/`: each router tag with its audited (method, route).
pub const AUDITED: &[(&str, &[(&str, &str)])] = &[
    (
        "Admin",
        &[
            ("DELETE", "/admin/users/delete/{user_uuid_to_delete}"),
            ("GET", "/admin/users"),
            ("GET", "/admin/wars/snapshot-stats"),
            ("PATCH", "/admin/users/demote/{user_uuid_to_demote}"),
            ("PATCH", "/admin/users/disable/{user_uuid_to_disable}"),
            ("PATCH", "/admin/users/enable/{user_uuid_to_enable}"),
            ("PATCH", "/admin/users/promote/{user_uuid_to_promote}"),
            ("POST", "/admin/wars/force-snapshot"),
        ],
    ),
    (
        "Admin Audit",
        &[
            ("DELETE", "/admin/audit-entries"),
            ("GET", "/admin/audit-entries"),
            ("GET", "/admin/audit-entries/filters"),
        ],
    ),
    (
        "Ascension Requests (Admin)",
        &[
            ("DELETE", "/admin/ascension-requests/{request_id}"),
            ("GET", "/admin/ascension-requests"),
            ("POST", "/admin/ascension-requests/{request_id}/accept"),
        ],
    ),
    (
        "Champions (Admin)",
        &[
            ("DELETE", "/admin/champions/{champion_id}"),
            ("PATCH", "/admin/champions/{champion_id}/alias"),
            ("PATCH", "/admin/champions/{champion_id}/ascendable"),
            ("PATCH", "/admin/champions/{champion_id}/prefight"),
            ("PATCH", "/admin/champions/{champion_id}/seven-stars"),
            ("POST", "/admin/champions/load"),
        ],
    ),
    ("Login Stats", &[("GET", "/admin/logins/stats")]),
    (
        "Moderation",
        &[
            ("DELETE", "/admin/users/{user_id}/mute"),
            ("GET", "/admin/mutes"),
            ("GET", "/admin/note-reports"),
            ("GET", "/admin/notes/{note_id}/revisions"),
            ("GET", "/admin/warns"),
            ("POST", "/admin/note-reports/{report_id}/resolve"),
            ("POST", "/admin/users/{user_id}/mute"),
            ("POST", "/admin/users/{user_id}/warn"),
        ],
    ),
    (
        "Season",
        &[
            ("GET", "/admin/seasons"),
            ("GET", "/admin/seasons/{season_id}/saga"),
            ("PATCH", "/admin/seasons/{season_id}/close"),
            ("PATCH", "/admin/seasons/{season_id}/open"),
            ("PATCH", "/admin/seasons/{season_id}/revert"),
            ("POST", "/admin/seasons"),
            ("PUT", "/admin/seasons/{season_id}/saga/{champion_id}"),
        ],
    ),
    (
        "Vision Stats",
        &[
            ("GET", "/admin/vision/imports"),
            ("GET", "/admin/vision/stats"),
            ("GET", "/admin/vision/users"),
        ],
    ),
];

#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct AuditEntryResponse {
    pub id: Uuid,
    pub created_at: DateTime<Utc>,
    pub user_id: Option<Uuid>,
    pub user_login: Option<String>,
    pub role: Option<Role>,
    pub method: String,
    pub route: String,
    pub status_code: i32,
    pub result: AuditResult,
    #[schema(value_type = Option<Object>)]
    pub details: Option<Value>,
}

#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct PaginatedAuditEntries {
    pub items: Vec<AuditEntryResponse>,
    pub total: i64,
    pub page: i64,
    pub size: i64,
    pub pages: i64,
}

pub async fn audit_entries(pool: &PgPool, query: &AuditQuery) -> ApiResult<PaginatedAuditEntries> {
    let mut routes: Option<Vec<String>> = query.router.as_ref().map(|name| {
        let mut set: Vec<String> = AUDITED
            .iter()
            .filter(|(tag, _)| tag == name)
            .flat_map(|(_, eps)| eps.iter().map(|(_, p)| (*p).to_owned()))
            .collect();
        set.sort();
        set.dedup();
        set
    });
    if let Some(route) = &query.route {
        routes = Some(match routes {
            None => vec![route.clone()],
            Some(routes) if routes.contains(route) => vec![route.clone()],
            Some(_) => Vec::new(),
        });
    }
    let total = admin_repository::count_audit(pool, routes.as_deref(), query).await?;
    let rows = admin_repository::audit_page(pool, routes.as_deref(), query).await?;
    let items = rows
        .into_iter()
        .map(|r| AuditEntryResponse {
            result: if r.status_code < 400 {
                AuditResult::Success
            } else if matches!(r.status_code, 401 | 403) {
                AuditResult::Refused
            } else {
                AuditResult::Error
            },
            id: r.id,
            created_at: r.created_at,
            user_id: r.user_id,
            user_login: r.user_login,
            role: r.role,
            method: r.method,
            route: r.route,
            status_code: r.status_code,
            details: r.details,
        })
        .collect();
    let pages = ((total + query.size - 1) / query.size).max(1);
    Ok(PaginatedAuditEntries {
        items,
        total,
        page: query.page,
        size: query.size,
        pages,
    })
}

#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct AuditEndpointFilter {
    pub method: String,
    pub route: String,
}

#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct AuditRouterFilter {
    pub name: String,
    pub endpoints: Vec<AuditEndpointFilter>,
}

#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct AuditAccountFilter {
    pub id: Uuid,
    pub login: String,
}

#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct AuditFiltersResponse {
    pub routers: Vec<AuditRouterFilter>,
    pub accounts: Vec<AuditAccountFilter>,
}

pub async fn audit_filters(pool: &PgPool) -> ApiResult<AuditFiltersResponse> {
    let routers = AUDITED
        .iter()
        .map(|(name, eps)| AuditRouterFilter {
            name: (*name).to_owned(),
            endpoints: eps
                .iter()
                .map(|(m, r)| AuditEndpointFilter {
                    method: (*m).to_owned(),
                    route: (*r).to_owned(),
                })
                .collect(),
        })
        .collect();
    let accounts = admin_repository::audited_accounts(pool).await?;
    Ok(AuditFiltersResponse {
        routers,
        accounts: accounts
            .into_iter()
            .map(|a| AuditAccountFilter {
                id: a.id,
                login: a.login,
            })
            .collect(),
    })
}

#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct PurgeResponse {
    pub deleted: u64,
}

pub async fn purge(pool: &PgPool, query: &PurgeQuery) -> ApiResult<PurgeResponse> {
    let deleted = admin_repository::purge(pool, query.before, query.scope).await?;
    Ok(PurgeResponse { deleted })
}
