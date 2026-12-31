//! SQL of the admin tabs: users, war snapshots, login stats, audit log.

use chrono::{DateTime, NaiveDateTime, Utc};
use serde_json::Value;
use sqlx::PgExecutor;
use uuid::Uuid;

use crate::dto::admin_dto::{
    AllianceSnapshotStatResponse, AuditQuery, AuditResult, PurgeScope, UserAdminViewSingleUser,
    UsersQuery,
};
use crate::enums::game::LoginEventKind;
use crate::enums::role::Role;

/// `%search%` on the login, `None` when there is nothing to search.
fn login_pattern(query: &UsersQuery) -> Option<String> {
    let search = query.search.as_deref()?.trim();
    (!search.is_empty()).then(|| format!("%{search}%"))
}

/// An unknown `status` filters nothing.
pub async fn count_users(executor: impl PgExecutor<'_>, query: &UsersQuery) -> sqlx::Result<i64> {
    sqlx::query_scalar!(
        r#"
        SELECT count(id) AS "value!"
        FROM "user"
        WHERE
            CASE $1::text
                WHEN 'deleted' THEN deleted_at IS NOT NULL WHEN
                    'disabled'
                    THEN deleted_at IS NULL AND disabled_at IS NOT NULL
                WHEN 'enabled' THEN deleted_at IS NULL AND disabled_at IS NULL ELSE TRUE
            END
            AND ($2::role IS NULL OR role = $2)
            AND ($3::text IS NULL OR login ILIKE $3)
        "#,
        query.status,
        query.role as Option<Role>,
        login_pattern(query)
    )
    .fetch_one(executor)
    .await
}

pub async fn users_page(
    executor: impl PgExecutor<'_>,
    query: &UsersQuery,
) -> sqlx::Result<Vec<UserAdminViewSingleUser>> {
    // ponytail: no ORDER BY in Python: pages are in heap order, unstable across updates.
    sqlx::query_as!(
        UserAdminViewSingleUser,
        r#"
        SELECT
            login,
            role AS "role: Role",
            id,
            created_at,
            last_login_date,
            disabled_at,
            deleted_at
        FROM "user"
        WHERE
            CASE $1::text
                WHEN 'deleted' THEN deleted_at IS NOT NULL WHEN
                    'disabled'
                    THEN deleted_at IS NULL AND disabled_at IS NOT NULL
                WHEN 'enabled' THEN deleted_at IS NULL AND disabled_at IS NULL ELSE TRUE
            END
            AND ($2::role IS NULL OR role = $2)
            AND ($3::text IS NULL OR login ILIKE $3)
        ORDER BY ctid
        LIMIT $5 OFFSET $4
        "#,
        query.status,
        query.role as Option<Role>,
        login_pattern(query),
        (query.page - 1) * query.size,
        query.size
    )
    .fetch_all(executor)
    .await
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
        r#"
        SELECT
            role,
            disabled_at,
            deleted_at
        FROM "user"
        WHERE id = $1
        "#,
        id
    )
    .fetch_optional(executor)
    .await
}

pub async fn disable(executor: impl PgExecutor<'_>, id: Uuid) -> sqlx::Result<()> {
    sqlx::query!(
        r#"
        UPDATE "user" SET disabled_at = now()
        WHERE id = $1
        "#,
        id
    )
    .execute(executor)
    .await?;
    Ok(())
}

pub async fn enable(executor: impl PgExecutor<'_>, id: Uuid) -> sqlx::Result<()> {
    sqlx::query!(
        r#"
        UPDATE "user" SET disabled_at = NULL
        WHERE id = $1
        "#,
        id
    )
    .execute(executor)
    .await?;
    Ok(())
}

pub async fn soft_delete(executor: impl PgExecutor<'_>, id: Uuid) -> sqlx::Result<()> {
    sqlx::query!(
        r#"
        UPDATE "user" SET deleted_at = now()
        WHERE id = $1
        "#,
        id
    )
    .execute(executor)
    .await?;
    Ok(())
}

/// Admin, and enabled again.
pub async fn make_admin(executor: impl PgExecutor<'_>, id: Uuid) -> sqlx::Result<()> {
    sqlx::query!(
        r#"
        UPDATE "user" SET role = 'ADMIN', disabled_at = NULL
        WHERE id = $1
        "#,
        id
    )
    .execute(executor)
    .await?;
    Ok(())
}

