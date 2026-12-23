//! `/vision/*` (`VisionImportService`, `VisionProgressService`, `VisionResultService.retry_job`,
//! `VisionCorrectionService`, `VisionDatasetService`).

use std::collections::BTreeMap;

use chrono::{DateTime, Duration, Utc};
use http::StatusCode;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;
use validator::Validate;

use crate::enums::game::{AttackPreference, VisionImportStatus, VisionJobStatus};
use crate::services::game_account_service::{self, GAME_ACCOUNT_NOT_FOUND, NOT_YOUR_GAME_ACCOUNT};
use crate::services::vision_infra::{self as infra, BUCKET_VISION, import_prefix, screen_key};
use crate::shared::error::{ApiError, ApiResult, bad_request, conflict, forbidden, http_error, not_found};

pub const MAX_SCREENS_PER_HOUR: i64 = 50;
pub const MAX_SCREENS_PER_IMPORT: usize = 25;
pub const MAX_SCREEN_BYTES: usize = 8 * 1024 * 1024;
const ALLOWED_CONTENT_TYPES: [&str; 3] = ["image/png", "image/jpeg", "image/webp"];
pub const UPLOAD_URL_TTL_SECONDS: i64 = 15 * 60;
const SCREEN_URL_TTL_SECONDS: i64 = 60 * 60;
const MAGIC_PREFIX_BYTES: usize = 12;
const RETENTION_DAYS: i64 = 7;

const VISION_IMPORT_NOT_FOUND: &str = "Vision import not found";
const NOT_YOUR_VISION_IMPORT: &str = "This import does not belong to you";
const BROKER_UNAVAILABLE: &str = "The vision service is unavailable, please retry in a moment";
pub const VISION_DISABLED: &str = "The AI roster import is not available on this environment";
const JOB_NEVER_QUEUED: &str = "This job was never queued: publishing failed for the batch";
const VISION_JOB_NOT_FOUND: &str = "Vision job not found";
const JOB_NOT_RETRYABLE: &str = "Only a failed screenshot can be relaunched";
const IMPORT_ALREADY_PENDING: &str = "An import is already awaiting your attention on this game account";

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct Import {
    pub id: Uuid,
    pub game_account_id: Uuid,
    pub created_at: DateTime<Utc>,
    pub status: VisionImportStatus,
    pub screens_total: i32,
    pub screens_done: i32,
    pub share_dataset: bool,
}

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct Job {
    pub id: Uuid,
    pub import_id: Uuid,
    pub status: VisionJobStatus,
    pub object_key: String,
    pub filename: Option<String>,
    pub error: Option<String>,
}

const IMPORT_COLUMNS: &str = "id, game_account_id, created_at, status, screens_total, screens_done, share_dataset";
const JOB_COLUMNS: &str = "id, import_id, status, object_key, filename, error";

/// One uploaded part of the multipart route.
pub struct UploadedFile {
    pub filename: Option<String>,
    pub content_type: Option<String>,
    pub data: Vec<u8>,
}

#[derive(Debug, Deserialize, Validate, utoipa::ToSchema)]
#[schema(as = VisionScreenDeclaration)]
pub struct ScreenDeclaration {
    #[validate(length(max = 255))]
    pub filename: String,
    pub content_type: String,
    #[validate(range(min = 0))]
    pub size: i64,
}

#[derive(Debug, Deserialize, Validate, utoipa::ToSchema)]
#[schema(as = VisionInitRequest)]
pub struct InitRequest {
    pub game_account_id: Uuid,
    #[validate(nested)]
    pub screens: Vec<ScreenDeclaration>,
    #[serde(default)]
    pub share_dataset: bool,
}

#[derive(Debug, Deserialize, Validate, utoipa::ToSchema)]
pub struct ConfirmedRow {
    pub champion_name: String,
    pub rarity: String,
    #[serde(default)]
    pub signature: i64,
    #[serde(default)]
    pub ascension: i64,
    #[serde(default)]
    pub attack_preference: AttackPreference,
    #[serde(default)]
    pub prediction_id: Option<Uuid>,
}

#[derive(Debug, Deserialize, Validate, utoipa::ToSchema)]
#[schema(as = VisionConfirmRequest)]
pub struct ConfirmRequest {
    pub rows: Vec<ConfirmedRow>,
    #[serde(default)]
    pub share_dataset: bool,
}

