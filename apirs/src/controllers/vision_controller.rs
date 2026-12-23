//! `/vision/*`: the AI roster import, plus its `/dev/vision/*` test seams.

use axum::body::Bytes;
use axum::extract::{DefaultBodyLimit, Multipart, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::Deserialize;
use serde_json::{Value, json};
use utoipa::ToSchema;
use utoipa_axum::router::{OpenApiRouter, UtoipaMethodRouterExt};
use utoipa_axum::routes;
use uuid::Uuid;
use validator::Validate;

use crate::extractors::current_user_extractor::CurrentUser;
use crate::services::vision_infra;
use crate::services::vision_service::{
    self as service, ConfirmRequest, CurrentQuery, CurrentVisionImportResponse, InitRequest, MAX_SCREEN_BYTES,
    MAX_SCREENS_PER_IMPORT, UploadedFile, VISION_DISABLED, VisionImportDetailResponse, VisionImportResponse,
    VisionInitResponse, VisionJobResponse, VisionPredictionsResponse,
};
use crate::shared::error::{ApiError, ApiResult, http_error};
use crate::shared::extract::{self, Path, Query, py_bool};
use crate::shared::openapi::{ErrorResponse, Tagged, ValidationErrorResponse};
use crate::state::AppState;

const TAG: &str = "Vision";
const DEV_TAG: &str = "Dev";

pub fn router() -> OpenApiRouter<AppState> {
    let body_limit = DefaultBodyLimit::max(MAX_SCREEN_BYTES * MAX_SCREENS_PER_IMPORT + 1024 * 1024);
    OpenApiRouter::new()
        .routes(routes!(create).layer(body_limit))
        .routes(routes!(init))
        .routes(routes!(current))
        .routes(routes!(detail, cancel))
        .routes(routes!(commit))
        .routes(routes!(commit_screen))
        .routes(routes!(predictions))
        .routes(routes!(confirm))
        .routes(routes!(retry))
        .tagged(TAG)
}

/// What the Python test fakes exposed in-process; mounted in dev only.
pub fn dev_router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(dev_objects, dev_put_object))
        .routes(routes!(dev_published, dev_clear_published))
        .routes(routes!(dev_fail_next))
        .routes(routes!(dev_reset))
        .tagged(DEV_TAG)
}

/// `_require_vision_enabled`, checked after authentication as FastAPI's router dependencies are.
// ponytail: only the in-memory backend exists, so vision is on in dev and a 503 everywhere else.
fn require_enabled(state: &AppState) -> ApiResult<()> {
    if state.config.environment.is_dev() {
        return Ok(());
    }
    Err(http_error(StatusCode::SERVICE_UNAVAILABLE, VISION_DISABLED))
}

fn form_error(field: &str, kind: &str, message: &str) -> ApiError {
    let mut errors = serde_json::Map::new();
    errors.insert(field.to_owned(), json!({ "type": kind, "message": message }));
    ApiError::Invalid(errors)
}

fn multipart_error(error: &axum::extract::multipart::MultipartError) -> ApiError {
    form_error("body", "value_error", &error.body_text())
}

/// The multipart form of `POST /vision/imports`, for the documentation only.
#[derive(ToSchema)]
#[allow(dead_code)]
struct VisionImportForm {
    game_account_id: Uuid,
    /// PNG, JPEG or WebP screenshots, 8 MiB each at most.
    #[schema(value_type = Vec<String>, format = Binary)]
    files: Vec<Vec<u8>>,
    #[schema(default = false)]
    share_dataset: bool,
}

/// The multipart form: `game_account_id`, `files[]`, `share_dataset`.
async fn read_form(mut form: Multipart) -> ApiResult<(Uuid, Vec<UploadedFile>, bool)> {
    let (mut account, mut files, mut share) = (None, Vec::new(), false);
    while let Some(field) = form.next_field().await.map_err(|e| multipart_error(&e))? {
        match field.name().unwrap_or_default() {
            "game_account_id" => {
                let text = field.text().await.map_err(|e| multipart_error(&e))?;
                account = Some(
                    Uuid::parse_str(text.trim())
                        .map_err(|_| form_error("game_account_id", "uuid_parsing", "Input should be a valid UUID"))?,
                );
            }
            "share_dataset" => {
                let text = field.text().await.map_err(|e| multipart_error(&e))?;
                share = py_bool::parse(text.trim())
                    .ok_or_else(|| form_error("share_dataset", "bool_parsing", "Input should be a valid boolean"))?;
            }
            "files" => {
                let filename = field.file_name().map(str::to_owned);
                let content_type = field.content_type().map(str::to_owned);
                let data = field.bytes().await.map_err(|e| multipart_error(&e))?.to_vec();
                files.push(UploadedFile { filename, content_type, data });
            }
            _ => {}
        }
    }
    let account = account.ok_or_else(|| form_error("game_account_id", "missing", "Field required"))?;
    if files.is_empty() {
        return Err(form_error("files", "missing", "Field required"));
    }
    Ok((account, files, share))
}

