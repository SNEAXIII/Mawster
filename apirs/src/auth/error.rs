//! Authentication failures, in authentication vocabulary, phrased in French for the front.

use crate::shared::error::ApiError;

#[derive(Debug, thiserror::Error)]
pub enum AuthError {
    /// FastAPI's `HTTPBearer` wording, English included.
    #[error("Not authenticated")]
    MissingToken,

    #[error("Le token est invalide")]
    InvalidToken,

    #[error("Le token a expiré, veuillez vous reconnecter")]
    ExpiredToken,

    /// A refresh token was presented where an access token is required, or the other way round.
    // ponytail: Python answers a refresh token on an access route with the 403 below (it has no role).
    #[error("Le role n'est pas suffisant, accès refusé")]
    WrongTokenType,
}

impl From<AuthError> for ApiError {
    fn from(error: AuthError) -> Self {
        match error {
            AuthError::WrongTokenType => Self::Forbidden(error.to_string()),
            _ => Self::Unauthorized(error.to_string()),
        }
    }
}
