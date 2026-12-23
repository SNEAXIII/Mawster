//! `/admin/vision/*` (`VisionStatsService`): read-only aggregates over the AI roster imports.
//!
//! `days=0` is all time; any other value is a rolling window of whole UTC days ending today.

use std::collections::HashMap;

use chrono::{DateTime, Duration, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use uuid::Uuid;
use validator::Validate;

use crate::dto::champion_dto::SortOrder;
use crate::enums::game::{VisionImportStatus, VisionJobStatus};
use crate::enums::role::Role;
use crate::services::admin_service::window_start;
use crate::shared::error::ApiResult;

const TOP_ERRORS_LIMIT: i64 = 5;
/// Share of the whole base whose confidence marks a card as among the worst read.
const LOW_CONFIDENCE_SHARE: f64 = 0.01;
const SINCE: &str = "($1::timestamptz IS NULL OR created_at >= $1)";

const fn thirty() -> i64 {
    30
}
const fn first_page() -> i64 {
    1
}
const fn twenty() -> i64 {
    20
}
const fn desc() -> SortOrder {
    SortOrder::Desc
}

#[derive(Debug, Deserialize, Validate, utoipa::IntoParams)]
pub struct StatsQuery {
    #[serde(default = "thirty")]
    #[validate(range(min = 0, max = 365))]
    pub days: i64,
}

#[derive(Debug, Clone, Copy, Default, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum UserSortField {
    #[default]
    ImportsTotal,
    ImportsConfirmed,
    ImportsCancelled,
    ImportsFailed,
    ScreensTotal,
    LastImportAt,
}

impl UserSortField {
    const fn column(self) -> &'static str {
        match self {
            Self::ImportsTotal => "imports_total",
            Self::ImportsConfirmed => "imports_confirmed",
            Self::ImportsCancelled => "imports_cancelled",
            Self::ImportsFailed => "imports_failed",
            Self::ScreensTotal => "screens_total",
            Self::LastImportAt => "last_import_at",
        }
    }
}

#[derive(Debug, Deserialize, Validate, utoipa::IntoParams)]
pub struct UsersQuery {
    #[serde(default = "thirty")]
    #[validate(range(min = 0, max = 365))]
    pub days: i64,
    #[serde(default = "first_page")]
    #[validate(range(min = 1))]
    pub page: i64,
    #[serde(default = "twenty")]
    #[validate(range(min = 1, max = 100))]
    pub size: i64,
    #[serde(default)]
    pub sort_by: UserSortField,
    #[serde(default = "desc")]
    pub sort_order: SortOrder,
}

#[derive(Debug, Deserialize, Validate, utoipa::IntoParams)]
pub struct ImportsQuery {
    #[serde(default = "thirty")]
    #[validate(range(min = 0, max = 365))]
    pub days: i64,
    #[serde(default = "first_page")]
    #[validate(range(min = 1))]
    pub page: i64,
    #[serde(default = "twenty")]
    #[validate(range(min = 1, max = 100))]
    pub size: i64,
    pub status: Option<VisionImportStatus>,
    pub user_id: Option<Uuid>,
}

fn round_to(value: f64, digits: i32) -> f64 {
    let scale = 10f64.powi(digits);
    (value * scale).round() / scale
}

fn rounded(value: Option<f64>) -> Option<f64> {
    Some(round_to(value?, 4))
}

#[allow(clippy::cast_precision_loss)]
fn ratio(numerator: i64, denominator: i64) -> f64 {
    if denominator == 0 { 0.0 } else { round_to(numerator as f64 / denominator as f64, 4) }
}

const fn pages(total: i64, size: i64) -> i64 {
    (total + size - 1) / size
}

/// Highest confidence among the worst 1 % of every card ever read, over the whole base.
async fn low_confidence_threshold(pool: &PgPool) -> sqlx::Result<Option<f64>> {
    let total: i64 = sqlx::query_scalar("SELECT count(id) FROM vision_prediction").fetch_one(pool).await?;
    if total == 0 {
        return Ok(None);
    }
    #[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
    let worst = (total as f64 * LOW_CONFIDENCE_SHARE).ceil() as i64;
    let value: f64 = sqlx::query_scalar("SELECT confidence FROM vision_prediction ORDER BY confidence OFFSET $1 LIMIT 1")
        .bind(worst - 1)
        .fetch_one(pool)
        .await?;
    Ok(Some(round_to(value, 4)))
}