/// Upload the screenshots through the API in one go, and queue them.
#[utoipa::path(
    post,
    path = "/vision/imports",
    request_body(content = VisionImportForm, content_type = "multipart/form-data"),
    responses(
        (status = 201, description = "Import queued", body = VisionImportResponse),
        (status = 400, description = "No, too many, too large or unsupported screenshots", body = ErrorResponse),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Not the caller's account", body = ErrorResponse),
        (status = 404, description = "Unknown account", body = ErrorResponse),
        (status = 409, description = "Another import awaits the caller on this account", body = ErrorResponse),
        (status = 422, description = "Invalid form", body = ValidationErrorResponse),
        (status = 429, description = "Hourly screenshot quota exceeded", body = ErrorResponse),
        (status = 503, description = "Vision disabled, or the broker refused the jobs", body = ErrorResponse),
    ),
)]
async fn create(CurrentUser(u): CurrentUser, State(s): State<AppState>, form: Multipart) -> ApiResult<Response> {
    require_enabled(&s)?;
    let (account, files, share) = read_form(form).await?;
    let import = service::create_import(&s.pool, u.id, account, files, share).await?;
    Ok((StatusCode::CREATED, Json(service::import_response(&import))).into_response())
}

/// Phase 1 of a direct upload: one presigned PUT URL per declared screenshot.
#[utoipa::path(
    post,
    path = "/vision/imports/init",
    request_body = InitRequest,
    responses(
        (status = 201, description = "Upload targets", body = VisionInitResponse),
        (status = 400, description = "No, too many, too large or unsupported screenshots", body = ErrorResponse),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Not the caller's account", body = ErrorResponse),
        (status = 404, description = "Unknown account", body = ErrorResponse),
        (status = 409, description = "Another import awaits the caller on this account", body = ErrorResponse),
        (status = 422, description = "Invalid body", body = ValidationErrorResponse),
        (status = 429, description = "Hourly screenshot quota exceeded", body = ErrorResponse),
        (status = 503, description = "Vision disabled", body = ErrorResponse),
    ),
)]
async fn init(
    CurrentUser(u): CurrentUser,
    State(s): State<AppState>,
    extract::Json(body): extract::Json<InitRequest>,
) -> ApiResult<(StatusCode, Json<VisionInitResponse>)> {
    require_enabled(&s)?;
    Ok((StatusCode::CREATED, Json(service::init_import(&s.pool, u.id, &body).await?)))
}

/// Phase 2, per screenshot: verify what landed in the bucket and queue it. Idempotent.
#[utoipa::path(
    post,
    path = "/vision/imports/{import_id}/screens/{job_id}/commit",
    params(("import_id" = Uuid, Path), ("job_id" = Uuid, Path)),
    responses(
        (status = 200, description = "The job", body = VisionJobResponse),
        (status = 400, description = "Never uploaded, too large, or not the declared image type", body = ErrorResponse),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Not the caller's import", body = ErrorResponse),
        (status = 404, description = "Unknown import or job", body = ErrorResponse),
        (status = 503, description = "Vision disabled, or the broker refused the job", body = ErrorResponse),
    ),
)]
async fn commit_screen(
    CurrentUser(u): CurrentUser,
    State(s): State<AppState>,
    Path((import_id, job_id)): Path<(Uuid, Uuid)>,
) -> ApiResult<Json<VisionJobResponse>> {
    require_enabled(&s)?;
    let import = service::own_import(&s.pool, import_id, u.id).await?;
    Ok(Json(service::commit_screen(&s.pool, &import, job_id).await?))
}

