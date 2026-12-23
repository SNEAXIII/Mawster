//! SQL of the admin vision statistics.

use chrono::{DateTime, NaiveDate, Utc};
use sqlx::PgExecutor;
use uuid::Uuid;

use crate::dto::champion_dto::SortOrder;
use crate::dto::vision_stats_dto::{ImportsQuery, UserSortField, UsersQuery};
use crate::enums::game::{VisionImportStatus, VisionJobStatus};
use crate::enums::role::Role;

const SINCE: &str = "($1::timestamptz IS NULL OR created_at >= $1)";

type Since = Option<DateTime<Utc>>;

/// The aggregate column a user sort reads.
const fn user_sort_column(field: UserSortField) -> &'static str {
    match field {
        UserSortField::ImportsTotal => "imports_total",
        UserSortField::ImportsConfirmed => "imports_confirmed",
        UserSortField::ImportsCancelled => "imports_cancelled",
        UserSortField::ImportsFailed => "imports_failed",
        UserSortField::ScreensTotal => "screens_total",
        UserSortField::LastImportAt => "last_import_at",
    }
}

pub async fn prediction_count(executor: impl PgExecutor<'_>) -> sqlx::Result<i64> {
    sqlx::query_scalar!(r#"SELECT count(id) AS "value!" FROM vision_prediction"#).fetch_one(executor).await
}

pub async fn nth_lowest_confidence(executor: impl PgExecutor<'_>, offset: i64) -> sqlx::Result<f64> {
    sqlx::query_scalar!("SELECT confidence FROM vision_prediction ORDER BY confidence OFFSET $1 LIMIT 1", offset)
        .fetch_one(executor)
        .await
}

/// `(status, imports, screens)` since `start`.
pub async fn imports_by_status(executor: impl PgExecutor<'_>, start: Since) -> sqlx::Result<Vec<(VisionImportStatus, i64, i64)>> {
    sqlx::query_as(r#"SELECT status, count(id), coalesce(sum(screens_total), 0)::bigint FROM vision_import WHERE ($1::timestamptz IS NULL OR created_at >= $1) GROUP BY status"#)
    .bind(start)
    .fetch_all(executor)
    .await
}

/// `(status, jobs, jobs with missing cells, missing cells)` since `start`.
pub async fn jobs_by_status(executor: impl PgExecutor<'_>, start: Since) -> sqlx::Result<Vec<(VisionJobStatus, i64, i64, i64)>> {
    sqlx::query_as(r#"SELECT status, count(id), coalesce(sum(CASE WHEN missing_cells > 0 THEN 1 ELSE 0 END), 0)::bigint, coalesce(sum(missing_cells), 0)::bigint FROM vision_job WHERE ($1::timestamptz IS NULL OR created_at >= $1) GROUP BY status"#)
    .bind(start)
    .fetch_all(executor)
    .await
}

/// `(count, avg, min, at or under threshold)` of the predictions since `start`.
pub async fn prediction_summary(executor: impl PgExecutor<'_>, start: Since, threshold: Option<f64>) -> sqlx::Result<(i64, Option<f64>, Option<f64>, i64)> {
    sqlx::query_as(
            "SELECT count(p.id), avg(p.confidence), min(p.confidence), \
             coalesce(sum(CASE WHEN p.confidence <= $2 THEN 1 ELSE 0 END), 0)::bigint \
             FROM vision_prediction p JOIN vision_job j ON j.id = p.job_id \
             WHERE ($1::timestamptz IS NULL OR j.created_at >= $1)",
        )
        .bind(start)
        .bind(threshold)
        .fetch_one(executor)
        .await
}

pub async fn avg_import_min_confidence(executor: impl PgExecutor<'_>, start: Since) -> sqlx::Result<Option<f64>> {
    sqlx::query_scalar!(
        "SELECT avg(lowest) FROM (SELECT min(p.confidence) AS lowest FROM vision_prediction p \
         JOIN vision_job j ON j.id = p.job_id WHERE ($1::timestamptz IS NULL OR j.created_at >= $1) GROUP BY j.import_id) s",
        start
    )
    .fetch_one(executor)
    .await
}

/// `(users, game accounts)` that imported since `start`.
pub async fn distinct_importers(executor: impl PgExecutor<'_>, start: Since) -> sqlx::Result<(i64, i64)> {
    sqlx::query_as(
        "SELECT count(DISTINCT g.user_id), count(DISTINCT i.game_account_id) FROM vision_import i \
         JOIN game_account g ON g.id = i.game_account_id WHERE ($1::timestamptz IS NULL OR i.created_at >= $1)",
    )
    .bind(start)
    .fetch_one(executor)
    .await
}

pub async fn import_count(executor: impl PgExecutor<'_>) -> sqlx::Result<i64> {
    sqlx::query_scalar!(r#"SELECT count(id) AS "value!" FROM vision_import"#).fetch_one(executor).await
}

/// `(day, imports, screens, confirmed)` per UTC day since `start`.
pub async fn daily(executor: impl PgExecutor<'_>, start: Since) -> sqlx::Result<Vec<(NaiveDate, i64, i64, i64)>> {
    sqlx::query_as(r#"SELECT (created_at AT TIME ZONE 'UTC')::date AS day, count(id), coalesce(sum(screens_total), 0)::bigint, coalesce(sum(CASE WHEN status = 'CONFIRMED' THEN 1 ELSE 0 END), 0)::bigint FROM vision_import WHERE ($1::timestamptz IS NULL OR created_at >= $1) GROUP BY day ORDER BY day"#)
    .bind(start)
    .fetch_all(executor)
    .await
}

const TOP_ERRORS_LIMIT: i64 = 5;

pub async fn top_errors(executor: impl PgExecutor<'_>, start: Since) -> sqlx::Result<Vec<(String, i64)>> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT error, count(id) AS n FROM vision_job WHERE status = 'FAILED' AND error IS NOT NULL AND {SINCE} \
         GROUP BY error ORDER BY n DESC LIMIT {TOP_ERRORS_LIMIT}"
    )))
    .bind(start)
    .fetch_all(executor)
    .await
}

/// One user's import aggregates.
#[derive(sqlx::FromRow)]
pub struct UserRow {
    pub id: Uuid,
    pub login: String,
    pub role: Role,
    pub imports_total: i64,
    pub imports_confirmed: i64,
    pub imports_cancelled: i64,
    pub imports_failed: i64,
    pub screens_total: i64,
    pub shared_dataset_imports: i64,
    pub first_import_at: Option<DateTime<Utc>>,
    pub last_import_at: Option<DateTime<Utc>>,
}

const USER_AGGREGATES: &str = "SELECT u.id, u.login, u.role, count(i.id) AS imports_total, \
    coalesce(sum(CASE WHEN i.status = 'CONFIRMED' THEN 1 ELSE 0 END), 0)::bigint AS imports_confirmed, \
    coalesce(sum(CASE WHEN i.status = 'CANCELLED' THEN 1 ELSE 0 END), 0)::bigint AS imports_cancelled, \
    coalesce(sum(CASE WHEN i.status = 'FAILED' THEN 1 ELSE 0 END), 0)::bigint AS imports_failed, \
    coalesce(sum(i.screens_total), 0)::bigint AS screens_total, \
    coalesce(sum(CASE WHEN i.share_dataset THEN 1 ELSE 0 END), 0)::bigint AS shared_dataset_imports, \
    min(i.created_at) AS first_import_at, max(i.created_at) AS last_import_at \
    FROM vision_import i JOIN game_account g ON g.id = i.game_account_id JOIN \"user\" u ON u.id = g.user_id \
    WHERE ($1::timestamptz IS NULL OR i.created_at >= $1) GROUP BY u.id, u.login, u.role";

pub async fn importer_count(executor: impl PgExecutor<'_>, start: Since) -> sqlx::Result<i64> {
    sqlx::query_scalar!(r#"SELECT count(*) AS "value!" FROM (SELECT u.id, u.login, u.role, count(i.id) AS imports_total, coalesce(sum(CASE WHEN i.status = 'CONFIRMED' THEN 1 ELSE 0 END), 0)::bigint AS imports_confirmed, coalesce(sum(CASE WHEN i.status = 'CANCELLED' THEN 1 ELSE 0 END), 0)::bigint AS imports_cancelled, coalesce(sum(CASE WHEN i.status = 'FAILED' THEN 1 ELSE 0 END), 0)::bigint AS imports_failed, coalesce(sum(i.screens_total), 0)::bigint AS screens_total, coalesce(sum(CASE WHEN i.share_dataset THEN 1 ELSE 0 END), 0)::bigint AS shared_dataset_imports, min(i.created_at) AS first_import_at, max(i.created_at) AS last_import_at FROM vision_import i JOIN game_account g ON g.id = i.game_account_id JOIN "user" u ON u.id = g.user_id WHERE ($1::timestamptz IS NULL OR i.created_at >= $1) GROUP BY u.id, u.login, u.role) s"#, start)
        .fetch_one(executor)
        .await
}

pub async fn importers(executor: impl PgExecutor<'_>, start: Since, q: &UsersQuery) -> sqlx::Result<Vec<UserRow>> {
    let direction = if matches!(q.sort_order, SortOrder::Asc) { "ASC" } else { "DESC" };
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{USER_AGGREGATES} ORDER BY {} {direction}, u.login OFFSET $2 LIMIT $3",
        user_sort_column(q.sort_by)
    )))
    .bind(start)
    .bind((q.page - 1) * q.size)
    .bind(q.size)
    .fetch_all(executor)
    .await
}