#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct VisionStatsOverview {
    pub imports_total: i64,
    pub imports_confirmed: i64,
    pub imports_cancelled: i64,
    pub imports_failed: i64,
    pub imports_in_progress: i64,
    pub imports_all_time: i64,
    pub screens_total: i64,
    pub jobs_total: i64,
    pub jobs_failed: i64,
    pub jobs_with_missing_cells: i64,
    pub missing_cells_total: i64,
    pub predictions_total: i64,
    pub distinct_users: i64,
    pub distinct_game_accounts: i64,
    pub avg_confidence: Option<f64>,
    pub min_confidence: Option<f64>,
    pub avg_import_min_confidence: Option<f64>,
    pub low_confidence_threshold: Option<f64>,
    pub low_confidence_predictions: i64,
    pub avg_screens_per_import: f64,
}

#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct VisionStatsDailyPoint {
    pub day: NaiveDate,
    pub imports: i64,
    pub screens: i64,
    pub confirmed: i64,
}

#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct VisionJobErrorStat {
    pub error: String,
    pub count: i64,
}

#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct VisionStatsResponse {
    pub days: i64,
    pub overview: VisionStatsOverview,
    /// One point per day of the window, zero-filled; all time (`days=0`) keeps the gaps.
    pub daily: Vec<VisionStatsDailyPoint>,
    pub top_errors: Vec<VisionJobErrorStat>,
}

pub async fn stats(pool: &PgPool, days: i64) -> ApiResult<VisionStatsResponse> {
    let start = window_start(days);
    let imports: Vec<(VisionImportStatus, i64, i64)> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT status, count(id), coalesce(sum(screens_total), 0)::bigint FROM vision_import WHERE {SINCE} GROUP BY status"
    )))
    .bind(start)
    .fetch_all(pool)
    .await?;
    let per_status: HashMap<VisionImportStatus, i64> = imports.iter().map(|(s, c, _)| (*s, *c)).collect();
    let imports_total: i64 = per_status.values().sum();
    let screens_total: i64 = imports.iter().map(|r| r.2).sum();
    let count = |s: VisionImportStatus| per_status.get(&s).copied().unwrap_or(0);
    let (confirmed, cancelled, failed) =
        (count(VisionImportStatus::Confirmed), count(VisionImportStatus::Cancelled), count(VisionImportStatus::Failed));

    let jobs: Vec<(VisionJobStatus, i64, i64, i64)> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT status, count(id), coalesce(sum(CASE WHEN missing_cells > 0 THEN 1 ELSE 0 END), 0)::bigint, \
         coalesce(sum(missing_cells), 0)::bigint FROM vision_job WHERE {SINCE} GROUP BY status"
    )))
    .bind(start)
    .fetch_all(pool)
    .await?;

    let threshold = low_confidence_threshold(pool).await?;
    let (predictions_total, avg_confidence, min_confidence, low_count): (i64, Option<f64>, Option<f64>, i64) =
        sqlx::query_as(
            "SELECT count(p.id), avg(p.confidence), min(p.confidence), \
             coalesce(sum(CASE WHEN p.confidence <= $2 THEN 1 ELSE 0 END), 0)::bigint \
             FROM vision_prediction p JOIN vision_job j ON j.id = p.job_id \
             WHERE ($1::timestamptz IS NULL OR j.created_at >= $1)",
        )
        .bind(start)
        .bind(threshold)
        .fetch_one(pool)
        .await?;
    let avg_import_min: Option<f64> = sqlx::query_scalar(
        "SELECT avg(lowest) FROM (SELECT min(p.confidence) AS lowest FROM vision_prediction p \
         JOIN vision_job j ON j.id = p.job_id WHERE ($1::timestamptz IS NULL OR j.created_at >= $1) GROUP BY j.import_id) s",
    )
    .bind(start)
    .fetch_one(pool)
    .await?;
    let (distinct_users, distinct_accounts): (i64, i64) = sqlx::query_as(
        "SELECT count(DISTINCT g.user_id), count(DISTINCT i.game_account_id) FROM vision_import i \
         JOIN game_account g ON g.id = i.game_account_id WHERE ($1::timestamptz IS NULL OR i.created_at >= $1)",
    )
    .bind(start)
    .fetch_one(pool)
    .await?;
    let all_time: i64 = sqlx::query_scalar("SELECT count(id) FROM vision_import").fetch_one(pool).await?;

    #[allow(clippy::cast_precision_loss)]
    let avg_screens = if imports_total == 0 { 0.0 } else { round_to(screens_total as f64 / imports_total as f64, 2) };
    let overview = VisionStatsOverview {
        imports_total,
        imports_confirmed: confirmed,
        imports_cancelled: cancelled,
        imports_failed: failed,
        imports_in_progress: imports_total - confirmed - cancelled - failed,
        imports_all_time: all_time,
        screens_total,
        jobs_total: jobs.iter().map(|j| j.1).sum(),
        jobs_failed: jobs.iter().filter(|j| j.0 == VisionJobStatus::Failed).map(|j| j.1).sum(),
        jobs_with_missing_cells: jobs.iter().map(|j| j.2).sum(),
        missing_cells_total: jobs.iter().map(|j| j.3).sum(),
        predictions_total,
        distinct_users,
        distinct_game_accounts: distinct_accounts,
        avg_confidence: rounded(avg_confidence),
        min_confidence: rounded(min_confidence),
        avg_import_min_confidence: rounded(avg_import_min),
        low_confidence_threshold: threshold,
        low_confidence_predictions: low_count,
        avg_screens_per_import: avg_screens,
    };
    Ok(VisionStatsResponse {
        days,
        overview,
        daily: daily(pool, days, start).await?,
        top_errors: top_errors(pool, start).await?,
    })
}