/// Phase 2, whole batch: a screenshot that fails verification fails its job, not the call.
#[utoipa::path(
    post,
    path = "/vision/imports/{import_id}/commit",
    params(("import_id" = Uuid, Path)),
    responses(
        (status = 200, description = "The import", body = VisionImportResponse),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Not the caller's import", body = ErrorResponse),
        (status = 404, description = "Unknown import", body = ErrorResponse),
        (status = 503, description = "Vision disabled, or the broker refused the jobs", body = ErrorResponse),
    ),
)]
async fn commit(
    CurrentUser(u): CurrentUser,
    State(s): State<AppState>,
    Path(import_id): Path<Uuid>,
) -> ApiResult<Json<VisionImportResponse>> {
    require_enabled(&s)?;
    let import = service::own_import(&s.pool, import_id, u.id).await?;
    Ok(Json(service::import_response(&service::commit_import(&s.pool, import).await?)))
}

/// The import awaiting the caller on this account, if any.
#[utoipa::path(
    get,
    path = "/vision/imports/current",
    params(CurrentQuery),
    responses(
        (status = 200, description = "The open import", body = CurrentVisionImportResponse),
        (status = 204, description = "No open import"),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Not the caller's account", body = ErrorResponse),
        (status = 404, description = "Unknown account", body = ErrorResponse),
        (status = 422, description = "Invalid query", body = ValidationErrorResponse),
        (status = 503, description = "Vision disabled", body = ErrorResponse),
    ),
)]
async fn current(CurrentUser(u): CurrentUser, State(s): State<AppState>, Query(q): Query<CurrentQuery>) -> ApiResult<Response> {
    require_enabled(&s)?;
    let body = service::current_response(&s.pool, u.id, q.game_account_id).await?;
    Ok(body.map_or_else(|| StatusCode::NO_CONTENT.into_response(), |body| Json(body).into_response()))
}

#[utoipa::path(
    get,
    path = "/vision/imports/{import_id}",
    params(("import_id" = Uuid, Path)),
    responses(
        (status = 200, description = "The import and its jobs", body = VisionImportDetailResponse),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Not the caller's import", body = ErrorResponse),
        (status = 404, description = "Unknown import", body = ErrorResponse),
        (status = 503, description = "Vision disabled", body = ErrorResponse),
    ),
)]
async fn detail(
    CurrentUser(u): CurrentUser,
    State(s): State<AppState>,
    Path(import_id): Path<Uuid>,
) -> ApiResult<Json<VisionImportDetailResponse>> {
    require_enabled(&s)?;
    let import = service::own_import(&s.pool, import_id, u.id).await?;
    Ok(Json(service::detail(&s.pool, &import).await?))
}

/// What the model read, with links to the finished screenshots.
#[utoipa::path(
    get,
    path = "/vision/imports/{import_id}/predictions",
    params(("import_id" = Uuid, Path)),
    responses(
        (status = 200, description = "Predictions", body = VisionPredictionsResponse),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Not the caller's import", body = ErrorResponse),
        (status = 404, description = "Unknown import", body = ErrorResponse),
        (status = 503, description = "Vision disabled", body = ErrorResponse),
    ),
)]
async fn predictions(
    CurrentUser(u): CurrentUser,
    State(s): State<AppState>,
    Path(import_id): Path<Uuid>,
) -> ApiResult<Json<VisionPredictionsResponse>> {
    require_enabled(&s)?;
    let import = service::own_import(&s.pool, import_id, u.id).await?;
    Ok(Json(service::predictions(&s.pool, &import).await?))
}

/// Close the import with the rows the player kept; shared imports feed the dataset.
#[utoipa::path(
    post,
    path = "/vision/imports/{import_id}/confirm",
    params(("import_id" = Uuid, Path)),
    request_body = ConfirmRequest,
    responses(
        (status = 200, description = "Samples archived for the dataset", body = ConfirmResponse),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Not the caller's import", body = ErrorResponse),
        (status = 404, description = "Unknown import", body = ErrorResponse),
        (status = 422, description = "Invalid body", body = ValidationErrorResponse),
        (status = 503, description = "Vision disabled", body = ErrorResponse),
    ),
)]
async fn confirm(
    CurrentUser(u): CurrentUser,
    State(s): State<AppState>,
    Path(import_id): Path<Uuid>,
    extract::Json(body): extract::Json<ConfirmRequest>,
) -> ApiResult<Json<ConfirmResponse>> {
    require_enabled(&s)?;
    let import = service::own_import(&s.pool, import_id, u.id).await?;
    Ok(Json(ConfirmResponse { samples_archived: service::confirm(&s.pool, &import, &body).await? }))
}