pub async fn make_user(executor: impl PgExecutor<'_>, id: Uuid) -> sqlx::Result<()> {
    sqlx::query!(
        r#"
        UPDATE "user" SET role = 'USER'
        WHERE id = $1
        "#,
        id
    )
    .execute(executor)
    .await?;
    Ok(())
}

/// `None`: no such user; `Some(None)`: a live one.
pub async fn deleted_at(
    executor: impl PgExecutor<'_>,
    id: Uuid,
) -> sqlx::Result<Option<Option<DateTime<Utc>>>> {
    sqlx::query_scalar!(
        r#"
        SELECT deleted_at FROM "user"
        WHERE id = $1
        "#,
        id
    )
    .fetch_optional(executor)
    .await
}

pub struct EndedWar {
    pub id: Uuid,
    pub snapshotted_at: Option<DateTime<Utc>>,
}

pub async fn ended_wars(executor: impl PgExecutor<'_>) -> sqlx::Result<Vec<EndedWar>> {
    sqlx::query_as!(
        EndedWar,
        r"
        SELECT
            id,
            snapshotted_at
        FROM war
        WHERE status = 'ENDED'
        ORDER BY ctid
        "
    )
    .fetch_all(executor)
    .await
}

pub async fn snapshot_stats(
    executor: impl PgExecutor<'_>,
) -> sqlx::Result<Vec<AllianceSnapshotStatResponse>> {
    sqlx::query_as!(
        AllianceSnapshotStatResponse,
        r#"
        SELECT
            a.id AS alliance_id,
            a.name AS alliance_name,
            a.created_at,
            count(w.snapshotted_at) AS "war_count!",
            max(CASE WHEN w.status = 'ENDED' THEN w.created_at END) AS last_war_at
        FROM alliance a
        LEFT JOIN war w ON w.alliance_id = a.id
        WHERE a.deleted_at IS NULL
        GROUP BY a.id, a.name, a.created_at
        "#
    )
    .fetch_all(executor)
    .await
}

/// Postgres' IANA database decides which zones exist.
pub async fn zone_is_known(executor: impl PgExecutor<'_>, tz: &str) -> bool {
    sqlx::query_scalar!("SELECT now() AT TIME ZONE $1", tz)
        .fetch_one(executor)
        .await
        .is_ok()
}

pub struct LoginEvent {
    pub user_id: Uuid,
    pub local: NaiveDateTime,
    pub kind: LoginEventKind,
}

pub async fn login_events(
    executor: impl PgExecutor<'_>,
    tz: &str,
    start: Option<DateTime<Utc>>,
    kind: Option<LoginEventKind>,
) -> sqlx::Result<Vec<LoginEvent>> {
    sqlx::query_as!(
        LoginEvent,
        r#"
        SELECT
            user_id,
            date_connexion AT TIME ZONE $1 AS "local!",
            kind AS "kind: LoginEventKind"
        FROM login_log
        WHERE
            ($2::timestamptz IS NULL OR date_connexion >= $2)
            AND ($3::logineventkind IS NULL OR kind = $3)
        "#,
        tz,
        start,
        kind as Option<LoginEventKind>
    )
    .fetch_all(executor)
    .await
}

pub async fn local_time(
    executor: impl PgExecutor<'_>,
    at: DateTime<Utc>,
    tz: &str,
) -> sqlx::Result<NaiveDateTime> {
    sqlx::query_scalar!(
        r#"SELECT $1::timestamptz AT TIME ZONE $2 AS "local!""#,
        at,
        tz
    )
    .fetch_one(executor)
    .await
}

pub async fn local_now(executor: impl PgExecutor<'_>, tz: &str) -> sqlx::Result<NaiveDateTime> {
    sqlx::query_scalar!(r#"SELECT now() AT TIME ZONE $1 AS "local!""#, tz)
        .fetch_one(executor)
        .await
}

const fn result_label(result: AuditResult) -> &'static str {
    match result {
        AuditResult::Success => "success",
        AuditResult::Refused => "refused",
        AuditResult::Error => "error",
    }
}