async fn daily(pool: &PgPool, days: i64, start: Option<DateTime<Utc>>) -> sqlx::Result<Vec<VisionStatsDailyPoint>> {
    let rows: Vec<(NaiveDate, i64, i64, i64)> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT (created_at AT TIME ZONE 'UTC')::date AS day, count(id), coalesce(sum(screens_total), 0)::bigint, \
         coalesce(sum(CASE WHEN status = 'CONFIRMED' THEN 1 ELSE 0 END), 0)::bigint \
         FROM vision_import WHERE {SINCE} GROUP BY day ORDER BY day"
    )))
    .bind(start)
    .fetch_all(pool)
    .await?;
    let point = |day: NaiveDate, imports: i64, screens: i64, confirmed: i64| VisionStatsDailyPoint { day, imports, screens, confirmed };
    if days <= 0 {
        // All time: no zero-filling, a gap of months between two imports is information.
        return Ok(rows.into_iter().map(|(d, i, s, c)| point(d, i, s, c)).collect());
    }
    let by_day: HashMap<NaiveDate, (i64, i64, i64)> = rows.into_iter().map(|(d, i, s, c)| (d, (i, s, c))).collect();
    let today = Utc::now().date_naive();
    Ok((0..days)
        .rev()
        .map(|offset| {
            let day = today - Duration::days(offset);
            let (i, s, c) = by_day.get(&day).copied().unwrap_or_default();
            point(day, i, s, c)
        })
        .collect())
}

async fn top_errors(pool: &PgPool, start: Option<DateTime<Utc>>) -> sqlx::Result<Vec<VisionJobErrorStat>> {
    let rows: Vec<(String, i64)> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT error, count(id) AS n FROM vision_job WHERE status = 'FAILED' AND error IS NOT NULL AND {SINCE} \
         GROUP BY error ORDER BY n DESC LIMIT {TOP_ERRORS_LIMIT}"
    )))
    .bind(start)
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(|(error, count)| VisionJobErrorStat { error, count }).collect())
}

