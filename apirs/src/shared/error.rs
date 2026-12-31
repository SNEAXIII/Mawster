//! The single place that knows how a failure becomes an HTTP response.
//!
//! Domains raise their own error enums and convert into `ApiError` at the edge.

use axum::Json;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use serde_json::json;
use validator::ValidationErrors;

#[derive(Debug, thiserror::Error)]
pub enum ApiError {
    /// Not authenticated, or authenticated as an account that may not be used.
    #[error("{0}")]
    Unauthorized(String),

    /// The request is well-formed but breaks a business rule.
    #[error("{0}")]
    BadRequest(String),

    /// Authenticated, but this account may not do that.
    #[error("{0}")]
    Forbidden(String),

    /// The addressed thing does not exist.
    #[error("{0}")]
    NotFound(String),

    /// The request conflicts with the current state (a taken login, …).
    #[error("{0}")]
    Conflict(String),

    /// The token_payload did not pass field validation.
    #[error("validation failed")]
    Validation(#[from] ValidationErrors),

    /// The body could not be parsed at all.
    #[error("{0}")]
    UnprocessableBody(String),

    /// A path, query or body that does not parse: the `errors` map, already shaped.
    #[error("invalid request")]
    Invalid(serde_json::Map<String, serde_json::Value>),

    /// Any other status, with a `detail` already shaped.
    #[error("{0}: {1}")]
    Detail(StatusCode, serde_json::Value),

    #[error(transparent)]
    Database(#[from] sqlx::Error),

    #[error(transparent)]
    Internal(#[from] anyhow::Error),
}

/// `api/`'s handlers: an `HTTPException` answers `{"message": detail}`, a validation failure
/// `{"message": VALIDATION_ERROR, "errors": {field: {type, message}}}`, a crash a bare 500.
impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        match self.into_parts() {
            Rendered::Message(status, detail) => {
                (status, Json(json!({ "message": detail }))).into_response()
            }
            Rendered::Validation(errors) => (
                StatusCode::UNPROCESSABLE_ENTITY,
                Json(json!({ "message": VALIDATION_ERROR, "errors": errors })),
            )
                .into_response(),
            Rendered::Crash => {
                (StatusCode::INTERNAL_SERVER_ERROR, "Internal Server Error").into_response()
            }
        }
    }
}

pub const VALIDATION_ERROR: &str = "Erreur lors de la validation";

enum Rendered {
    Message(StatusCode, serde_json::Value),
    Validation(serde_json::Map<String, serde_json::Value>),
    Crash,
}

impl ApiError {
    fn into_parts(self) -> Rendered {
        match self {
            Self::Unauthorized(message) => {
                Rendered::Message(StatusCode::UNAUTHORIZED, json!(message))
            }
            Self::BadRequest(message) => Rendered::Message(StatusCode::BAD_REQUEST, json!(message)),
            Self::Forbidden(message) => Rendered::Message(StatusCode::FORBIDDEN, json!(message)),
            Self::NotFound(message) => Rendered::Message(StatusCode::NOT_FOUND, json!(message)),
            Self::Conflict(message) => Rendered::Message(StatusCode::CONFLICT, json!(message)),
            Self::UnprocessableBody(message) => {
                Rendered::Message(StatusCode::UNPROCESSABLE_ENTITY, json!(message))
            }
            Self::Detail(status, detail) => Rendered::Message(status, detail),
            Self::Validation(errors) => Rendered::Validation(validation_details(&errors)),
            Self::Invalid(errors) => Rendered::Validation(errors),
            // Nothing the caller can act on: log the cause, never leak SQL.
            Self::Database(error) => {
                tracing::error!(error = %error, "database error");
                Rendered::Crash
            }
            Self::Internal(error) => {
                tracing::error!(error = ?error, "internal error");
                Rendered::Crash
            }
        }
    }
}

/// `{field: {"type": ..., "message": ...}}`, keyed by the last element of Pydantic's `loc`.
fn validation_details(errors: &ValidationErrors) -> serde_json::Map<String, serde_json::Value> {
    let mut out = serde_json::Map::new();
    collect(errors, &mut out);
    out
}

fn collect(errors: &ValidationErrors, out: &mut serde_json::Map<String, serde_json::Value>) {
    use validator::ValidationErrorsKind;
    for (field, kind) in errors.errors() {
        match kind {
            ValidationErrorsKind::Field(field_errors) => {
                for error in field_errors {
                    let message = error
                        .message
                        .as_ref()
                        .map_or_else(|| error.code.to_string(), ToString::to_string);
                    out.insert(
                        field.to_string(),
                        json!({ "type": error.code, "message": message }),
                    );
                }
            }
            ValidationErrorsKind::Struct(inner) => collect(inner, out),
            ValidationErrorsKind::List(items) => {
                for inner in items.values() {
                    collect(inner, out);
                }
            }
        }
    }
}

pub type ApiResult<T> = Result<T, ApiError>;

/// `raise HTTPException(status_code=..., detail=...)`, for the statuses the variants do not name.
pub fn http_error(status: StatusCode, detail: impl Into<String>) -> ApiError {
    ApiError::Detail(status, serde_json::Value::String(detail.into()))
}

pub fn not_found(detail: impl Into<String>) -> ApiError {
    ApiError::NotFound(detail.into())
}

pub fn forbidden(detail: impl Into<String>) -> ApiError {
    ApiError::Forbidden(detail.into())
}

pub fn bad_request(detail: impl Into<String>) -> ApiError {
    ApiError::BadRequest(detail.into())
}

pub fn conflict(detail: impl Into<String>) -> ApiError {
    ApiError::Conflict(detail.into())
}

pub fn unprocessable(detail: impl Into<String>) -> ApiError {
    ApiError::UnprocessableBody(detail.into())
}