#[derive(Debug, Deserialize, Validate, utoipa::IntoParams)]
pub struct CurrentQuery {
    pub game_account_id: Uuid,
}

fn shown(value: Option<&str>) -> &str {
    value.unwrap_or("None")
}

fn unavailable() -> ApiError {
    http_error(StatusCode::SERVICE_UNAVAILABLE, BROKER_UNAVAILABLE)
}

fn check_count(count: usize) -> ApiResult<()> {
    if count == 0 {
        return Err(bad_request("At least one screenshot is required"));
    }
    if count > MAX_SCREENS_PER_IMPORT {
        return Err(bad_request(format!("Too many screenshots: {count} provided, {MAX_SCREENS_PER_IMPORT} allowed")));
    }
    Ok(())
}

fn check_type(filename: Option<&str>, content_type: Option<&str>) -> ApiResult<()> {
    if content_type.is_some_and(|t| ALLOWED_CONTENT_TYPES.contains(&t)) {
        return Ok(());
    }
    Err(bad_request(format!(
        "Screenshot '{}' has unsupported type '{}'",
        shown(filename),
        shown(content_type)
    )))
}

fn check_size(filename: Option<&str>, size: i64) -> ApiResult<()> {
    if size > i64::try_from(MAX_SCREEN_BYTES).unwrap_or(i64::MAX) {
        return Err(bad_request(format!(
            "Screenshot '{}' is too large ({size} bytes, max {MAX_SCREEN_BYTES})",
            shown(filename)
        )));
    }
    Ok(())
}

fn sniff_image_type(head: &[u8]) -> Option<&'static str> {
    if head.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Some("image/png");
    }
    if head.starts_with(b"\xff\xd8\xff") {
        return Some("image/jpeg");
    }
    if head.get(..4) == Some(b"RIFF") && head.get(8..12) == Some(b"WEBP") {
        return Some("image/webp");
    }
    None
}

#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct VisionImportResponse {
    pub id: Uuid,
    pub status: VisionImportStatus,
    pub screens_total: i32,
    pub screens_done: i32,
    pub share_dataset: bool,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct VisionJobResponse {
    pub id: Uuid,
    pub status: VisionJobStatus,
    pub error: Option<String>,
}

#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct VisionImportDetailResponse {
    #[serde(flatten)]
    pub import: VisionImportResponse,
    pub jobs: Vec<VisionJobResponse>,
}

pub const fn import_response(import: &Import) -> VisionImportResponse {
    VisionImportResponse {
        id: import.id,
        status: import.status,
        screens_total: import.screens_total,
        screens_done: import.screens_done,
        share_dataset: import.share_dataset,
        created_at: import.created_at,
    }
}

pub fn job_response(job: &Job) -> VisionJobResponse {
    VisionJobResponse { id: job.id, status: job.status, error: job.error.clone() }
}

// ─── Loading and ownership ────────────────────────────────────

async fn find_import(pool: &PgPool, id: Uuid) -> sqlx::Result<Option<Import>> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!("SELECT {IMPORT_COLUMNS} FROM vision_import WHERE id = $1")))
        .bind(id)
        .fetch_optional(pool)
        .await
}

async fn find_job(pool: &PgPool, id: Uuid) -> sqlx::Result<Option<Job>> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!("SELECT {JOB_COLUMNS} FROM vision_job WHERE id = $1")))
        .bind(id)
        .fetch_optional(pool)
        .await
}

/// `_get_own_import`: 404 unknown, 403 when its (live) game account is not the caller's.
pub async fn own_import(pool: &PgPool, import_id: Uuid, user_id: Uuid) -> ApiResult<Import> {
    let import = find_import(pool, import_id).await?.ok_or_else(|| not_found(VISION_IMPORT_NOT_FOUND))?;
    let account = game_account_service::find(pool, import.game_account_id, false).await?;
    if account.is_none_or(|a| a.user_id != user_id) {
        return Err(forbidden(NOT_YOUR_VISION_IMPORT));
    }
    Ok(import)
}

async fn own_game_account(pool: &PgPool, game_account_id: Uuid, user_id: Uuid, not_yours: &str) -> ApiResult<()> {
    let account = game_account_service::find(pool, game_account_id, false)
        .await?
        .ok_or_else(|| not_found(GAME_ACCOUNT_NOT_FOUND))?;
    if account.user_id != user_id {
        return Err(forbidden(not_yours));
    }
    Ok(())
}

