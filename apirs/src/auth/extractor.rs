//! Turning an access token into a caller identity: the `Authorization: Bearer` header first
//! (tests, tooling), else the access cookie the browser sends.
//!
//! Database-free on purpose: whether the account still exists is the user domain's business.

use axum::extract::FromRequestParts;
use axum::http::header::AUTHORIZATION;
use axum::http::request::Parts;
use http::HeaderValue;
use uuid::Uuid;

use crate::auth::cookie::{self, ACCESS_COOKIE};
use crate::auth::error::AuthError;
use crate::enums::role::Role;
use crate::shared::error::ApiError;
use crate::state::AppState;

/// A verified access token, reduced to what authorization needs.
#[derive(Debug, Clone, Copy)]
pub struct TokenPayload {
    pub user_id: Uuid,
    pub role: Role,
    /// The token's `exp`, in seconds since the epoch: a socket closes on it.
    pub expires_at: i64,
}

impl FromRequestParts<AppState> for TokenPayload {
    type Rejection = ApiError;

    #[expect(
        clippy::unused_async_trait_impl,
        reason = "axum's trait is async; checking a JWT awaits nothing"
    )]
    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let token = if let Some(header_value) = parts.headers.get(AUTHORIZATION) {
            parse_authorisation_header(header_value)?
        } else {
            cookie::read(&parts.headers, ACCESS_COOKIE).ok_or(AuthError::MissingToken)?
        };
        let claims = &state.jwt_codec.decode_access(token)?;
        Ok(Self {
            user_id: claims.sub,
            role: claims.role,
            expires_at: claims.exp,
        })
    }
}
fn parse_authorisation_header(header_value: &HeaderValue) -> Result<&str, AuthError> {
    let string_value = header_value.to_str().map_err(|_| AuthError::InvalidToken)?;
    let Some((scheme, token)) = string_value.split_once(' ') else {
        return Err(AuthError::InvalidToken);
    };
    if !"bearer".eq_ignore_ascii_case(scheme) {
        return Err(AuthError::InvalidToken);
    }
    Ok(token.trim())
}