/// `routes`: the audited routes a router filter expands to, `None` for every route.
pub async fn count_audit(
    executor: impl PgExecutor<'_>,
    routes: Option<&[String]>,
    query: &AuditQuery,
) -> sqlx::Result<i64> {
    sqlx::query_scalar!(
        r#"
        SELECT count(*) AS "value!"
        FROM admin_audit_entry e
        WHERE
            ($1::text[] IS NULL OR e.route = any($1))
            AND ($2::text IS NULL OR e.method = $2)
            AND CASE $3::text
                WHEN 'success' THEN e.status_code < 400 WHEN
                    'refused'
                    THEN e.status_code IN (401, 403)
                WHEN
                    'error'
                    THEN e.status_code >= 400 AND e.status_code NOT IN (401, 403)
                ELSE TRUE
            END
            AND ($4::uuid IS NULL OR e.user_id = $4)
            AND ($5::timestamptz IS NULL OR e.created_at >= $5)
            AND ($6::timestamptz IS NULL OR e.created_at <= $6)
        "#,
        routes,
        query.method,
        query.result.map(result_label),
        query.user_id,
        query.date_from,
        query.date_to
    )
    .fetch_one(executor)
    .await
}

pub struct AuditRow {
    pub id: Uuid,
    pub created_at: DateTime<Utc>,
    pub user_id: Option<Uuid>,
    pub user_login: Option<String>,
    pub role: Option<Role>,
    pub method: String,
    pub route: String,
    pub status_code: i32,
    pub details: Option<Value>,
}

pub async fn audit_page(
    executor: impl PgExecutor<'_>,
    routes: Option<&[String]>,
    query: &AuditQuery,
) -> sqlx::Result<Vec<AuditRow>> {
    sqlx::query_as!(
        AuditRow,
        r#"
        SELECT
            e.id,
            e.created_at,
            e.user_id,
            u.login AS "user_login?",
            e.role AS "role: Role",
            e.method,
            e.route,
            e.status_code,
            e.details::jsonb AS details
        FROM admin_audit_entry e
        LEFT JOIN "user" u ON u.id = e.user_id
        WHERE
            ($1::text[] IS NULL OR e.route = ANY($1))
            AND ($2::text IS NULL OR e.method = $2)
            AND CASE $3::text
                WHEN 'success' THEN e.status_code < 400 WHEN
                    'refused'
                    THEN e.status_code IN (401, 403)
                WHEN
                    'error'
                    THEN e.status_code >= 400 AND e.status_code NOT IN (401, 403)
                ELSE TRUE
            END
            AND ($4::uuid IS NULL OR e.user_id = $4)
            AND ($5::timestamptz IS NULL OR e.created_at >= $5)
            AND ($6::timestamptz IS NULL OR e.created_at <= $6)
        ORDER BY e.created_at DESC, e.id DESC
        LIMIT $8 OFFSET $7
        "#,
        routes,
        query.method,
        query.result.map(result_label),
        query.user_id,
        query.date_from,
        query.date_to,
        (query.page - 1) * query.size,
        query.size
    )
    .fetch_all(executor)
    .await
}

pub struct AuditedAccount {
    pub id: Uuid,
    pub login: String,
}

pub async fn audited_accounts(executor: impl PgExecutor<'_>) -> sqlx::Result<Vec<AuditedAccount>> {
    sqlx::query_as!(
        AuditedAccount,
        r#"
        SELECT DISTINCT
            u.id,
            u.login
        FROM "user" u
        JOIN admin_audit_entry e ON e.user_id = u.id
        ORDER BY u.login
        "#
    )
    .fetch_all(executor)
    .await
}

/// Delete one caller scope's entries older than `before`; how many went.
pub async fn purge(
    executor: impl PgExecutor<'_>,
    before: DateTime<Utc>,
    scope: PurgeScope,
) -> sqlx::Result<u64> {
    let result = match scope {
        PurgeScope::Anonymous => {
            sqlx::query!(
                r"
                DELETE FROM admin_audit_entry
                WHERE created_at < $1 AND role IS NULL
                ",
                before
            )
            .execute(executor)
            .await?
        }
        PurgeScope::Users => {
            sqlx::query!(
                r"
                DELETE FROM admin_audit_entry
                WHERE created_at < $1 AND role = 'USER'
                ",
                before
            )
            .execute(executor)
            .await?
        }
        PurgeScope::Admins => {
            sqlx::query!(
                r"
                DELETE FROM admin_audit_entry
                WHERE created_at < $1 AND role IN ('ADMIN', 'SUPER_ADMIN')
                ",
                before
            )
            .execute(executor)
            .await?
        }
    };
    Ok(result.rows_affected())
}