/// Screenshots the user queued in the last hour, over every account, whatever their status.
async fn enforce_screen_quota(pool: &PgPool, user_id: Uuid, requested: usize) -> ApiResult<()> {
    let recent: i64 = sqlx::query_scalar(
        "SELECT count(j.id) FROM vision_job j JOIN vision_import i ON i.id = j.import_id \
         JOIN game_account g ON g.id = i.game_account_id WHERE g.user_id = $1 AND i.created_at > $2",
    )
    .bind(user_id)
    .bind(Utc::now() - Duration::hours(1))
    .fetch_one(pool)
    .await?;
    let requested = i64::try_from(requested).unwrap_or(i64::MAX);
    if recent + requested > MAX_SCREENS_PER_HOUR {
        let remaining = (MAX_SCREENS_PER_HOUR - recent).max(0);
        return Err(http_error(
            StatusCode::TOO_MANY_REQUESTS,
            format!("Too many screenshots in the last hour: {requested} requested, {remaining} left"),
        ));
    }
    Ok(())
}

/// `get_current`: the import still awaiting attention, uploads stuck past their URL TTL aside.
pub async fn current(pool: &PgPool, game_account_id: Uuid) -> sqlx::Result<Option<Import>> {
    let now = Utc::now();
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {IMPORT_COLUMNS} FROM vision_import i WHERE i.game_account_id = $1 \
         AND i.status NOT IN ('CONFIRMED', 'CANCELLED') AND i.created_at > $2 \
         AND (NOT EXISTS (SELECT 1 FROM vision_job j WHERE j.import_id = i.id AND j.status = 'AWAITING_UPLOAD') \
              OR i.created_at > $3) \
         ORDER BY i.created_at DESC, i.id DESC LIMIT 1"
    )))
    .bind(game_account_id)
    .bind(now - Duration::days(RETENTION_DAYS))
    .bind(now - Duration::seconds(UPLOAD_URL_TTL_SECONDS))
    .fetch_optional(pool)
    .await
}

async fn refuse_if_blocked(pool: &PgPool, game_account_id: Uuid) -> ApiResult<()> {
    if let Some(blocking) = current(pool, game_account_id).await? {
        return Err(conflict(format!("{IMPORT_ALREADY_PENDING}: {}", blocking.id)));
    }
    Ok(())
}

/// `VisionProgressService.sync`: `screens_done` and the status recounted from the jobs.
async fn sync_progress(conn: &mut PgConnection, import_id: Uuid) -> sqlx::Result<Import> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "WITH c AS (SELECT count(*)::int AS n FROM vision_job WHERE import_id = $1 AND status IN ('DONE', 'FAILED')) \
         UPDATE vision_import SET screens_done = c.n, status = (CASE WHEN c.n >= screens_total THEN 'DONE' \
         WHEN c.n > 0 THEN 'RUNNING' ELSE 'PENDING' END)::visionimportstatus FROM c WHERE id = $1 RETURNING {IMPORT_COLUMNS}"
    )))
    .bind(import_id)
    .fetch_one(conn)
    .await
}

async fn set_job(conn: &mut PgConnection, id: Uuid, status: VisionJobStatus, error: Option<&str>) -> sqlx::Result<()> {
    sqlx::query("UPDATE vision_job SET status = $2, error = $3 WHERE id = $1")
        .bind(id)
        .bind(status)
        .bind(error)
        .execute(conn)
        .await
        .map(|_| ())
}

async fn insert_job(
    conn: &mut PgConnection,
    import_id: Uuid,
    status: VisionJobStatus,
    filename: Option<&str>,
) -> sqlx::Result<Job> {
    let id = Uuid::now_v7();
    let object_key = screen_key(import_id, id);
    sqlx::query(
        "INSERT INTO vision_job (id, created_at, import_id, status, object_key, filename, attempts, missing_cells) \
         VALUES ($1, $2, $3, $4, $5, $6, 0, 0)",
    )
    .bind(id)
    .bind(Utc::now())
    .bind(import_id)
    .bind(status)
    .bind(&object_key)
    .bind(filename)
    .execute(conn)
    .await?;
    Ok(Job { id, import_id, status, object_key, filename: filename.map(str::to_owned), error: None })
}