#[derive(Debug, serde::Serialize, ToSchema)]
#[schema(as = VisionConfirmResponse)]
struct ConfirmResponse {
    samples_archived: i64,
}

/// Cancel the import and delete its screenshots.
#[utoipa::path(
    delete,
    path = "/vision/imports/{import_id}",
    params(("import_id" = Uuid, Path)),
    responses(
        (status = 204, description = "Import cancelled"),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Not the caller's import", body = ErrorResponse),
        (status = 404, description = "Unknown import", body = ErrorResponse),
        (status = 503, description = "Vision disabled", body = ErrorResponse),
    ),
)]
async fn cancel(CurrentUser(u): CurrentUser, State(s): State<AppState>, Path(import_id): Path<Uuid>) -> ApiResult<StatusCode> {
    require_enabled(&s)?;
    let import = service::own_import(&s.pool, import_id, u.id).await?;
    service::cancel(&s.pool, &import).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Queue a failed screenshot again.
#[utoipa::path(
    post,
    path = "/vision/jobs/{job_id}/retry",
    params(("job_id" = Uuid, Path)),
    responses(
        (status = 202, description = "Queued again; the body is `null`"),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Not the caller's import", body = ErrorResponse),
        (status = 404, description = "Unknown job", body = ErrorResponse),
        (status = 409, description = "Job not failed", body = ErrorResponse),
        (status = 503, description = "Vision disabled, or the broker refused the job", body = ErrorResponse),
    ),
)]
async fn retry(CurrentUser(u): CurrentUser, State(s): State<AppState>, Path(job_id): Path<Uuid>) -> ApiResult<Response> {
    require_enabled(&s)?;
    service::retry_job(&s.pool, u.id, job_id).await?;
    Ok((StatusCode::ACCEPTED, Json(Value::Null)).into_response())
}

// ─── /dev/vision/*: what the Python fakes exposed in-process ───

/// Stored objects, key → content type.
#[utoipa::path(
    get,
    path = "/dev/vision/objects",
    security(()),
    responses((status = 200, description = "Objects", body = std::collections::BTreeMap<String, String>)),
)]
async fn dev_objects() -> Json<Value> {
    let infra = vision_infra::infra();
    Json(Value::Object(infra.objects.iter().map(|(k, o)| (k.clone(), json!(o.content_type))).collect()))
}

#[derive(Debug, Deserialize, Validate, utoipa::IntoParams)]
struct ObjectKey {
    key: String,
}

/// The browser's PUT against a presigned URL: bytes land without the API seeing them.
#[utoipa::path(
    put,
    path = "/dev/vision/objects",
    security(()),
    params(ObjectKey),
    request_body(content = Vec<u8>, content_type = "application/octet-stream"),
    responses((status = 204, description = "Stored")),
)]
async fn dev_put_object(Query(q): Query<ObjectKey>, headers: HeaderMap, body: Bytes) -> StatusCode {
    let content_type = headers.get(http::header::CONTENT_TYPE).and_then(|v| v.to_str().ok()).unwrap_or("image/png");
    vision_infra::put_bytes(&q.key, body.to_vec(), content_type);
    StatusCode::NO_CONTENT
}

/// Jobs handed to the (recording) broker.
#[utoipa::path(
    get,
    path = "/dev/vision/published",
    security(()),
    responses((status = 200, description = "Published jobs", body = Vec<Object>)),
)]
async fn dev_published() -> Json<Vec<Value>> {
    Json(vision_infra::infra().published.clone())
}

#[utoipa::path(
    delete,
    path = "/dev/vision/published",
    security(()),
    responses((status = 204, description = "Cleared")),
)]
async fn dev_clear_published() -> StatusCode {
    vision_infra::infra().published.clear();
    StatusCode::NO_CONTENT
}

/// Make the broker refuse the next publish.
#[utoipa::path(
    post,
    path = "/dev/vision/fail-next",
    security(()),
    responses((status = 204, description = "Armed")),
)]
async fn dev_fail_next() -> StatusCode {
    vision_infra::infra().fail_next = true;
    StatusCode::NO_CONTENT
}

/// Empty the storage and the broker.
#[utoipa::path(
    post,
    path = "/dev/vision/reset",
    security(()),
    responses((status = 204, description = "Reset")),
)]
async fn dev_reset() -> StatusCode {
    *vision_infra::infra() = vision_infra::Infra::default();
    StatusCode::NO_CONTENT
}