/// `(user, pseudo)` of every account, deleted ones included.
pub async fn pseudos_of_users(executor: impl PgExecutor<'_>, ids: &[Uuid]) -> sqlx::Result<Vec<(Uuid, String)>> {
    sqlx::query_as("SELECT user_id, game_pseudo FROM game_account WHERE user_id = ANY($1) ORDER BY game_pseudo")
            .bind(ids)
            .fetch_all(executor)
            .await
}

pub async fn predictions_per_user(executor: impl PgExecutor<'_>, ids: &[Uuid], start: Since) -> sqlx::Result<Vec<(Uuid, i64)>> {
    sqlx::query_as::<_, (Uuid, i64)>(
        "SELECT g.user_id, count(p.id) FROM vision_prediction p JOIN vision_job j ON j.id = p.job_id \
         JOIN vision_import i ON i.id = j.import_id JOIN game_account g ON g.id = i.game_account_id \
         WHERE g.user_id = ANY($1) AND ($2::timestamptz IS NULL OR i.created_at >= $2) GROUP BY g.user_id",
    )
    .bind(ids)
    .bind(start)
    .fetch_all(executor)
    .await
}

#[derive(sqlx::FromRow)]
pub struct ImportRow {
    pub id: Uuid,
    pub created_at: DateTime<Utc>,
    pub status: VisionImportStatus,
    pub user_id: Uuid,
    pub login: String,
    pub game_account_id: Uuid,
    pub game_pseudo: String,
    pub screens_total: i32,
    pub screens_done: i32,
    pub share_dataset: bool,
}