async fn insert_import(
    conn: &mut PgConnection,
    game_account_id: Uuid,
    status: VisionImportStatus,
    total: usize,
    share_dataset: bool,
) -> sqlx::Result<Import> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "INSERT INTO vision_import (id, created_at, game_account_id, status, screens_total, screens_done, share_dataset) \
         VALUES ($1, $2, $3, $4, $5, 0, $6) RETURNING {IMPORT_COLUMNS}"
    )))
    .bind(Uuid::now_v7())
    .bind(Utc::now())
    .bind(game_account_id)
    .bind(status)
    .bind(i32::try_from(total).unwrap_or(i32::MAX))
    .bind(share_dataset)
    .fetch_one(conn)
    .await
}

// ─── Multipart upload ─────────────────────────────────────────

pub async fn create_import(
    pool: &PgPool,
    user_id: Uuid,
    game_account_id: Uuid,
    files: Vec<UploadedFile>,
    share_dataset: bool,
) -> ApiResult<Import> {
    own_game_account(pool, game_account_id, user_id, "You can only import screenshots into your own game accounts").await?;
    // Quota first: a user blocked by the 409 must still learn they are over quota.
    enforce_screen_quota(pool, user_id, files.len()).await?;
    refuse_if_blocked(pool, game_account_id).await?;

    check_count(files.len())?;
    for file in &files {
        check_type(file.filename.as_deref(), file.content_type.as_deref())?;
    }
    let mut tx = pool.begin().await?;
    let import = insert_import(&mut tx, game_account_id, VisionImportStatus::Pending, files.len(), share_dataset).await?;
    let mut jobs = Vec::with_capacity(files.len());
    for file in files {
        let size = i64::try_from(file.data.len()).unwrap_or(i64::MAX);
        if let Err(error) = check_size(file.filename.as_deref(), size) {
            // Nothing is committed, but the earlier screenshots already sit in the bucket.
            if !jobs.is_empty() {
                infra::delete_prefix(&import_prefix(import.id));
            }
            return Err(error);
        }
        let job = insert_job(&mut tx, import.id, VisionJobStatus::Pending, None).await?;
        infra::put_bytes(&job.object_key, file.data, file.content_type.as_deref().unwrap_or_default());
        jobs.push(job);
    }
    tx.commit().await?;

    // The batch is atomic here: a broker failure fails the import and its unpublished tail.
    for (index, job) in jobs.iter().enumerate() {
        if !infra::publish_job(job.id, import.id, &job.object_key) {
            let mut tx = pool.begin().await?;
            sqlx::query("UPDATE vision_import SET status = 'FAILED' WHERE id = $1").bind(import.id).execute(&mut *tx).await?;
            for unpublished in &jobs[index..] {
                set_job(&mut tx, unpublished.id, VisionJobStatus::Failed, Some(JOB_NEVER_QUEUED)).await?;
            }
            tx.commit().await?;
            return Err(unavailable());
        }
    }
    Ok(import)
}

// ─── Presigned upload ─────────────────────────────────────────

#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct VisionUploadTarget {
    pub job_id: Uuid,
    pub filename: String,
    /// Presigned PUT URL: the browser uploads the bytes there, not to the API.
    pub url: String,
    pub content_type: String,
}

#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct VisionInitResponse {
    pub import_id: Uuid,
    /// Seconds the upload URLs stay valid.
    pub expires_in: i64,
    pub uploads: Vec<VisionUploadTarget>,
}

