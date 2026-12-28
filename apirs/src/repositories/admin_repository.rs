//! SQL of the admin tabs: users, war snapshots, login stats, audit log.

use chrono::{DateTime, NaiveDateTime, Utc};
use serde_json::Value;
use sqlx::{PgExecutor, Postgres, QueryBuilder};
use uuid::Uuid;

use crate::dto::admin_dto::{AllianceSnapshotStatResponse, AuditQuery, AuditResult, PurgeScope, UserAdminViewSingleUser, UsersQuery};
use crate::enums::game::LoginEventKind;
use crate::enums::role::Role;

fn push_user_filters(sql: &mut QueryBuilder<Postgres>, query: &UsersQuery) {
    sql.push(" WHERE true");
    match query.status.as_deref() {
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
    if let Some(role) = query.role {
        sql.push(" AND role = ").push_bind(role);
    }
    if let Some(search) = query.search.as_ref().map(|s| s.trim()).filter(|s| !s.is_empty()) {
        sql.push(" AND login ILIKE ").push_bind(format!("%{search}%"));
    }
}

pub async fn count_users(executor: impl PgExecutor<'_>, query: &UsersQuery) -> sqlx::Result<i64> {
    let mut count = QueryBuilder::<Postgres>::new("SELECT count(id) FROM \"user\"");
    push_user_filters(&mut count, query);
    count.build_query_scalar().fetch_one(executor).await
}

pub async fn users_page(executor: impl PgExecutor<'_>, query: &UsersQuery) -> sqlx::Result<Vec<UserAdminViewSingleUser>> {
    let mut sql = QueryBuilder::<Postgres>::new("SELECT login, role, id, created_at, last_login_date, disabled_at, deleted_at FROM \"user\"");
    push_user_filters(&mut sql, query);
    // ponytail: no ORDER BY in Python: pages are in heap order, unstable across updates.
    sql.push(" ORDER BY ctid OFFSET ").push_bind((query.page - 1) * query.size).push(" LIMIT ").push_bind(query.size);
    sql.build_query_as().fetch_all(executor).await
}

/// What an admin action needs to know about its target.
#[derive(sqlx::FromRow)]
pub struct UserTarget {
    pub role: Role,
    pub disabled_at: Option<DateTime<Utc>>,
    pub deleted_at: Option<DateTime<Utc>>,
}

pub async fn target(executor: impl PgExecutor<'_>, id: Uuid) -> sqlx::Result<Option<UserTarget>> {
    sqlx::query_as!(
        UserTarget,
        "SELECT role, disabled_at, deleted_at FROM \"user\" WHERE id = $1",
        id
    )
        .fetch_optional(executor)
        .await
}

pub async fn disable(executor: impl PgExecutor<'_>, id: Uuid) -> sqlx::Result<()> {
    sqlx::query!("UPDATE \"user\" SET disabled_at = now() WHERE id = $1", id).execute(executor).await?;
    Ok(())
}

pub async fn enable(executor: impl PgExecutor<'_>, id: Uuid) -> sqlx::Result<()> {
    sqlx::query!("UPDATE \"user\" SET disabled_at = NULL WHERE id = $1", id).execute(executor).await?;
    Ok(())
}

pub async fn soft_delete(executor: impl PgExecutor<'_>, id: Uuid) -> sqlx::Result<()> {
    sqlx::query!("UPDATE \"user\" SET deleted_at = now() WHERE id = $1", id).execute(executor).await?;
    Ok(())
}

/// Admin, and enabled again.
pub async fn make_admin(executor: impl PgExecutor<'_>, id: Uuid) -> sqlx::Result<()> {
    sqlx::query!("UPDATE \"user\" SET role = 'ADMIN', disabled_at = NULL WHERE id = $1", id).execute(executor).await?;
    Ok(())
}

pub async fn make_user(executor: impl PgExecutor<'_>, id: Uuid) -> sqlx::Result<()> {
    sqlx::query!("UPDATE \"user\" SET role = 'USER' WHERE id = $1", id).execute(executor).await?;
    Ok(())
}

/// `None`: no such user; `Some(None)`: a live one.
pub async fn deleted_at(executor: impl PgExecutor<'_>, id: Uuid) -> sqlx::Result<Option<Option<DateTime<Utc>>>> {
    sqlx::query_scalar!("SELECT deleted_at FROM \"user\" WHERE id = $1", id).fetch_optional(executor).await
}

pub struct EndedWar {
    pub id: Uuid,
    pub snapshotted_at: Option<DateTime<Utc>>,
}

pub async fn ended_wars(executor: impl PgExecutor<'_>) -> sqlx::Result<Vec<EndedWar>> {
    sqlx::query_as!(
        EndedWar,"SELECT id, snapshotted_at FROM war WHERE status = 'ENDED' ORDER BY ctid").fetch_all(executor).await
}

pub async fn snapshot_stats(executor: impl PgExecutor<'_>) -> sqlx::Result<Vec<AllianceSnapshotStatResponse>> {
    sqlx::query_as!(
        AllianceSnapshotStatResponse,
        "SELECT a.id AS alliance_id, a.name AS alliance_name, a.created_at, count(w.snapshotted_at) AS \"war_count!\", \
         max(CASE WHEN w.status = 'ENDED' THEN w.created_at END) AS last_war_at FROM alliance a \
         LEFT JOIN war w ON w.alliance_id = a.id WHERE a.deleted_at IS NULL GROUP BY a.id, a.name, a.created_at"
    )
    .fetch_all(executor)
    .await
}

/// Postgres' IANA database decides which zones exist.
pub async fn zone_is_known(executor: impl PgExecutor<'_>, tz: &str) -> bool {
    sqlx::query_scalar!("SELECT now() AT TIME ZONE $1", tz).fetch_one(executor).await.is_ok()
}

pub struct LoginEvent {
    pub user_id: Uuid,
    pub local: NaiveDateTime,
    pub kind: LoginEventKind,
}

pub async fn login_events(executor: impl PgExecutor<'_>, tz: &str, start: Option<DateTime<Utc>>, kind: Option<LoginEventKind>) -> sqlx::Result<Vec<LoginEvent>> {
    sqlx::query_as!(
        LoginEvent,
        r#"SELECT user_id, date_connexion AT TIME ZONE $1 AS "local!", kind AS "kind: LoginEventKind" FROM login_log
           WHERE ($2::timestamptz IS NULL OR date_connexion >= $2) AND ($3::logineventkind IS NULL OR kind = $3)"#,
        tz,
        start,
        kind as Option<LoginEventKind>
    )
    .fetch_all(executor)
    .await
}

pub async fn local_time(executor: impl PgExecutor<'_>, at: DateTime<Utc>, tz: &str) -> sqlx::Result<NaiveDateTime> {
    sqlx::query_scalar!(
        r#"SELECT $1::timestamptz AT TIME ZONE $2 AS "local!""#,
        at,
        tz
    ).fetch_one(executor).await
}

pub async fn local_now(executor: impl PgExecutor<'_>, tz: &str) -> sqlx::Result<NaiveDateTime> {
    sqlx::query_scalar!(r#"SELECT now() AT TIME ZONE $1 AS "local!""#, tz).fetch_one(executor).await
}

/// `routes`: the audited routes a router filter expands to, `None` for every route.
fn push_audit_filters(sql: &mut QueryBuilder<Postgres>, routes: Option<&[String]>, query: &AuditQuery) {
    sql.push(" WHERE true");
    if let Some(routes) = routes {
        sql.push(" AND e.route = ANY(").push_bind(routes.to_vec()).push(")");
    }
    if let Some(method) = &query.method {
        sql.push(" AND e.method = ").push_bind(method.clone());
    }
    match query.result {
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
    if let Some(user_id) = query.user_id {
        sql.push(" AND e.user_id = ").push_bind(user_id);
    }
    if let Some(date_from) = query.date_from {
        sql.push(" AND e.created_at >= ").push_bind(date_from);
    }
    if let Some(date_to) = query.date_to {
        sql.push(" AND e.created_at <= ").push_bind(date_to);
    }
}

pub async fn count_audit(executor: impl PgExecutor<'_>, routes: Option<&[String]>, query: &AuditQuery) -> sqlx::Result<i64> {
    let mut count = QueryBuilder::<Postgres>::new("SELECT count(*) FROM admin_audit_entry e");
    push_audit_filters(&mut count, routes, query);
    count.build_query_scalar().fetch_one(executor).await
}

#[derive(sqlx::FromRow)]
pub struct AuditRow {
    pub id: Uuid,
    pub created_at: DateTime<Utc>,
    pub user_id: Option<Uuid>,
    pub user_login: Option<String>,
    pub role: Option<Role>,
    pub method: String,
    pub route: String,
    pub status_code: i32,
    pub details: Option<sqlx::types::Json<Value>>,
}

pub async fn audit_page(executor: impl PgExecutor<'_>, routes: Option<&[String]>, query: &AuditQuery) -> sqlx::Result<Vec<AuditRow>> {
    let mut sql = QueryBuilder::<Postgres>::new(
        "SELECT e.id, e.created_at, e.user_id, u.login AS user_login, e.role, e.method, e.route, e.status_code, e.details::jsonb AS details \
         FROM admin_audit_entry e LEFT JOIN \"user\" u ON u.id = e.user_id",
    );
    push_audit_filters(&mut sql, routes, query);
    sql.push(" ORDER BY e.created_at DESC, e.id DESC OFFSET ").push_bind((query.page - 1) * query.size).push(" LIMIT ").push_bind(query.size);
    sql.build_query_as().fetch_all(executor).await
}

pub struct AuditedAccount {
    pub id: Uuid,
    pub login: String,
}

pub async fn audited_accounts(executor: impl PgExecutor<'_>) -> sqlx::Result<Vec<AuditedAccount>> {
    sqlx::query_as!(
        AuditedAccount,
        r#"SELECT DISTINCT u.id, u.login FROM "user" u JOIN admin_audit_entry e ON e.user_id = u.id ORDER BY u.login"#
    )
    .fetch_all(executor)
    .await
}

/// Delete one caller scope's entries older than `before`; how many went.
pub async fn purge(executor: impl PgExecutor<'_>, before: DateTime<Utc>, scope: PurgeScope) -> sqlx::Result<u64> {
    let scope = match scope {
        PurgeScope::Anonymous => "role IS NULL",
        PurgeScope::Users => "role = 'USER'",
        PurgeScope::Admins => "role IN ('ADMIN', 'SUPER_ADMIN')",
    };
    Ok(sqlx::query(sqlx::AssertSqlSafe(format!("DELETE FROM admin_audit_entry WHERE created_at < $1 AND {scope}")))
        .bind(before)
        .execute(executor)
        .await?
        .rows_affected())
}
