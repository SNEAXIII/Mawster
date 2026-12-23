//! Admin users, war snapshots, login stats and the audit tab.

use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sqlx::{PgPool, Postgres, QueryBuilder};
use uuid::Uuid;
use validator::Validate;

use crate::enums::game::LoginEventKind;
use crate::enums::role::Role;
use crate::shared::error::{ApiError, ApiResult, bad_request};

// ─── Users ─────────────────────────────────────────────────────

#[derive(Debug, Deserialize, Validate, utoipa::IntoParams)]
pub struct UsersQuery {
    #[serde(default = "one")]
    #[validate(range(min = 1))]
    pub page: i64,
    #[serde(default = "ten")]
    #[validate(range(min = 1))]
    pub size: i64,
    pub status: Option<String>,
    pub role: Option<Role>,
    pub search: Option<String>,
}

const fn one() -> i64 {
    1
}
const fn ten() -> i64 {
    10
}

fn push_user_filters(sql: &mut QueryBuilder<Postgres>, q: &UsersQuery) {
    sql.push(" WHERE true");
    match q.status.as_deref() {
        Some("deleted") => {
            sql.push(" AND deleted_at IS NOT NULL");
        }
        Some("disabled") => {
            sql.push(" AND deleted_at IS NULL AND disabled_at IS NOT NULL");
        }
        Some("enabled") => {
            sql.push(" AND deleted_at IS NULL AND disabled_at IS NULL");
        }
        _ => {}
    }
    if let Some(role) = q.role {
        sql.push(" AND role = ").push_bind(role);
    }
    if let Some(search) = q.search.as_ref().map(|s| s.trim()).filter(|s| !s.is_empty()) {
        sql.push(" AND login ILIKE ").push_bind(format!("%{search}%"));
    }
}

#[derive(Debug, sqlx::FromRow, Serialize, utoipa::ToSchema)]
pub struct UserAdminViewSingleUser {
    pub login: String,
    pub role: Role,
    pub id: Uuid,
    pub created_at: DateTime<Utc>,
    pub last_login_date: Option<DateTime<Utc>>,
    pub disabled_at: Option<DateTime<Utc>>,
    pub deleted_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct UserAdminViewAllUsers {
    pub users: Vec<UserAdminViewSingleUser>,
    pub total_users: i64,
    pub total_pages: i64,
    pub current_page: i64,
}

pub async fn users(pool: &PgPool, q: &UsersQuery) -> ApiResult<UserAdminViewAllUsers> {
    let mut count = QueryBuilder::<Postgres>::new("SELECT count(id) FROM \"user\"");
    push_user_filters(&mut count, q);
    let total: i64 = count.build_query_scalar().fetch_one(pool).await?;
    let mut sql = QueryBuilder::<Postgres>::new("SELECT login, role, id, created_at, last_login_date, disabled_at, deleted_at FROM \"user\"");
    push_user_filters(&mut sql, q);
    // ponytail: no ORDER BY in Python: pages are in heap order, unstable across updates.
    sql.push(" ORDER BY ctid OFFSET ").push_bind((q.page - 1) * q.size).push(" LIMIT ").push_bind(q.size);
    let users = sql.build_query_as().fetch_all(pool).await?;
    Ok(UserAdminViewAllUsers { users, total_users: total, total_pages: (total + q.size - 1) / q.size, current_page: q.page })
}

#[derive(sqlx::FromRow)]
struct Target {
    role: Role,
    disabled_at: Option<DateTime<Utc>>,
    deleted_at: Option<DateTime<Utc>>,
}

async fn target(pool: &PgPool, id: Uuid, require_disabled: Option<bool>, forbid_admin: bool) -> ApiResult<Target> {
    let user: Target = sqlx::query_as("SELECT role, disabled_at, deleted_at FROM \"user\" WHERE id = $1")
        .bind(id)
        .fetch_optional(pool)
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
    sqlx::query("UPDATE \"user\" SET disabled_at = now() WHERE id = $1").bind(id).execute(pool).await?;
    Ok(())
}

pub async fn enable(pool: &PgPool, id: Uuid) -> ApiResult<()> {
    target(pool, id, Some(true), false).await?;
    sqlx::query("UPDATE \"user\" SET disabled_at = NULL WHERE id = $1").bind(id).execute(pool).await?;
    Ok(())
}

pub async fn delete(pool: &PgPool, id: Uuid) -> ApiResult<()> {
    let deleted: Option<Option<DateTime<Utc>>> = sqlx::query_scalar("SELECT deleted_at FROM \"user\" WHERE id = $1").bind(id).fetch_optional(pool).await?;
    match deleted {
        None => return Err(bad_request("Le compte cible n'existe pas")),
        Some(Some(_)) => return Err(bad_request("Le compte cible est déjà supprimé")),
        Some(None) => {}
    }
    target(pool, id, None, true).await?;
    sqlx::query("UPDATE \"user\" SET deleted_at = now() WHERE id = $1").bind(id).execute(pool).await?;
    Ok(())
}

pub async fn promote(pool: &PgPool, id: Uuid) -> ApiResult<()> {
    let user = target(pool, id, None, true).await?;
    // ponytail: unreachable, forbid_admin already refused an admin with "est un administrateur".
    if user.role == Role::Admin {
        return Err(bad_request("Le compte cible est déjà administrateur"));
    }
    sqlx::query("UPDATE \"user\" SET role = 'ADMIN', disabled_at = NULL WHERE id = $1").bind(id).execute(pool).await?;
    Ok(())
}

pub async fn demote(pool: &PgPool, id: Uuid) -> ApiResult<()> {
    let user = target(pool, id, None, false).await?;
    if user.role != Role::Admin {
        return Err(bad_request("Le compte cible n'est pas administrateur"));
    }
    sqlx::query("UPDATE \"user\" SET role = 'USER' WHERE id = $1").bind(id).execute(pool).await?;
    Ok(())
}

// ─── War snapshots ─────────────────────────────────────────────

#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct ForceSnapshotResponse {
    pub snapshotted: i64,
    pub skipped: i64,
}