pub async fn init_import(pool: &PgPool, user_id: Uuid, body: &InitRequest) -> ApiResult<VisionInitResponse> {
    own_game_account(pool, body.game_account_id, user_id, NOT_YOUR_GAME_ACCOUNT).await?;
    enforce_screen_quota(pool, user_id, body.screens.len()).await?;
    refuse_if_blocked(pool, body.game_account_id).await?;

    check_count(body.screens.len())?;
    for screen in &body.screens {
        check_type(Some(&screen.filename), Some(&screen.content_type))?;
        check_size(Some(&screen.filename), screen.size)?;
    }
    let mut tx = pool.begin().await?;
    let import =
        insert_import(&mut tx, body.game_account_id, VisionImportStatus::AwaitingUpload, body.screens.len(), body.share_dataset)
            .await?;
    let mut uploads = Vec::with_capacity(body.screens.len());
    for screen in &body.screens {
        let job = insert_job(&mut tx, import.id, VisionJobStatus::AwaitingUpload, Some(&screen.filename)).await?;
        uploads.push((job, screen));
    }
    // Committed before signing: a URL whose job row does not exist could never be committed.
    tx.commit().await?;
    let uploads = uploads
        .into_iter()
        .map(|(job, screen)| VisionUploadTarget {
            job_id: job.id,
            filename: screen.filename.clone(),
            url: infra::presigned_put_url(BUCKET_VISION, &job.object_key, UPLOAD_URL_TTL_SECONDS),
            content_type: screen.content_type.clone(),
        })
        .collect();
    Ok(VisionInitResponse { import_id: import.id, expires_in: UPLOAD_URL_TTL_SECONDS, uploads })
}

/// `_verify_uploaded`: the stored object is re-measured and sniffed, the declaration is never trusted.
/// The error is the 400's message: `commit_import` stores it on the job instead of raising.
fn verify_uploaded(job: &Job) -> Result<(), String> {
    let filename = job.filename.as_deref().unwrap_or(&job.object_key);
    let Some((size, content_type)) = infra::stat_object(&job.object_key) else {
        return Err(format!("Screenshot '{filename}' was never uploaded"));
    };
    if size > MAX_SCREEN_BYTES {
        return Err(format!("Screenshot '{filename}' is too large ({size} bytes, max {MAX_SCREEN_BYTES})"));
    }
    if !ALLOWED_CONTENT_TYPES.contains(&content_type.as_str()) {
        return Err(format!("Screenshot '{filename}' has unsupported type '{content_type}'"));
    }
    let head = infra::head_bytes(&job.object_key, MAGIC_PREFIX_BYTES);
    let Some(sniffed) = sniff_image_type(&head) else {
        return Err(format!("Screenshot '{filename}' is not a valid PNG, JPEG or WebP image"));
    };
    if sniffed != content_type {
        return Err(format!("Screenshot '{filename}' was uploaded as '{sniffed}' but declared as '{content_type}'"));
    }
    Ok(())
}

/// `_publish_one`: a job the broker refuses is failed, or the import would never finish.
async fn publish_one(pool: &PgPool, import_id: Uuid, job: &Job) -> ApiResult<()> {
    if infra::publish_job(job.id, import_id, &job.object_key) {
        return Ok(());
    }
    let mut tx = pool.begin().await?;
    set_job(&mut tx, job.id, VisionJobStatus::Failed, Some(JOB_NEVER_QUEUED)).await?;
    sync_progress(&mut tx, import_id).await?;
    tx.commit().await?;
    Err(unavailable())
}

pub async fn commit_screen(pool: &PgPool, import: &Import, job_id: Uuid) -> ApiResult<VisionJobResponse> {
    let mut job = find_job(pool, job_id)
        .await?
        .filter(|j| j.import_id == import.id)
        .ok_or_else(|| not_found(VISION_JOB_NOT_FOUND))?;
    if job.status != VisionJobStatus::AwaitingUpload {
        return Ok(job_response(&job));
    }
    verify_uploaded(&job).map_err(bad_request)?;
    let mut tx = pool.begin().await?;
    set_job(&mut tx, job.id, VisionJobStatus::Pending, job.error.as_deref()).await?;
    // Only ever upward from AWAITING_UPLOAD: a racing worker result owns the status after that.
    if import.status == VisionImportStatus::AwaitingUpload {
        sqlx::query("UPDATE vision_import SET status = 'PENDING' WHERE id = $1").bind(import.id).execute(&mut *tx).await?;
    }
    tx.commit().await?;
    job.status = VisionJobStatus::Pending;
    publish_one(pool, import.id, &job).await?;
    Ok(job_response(&job))
}

