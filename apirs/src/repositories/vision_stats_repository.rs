//! SQL of the admin vision statistics.

use chrono::{DateTime, NaiveDate, Utc};
use sqlx::PgExecutor;
use uuid::Uuid;

use crate::dto::champion_dto::SortOrder;
use crate::dto::vision_stats_dto::{ImportsQuery, UserSortField, VisionUsersQuery};
use crate::enums::game::{VisionImportStatus, VisionJobStatus};
use crate::enums::role::Role;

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
    sqlx::query_scalar!(r#"SELECT count(id) AS "value!" FROM vision_prediction"#)
        .fetch_one(executor)
        .await
}

pub async fn nth_lowest_confidence(
    executor: impl PgExecutor<'_>,
    offset: i64,
) -> sqlx::Result<f64> {
    sqlx::query_scalar!(
        r"
        SELECT confidence FROM vision_prediction
        ORDER BY confidence LIMIT 1 OFFSET $1
        ",
        offset
    )
    .fetch_one(executor)
    .await
}

pub struct ImportStatusCount {
    pub status: VisionImportStatus,
    pub imports: i64,
    pub screens: i64,
}

pub async fn imports_by_status(
    executor: impl PgExecutor<'_>,
    start: Since,
) -> sqlx::Result<Vec<ImportStatusCount>> {
    sqlx::query_as!(
        ImportStatusCount,
        r#"
        SELECT
            status,
            count(id) AS "imports!",
            coalesce(sum(screens_total), 0)::bigint AS "screens!"
        FROM vision_import
        WHERE ($1::timestamptz IS NULL OR created_at >= $1)
        GROUP BY status
        "#,
        start
    )
    .fetch_all(executor)
    .await
}

pub struct JobStatusCount {
    pub status: VisionJobStatus,
    pub jobs: i64,
    pub incomplete: i64,
    pub missing: i64,
}

pub async fn jobs_by_status(
    executor: impl PgExecutor<'_>,
    start: Since,
) -> sqlx::Result<Vec<JobStatusCount>> {
    sqlx::query_as!(
        JobStatusCount,
        r#"
        SELECT
            status,
            count(id) AS "jobs!",
            coalesce(sum(CASE WHEN missing_cells > 0 THEN 1 ELSE 0 END), 0)::bigint
                AS "incomplete!",
            coalesce(sum(missing_cells), 0)::bigint AS "missing!"
        FROM vision_job
        WHERE ($1::timestamptz IS NULL OR created_at >= $1)
        GROUP BY status
        "#,
        start
    )
    .fetch_all(executor)
    .await
}

pub struct PredictionSummary {
    pub predictions: i64,
    pub mean: Option<f64>,
    pub lowest: Option<f64>,
    pub low: i64,
}

pub async fn prediction_summary(
    executor: impl PgExecutor<'_>,
    start: Since,
    threshold: Option<f64>,
) -> sqlx::Result<PredictionSummary> {
    sqlx::query_as!(
        PredictionSummary,
        r#"
        SELECT
            count(p.id) AS "predictions!",
            avg(p.confidence) AS mean,
            min(p.confidence) AS lowest,
            coalesce(sum(CASE WHEN p.confidence <= $2 THEN 1 ELSE 0 END), 0)::bigint
                AS "low!"
        FROM vision_prediction p
        JOIN vision_job j ON j.id = p.job_id
        WHERE ($1::timestamptz IS NULL OR j.created_at >= $1)
        "#,
        start,
        threshold
    )
    .fetch_one(executor)
    .await
}

pub async fn avg_import_min_confidence(
    executor: impl PgExecutor<'_>,
    start: Since,
) -> sqlx::Result<Option<f64>> {
    sqlx::query_scalar!(
        r"
        SELECT avg(lowest)
        FROM
            (
                SELECT min(p.confidence) AS lowest
                FROM vision_prediction p
                JOIN vision_job j ON j.id = p.job_id
                WHERE ($1::timestamptz IS NULL OR j.created_at >= $1)
                GROUP BY j.import_id
            ) s
        ",
        start
    )
    .fetch_one(executor)
    .await
}

