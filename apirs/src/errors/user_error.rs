//! User-domain failures, phrased in domain vocabulary — no HTTP here but the mapping at the bottom.

use axum::http::StatusCode;
use serde_json::json;

use crate::shared::error::ApiError;

#[derive(Debug, thiserror::Error)]
pub enum UserError {
    #[error("Ce compte n'existe pas")]
    DoesNotExist,

    #[error("Ce compte est supprimé")]
    IsDeleted,

    #[error("Ce compte est désactivé")]
    IsDisabled,

    #[error("Ce pseudo est déjà pris")]
    LoginAlreadyTaken,

    #[error("Le compte cible est déjà supprimé")]
    AlreadyDeleted,

    #[error("Ce fournisseur de connexion n'est pas activé")]
    ProviderDisabled,

    /// A refused code or an unreachable provider: what it answered goes to the logs only.
    #[error("La connexion avec ce fournisseur a échoué")]
    ProviderRefused,

    /// The account with this email already holds another id at the same provider.
    #[error("This email is already linked to another account for this provider.")]
    AlreadyLinked,

    /// A provider sign-in reached a disabled or deleted account.
    #[error("This account is disabled or deleted.")]
    AccountUnavailable,

    /// A hashing or configuration failure: nothing the caller can act on.
    #[error(transparent)]
    Internal(#[from] anyhow::Error),

    /// Kept only so services can `?` on repository calls; handed straight back to `ApiError`.
    #[error(transparent)]
    Database(#[from] sqlx::Error),
}

/// PostgreSQL's `unique_violation`.
const UNIQUE_VIOLATION: &str = "23505";

impl UserError {
    /// Read the business meaning out of a failed write: the unique index is the real
    /// guarantee against a login taken between the pre-check and the insert.
    pub fn from_write(error: sqlx::Error) -> Self {
        if is_unique_violation_on(&error, "login") {
            Self::LoginAlreadyTaken
        } else {
            Self::Database(error)
        }
    }
}

/// A write lost a race against another one on a unique column.
pub fn is_unique_violation(error: &sqlx::Error) -> bool {
    is_unique_violation_on(error, "")
}

fn is_unique_violation_on(error: &sqlx::Error, column: &str) -> bool {
    error.as_database_error().is_some_and(|database_error| {
        database_error.code().as_deref() == Some(UNIQUE_VIOLATION)
            && database_error
                .constraint()
                .is_some_and(|constraint| constraint.contains(column))
    })
}

/// The front picks its translation from `code`.
fn coded_conflict(code: &str, message: &str) -> ApiError {
    ApiError::Detail(
        StatusCode::CONFLICT,
        json!({ "code": code, "message": message }),
    )
}

impl From<UserError> for ApiError {
    fn from(error: UserError) -> Self {
        // Rendered before the match: the `Database` arm moves out of `error`.
        let message = error.to_string();
        match error {
            UserError::Database(cause) => Self::Database(cause),
            // The caller's own account cannot be used: an authentication answer.
            UserError::DoesNotExist
            | UserError::IsDeleted
            | UserError::IsDisabled
            | UserError::ProviderRefused => Self::Unauthorized(message),
            UserError::LoginAlreadyTaken => Self::Conflict(message),
            UserError::AlreadyLinked => coded_conflict("PROVIDER_ALREADY_LINKED", &message),
            UserError::AccountUnavailable => coded_conflict("ACCOUNT_UNAVAILABLE", &message),
            UserError::AlreadyDeleted => Self::BadRequest(message),
            UserError::ProviderDisabled => Self::NotFound(message),
            UserError::Internal(cause) => Self::Internal(cause),
        }
    }
}