pub async fn commit_import(pool: &PgPool, import: Import) -> ApiResult<Import> {
    if matches!(import.status, VisionImportStatus::Confirmed | VisionImportStatus::Cancelled) {
        return Ok(import);
    }
    let jobs: Vec<Job> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {JOB_COLUMNS} FROM vision_job WHERE import_id = $1 ORDER BY created_at, ctid"
    )))
    .bind(import.id)
    .fetch_all(pool)
    .await?;
    let mut leftover: Vec<Job> = jobs.into_iter().filter(|j| j.status == VisionJobStatus::AwaitingUpload).collect();

    let mut tx = pool.begin().await?;
    for job in &mut leftover {
        match verify_uploaded(job) {
            Ok(()) => job.status = VisionJobStatus::Pending,
            Err(message) => {
                job.status = VisionJobStatus::Failed;
                job.error = Some(message);
            }
        }
        set_job(&mut tx, job.id, job.status, job.error.as_deref()).await?;
    }
    let mut import = sync_progress(&mut tx, import.id).await?;
    tx.commit().await?;

    // One at a time, after the commit: a broker failure on the third leaves the first two running.
    for job in leftover.iter().filter(|j| j.status == VisionJobStatus::Pending) {
        publish_one(pool, import.id, job).await?;
    }
    if let Some(fresh) = find_import(pool, import.id).await? {
        import = fresh;
    }
    Ok(import)
}

// ─── Reads ────────────────────────────────────────────────────

pub async fn detail(pool: &PgPool, import: &Import) -> ApiResult<VisionImportDetailResponse> {
    let jobs: Vec<Job> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {JOB_COLUMNS} FROM vision_job WHERE import_id = $1 ORDER BY ctid"
    )))
    .bind(import.id)
    .fetch_all(pool)
    .await?;
    Ok(VisionImportDetailResponse { import: import_response(import), jobs: jobs.iter().map(job_response).collect() })
}

#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct CurrentVisionImportResponse {
    pub id: Uuid,
    pub status: VisionImportStatus,
    pub screens_total: i32,
    pub screens_done: i32,
    pub created_at: DateTime<Utc>,
    pub predictions_count: i64,
}

pub async fn current_response(pool: &PgPool, user_id: Uuid, game_account_id: Uuid) -> ApiResult<Option<CurrentVisionImportResponse>> {
    own_game_account(pool, game_account_id, user_id, NOT_YOUR_GAME_ACCOUNT).await?;
    let Some(import) = current(pool, game_account_id).await? else {
        return Ok(None);
    };
    let predictions: i64 = sqlx::query_scalar(
        "SELECT count(p.id) FROM vision_prediction p JOIN vision_job j ON j.id = p.job_id WHERE j.import_id = $1",
    )
    .bind(import.id)
    .fetch_one(pool)
    .await?;
    Ok(Some(CurrentVisionImportResponse {
        id: import.id,
        status: import.status,
        screens_total: import.screens_total,
        screens_done: import.screens_done,
        created_at: import.created_at,
        predictions_count: predictions,
    }))
}

#[derive(sqlx::FromRow)]
struct PredictionRow {
    id: Uuid,
    job_id: Uuid,
    champion_name: Option<String>,
    champion_class: Option<String>,
    stars: i32,
    rank: i32,
    signature: i32,
    ascension: i32,
    confidence: f64,
    preview_left: Option<f64>,
    preview_right: Option<f64>,
    preview_top: Option<f64>,
    preview_bottom: Option<f64>,
}

/// The card's box, in screenshot pixels as the detector gives them.
#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct VisionPreview {
    pub left: Option<f64>,
    pub right: Option<f64>,
    pub top: Option<f64>,
    pub bottom: Option<f64>,
}

impl PredictionRow {
    fn preview(&self) -> Option<VisionPreview> {
        // `is None` on left only: 0.0 is a real left, a card touching the screenshot's edge.
        self.preview_left?;
        Some(VisionPreview { left: self.preview_left, right: self.preview_right, top: self.preview_top, bottom: self.preview_bottom })
    }
}

#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct VisionPredictionResponse {
    pub id: Uuid,
    pub job_id: Uuid,
    pub champion_name: Option<String>,
    pub champion_class: Option<String>,
    pub stars: i32,
    pub rank: i32,
    pub signature: i32,
    pub ascension: i32,
    pub confidence: f64,
    pub preview: Option<VisionPreview>,
    /// Position of the screenshot in the import.
    pub job_index: usize,
}

#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct VisionPredictionsResponse {
    pub import_id: Uuid,
    pub predictions: Vec<VisionPredictionResponse>,
    /// Job id → presigned GET URL of its screenshot, for finished jobs only.
    pub screens: BTreeMap<Uuid, String>,
}

