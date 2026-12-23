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

    /// Any other status, with a `detail` already shaped (a string, or FastAPI's 422 list).
    #[error("{0}: {1}")]
    Detail(StatusCode, serde_json::Value),

    #[error(transparent)]
    Database(#[from] sqlx::Error),

    #[error(transparent)]
    Internal(#[from] anyhow::Error),
}

/// Every error answers `{"detail": ...}`.
impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let (status, detail) = self.into_parts();
        (status, Json(json!({ "detail": detail }))).into_response()
    }
}

impl ApiError {
    fn into_parts(self) -> (StatusCode, serde_json::Value) {
        match self {
            Self::Unauthorized(message) => (StatusCode::UNAUTHORIZED, json!(message)),
            Self::BadRequest(message) => (StatusCode::BAD_REQUEST, json!(message)),
            Self::Forbidden(message) => (StatusCode::FORBIDDEN, json!(message)),
            Self::NotFound(message) => (StatusCode::NOT_FOUND, json!(message)),
            Self::Conflict(message) => (StatusCode::CONFLICT, json!(message)),
            Self::UnprocessableBody(message) => (StatusCode::UNPROCESSABLE_ENTITY, json!(message)),
            Self::Detail(status, detail) => (status, detail),
            Self::Validation(errors) => (
                StatusCode::UNPROCESSABLE_ENTITY,
                json!(validation_details(&errors)),
            ),
            // Nothing the caller can act on: log the cause, never leak SQL.
            Self::Database(error) => {
                tracing::error!(error = %error, "database error");
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    json!("Erreur interne du serveur"),
                )
            }
            Self::Internal(error) => {
                tracing::error!(error = ?error, "internal error");
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    json!("Erreur interne du serveur"),
                )
            }
        }
    }
}

/// Flatten `validator`'s nested map into a `[{loc, msg, type}]` list.
fn validation_details(errors: &ValidationErrors) -> Vec<serde_json::Value> {
    errors
        .field_errors()
        .iter()
        .flat_map(|(field, field_errors)| {
            field_errors.iter().map(move |error| {
                json!({
                    "loc": ["body", field],
                    "msg": error
                        .message
                        .as_ref().map_or_else(|| error.code.to_string(), ToString::to_string),
                    "type": error.code,
                })
            })
        })
        .collect()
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