pub async fn force_snapshot(pool: &PgPool) -> ApiResult<ForceSnapshotResponse> {
    let wars: Vec<(Uuid, Option<DateTime<Utc>>)> = sqlx::query_as("SELECT id, snapshotted_at FROM war WHERE status = 'ENDED' ORDER BY ctid")
        .fetch_all(pool)
        .await?;
    let (mut snapshotted, mut skipped) = (0_i64, 0_i64);
    for (id, at) in wars {
        if at.is_some() {
            skipped += 1;
        } else {
            crate::services::war_service::snapshot(pool, &crate::services::war_service::load(pool, id).await?).await?;
            snapshotted += 1;
        }
    }
    Ok(ForceSnapshotResponse { snapshotted, skipped })
}

#[derive(Debug, sqlx::FromRow, Serialize, utoipa::ToSchema)]
pub struct AllianceSnapshotStatResponse {
    pub alliance_id: Uuid,
    pub alliance_name: String,
    pub created_at: DateTime<Utc>,
    /// Snapshotted wars.
    pub war_count: i64,
    pub last_war_at: Option<DateTime<Utc>>,
}

pub async fn snapshot_stats(pool: &PgPool) -> ApiResult<Vec<AllianceSnapshotStatResponse>> {
    Ok(sqlx::query_as(
        "SELECT a.id AS alliance_id, a.name AS alliance_name, a.created_at, count(w.snapshotted_at) AS war_count, \
         max(CASE WHEN w.status = 'ENDED' THEN w.created_at END) AS last_war_at FROM alliance a \
         LEFT JOIN war w ON w.alliance_id = a.id WHERE a.deleted_at IS NULL GROUP BY a.id, a.name, a.created_at",
    )
    .fetch_all(pool)
    .await?)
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
    (days > 0).then(|| (Utc::now().date_naive() - Duration::days(days - 1)).and_hms_opt(0, 0, 0).map(|d| d.and_utc())).flatten()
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

fn bucket(events: &[&(Uuid, chrono::NaiveDateTime, LoginEventKind)]) -> LoginBucket {
    let logins = events.iter().filter(|e| e.2 == LoginEventKind::Login).count();
    let accounts: std::collections::HashSet<Uuid> = events.iter().map(|e| e.0).collect();
    LoginBucket { accounts: accounts.len(), events: events.len(), logins, refreshes: events.len() - logins }
}

/// Buckets in the asked time zone; the zone is validated (and applied) by Postgres' IANA db.
pub async fn login_stats(pool: &PgPool, q: &LoginStatsQuery) -> ApiResult<LoginStatsResponse> {
    use chrono::{Datelike, Timelike};
    let zone_ok = sqlx::query("SELECT now() AT TIME ZONE $1").bind(&q.tz).execute(pool).await;
    if zone_ok.is_err() {
        return Err(ApiError::Detail(http::StatusCode::UNPROCESSABLE_ENTITY, json!(format!("Unknown time zone: {}", q.tz))));
    }
    let start = window_start(q.days);
    let rows: Vec<(Uuid, chrono::NaiveDateTime, LoginEventKind)> = sqlx::query_as(
        "SELECT user_id, date_connexion AT TIME ZONE $1, kind FROM login_log \
         WHERE ($2::timestamptz IS NULL OR date_connexion >= $2) AND ($3::logineventkind IS NULL OR kind = $3)",
    )
    .bind(&q.tz).bind(start).bind(q.kind).fetch_all(pool).await?;
    let first: Option<chrono::NaiveDateTime> = match start {
        Some(s) => Some(sqlx::query_scalar("SELECT $1::timestamptz AT TIME ZONE $2").bind(s).bind(&q.tz).fetch_one(pool).await?),
        None => rows.iter().map(|r| r.1).min(),
    };
    let mut months = Vec::new();
    if let Some(first) = first {
        let now: chrono::NaiveDateTime = sqlx::query_scalar("SELECT now() AT TIME ZONE $1").bind(&q.tz).fetch_one(pool).await?;
        let last = rows.iter().map(|r| r.1).chain([now]).max().unwrap_or(now);
        let (mut y, mut m) = (first.year(), first.month());
        while (y, m) <= (last.year(), last.month()) {
            let key = format!("{y:04}-{m:02}");
            let group: Vec<_> = rows.iter().filter(|r| r.1.year() == y && r.1.month() == m).collect();
            months.push(LoginMonthStat { bucket: bucket(&group), month: key });
            (y, m) = if m == 12 { (y + 1, 1) } else { (y, m + 1) };
        }
    }
    let by_weekday = (0..7u32)
        .map(|weekday| {
            let group: Vec<_> = rows.iter().filter(|r| r.1.weekday().num_days_from_monday() == weekday).collect();
            LoginWeekdayStat { bucket: bucket(&group), weekday }
        })
        .collect();
    let by_hour = (0..24u32)
        .map(|hour| {
            let group: Vec<_> = rows.iter().filter(|r| r.1.hour() == hour).collect();
            LoginHourStat { bucket: bucket(&group), hour }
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
    ("Admin", &[("DELETE", "/admin/users/delete/{user_uuid_to_delete}"), ("GET", "/admin/users"), ("GET", "/admin/wars/snapshot-stats"), ("PATCH", "/admin/users/demote/{user_uuid_to_demote}"), ("PATCH", "/admin/users/disable/{user_uuid_to_disable}"), ("PATCH", "/admin/users/enable/{user_uuid_to_enable}"), ("PATCH", "/admin/users/promote/{user_uuid_to_promote}"), ("POST", "/admin/wars/force-snapshot")]),
    ("Admin Audit", &[("DELETE", "/admin/audit-entries"), ("GET", "/admin/audit-entries"), ("GET", "/admin/audit-entries/filters")]),
    ("Ascension Requests (Admin)", &[("DELETE", "/admin/ascension-requests/{request_id}"), ("GET", "/admin/ascension-requests"), ("POST", "/admin/ascension-requests/{request_id}/accept")]),
    ("Champions (Admin)", &[("DELETE", "/admin/champions/{champion_id}"), ("PATCH", "/admin/champions/{champion_id}/alias"), ("PATCH", "/admin/champions/{champion_id}/ascendable"), ("PATCH", "/admin/champions/{champion_id}/prefight"), ("PATCH", "/admin/champions/{champion_id}/seven-stars"), ("POST", "/admin/champions/load")]),
    ("Login Stats", &[("GET", "/admin/logins/stats")]),
    ("Moderation", &[("DELETE", "/admin/users/{user_id}/mute"), ("GET", "/admin/mutes"), ("GET", "/admin/note-reports"), ("GET", "/admin/notes/{note_id}/revisions"), ("GET", "/admin/warns"), ("POST", "/admin/note-reports/{report_id}/resolve"), ("POST", "/admin/users/{user_id}/mute"), ("POST", "/admin/users/{user_id}/warn")]),
    ("Season", &[("GET", "/admin/seasons"), ("GET", "/admin/seasons/{season_id}/saga"), ("PATCH", "/admin/seasons/{season_id}/close"), ("PATCH", "/admin/seasons/{season_id}/open"), ("PATCH", "/admin/seasons/{season_id}/revert"), ("POST", "/admin/seasons"), ("PUT", "/admin/seasons/{season_id}/saga/{champion_id}")]),
    ("Vision Stats", &[("GET", "/admin/vision/imports"), ("GET", "/admin/vision/stats"), ("GET", "/admin/vision/users")]),
];

#[derive(Debug, Deserialize, Validate, utoipa::IntoParams)]
pub struct AuditQuery {
    pub router: Option<String>,
    pub route: Option<String>,
    pub method: Option<String>,
    pub result: Option<AuditResult>,
    pub user_id: Option<Uuid>,
    #[serde(default, deserialize_with = "aware_option")]
    pub date_from: Option<DateTime<Utc>>,
    #[serde(default, deserialize_with = "aware_option")]
    pub date_to: Option<DateTime<Utc>>,
    #[serde(default = "one")]
    #[validate(range(min = 1))]
    pub page: i64,
    #[serde(default = "twenty")]
    #[validate(range(min = 1, max = 100))]
    pub size: i64,
}

const fn twenty() -> i64 {
    20
}

#[derive(Debug, Clone, Copy, Deserialize, Serialize, PartialEq, Eq, utoipa::ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum AuditResult {
    Success,
    Refused,
    Error,
}

/// `AwareDatetime`: an offset is required.
fn aware_option<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<DateTime<Utc>>, D::Error> {
    let raw: Option<String> = Option::deserialize(d)?;
    raw.map(|r| {
        DateTime::parse_from_rfc3339(&r)
            .map(|v| v.with_timezone(&Utc))
            .map_err(|_| serde::de::Error::custom("Input should have timezone info"))
    })
    .transpose()
}

#[derive(Debug, Deserialize, Validate, utoipa::IntoParams)]
pub struct PurgeQuery {
    #[serde(deserialize_with = "aware")]
    pub before: DateTime<Utc>,
    pub scope: PurgeScope,
}

fn aware<'de, D: serde::Deserializer<'de>>(d: D) -> Result<DateTime<Utc>, D::Error> {
    aware_option(d)?.ok_or_else(|| serde::de::Error::custom("Field required"))
}

#[derive(Debug, Clone, Copy, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum PurgeScope {
    Anonymous,
    Users,
    Admins,
}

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

pub async fn audit_entries(pool: &PgPool, q: &AuditQuery) -> ApiResult<PaginatedAuditEntries> {
    let mut routes: Option<Vec<String>> = q.router.as_ref().map(|name| {
        let mut set: Vec<String> = AUDITED
            .iter()
            .filter(|(tag, _)| tag == name)
            .flat_map(|(_, eps)| eps.iter().map(|(_, p)| (*p).to_owned()))
            .collect();
        set.sort();
        set.dedup();
        set
    });
    if let Some(route) = &q.route {
        routes = Some(match routes {
            None => vec![route.clone()],
            Some(r) if r.contains(route) => vec![route.clone()],
            Some(_) => Vec::new(),
        });
    }
    let push = |sql: &mut QueryBuilder<Postgres>| {
        sql.push(" WHERE true");
        if let Some(r) = &routes {
            sql.push(" AND e.route = ANY(").push_bind(r.clone()).push(")");
        }
        if let Some(m) = &q.method {
            sql.push(" AND e.method = ").push_bind(m.clone());
        }
        match q.result {
            Some(AuditResult::Success) => {
                sql.push(" AND e.status_code < 400");
            }
            Some(AuditResult::Refused) => {
                sql.push(" AND e.status_code IN (401, 403)");
            }
            Some(AuditResult::Error) => {
                sql.push(" AND e.status_code >= 400 AND e.status_code NOT IN (401, 403)");
            }
            None => {}
        }
        if let Some(u) = q.user_id {
            sql.push(" AND e.user_id = ").push_bind(u);
        }
        if let Some(d) = q.date_from {
            sql.push(" AND e.created_at >= ").push_bind(d);
        }
        if let Some(d) = q.date_to {
            sql.push(" AND e.created_at <= ").push_bind(d);
        }
    };
    let mut count = QueryBuilder::<Postgres>::new("SELECT count(*) FROM admin_audit_entry e");
    push(&mut count);
    let total: i64 = count.build_query_scalar().fetch_one(pool).await?;
    #[derive(sqlx::FromRow)]
    struct Row {
        id: Uuid,
        created_at: DateTime<Utc>,
        user_id: Option<Uuid>,
        user_login: Option<String>,
        role: Option<Role>,
        method: String,
        route: String,
        status_code: i32,
        details: Option<sqlx::types::Json<Value>>,
    }
    let mut sql = QueryBuilder::<Postgres>::new(
        "SELECT e.id, e.created_at, e.user_id, u.login AS user_login, e.role, e.method, e.route, e.status_code, e.details::jsonb AS details \
         FROM admin_audit_entry e LEFT JOIN \"user\" u ON u.id = e.user_id",
    );
    push(&mut sql);
    sql.push(" ORDER BY e.created_at DESC, e.id DESC OFFSET ").push_bind((q.page - 1) * q.size).push(" LIMIT ").push_bind(q.size);
    let rows: Vec<Row> = sql.build_query_as().fetch_all(pool).await?;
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
            details: r.details.map(|d| d.0),
        })
        .collect();
    let pages = ((total + q.size - 1) / q.size).max(1);
    Ok(PaginatedAuditEntries { items, total, page: q.page, size: q.size, pages })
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
            endpoints: eps.iter().map(|(m, r)| AuditEndpointFilter { method: (*m).to_owned(), route: (*r).to_owned() }).collect(),
        })
        .collect();
    let accounts: Vec<(Uuid, String)> = sqlx::query_as(
        "SELECT DISTINCT u.id, u.login FROM \"user\" u JOIN admin_audit_entry e ON e.user_id = u.id ORDER BY u.login",
    )
    .fetch_all(pool)
    .await?;
    Ok(AuditFiltersResponse {
        routers,
        accounts: accounts.into_iter().map(|(id, login)| AuditAccountFilter { id, login }).collect(),
    })
}

#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct PurgeResponse {
    pub deleted: u64,
}

pub async fn purge(pool: &PgPool, q: &PurgeQuery) -> ApiResult<PurgeResponse> {
    let scope = match q.scope {
        PurgeScope::Anonymous => "role IS NULL",
        PurgeScope::Users => "role = 'USER'",
        PurgeScope::Admins => "role IN ('ADMIN', 'SUPER_ADMIN')",
    };
    let deleted = sqlx::query(sqlx::AssertSqlSafe(format!("DELETE FROM admin_audit_entry WHERE created_at < $1 AND {scope}")))
        .bind(q.before)
        .execute(pool)
        .await?
        .rows_affected();
    Ok(PurgeResponse { deleted })
}