const PREDICTION_COLUMNS: &str = "p.id, p.job_id, p.champion_name, p.champion_class, p.stars, p.rank, p.signature, \
    p.ascension, p.confidence, p.preview_left, p.preview_right, p.preview_top, p.preview_bottom";

pub async fn predictions(pool: &PgPool, import: &Import) -> ApiResult<VisionPredictionsResponse> {
    let jobs: Vec<(Uuid, VisionJobStatus, String)> =
        sqlx::query_as("SELECT id, status, object_key FROM vision_job WHERE import_id = $1 ORDER BY created_at, ctid")
            .bind(import.id)
            .fetch_all(pool)
            .await?;
    let ids: Vec<Uuid> = jobs.iter().map(|j| j.0).collect();
    let mut rows: Vec<PredictionRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {PREDICTION_COLUMNS} FROM vision_prediction p WHERE p.job_id = ANY($1)"
    )))
    .bind(&ids)
    .fetch_all(pool)
    .await?;
    let index_of = |job: Uuid| ids.iter().position(|id| *id == job).unwrap_or(usize::MAX);
    rows.sort_by_key(|p| (index_of(p.job_id), p.id));
    let predictions = rows
        .iter()
        .map(|p| VisionPredictionResponse {
            id: p.id,
            job_id: p.job_id,
            champion_name: p.champion_name.clone(),
            champion_class: p.champion_class.clone(),
            stars: p.stars,
            rank: p.rank,
            signature: p.signature,
            ascension: p.ascension,
            confidence: p.confidence,
            preview: p.preview(),
            job_index: index_of(p.job_id),
        })
        .collect();
    // Only DONE jobs: an object that never passed verification may hold anything.
    let screens = jobs
        .iter()
        .filter(|j| j.1 == VisionJobStatus::Done)
        .map(|(id, _, key)| (*id, infra::presigned_get_url(BUCKET_VISION, key, SCREEN_URL_TTL_SECONDS)))
        .collect();
    Ok(VisionPredictionsResponse { import_id: import.id, predictions, screens })
}

// ─── Confirm, cancel, retry ───────────────────────────────────

fn predicted_fields(p: &PredictionRow) -> [(&'static str, Option<String>); 4] {
    [
        ("champion_name", p.champion_name.clone()),
        ("rarity", Some(format!("{}r{}", p.stars, p.rank))),
        ("signature", Some(p.signature.to_string())),
        ("ascension", Some(p.ascension.to_string())),
    ]
}

fn confirmed_fields(row: &ConfirmedRow) -> [String; 4] {
    [row.champion_name.clone(), row.rarity.clone(), row.signature.to_string(), row.ascension.to_string()]
}

/// `VisionCorrectionService.record`: one row per changed field; a prediction outside the import is skipped.
async fn record_corrections(conn: &mut PgConnection, import_id: Uuid, rows: &[ConfirmedRow]) -> sqlx::Result<()> {
    let predictions: Vec<PredictionRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {PREDICTION_COLUMNS} FROM vision_prediction p JOIN vision_job j ON j.id = p.job_id WHERE j.import_id = $1"
    )))
    .bind(import_id)
    .fetch_all(&mut *conn)
    .await?;
    for row in rows {
        let Some(prediction) = row.prediction_id.and_then(|id| predictions.iter().find(|p| p.id == id)) else {
            continue;
        };
        for ((field, predicted), confirmed) in predicted_fields(prediction).into_iter().zip(confirmed_fields(row)) {
            if predicted.as_deref() == Some(confirmed.as_str()) {
                continue;
            }
            sqlx::query(
                "INSERT INTO vision_correction (id, created_at, import_id, prediction_id, field, predicted, corrected) \
                 VALUES ($1, $2, $3, $4, $5, $6, $7)",
            )
            .bind(Uuid::now_v7())
            .bind(Utc::now())
            .bind(import_id)
            .bind(prediction.id)
            .bind(field)
            .bind(predicted)
            .bind(confirmed)
            .execute(&mut *conn)
            .await?;
        }
    }
    Ok(())
}