#[derive(sqlx::FromRow)]
struct UserRow {
    id: Uuid,
    login: String,
    role: Role,
    imports_total: i64,
    imports_confirmed: i64,
    imports_cancelled: i64,
    imports_failed: i64,
    screens_total: i64,
    shared_dataset_imports: i64,
    first_import_at: Option<DateTime<Utc>>,
    last_import_at: Option<DateTime<Utc>>,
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

#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct VisionUserStat {
    pub user_id: Uuid,
    pub login: String,
    pub role: Role,
    pub game_pseudos: Vec<String>,
    pub imports_total: i64,
    pub imports_confirmed: i64,
    pub imports_cancelled: i64,
    pub imports_failed: i64,
    pub screens_total: i64,
    pub predictions_total: i64,
    pub shared_dataset_imports: i64,
    pub confirm_rate: f64,
    pub first_import_at: Option<DateTime<Utc>>,
    pub last_import_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct PaginatedVisionUserStats {
    pub items: Vec<VisionUserStat>,
    pub total: i64,
    pub page: i64,
    pub size: i64,
    pub pages: i64,
}

pub async fn user_stats(pool: &PgPool, q: &UsersQuery) -> ApiResult<PaginatedVisionUserStats> {
    let start = window_start(q.days);
    let total: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!("SELECT count(*) FROM ({USER_AGGREGATES}) s")))
        .bind(start)
        .fetch_one(pool)
        .await?;
    let direction = if matches!(q.sort_order, SortOrder::Asc) { "ASC" } else { "DESC" };
    let rows: Vec<UserRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{USER_AGGREGATES} ORDER BY {} {direction}, u.login OFFSET $2 LIMIT $3",
        q.sort_by.column()
    )))
    .bind(start)
    .bind((q.page - 1) * q.size)
    .bind(q.size)
    .fetch_all(pool)
    .await?;

    let ids: Vec<Uuid> = rows.iter().map(|r| r.id).collect();
    let mut pseudos: HashMap<Uuid, Vec<String>> = HashMap::new();
    let predictions: HashMap<Uuid, i64> = if ids.is_empty() {
        HashMap::new()
    } else {
        // Resolved apart: joining every account into the aggregate would fan out its sums.
        let accounts: Vec<(Uuid, String)> =
            sqlx::query_as("SELECT user_id, game_pseudo FROM game_account WHERE user_id = ANY($1) ORDER BY game_pseudo")
                .bind(&ids)
                .fetch_all(pool)
                .await?;
        for (user, pseudo) in accounts {
            pseudos.entry(user).or_default().push(pseudo);
        }
        sqlx::query_as::<_, (Uuid, i64)>(
            "SELECT g.user_id, count(p.id) FROM vision_prediction p JOIN vision_job j ON j.id = p.job_id \
             JOIN vision_import i ON i.id = j.import_id JOIN game_account g ON g.id = i.game_account_id \
             WHERE g.user_id = ANY($1) AND ($2::timestamptz IS NULL OR i.created_at >= $2) GROUP BY g.user_id",
        )
        .bind(&ids)
        .bind(start)
        .fetch_all(pool)
        .await?
        .into_iter()
        .collect()
    };
    let items = rows
        .into_iter()
        .map(|r| VisionUserStat {
            game_pseudos: pseudos.remove(&r.id).unwrap_or_default(),
            predictions_total: predictions.get(&r.id).copied().unwrap_or(0),
            confirm_rate: ratio(r.imports_confirmed, r.imports_total),
            user_id: r.id,
            login: r.login,
            role: r.role,
            imports_total: r.imports_total,
            imports_confirmed: r.imports_confirmed,
            imports_cancelled: r.imports_cancelled,
            imports_failed: r.imports_failed,
            screens_total: r.screens_total,
            shared_dataset_imports: r.shared_dataset_imports,
            first_import_at: r.first_import_at,
            last_import_at: r.last_import_at,
        })
        .collect();
    Ok(PaginatedVisionUserStats { items, total, page: q.page, size: q.size, pages: pages(total, q.size) })
}

/// `(import_id, predictions, min, avg, low-confidence count)`.
type Rollup = (Uuid, i64, Option<f64>, Option<f64>, i64);

#[derive(sqlx::FromRow)]
struct ImportRow {
    id: Uuid,
    created_at: DateTime<Utc>,
    status: VisionImportStatus,
    user_id: Uuid,
    login: String,
    game_account_id: Uuid,
    game_pseudo: String,
    screens_total: i32,
    screens_done: i32,
    share_dataset: bool,
}

const IMPORT_FILTERS: &str = "FROM vision_import i JOIN game_account g ON g.id = i.game_account_id \
    JOIN \"user\" u ON u.id = g.user_id \
    WHERE ($1::timestamptz IS NULL OR i.created_at >= $1) AND ($2::visionimportstatus IS NULL OR i.status = $2) \
    AND ($3::uuid IS NULL OR g.user_id = $3)";