pub struct ImporterCounts {
    pub users: i64,
    pub accounts: i64,
}

pub async fn distinct_importers(
    executor: impl PgExecutor<'_>,
    start: Since,
) -> sqlx::Result<ImporterCounts> {
    sqlx::query_as!(
        ImporterCounts,
        r#"
        SELECT
            count(DISTINCT g.user_id) AS "users!",
            count(DISTINCT i.game_account_id) AS "accounts!"
        FROM vision_import i
        JOIN game_account g ON g.id = i.game_account_id
        WHERE ($1::timestamptz IS NULL OR i.created_at >= $1)
        "#,
        start
    )
    .fetch_one(executor)
    .await
}

pub async fn import_count(executor: impl PgExecutor<'_>) -> sqlx::Result<i64> {
    sqlx::query_scalar!(r#"SELECT count(id) AS "value!" FROM vision_import"#)
        .fetch_one(executor)
        .await
}

pub struct DailyImports {
    pub day: NaiveDate,
    pub imports: i64,
    pub screens: i64,
    pub confirmed: i64,
}

pub async fn daily(executor: impl PgExecutor<'_>, start: Since) -> sqlx::Result<Vec<DailyImports>> {
    sqlx::query_as!(
        DailyImports,
        r#"
        SELECT
            (created_at AT TIME ZONE 'UTC')::date AS "day!",
            count(id) AS "imports!",
            coalesce(sum(screens_total), 0)::bigint AS "screens!",
            coalesce(sum(CASE WHEN status = 'CONFIRMED' THEN 1 ELSE 0 END), 0)::bigint
                AS "confirmed!"
        FROM vision_import
        WHERE ($1::timestamptz IS NULL OR created_at >= $1)
        GROUP BY 1
        ORDER BY 1
        "#,
        start
    )
    .fetch_all(executor)
    .await
}

pub struct JobError {
    pub error: String,
    pub count: i64,
}

/// The five most frequent.
pub async fn top_errors(
    executor: impl PgExecutor<'_>,
    start: Since,
) -> sqlx::Result<Vec<JobError>> {
    sqlx::query_as!(
        JobError,
        r#"
        SELECT
            error AS "error!",
            count(id) AS "count!"
        FROM vision_job
        WHERE
            status = 'FAILED'
            AND error IS NOT NULL
            AND ($1::timestamptz IS NULL OR created_at >= $1)
        GROUP BY error
        ORDER BY count(id) DESC
        LIMIT 5
        "#,
        start
    )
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

pub async fn importer_count(executor: impl PgExecutor<'_>, start: Since) -> sqlx::Result<i64> {
    sqlx::query_scalar!(
        r#"
        SELECT count(*) AS "value!"
        FROM (
            SELECT
                u.id,
                u.login,
                u.role,
                count(i.id) AS imports_total,
                coalesce(
                    sum(CASE WHEN i.status = 'CONFIRMED' THEN 1 ELSE 0 END), 0
                )::bigint AS imports_confirmed,
                coalesce(
                    sum(CASE WHEN i.status = 'CANCELLED' THEN 1 ELSE 0 END), 0
                )::bigint AS imports_cancelled,
                coalesce(
                    sum(CASE WHEN i.status = 'FAILED' THEN 1 ELSE 0 END), 0
                )::bigint
                    AS imports_failed,
                coalesce(sum(i.screens_total), 0)::bigint AS screens_total,
                coalesce(sum(CASE WHEN i.share_dataset THEN 1 ELSE 0 END), 0)::bigint
                    AS shared_dataset_imports,
                min(i.created_at) AS first_import_at,
                max(i.created_at) AS last_import_at
            FROM vision_import i
            JOIN game_account g ON g.id = i.game_account_id
            JOIN "user" u ON u.id = g.user_id
            WHERE ($1::timestamptz IS NULL OR i.created_at >= $1)
            GROUP BY u.id, u.login, u.role
        ) s
        "#,
        start
    )
    .fetch_one(executor)
    .await
}

/// `sort_by` and `sort_order` become one number per user, so that the statement stays the same.
pub async fn importers(
    executor: impl PgExecutor<'_>,
    start: Since,
    query: &VisionUsersQuery,
) -> sqlx::Result<Vec<UserRow>> {
    let direction = if matches!(query.sort_order, SortOrder::Asc) {
        1
    } else {
        -1
    };
    sqlx::query_as!(
        UserRow,
        r#"
        SELECT
            s.id,
            s.login,
            s.role AS "role: Role",
            s.imports_total AS "imports_total!",
            s.imports_confirmed AS "imports_confirmed!",
            s.imports_cancelled AS "imports_cancelled!",
            s.imports_failed AS "imports_failed!",
            s.screens_total AS "screens_total!",
            s.shared_dataset_imports AS "shared_dataset_imports!",
            s.first_import_at,
            s.last_import_at
        FROM
            (
                SELECT
                    u.id,
                    u.login,
                    u.role,
                    count(i.id) AS imports_total,
                    coalesce(
                        sum(CASE WHEN i.status = 'CONFIRMED' THEN 1 ELSE 0 END), 0
                    )::bigint AS imports_confirmed,
                    coalesce(
                        sum(CASE WHEN i.status = 'CANCELLED' THEN 1 ELSE 0 END), 0
                    )::bigint AS imports_cancelled,
                    coalesce(
                        sum(CASE WHEN i.status = 'FAILED' THEN 1 ELSE 0 END), 0
                    )::bigint AS imports_failed,
                    coalesce(sum(i.screens_total), 0)::bigint AS screens_total,
                    coalesce(
                        sum(CASE WHEN i.share_dataset THEN 1 ELSE 0 END), 0
                    )::bigint
                        AS shared_dataset_imports,
                    min(i.created_at) AS first_import_at,
                    max(i.created_at) AS last_import_at
                FROM vision_import i
                JOIN game_account g ON g.id = i.game_account_id
                JOIN "user" u ON u.id = g.user_id
                WHERE ($1::timestamptz IS NULL OR i.created_at >= $1)
                GROUP BY u.id, u.login, u.role
            ) s
        ORDER BY
            $4::int
            * CASE $5::text
                WHEN 'imports_total' THEN s.imports_total WHEN
                    'imports_confirmed'
                    THEN s.imports_confirmed
                WHEN 'imports_cancelled' THEN s.imports_cancelled WHEN
                    'imports_failed'
                    THEN s.imports_failed
                WHEN 'screens_total' THEN s.screens_total ELSE
                    extract(EPOCH FROM s.last_import_at)
            END,
            s.login
        LIMIT $3 OFFSET $2
        "#,
        start,
        (query.page - 1) * query.size,
        query.size,
        direction,
        user_sort_column(query.sort_by)
    )
    .fetch_all(executor)
    .await
}

pub struct UserPseudo {
    pub user_id: Uuid,
    pub game_pseudo: String,
}

pub async fn pseudos_of_users(
    executor: impl PgExecutor<'_>,
    ids: &[Uuid],
) -> sqlx::Result<Vec<UserPseudo>> {
    sqlx::query_as!(
        UserPseudo,
        r"
        SELECT
            user_id,
            game_pseudo
        FROM game_account
        WHERE user_id = ANY($1)
        ORDER BY game_pseudo
        ",
        ids
    )
    .fetch_all(executor)
    .await
}

pub struct UserPredictions {
    pub user_id: Uuid,
    pub predictions: i64,
}

pub async fn predictions_per_user(
    executor: impl PgExecutor<'_>,
    ids: &[Uuid],
    start: Since,
) -> sqlx::Result<Vec<UserPredictions>> {
    sqlx::query_as!(
        UserPredictions,
        r#"
        SELECT
            g.user_id,
            count(p.id) AS "predictions!"
        FROM vision_prediction p
        JOIN vision_job j ON j.id = p.job_id
        JOIN vision_import i ON i.id = j.import_id
        JOIN game_account g ON g.id = i.game_account_id
        WHERE g.user_id = any($1) AND ($2::timestamptz IS NULL OR i.created_at >= $2)
        GROUP BY g.user_id
        "#,
        ids,
        start
    )
    .fetch_all(executor)
    .await
}

#[derive(sqlx::FromRow)]
pub struct ImportStatsRow {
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

pub async fn import_total(
    executor: impl PgExecutor<'_>,
    start: Since,
    query: &ImportsQuery,
) -> sqlx::Result<i64> {
    sqlx::query_scalar!(
        r#"
        SELECT count(*) AS "value!"
        FROM vision_import i
        JOIN game_account g ON g.id = i.game_account_id
        JOIN "user" u ON u.id = g.user_id
        WHERE
            ($1::timestamptz IS NULL OR i.created_at >= $1)
            AND ($2::visionimportstatus IS NULL OR i.status = $2)
            AND ($3::uuid IS NULL OR g.user_id = $3)
        "#,
        start,
        query.status,
        query.user_id
    )
    .fetch_one(executor)
    .await
}

pub async fn imports_page(
    executor: impl PgExecutor<'_>,
    start: Since,
    query: &ImportsQuery,
) -> sqlx::Result<Vec<ImportStatsRow>> {
    sqlx::query_as!(
        ImportStatsRow,
        r#"
        SELECT
            i.id,
            i.created_at,
            i.status,
            u.id AS user_id,
            u.login,
            g.id AS game_account_id,
            g.game_pseudo,
            i.screens_total,
            i.screens_done,
            i.share_dataset
        FROM vision_import i
        JOIN game_account g ON g.id = i.game_account_id
        JOIN "user" u ON u.id = g.user_id
        WHERE
            ($1::timestamptz IS NULL OR i.created_at >= $1)
            AND ($2::visionimportstatus IS NULL OR i.status = $2)
            AND ($3::uuid IS NULL OR g.user_id = $3)
        ORDER BY i.created_at DESC
        LIMIT $5 OFFSET $4
        "#,
        start,
        query.status,
        query.user_id,
        (query.page - 1) * query.size,
        query.size
    )
    .fetch_all(executor)
    .await
}

pub struct JobRollup {
    pub import_id: Uuid,
    pub failed: i64,
    pub missing: i64,
}

pub async fn job_rollups(
    executor: impl PgExecutor<'_>,
    ids: &[Uuid],
) -> sqlx::Result<Vec<JobRollup>> {
    sqlx::query_as!(
        JobRollup,
        r#"
        SELECT
            import_id,
            coalesce(sum(CASE WHEN status = 'FAILED' THEN 1 ELSE 0 END), 0)::bigint
                AS "failed!",
            coalesce(sum(missing_cells), 0)::bigint AS "missing!"
        FROM vision_job
        WHERE import_id = any($1)
        GROUP BY import_id
        "#,
        ids
    )
    .fetch_all(executor)
    .await
}

pub struct Rollup {
    pub import_id: Uuid,
    pub predictions: i64,
    pub lowest: Option<f64>,
    pub mean: Option<f64>,
    pub low: i64,
}

pub async fn prediction_rollups(
    executor: impl PgExecutor<'_>,
    ids: &[Uuid],
    threshold: Option<f64>,
) -> sqlx::Result<Vec<Rollup>> {
    sqlx::query_as!(
        Rollup,
        r#"
        SELECT
            j.import_id,
            count(p.id) AS "predictions!",
            min(p.confidence) AS lowest,
            avg(p.confidence) AS mean,
            coalesce(sum(CASE WHEN p.confidence <= $2 THEN 1 ELSE 0 END), 0)::bigint
                AS "low!"
        FROM vision_job j
        JOIN vision_prediction p ON p.job_id = j.id
        WHERE j.import_id = any($1)
        GROUP BY j.import_id
        "#,
        ids,
        threshold
    )
    .fetch_all(executor)
    .await
}