pub async fn import_total(executor: impl PgExecutor<'_>, start: Since, q: &ImportsQuery) -> sqlx::Result<i64> {
    sqlx::query_scalar!(
        r#"SELECT count(*) AS "value!" FROM vision_import i JOIN game_account g ON g.id = i.game_account_id JOIN "user" u ON u.id = g.user_id WHERE ($1::timestamptz IS NULL OR i.created_at >= $1) AND ($2::visionimportstatus IS NULL OR i.status = $2) AND ($3::uuid IS NULL OR g.user_id = $3)"#,
        start,
        q.status,
        q.user_id
    )
        .fetch_one(executor)
        .await
}

pub async fn imports_page(executor: impl PgExecutor<'_>, start: Since, q: &ImportsQuery) -> sqlx::Result<Vec<ImportRow>> {
    sqlx::query_as!(
        ImportRow,
        r#"SELECT i.id, i.created_at, i.status, u.id AS user_id, u.login, g.id AS game_account_id, g.game_pseudo, i.screens_total, i.screens_done, i.share_dataset FROM vision_import i JOIN game_account g ON g.id = i.game_account_id JOIN "user" u ON u.id = g.user_id WHERE ($1::timestamptz IS NULL OR i.created_at >= $1) AND ($2::visionimportstatus IS NULL OR i.status = $2) AND ($3::uuid IS NULL OR g.user_id = $3) ORDER BY i.created_at DESC OFFSET $4 LIMIT $5"#,
        start,
        q.status,
        q.user_id,
        (q.page - 1) * q.size,
        q.size
    )
    .fetch_all(executor)
    .await
}

/// `(import, failed jobs, missing cells)`.
pub async fn job_rollups(executor: impl PgExecutor<'_>, ids: &[Uuid]) -> sqlx::Result<Vec<(Uuid, i64, i64)>> {
    sqlx::query_as::<_, (Uuid, i64, i64)>(
        "SELECT import_id, coalesce(sum(CASE WHEN status = 'FAILED' THEN 1 ELSE 0 END), 0)::bigint, \
         coalesce(sum(missing_cells), 0)::bigint FROM vision_job WHERE import_id = ANY($1) GROUP BY import_id",
    )
    .bind(ids)
    .fetch_all(executor)
    .await
}

/// `(import_id, predictions, min, avg, low-confidence count)`.
pub type Rollup = (Uuid, i64, Option<f64>, Option<f64>, i64);

pub async fn prediction_rollups(executor: impl PgExecutor<'_>, ids: &[Uuid], threshold: Option<f64>) -> sqlx::Result<Vec<Rollup>> {
    let rows = sqlx::query!(
        r#"SELECT j.import_id, count(p.id) AS "predictions!", min(p.confidence) AS lowest, avg(p.confidence) AS mean,
           coalesce(sum(CASE WHEN p.confidence <= $2 THEN 1 ELSE 0 END), 0)::bigint AS "low!"
           FROM vision_job j JOIN vision_prediction p ON p.job_id = j.id WHERE j.import_id = ANY($1) GROUP BY j.import_id"#,
        ids,
        threshold
    )
    .fetch_all(executor)
    .await?;
    Ok(rows.into_iter().map(|r| (r.import_id, r.predictions, r.lowest, r.mean, r.low)).collect())
}
