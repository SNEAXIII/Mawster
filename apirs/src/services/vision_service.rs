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
use crate::models::vision_model::PredictionRow;
use crate::repositories::vision_repository;
use crate::services::game_account_service::{self, GAME_ACCOUNT_NOT_FOUND, NOT_YOUR_GAME_ACCOUNT};
use crate::services::vision_infra::{self, BUCKET_VISION, import_prefix, screen_key};
use crate::shared::error::{
    ApiError, ApiResult, bad_request, conflict, forbidden, http_error, not_found,
};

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
const IMPORT_ALREADY_PENDING: &str =
    "An import is already awaiting your attention on this game account";

pub use crate::models::vision_model::{Import, Job};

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

fn assert_screen_count(count: usize) -> ApiResult<()> {
    if count == 0 {
        return Err(bad_request("At least one screenshot is required"));
    }
    if count > MAX_SCREENS_PER_IMPORT {
        return Err(bad_request(format!(
            "Too many screenshots: {count} provided, {MAX_SCREENS_PER_IMPORT} allowed"
        )));
    }
    Ok(())
}

fn assert_screen_type(filename: Option<&str>, content_type: Option<&str>) -> ApiResult<()> {
    if content_type.is_some_and(|t| ALLOWED_CONTENT_TYPES.contains(&t)) {
        return Ok(());
    }
    Err(bad_request(format!(
        "Screenshot '{}' has unsupported type '{}'",
        shown(filename),
        shown(content_type)
    )))
}

fn assert_screen_size(filename: Option<&str>, size: i64) -> ApiResult<()> {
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
    VisionJobResponse {
        id: job.id,
        status: job.status,
        error: job.error.clone(),
    }
}

/// A fresh job id and the object key its screenshot goes to.
fn new_job_key(import_id: Uuid) -> (Uuid, String) {
    let id = Uuid::now_v7();
    (id, screen_key(import_id, id))
}

// ─── Loading and ownership ────────────────────────────────────

/// `_get_own_import`: 404 unknown, 403 when its (live) game account is not the caller's.
pub async fn own_import(pool: &PgPool, import_id: Uuid, user_id: Uuid) -> ApiResult<Import> {
    let import = vision_repository::find_import(pool, import_id)
        .await?
        .ok_or_else(|| not_found(VISION_IMPORT_NOT_FOUND))?;
    let account = game_account_service::find(pool, import.game_account_id, false).await?;
    if account.is_none_or(|a| a.user_id != user_id) {
        return Err(forbidden(NOT_YOUR_VISION_IMPORT));
    }
    Ok(import)
}

async fn own_game_account(
    pool: &PgPool,
    game_account_id: Uuid,
    user_id: Uuid,
    not_yours: &str,
) -> ApiResult<()> {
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
    let recent =
        vision_repository::screens_since(pool, user_id, Utc::now() - Duration::hours(1)).await?;
    let requested = i64::try_from(requested).unwrap_or(i64::MAX);
    if recent + requested > MAX_SCREENS_PER_HOUR {
        let remaining = (MAX_SCREENS_PER_HOUR - recent).max(0);
        return Err(http_error(
            StatusCode::TOO_MANY_REQUESTS,
            format!(
                "Too many screenshots in the last hour: {requested} requested, {remaining} left"
            ),
        ));
    }
    Ok(())
}

/// `get_current`: the import still awaiting attention, uploads stuck past their URL TTL aside.
pub async fn current(pool: &PgPool, game_account_id: Uuid) -> sqlx::Result<Option<Import>> {
    let now = Utc::now();
    vision_repository::open_import(
        pool,
        game_account_id,
        now - Duration::days(RETENTION_DAYS),
        now - Duration::seconds(UPLOAD_URL_TTL_SECONDS),
    )
    .await
}

async fn assert_no_pending_import(pool: &PgPool, game_account_id: Uuid) -> ApiResult<()> {
    if let Some(blocking) = current(pool, game_account_id).await? {
        return Err(conflict(format!(
            "{IMPORT_ALREADY_PENDING}: {}",
            blocking.id
        )));
    }
    Ok(())
}