#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct VisionImportRow {
    pub game_account_id: Uuid,
    pub game_pseudo: String,
    pub id: Uuid,
    pub created_at: DateTime<Utc>,
    pub status: VisionImportStatus,
    pub user_id: Uuid,
    pub login: String,
    pub screens_total: i32,
    pub screens_done: i32,
    pub jobs_failed: i64,
    pub missing_cells: i64,
    pub predictions_total: i64,
    pub min_confidence: Option<f64>,
    pub avg_confidence: Option<f64>,
    pub low_confidence_predictions: i64,
    pub share_dataset: bool,
}

#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct PaginatedVisionImports {
    pub items: Vec<VisionImportRow>,
    pub total: i64,
    pub page: i64,
    pub size: i64,
    pub pages: i64,
}

pub async fn recent_imports(pool: &PgPool, q: &ImportsQuery) -> ApiResult<PaginatedVisionImports> {
    let start = window_start(q.days);
    let total: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!("SELECT count(*) {IMPORT_FILTERS}")))
        .bind(start)
        .bind(q.status)
        .bind(q.user_id)
        .fetch_one(pool)
        .await?;
    let rows: Vec<ImportRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT i.id, i.created_at, i.status, u.id AS user_id, u.login, g.id AS game_account_id, g.game_pseudo, \
         i.screens_total, i.screens_done, i.share_dataset {IMPORT_FILTERS} ORDER BY i.created_at DESC OFFSET $4 LIMIT $5"
    )))
    .bind(start)
    .bind(q.status)
    .bind(q.user_id)
    .bind((q.page - 1) * q.size)
    .bind(q.size)
    .fetch_all(pool)
    .await?;

    let threshold = low_confidence_threshold(pool).await?;
    let ids: Vec<Uuid> = rows.iter().map(|r| r.id).collect();
    let jobs: HashMap<Uuid, (i64, i64)> = sqlx::query_as::<_, (Uuid, i64, i64)>(
        "SELECT import_id, coalesce(sum(CASE WHEN status = 'FAILED' THEN 1 ELSE 0 END), 0)::bigint, \
         coalesce(sum(missing_cells), 0)::bigint FROM vision_job WHERE import_id = ANY($1) GROUP BY import_id",
    )
    .bind(&ids)
    .fetch_all(pool)
    .await?
    .into_iter()
    .map(|(id, failed, missing)| (id, (failed, missing)))
    .collect();
    let predictions: HashMap<Uuid, Rollup> = sqlx::query_as::<_, Rollup>(
        "SELECT j.import_id, count(p.id), min(p.confidence), avg(p.confidence), \
         coalesce(sum(CASE WHEN p.confidence <= $2 THEN 1 ELSE 0 END), 0)::bigint \
         FROM vision_job j JOIN vision_prediction p ON p.job_id = j.id WHERE j.import_id = ANY($1) GROUP BY j.import_id",
    )
    .bind(&ids)
    .bind(threshold)
    .fetch_all(pool)
    .await?
    .into_iter()
    .map(|row| (row.0, row))
    .collect();

    let items = rows
        .into_iter()
        .map(|r| {
            let (jobs_failed, missing_cells) = jobs.get(&r.id).copied().unwrap_or_default();
            let (count, lowest, mean, low) = predictions.get(&r.id).map_or((0, None, None, 0), |p| (p.1, p.2, p.3, p.4));
            VisionImportRow {
                game_account_id: r.game_account_id,
                game_pseudo: r.game_pseudo,
                id: r.id,
                created_at: r.created_at,
                status: r.status,
                user_id: r.user_id,
                login: r.login,
                screens_total: r.screens_total,
                screens_done: r.screens_done,
                jobs_failed,
                missing_cells,
                predictions_total: count,
                min_confidence: rounded(lowest),
                avg_confidence: rounded(mean),
                low_confidence_predictions: low,
                share_dataset: r.share_dataset,
            }
        })
        .collect();
    Ok(PaginatedVisionImports { items, total, page: q.page, size: q.size, pages: pages(total, q.size) })
}
