//! `/admin/vision/*` (`VisionStatsService`): read-only aggregates over the AI roster imports.
//!
//! `days=0` is all time; any other value is a rolling window of whole UTC days ending today.

use std::collections::HashMap;

use chrono::{DateTime, Duration, NaiveDate, Utc};
use serde::Serialize;
use sqlx::PgPool;
use uuid::Uuid;

use crate::enums::game::{VisionImportStatus, VisionJobStatus};
use crate::enums::role::Role;
use crate::repositories::vision_stats_repository::{self, Rollup};
use crate::services::admin_service::window_start;
use crate::shared::error::ApiResult;

/// Share of the whole base whose confidence marks a card as among the worst read.
const LOW_CONFIDENCE_SHARE: f64 = 0.01;

pub use crate::dto::vision_stats_dto::{ImportsQuery, StatsQuery, UserSortField, VisionUsersQuery};

fn round_to(value: f64, digits: i32) -> f64 {
    let scale = 10f64.powi(digits);
    (value * scale).round() / scale
}

fn rounded(value: Option<f64>) -> Option<f64> {
    Some(round_to(value?, 4))
}

#[allow(clippy::cast_precision_loss)]
fn ratio(numerator: i64, denominator: i64) -> f64 {
    if denominator == 0 {
        0.0
    } else {
        round_to(numerator as f64 / denominator as f64, 4)
    }
}

const fn pages(total: i64, size: i64) -> i64 {
    (total + size - 1) / size
}

/// Highest confidence among the worst 1 % of every card ever read, over the whole base.
async fn low_confidence_threshold(pool: &PgPool) -> sqlx::Result<Option<f64>> {
    let total = vision_stats_repository::prediction_count(pool).await?;
    if total == 0 {
        return Ok(None);
    }
    #[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
    let worst = (total as f64 * LOW_CONFIDENCE_SHARE).ceil() as i64;
    let value = vision_stats_repository::nth_lowest_confidence(pool, worst - 1).await?;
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
    let imports = vision_stats_repository::imports_by_status(pool, start).await?;
    let per_status: HashMap<VisionImportStatus, i64> =
        imports.iter().map(|r| (r.status, r.imports)).collect();
    let imports_total: i64 = per_status.values().sum();
    let screens_total: i64 = imports.iter().map(|r| r.screens).sum();
    let count = |s: VisionImportStatus| per_status.get(&s).copied().unwrap_or(0);
    let (confirmed, cancelled, failed) = (
        count(VisionImportStatus::Confirmed),
        count(VisionImportStatus::Cancelled),
        count(VisionImportStatus::Failed),
    );

    let jobs = vision_stats_repository::jobs_by_status(pool, start).await?;

    let threshold = low_confidence_threshold(pool).await?;
    let summary = vision_stats_repository::prediction_summary(pool, start, threshold).await?;
    let avg_import_min = vision_stats_repository::avg_import_min_confidence(pool, start).await?;
    let importers = vision_stats_repository::distinct_importers(pool, start).await?;
    let all_time = vision_stats_repository::import_count(pool).await?;

    #[allow(clippy::cast_precision_loss)]
    let avg_screens = if imports_total == 0 {
        0.0
    } else {
        round_to(screens_total as f64 / imports_total as f64, 2)
    };
    let overview = VisionStatsOverview {
        imports_total,
        imports_confirmed: confirmed,
        imports_cancelled: cancelled,
        imports_failed: failed,
        imports_in_progress: imports_total - confirmed - cancelled - failed,
        imports_all_time: all_time,
        screens_total,
        jobs_total: jobs.iter().map(|j| j.jobs).sum(),
        jobs_failed: jobs
            .iter()
            .filter(|j| j.status == VisionJobStatus::Failed)
            .map(|j| j.jobs)
            .sum(),
        jobs_with_missing_cells: jobs.iter().map(|j| j.incomplete).sum(),
        missing_cells_total: jobs.iter().map(|j| j.missing).sum(),
        predictions_total: summary.predictions,
        distinct_users: importers.users,
        distinct_game_accounts: importers.accounts,
        avg_confidence: rounded(summary.mean),
        min_confidence: rounded(summary.lowest),
        avg_import_min_confidence: rounded(avg_import_min),
        low_confidence_threshold: threshold,
        low_confidence_predictions: summary.low,
        avg_screens_per_import: avg_screens,
    };
    Ok(VisionStatsResponse {
        days,
        overview,
        daily: daily(pool, days, start).await?,
        top_errors: top_errors(pool, start).await?,
    })
}