/// `VisionDatasetService.archive`: one sample JSON per row, the screenshot copied once per job.
async fn archive(pool: &PgPool, import_id: Uuid, rows: &[ConfirmedRow]) -> ApiResult<i64> {
    let prefix = format!("samples/{import_id}/");
    let mut copied: Vec<(Uuid, String)> = Vec::new();
    for (index, row) in rows.iter().enumerate() {
        // ponytail: unlike the corrections, a prediction of another import is accepted here, as in Python.
        let prediction: Option<PredictionRow> = match row.prediction_id {
            Some(id) => sqlx::query_as(sqlx::AssertSqlSafe(format!(
                "SELECT {PREDICTION_COLUMNS} FROM vision_prediction p WHERE p.id = $1"
            )))
            .bind(id)
            .fetch_optional(pool)
            .await?,
            None => None,
        };
        let job = match &prediction {
            Some(p) => find_job(pool, p.job_id).await?,
            None => None,
        };
        let mut screen = String::new();
        if let Some(job) = job {
            if let Some((_, key)) = copied.iter().find(|(id, _)| *id == job.id) {
                screen.clone_from(key);
            } else {
                screen = format!("{prefix}{}.png", job.id);
                infra::copy_object(&job.object_key, &screen)
                    .ok_or_else(|| anyhow::anyhow!("dataset copy of a missing object {}", job.object_key))?;
                copied.push((job.id, screen.clone()));
            }
        }
        let payload = json!({
            "prediction": prediction.as_ref().map(|p| json!({
                "champion_name": p.champion_name,
                "champion_class": p.champion_class,
                "stars": p.stars,
                "rank": p.rank,
                "signature": p.signature,
                "ascension": p.ascension,
                "confidence": p.confidence,
                "preview": p.preview(),
            })),
            "truth": {
                "champion_name": row.champion_name,
                "rarity": row.rarity,
                "signature": row.signature,
                "ascension": row.ascension,
                "attack_preference": row.attack_preference,
            },
            "screen_key": screen,
        });
        infra::put_bytes(&format!("{prefix}{index}.json"), payload.to_string().into_bytes(), "application/json");
    }
    Ok(i64::try_from(rows.len()).unwrap_or(i64::MAX))
}

pub async fn confirm(pool: &PgPool, import: &Import, body: &ConfirmRequest) -> ApiResult<i64> {
    // Idempotent: a retried confirm archives nothing twice.
    if import.status == VisionImportStatus::Confirmed {
        return Ok(0);
    }
    let mut tx = pool.begin().await?;
    record_corrections(&mut tx, import.id, &body.rows).await?;
    // The review-screen opt-in is authoritative over the upload's.
    let archived = if body.share_dataset { archive(pool, import.id, &body.rows).await? } else { 0 };
    sqlx::query("UPDATE vision_import SET status = 'CONFIRMED', share_dataset = $2 WHERE id = $1")
        .bind(import.id)
        .bind(body.share_dataset)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(archived)
}

/// Cancel keeps the row (the hourly quota counts its jobs) and purges the objects.
pub async fn cancel(pool: &PgPool, import: &Import) -> ApiResult<()> {
    sqlx::query("UPDATE vision_import SET status = 'CANCELLED' WHERE id = $1").bind(import.id).execute(pool).await?;
    infra::delete_prefix(&import_prefix(import.id));
    Ok(())
}

pub async fn retry_job(pool: &PgPool, user_id: Uuid, job_id: Uuid) -> ApiResult<()> {
    let job = find_job(pool, job_id).await?.ok_or_else(|| not_found(VISION_JOB_NOT_FOUND))?;
    let import = own_import(pool, job.import_id, user_id).await?;
    if job.status != VisionJobStatus::Failed {
        return Err(conflict(JOB_NOT_RETRYABLE));
    }
    let mut tx = pool.begin().await?;
    set_job(&mut tx, job.id, VisionJobStatus::Pending, None).await?;
    sync_progress(&mut tx, import.id).await?;
    tx.commit().await?;
    if infra::publish_job(job.id, import.id, &job.object_key) {
        return Ok(());
    }
    // Back to FAILED: a PENDING job nobody queued could never be retried again.
    let mut tx = pool.begin().await?;
    set_job(&mut tx, job.id, VisionJobStatus::Failed, Some(JOB_NEVER_QUEUED)).await?;
    sync_progress(&mut tx, import.id).await?;
    tx.commit().await?;
    Err(unavailable())
}
