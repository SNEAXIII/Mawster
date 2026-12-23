//! `/vision/*`: the AI roster import, plus its `/dev/vision/*` test seams.

use axum::body::Bytes;
use axum::extract::{DefaultBodyLimit, Multipart, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{Value, json};
use uuid::Uuid;
use validator::Validate;

use crate::extractors::current_user_extractor::CurrentUser;
use crate::services::vision_infra;
use crate::services::vision_service::{
    self as service, ConfirmRequest, CurrentQuery, InitRequest, MAX_SCREEN_BYTES, MAX_SCREENS_PER_IMPORT, UploadedFile,
    VISION_DISABLED,
};
use crate::shared::error::{ApiError, ApiResult, http_error};
use crate::shared::extract::{self, Path, Query, py_bool};
use crate::state::AppState;

pub fn router(dev: bool) -> Router<AppState> {
    let router = Router::new()
        .route(
            "/vision/imports",
            post(create).layer(DefaultBodyLimit::max(MAX_SCREEN_BYTES * MAX_SCREENS_PER_IMPORT + 1024 * 1024)),
        )
        .route("/vision/imports/init", post(init))
        .route("/vision/imports/current", get(current))
        .route("/vision/imports/{import_id}", get(detail).delete(cancel))
        .route("/vision/imports/{import_id}/commit", post(commit))
        .route("/vision/imports/{import_id}/screens/{job_id}/commit", post(commit_screen))
        .route("/vision/imports/{import_id}/predictions", get(predictions))
        .route("/vision/imports/{import_id}/confirm", post(confirm))
        .route("/vision/jobs/{job_id}/retry", post(retry));
    if !dev {
        return router;
    }
    router
        .route("/dev/vision/objects", get(dev_objects).put(dev_put_object))
        .route("/dev/vision/published", get(dev_published).delete(dev_clear_published))
        .route("/dev/vision/fail-next", post(dev_fail_next))
        .route("/dev/vision/reset", post(dev_reset))
}

/// `_require_vision_enabled`, checked after authentication as FastAPI's router dependencies are.
// ponytail: only the in-memory backend exists, so vision is on in dev and a 503 everywhere else.
fn require_enabled(state: &AppState) -> ApiResult<()> {
    if state.config.environment.is_dev() {
        return Ok(());
    }
    Err(http_error(StatusCode::SERVICE_UNAVAILABLE, VISION_DISABLED))
}

type JsonResult = ApiResult<Json<Value>>;

fn form_error(field: &str, kind: &str, message: &str) -> ApiError {
    let mut errors = serde_json::Map::new();
    errors.insert(field.to_owned(), json!({ "type": kind, "message": message }));
    ApiError::Invalid(errors)
}

fn multipart_error(error: &axum::extract::multipart::MultipartError) -> ApiError {
    form_error("body", "value_error", &error.body_text())
}

/// The multipart form of `create_vision_import`: `game_account_id`, `files[]`, `share_dataset`.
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

async fn create(CurrentUser(u): CurrentUser, State(s): State<AppState>, form: Multipart) -> ApiResult<Response> {
    require_enabled(&s)?;
    let (account, files, share) = read_form(form).await?;
    let import = service::create_import(&s.pool, u.id, account, files, share).await?;
    Ok((StatusCode::CREATED, Json(service::import_response(&import))).into_response())
}

async fn init(CurrentUser(u): CurrentUser, State(s): State<AppState>, extract::Json(body): extract::Json<InitRequest>) -> ApiResult<Response> {
    require_enabled(&s)?;
    Ok((StatusCode::CREATED, Json(service::init_import(&s.pool, u.id, &body).await?)).into_response())
}

async fn commit_screen(CurrentUser(u): CurrentUser, State(s): State<AppState>, Path((import_id, job_id)): Path<(Uuid, Uuid)>) -> JsonResult {
    require_enabled(&s)?;
    let import = service::own_import(&s.pool, import_id, u.id).await?;
    Ok(Json(service::commit_screen(&s.pool, &import, job_id).await?))
}

async fn commit(CurrentUser(u): CurrentUser, State(s): State<AppState>, Path(import_id): Path<Uuid>) -> JsonResult {
    require_enabled(&s)?;
    let import = service::own_import(&s.pool, import_id, u.id).await?;
    Ok(Json(service::import_response(&service::commit_import(&s.pool, import).await?)))
}

async fn current(CurrentUser(u): CurrentUser, State(s): State<AppState>, Query(q): Query<CurrentQuery>) -> ApiResult<Response> {
    require_enabled(&s)?;
    let body = service::current_response(&s.pool, u.id, q.game_account_id).await?;
    Ok(body.map_or_else(|| StatusCode::NO_CONTENT.into_response(), |body| Json(body).into_response()))
}

async fn detail(CurrentUser(u): CurrentUser, State(s): State<AppState>, Path(import_id): Path<Uuid>) -> JsonResult {
    require_enabled(&s)?;
    let import = service::own_import(&s.pool, import_id, u.id).await?;
    Ok(Json(service::detail(&s.pool, &import).await?))
}

async fn predictions(CurrentUser(u): CurrentUser, State(s): State<AppState>, Path(import_id): Path<Uuid>) -> JsonResult {
    require_enabled(&s)?;
    let import = service::own_import(&s.pool, import_id, u.id).await?;
    Ok(Json(service::predictions(&s.pool, &import).await?))
}

async fn confirm(
    CurrentUser(u): CurrentUser,
    State(s): State<AppState>,
    Path(import_id): Path<Uuid>,
    extract::Json(body): extract::Json<ConfirmRequest>,
) -> JsonResult {
    require_enabled(&s)?;
    let import = service::own_import(&s.pool, import_id, u.id).await?;
    Ok(Json(json!({ "samples_archived": service::confirm(&s.pool, &import, &body).await? })))
}

async fn cancel(CurrentUser(u): CurrentUser, State(s): State<AppState>, Path(import_id): Path<Uuid>) -> ApiResult<StatusCode> {
    require_enabled(&s)?;
    let import = service::own_import(&s.pool, import_id, u.id).await?;
    service::cancel(&s.pool, &import).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn retry(CurrentUser(u): CurrentUser, State(s): State<AppState>, Path(job_id): Path<Uuid>) -> ApiResult<Response> {
    require_enabled(&s)?;
    service::retry_job(&s.pool, u.id, job_id).await?;
    Ok((StatusCode::ACCEPTED, Json(Value::Null)).into_response())
}

// ─── /dev/vision/*: what the Python fakes exposed in-process ───

async fn dev_objects() -> Json<Value> {
    let infra = vision_infra::infra();
    Json(Value::Object(infra.objects.iter().map(|(k, o)| (k.clone(), json!(o.content_type))).collect()))
}

#[derive(Debug, Deserialize, Validate)]
struct ObjectKey {
    key: String,
}

/// The browser's PUT against a presigned URL: bytes land without the API seeing them.
async fn dev_put_object(Query(q): Query<ObjectKey>, headers: HeaderMap, body: Bytes) -> StatusCode {
    let content_type = headers.get(http::header::CONTENT_TYPE).and_then(|v| v.to_str().ok()).unwrap_or("image/png");
    vision_infra::put_bytes(&q.key, body.to_vec(), content_type);
    StatusCode::NO_CONTENT
}

async fn dev_published() -> Json<Vec<Value>> {
    Json(vision_infra::infra().published.clone())
}

async fn dev_clear_published() -> StatusCode {
    vision_infra::infra().published.clear();
    StatusCode::NO_CONTENT
}

async fn dev_fail_next() -> StatusCode {
    vision_infra::infra().fail_next = true;
    StatusCode::NO_CONTENT
}

async fn dev_reset() -> StatusCode {
    *vision_infra::infra() = vision_infra::Infra::default();
    StatusCode::NO_CONTENT
}