async fn daily(
    pool: &PgPool,
    days: i64,
    start: Option<DateTime<Utc>>,
) -> sqlx::Result<Vec<VisionStatsDailyPoint>> {
    let rows = vision_stats_repository::daily(pool, start).await?;
    let point =
        |day: NaiveDate, imports: i64, screens: i64, confirmed: i64| VisionStatsDailyPoint {
            day,
            imports,
            screens,
            confirmed,
        };
    if days <= 0 {
        // All time: no zero-filling, a gap of months between two imports is information.
        return Ok(rows
            .into_iter()
            .map(|r| point(r.day, r.imports, r.screens, r.confirmed))
            .collect());
    }
    let by_day: HashMap<NaiveDate, (i64, i64, i64)> = rows
        .into_iter()
        .map(|r| (r.day, (r.imports, r.screens, r.confirmed)))
        .collect();
    let today = Utc::now().date_naive();
    Ok((0..days)
        .rev()
        .map(|offset| {
            let day = today - Duration::days(offset);
            let (imports, screens, confirmed) = by_day.get(&day).copied().unwrap_or_default();
            point(day, imports, screens, confirmed)
        })
        .collect())
}

async fn top_errors(
    pool: &PgPool,
    start: Option<DateTime<Utc>>,
) -> sqlx::Result<Vec<VisionJobErrorStat>> {
    let rows = vision_stats_repository::top_errors(pool, start).await?;
    Ok(rows
        .into_iter()
        .map(|row| VisionJobErrorStat {
            error: row.error,
            count: row.count,
        })
        .collect())
}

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

pub async fn user_stats(
    pool: &PgPool,
    query: &VisionUsersQuery,
) -> ApiResult<PaginatedVisionUserStats> {
    let start = window_start(query.days);
    let total = vision_stats_repository::importer_count(pool, start).await?;
    let rows = vision_stats_repository::importers(pool, start, query).await?;

    let ids: Vec<Uuid> = rows.iter().map(|r| r.id).collect();
    let mut pseudos: HashMap<Uuid, Vec<String>> = HashMap::new();
    let predictions: HashMap<Uuid, i64> = if ids.is_empty() {
        HashMap::new()
    } else {
        // Resolved apart: joining every account into the aggregate would fan out its sums.
        let accounts = vision_stats_repository::pseudos_of_users(pool, &ids).await?;
        for account in accounts {
            pseudos
                .entry(account.user_id)
                .or_default()
                .push(account.game_pseudo);
        }
        vision_stats_repository::predictions_per_user(pool, &ids, start)
            .await?
            .into_iter()
            .map(|u| (u.user_id, u.predictions))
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
    Ok(PaginatedVisionUserStats {
        items,
        total,
        page: query.page,
        size: query.size,
        pages: pages(total, query.size),
    })
}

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

pub async fn recent_imports(
    pool: &PgPool,
    query: &ImportsQuery,
) -> ApiResult<PaginatedVisionImports> {
    let start = window_start(query.days);
    let total = vision_stats_repository::import_total(pool, start, query).await?;
    let rows = vision_stats_repository::imports_page(pool, start, query).await?;

    let threshold = low_confidence_threshold(pool).await?;
    let ids: Vec<Uuid> = rows.iter().map(|r| r.id).collect();
    let jobs: HashMap<Uuid, (i64, i64)> = vision_stats_repository::job_rollups(pool, &ids)
        .await?
        .into_iter()
        .map(|j| (j.import_id, (j.failed, j.missing)))
        .collect();
    let predictions: HashMap<Uuid, Rollup> =
        vision_stats_repository::prediction_rollups(pool, &ids, threshold)
            .await?
            .into_iter()
            .map(|p| (p.import_id, p))
            .collect();

    let items = rows
        .into_iter()
        .map(|r| {
            let (jobs_failed, missing_cells) = jobs.get(&r.id).copied().unwrap_or_default();
            let (count, lowest, mean, low) =
                predictions.get(&r.id).map_or((0, None, None, 0), |p| {
                    (p.predictions, p.lowest, p.mean, p.low)
                });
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
    Ok(PaginatedVisionImports {
        items,
        total,
        page: query.page,
        size: query.size,
        pages: pages(total, query.size),
    })
}