// ─── Multipart upload ─────────────────────────────────────────

pub async fn create_import(
    pool: &PgPool,
    user_id: Uuid,
    game_account_id: Uuid,
    files: Vec<UploadedFile>,
    share_dataset: bool,
) -> ApiResult<Import> {
    own_game_account(
        pool,
        game_account_id,
        user_id,
        "You can only import screenshots into your own game accounts",
    )
    .await?;
    // Quota first: a user blocked by the 409 must still learn they are over quota.
    enforce_screen_quota(pool, user_id, files.len()).await?;
    assert_no_pending_import(pool, game_account_id).await?;

    assert_screen_count(files.len())?;
    for file in &files {
        assert_screen_type(file.filename.as_deref(), file.content_type.as_deref())?;
    }
    let mut transaction = pool.begin().await?;
    let import = vision_repository::insert_import(
        &mut transaction,
        game_account_id,
        VisionImportStatus::Pending,
        files.len(),
        share_dataset,
    )
    .await?;
    let mut jobs = Vec::with_capacity(files.len());
    for file in files {
        let size = i64::try_from(file.data.len()).unwrap_or(i64::MAX);
        if let Err(error) = assert_screen_size(file.filename.as_deref(), size) {
            // Nothing is committed, but the earlier screenshots already sit in the bucket.
            if !jobs.is_empty() {
                vision_infra::delete_prefix(&import_prefix(import.id));
            }
            return Err(error);
        }
        let job = vision_repository::insert_job(
            &mut transaction,
            new_job_key(import.id),
            import.id,
            VisionJobStatus::Pending,
            None,
        )
        .await?;
        vision_infra::put_bytes(
            &job.object_key,
            file.data,
            file.content_type.as_deref().unwrap_or_default(),
        );
        jobs.push(job);
    }
    transaction.commit().await?;

    // The batch is atomic here: a broker failure fails the import and its unpublished tail.
    for (index, job) in jobs.iter().enumerate() {
        if !vision_infra::publish_job(job.id, import.id, &job.object_key) {
            let mut transaction = pool.begin().await?;
            vision_repository::set_import_status(
                &mut *transaction,
                import.id,
                VisionImportStatus::Failed,
            )
            .await?;
            for unpublished in &jobs[index..] {
                vision_repository::set_job(
                    &mut transaction,
                    unpublished.id,
                    VisionJobStatus::Failed,
                    Some(JOB_NEVER_QUEUED),
                )
                .await?;
            }
            transaction.commit().await?;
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

pub async fn init_import(
    pool: &PgPool,
    user_id: Uuid,
    body: &InitRequest,
) -> ApiResult<VisionInitResponse> {
    own_game_account(pool, body.game_account_id, user_id, NOT_YOUR_GAME_ACCOUNT).await?;
    enforce_screen_quota(pool, user_id, body.screens.len()).await?;
    assert_no_pending_import(pool, body.game_account_id).await?;

    assert_screen_count(body.screens.len())?;
    for screen in &body.screens {
        assert_screen_type(Some(&screen.filename), Some(&screen.content_type))?;
        assert_screen_size(Some(&screen.filename), screen.size)?;
    }
    let mut transaction = pool.begin().await?;
    let import = vision_repository::insert_import(
        &mut transaction,
        body.game_account_id,
        VisionImportStatus::AwaitingUpload,
        body.screens.len(),
        body.share_dataset,
    )
    .await?;
    let mut uploads = Vec::with_capacity(body.screens.len());
    for screen in &body.screens {
        let job = vision_repository::insert_job(
            &mut transaction,
            new_job_key(import.id),
            import.id,
            VisionJobStatus::AwaitingUpload,
            Some(&screen.filename),
        )
        .await?;
        uploads.push((job, screen));
    }
    // Committed before signing: a URL whose job row does not exist could never be committed.
    transaction.commit().await?;
    let uploads = uploads
        .into_iter()
        .map(|(job, screen)| VisionUploadTarget {
            job_id: job.id,
            filename: screen.filename.clone(),
            url: vision_infra::presigned_put_url(
                BUCKET_VISION,
                &job.object_key,
                UPLOAD_URL_TTL_SECONDS,
            ),
            content_type: screen.content_type.clone(),
        })
        .collect();
    Ok(VisionInitResponse {
        import_id: import.id,
        expires_in: UPLOAD_URL_TTL_SECONDS,
        uploads,
    })
}

/// `_verify_uploaded`: the stored object is re-measured and sniffed, the declaration is never trusted.
/// The error is the 400's message: `commit_import` stores it on the job instead of raising.
fn verify_uploaded(job: &Job) -> Result<(), String> {
    let filename = job.filename.as_deref().unwrap_or(&job.object_key);
    let Some((size, content_type)) = vision_infra::stat_object(&job.object_key) else {
        return Err(format!("Screenshot '{filename}' was never uploaded"));
    };
    if size > MAX_SCREEN_BYTES {
        return Err(format!(
            "Screenshot '{filename}' is too large ({size} bytes, max {MAX_SCREEN_BYTES})"
        ));
    }
    if !ALLOWED_CONTENT_TYPES.contains(&content_type.as_str()) {
        return Err(format!(
            "Screenshot '{filename}' has unsupported type '{content_type}'"
        ));
    }
    let head = vision_infra::head_bytes(&job.object_key, MAGIC_PREFIX_BYTES);
    let Some(sniffed) = sniff_image_type(&head) else {
        return Err(format!(
            "Screenshot '{filename}' is not a valid PNG, JPEG or WebP image"
        ));
    };
    if sniffed != content_type {
        return Err(format!(
            "Screenshot '{filename}' was uploaded as '{sniffed}' but declared as '{content_type}'"
        ));
    }
    Ok(())
}

/// `_publish_one`: a job the broker refuses is failed, or the import would never finish.
async fn publish_one(pool: &PgPool, import_id: Uuid, job: &Job) -> ApiResult<()> {
    if vision_infra::publish_job(job.id, import_id, &job.object_key) {
        return Ok(());
    }
    let mut transaction = pool.begin().await?;
    vision_repository::set_job(
        &mut transaction,
        job.id,
        VisionJobStatus::Failed,
        Some(JOB_NEVER_QUEUED),
    )
    .await?;
    vision_repository::sync_progress(&mut transaction, import_id).await?;
    transaction.commit().await?;
    Err(unavailable())
}

pub async fn commit_screen(
    pool: &PgPool,
    import: &Import,
    job_id: Uuid,
) -> ApiResult<VisionJobResponse> {
    let mut job = vision_repository::find_job(pool, job_id)
        .await?
        .filter(|j| j.import_id == import.id)
        .ok_or_else(|| not_found(VISION_JOB_NOT_FOUND))?;
    if job.status != VisionJobStatus::AwaitingUpload {
        return Ok(job_response(&job));
    }
    verify_uploaded(&job).map_err(bad_request)?;
    let mut transaction = pool.begin().await?;
    vision_repository::set_job(
        &mut transaction,
        job.id,
        VisionJobStatus::Pending,
        job.error.as_deref(),
    )
    .await?;
    // Only ever upward from AWAITING_UPLOAD: a racing worker result owns the status after that.
    if import.status == VisionImportStatus::AwaitingUpload {
        vision_repository::set_import_status(
            &mut *transaction,
            import.id,
            VisionImportStatus::Pending,
        )
        .await?;
    }
    transaction.commit().await?;
    job.status = VisionJobStatus::Pending;
    publish_one(pool, import.id, &job).await?;
    Ok(job_response(&job))
}

pub async fn commit_import(pool: &PgPool, import: Import) -> ApiResult<Import> {
    if matches!(
        import.status,
        VisionImportStatus::Confirmed | VisionImportStatus::Cancelled
    ) {
        return Ok(import);
    }
    let jobs = vision_repository::jobs_by_creation(pool, import.id).await?;
    let mut leftover: Vec<Job> = jobs
        .into_iter()
        .filter(|j| j.status == VisionJobStatus::AwaitingUpload)
        .collect();

    let mut transaction = pool.begin().await?;
    for job in &mut leftover {
        match verify_uploaded(job) {
            Ok(()) => job.status = VisionJobStatus::Pending,
            Err(message) => {
                job.status = VisionJobStatus::Failed;
                job.error = Some(message);
            }
        }
        vision_repository::set_job(&mut transaction, job.id, job.status, job.error.as_deref())
            .await?;
    }
    let mut import = vision_repository::sync_progress(&mut transaction, import.id).await?;
    transaction.commit().await?;

    // One at a time, after the commit: a broker failure on the third leaves the first two running.
    for job in leftover
        .iter()
        .filter(|j| j.status == VisionJobStatus::Pending)
    {
        publish_one(pool, import.id, job).await?;
    }
    if let Some(fresh) = vision_repository::find_import(pool, import.id).await? {
        import = fresh;
    }
    Ok(import)
}

// ─── Reads ────────────────────────────────────────────────────

pub async fn detail(pool: &PgPool, import: &Import) -> ApiResult<VisionImportDetailResponse> {
    let jobs = vision_repository::jobs_by_storage(pool, import.id).await?;
    Ok(VisionImportDetailResponse {
        import: import_response(import),
        jobs: jobs.iter().map(job_response).collect(),
    })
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

pub async fn current_response(
    pool: &PgPool,
    user_id: Uuid,
    game_account_id: Uuid,
) -> ApiResult<Option<CurrentVisionImportResponse>> {
    own_game_account(pool, game_account_id, user_id, NOT_YOUR_GAME_ACCOUNT).await?;
    let Some(import) = current(pool, game_account_id).await? else {
        return Ok(None);
    };
    let predictions = vision_repository::prediction_count(pool, import.id).await?;
    Ok(Some(CurrentVisionImportResponse {
        id: import.id,
        status: import.status,
        screens_total: import.screens_total,
        screens_done: import.screens_done,
        created_at: import.created_at,
        predictions_count: predictions,
    }))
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
        Some(VisionPreview {
            left: self.preview_left,
            right: self.preview_right,
            top: self.preview_top,
            bottom: self.preview_bottom,
        })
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

pub async fn predictions(pool: &PgPool, import: &Import) -> ApiResult<VisionPredictionsResponse> {
    let jobs = vision_repository::job_keys(pool, import.id).await?;
    let ids: Vec<Uuid> = jobs.iter().map(|j| j.id).collect();
    let mut rows = vision_repository::predictions_of_jobs(pool, &ids).await?;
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
        .filter(|j| j.status == VisionJobStatus::Done)
        .map(|j| {
            (
                j.id,
                vision_infra::presigned_get_url(
                    BUCKET_VISION,
                    &j.object_key,
                    SCREEN_URL_TTL_SECONDS,
                ),
            )
        })
        .collect();
    Ok(VisionPredictionsResponse {
        import_id: import.id,
        predictions,
        screens,
    })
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
    [
        row.champion_name.clone(),
        row.rarity.clone(),
        row.signature.to_string(),
        row.ascension.to_string(),
    ]
}

/// `VisionCorrectionService.record`: one row per changed field; a prediction outside the import is skipped.
async fn record_corrections(
    conn: &mut PgConnection,
    import_id: Uuid,
    rows: &[ConfirmedRow],
) -> sqlx::Result<()> {
    let predictions = vision_repository::predictions_of_import(&mut *conn, import_id).await?;
    for row in rows {
        let Some(prediction) = row
            .prediction_id
            .and_then(|id| predictions.iter().find(|p| p.id == id))
        else {
            continue;
        };
        for ((field, predicted), confirmed) in predicted_fields(prediction)
            .into_iter()
            .zip(confirmed_fields(row))
        {
            if predicted.as_deref() == Some(confirmed.as_str()) {
                continue;
            }
            vision_repository::insert_correction(
                &mut *conn,
                import_id,
                prediction.id,
                field,
                predicted,
                confirmed,
            )
            .await?;
        }
    }
    Ok(())
}

/// `VisionDatasetService.archive`: one sample JSON per row, the screenshot copied once per job.
async fn archive(pool: &PgPool, import_id: Uuid, rows: &[ConfirmedRow]) -> ApiResult<i64> {
    let prefix = format!("samples/{import_id}/");
    // ponytail: unlike the corrections, a prediction of another import is accepted here, as in Python.
    let prediction_ids: Vec<Uuid> = rows.iter().filter_map(|row| row.prediction_id).collect();
    let predictions = vision_repository::predictions(pool, &prediction_ids).await?;
    let job_ids: Vec<Uuid> = predictions
        .iter()
        .map(|prediction| prediction.job_id)
        .collect();
    let jobs = vision_repository::jobs(pool, &job_ids).await?;

    let mut copied: Vec<(Uuid, String)> = Vec::new();
    for (index, row) in rows.iter().enumerate() {
        let prediction = predictions
            .iter()
            .find(|prediction| Some(prediction.id) == row.prediction_id);
        let job =
            prediction.and_then(|prediction| jobs.iter().find(|job| job.id == prediction.job_id));
        let mut screen = String::new();
        if let Some(job) = job {
            if let Some((_, key)) = copied.iter().find(|(id, _)| *id == job.id) {
                screen.clone_from(key);
            } else {
                screen = format!("{prefix}{}.png", job.id);
                vision_infra::copy_object(&job.object_key, &screen).ok_or_else(|| {
                    anyhow::anyhow!("dataset copy of a missing object {}", job.object_key)
                })?;
                copied.push((job.id, screen.clone()));
            }
        }
        let payload = json!({
            "prediction": prediction.map(|p| json!({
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
        vision_infra::put_bytes(
            &format!("{prefix}{index}.json"),
            payload.to_string().into_bytes(),
            "application/json",
        );
    }
    Ok(i64::try_from(rows.len()).unwrap_or(i64::MAX))
}

pub async fn confirm(pool: &PgPool, import: &Import, body: &ConfirmRequest) -> ApiResult<i64> {
    // Idempotent: a retried confirm archives nothing twice.
    if import.status == VisionImportStatus::Confirmed {
        return Ok(0);
    }
    // The review-screen opt-in is authoritative over the upload's.
    // Before the transaction: it copies screenshots, and a retry writes the same keys again.
    let archived = if body.share_dataset {
        archive(pool, import.id, &body.rows).await?
    } else {
        0
    };
    let mut transaction = pool.begin().await?;
    record_corrections(&mut transaction, import.id, &body.rows).await?;
    vision_repository::confirm(&mut *transaction, import.id, body.share_dataset).await?;
    transaction.commit().await?;
    Ok(archived)
}

/// Cancel keeps the row (the hourly quota counts its jobs) and purges the objects.
pub async fn cancel(pool: &PgPool, import: &Import) -> ApiResult<()> {
    vision_repository::set_import_status(pool, import.id, VisionImportStatus::Cancelled).await?;
    vision_infra::delete_prefix(&import_prefix(import.id));
    Ok(())
}

pub async fn retry_job(pool: &PgPool, user_id: Uuid, job_id: Uuid) -> ApiResult<()> {
    let job = vision_repository::find_job(pool, job_id)
        .await?
        .ok_or_else(|| not_found(VISION_JOB_NOT_FOUND))?;
    let import = own_import(pool, job.import_id, user_id).await?;
    if job.status != VisionJobStatus::Failed {
        return Err(conflict(JOB_NOT_RETRYABLE));
    }
    let mut transaction = pool.begin().await?;
    vision_repository::set_job(&mut transaction, job.id, VisionJobStatus::Pending, None).await?;
    vision_repository::sync_progress(&mut transaction, import.id).await?;
    transaction.commit().await?;
    if vision_infra::publish_job(job.id, import.id, &job.object_key) {
        return Ok(());
    }
    // Back to FAILED: a PENDING job nobody queued could never be retried again.
    let mut transaction = pool.begin().await?;
    vision_repository::set_job(
        &mut transaction,
        job.id,
        VisionJobStatus::Failed,
        Some(JOB_NEVER_QUEUED),
    )
    .await?;
    vision_repository::sync_progress(&mut transaction, import.id).await?;
    transaction.commit().await?;
    Err(unavailable())
}
