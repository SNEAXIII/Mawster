//! Handler arguments that guarantee an authenticated account that still exists.
//!
//! Apart from `auth`, which touches no table: this one reads the `user` table.

use axum::extract::FromRequestParts;
use axum::http::request::Parts;

use crate::auth::TokenPayload;
use crate::models::user_model::User;
use crate::services::user_service;
use crate::shared::error::ApiError;
use crate::state::AppState;

/// An authenticated user whose account still exists.
#[derive(Debug, Clone)]
pub struct CurrentUser(pub User);

impl FromRequestParts<AppState> for CurrentUser {
    type Rejection = ApiError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let token_payload = TokenPayload::from_request_parts(parts, state).await?;
        Ok(Self(
            user_service::load_active(&state.pool, token_payload.user_id).await?,
        ))
    }
}
