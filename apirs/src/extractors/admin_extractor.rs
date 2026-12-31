//! `AuthService.require_admin` / `require_super_admin`: the role is read from the database.

use axum::extract::FromRequestParts;
use axum::http::request::Parts;

use crate::enums::role::Role;
use crate::extractors::current_user_extractor::CurrentUser;
use crate::models::user_model::User;
use crate::shared::audit::AuditSlot;
use crate::shared::error::{ApiError, forbidden};
use crate::state::AppState;

pub const INSUFFICIENT_ROLE: &str = "Le role n'est pas suffisant, accès refusé";

/// An admin or super admin; tells the audit who called before refusing anyone else.
#[derive(Debug, Clone)]
pub struct AdminUser(pub User);

impl FromRequestParts<AppState> for AdminUser {
    type Rejection = ApiError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let CurrentUser(user) = CurrentUser::from_request_parts(parts, state).await?;
        let slot = parts.extensions.get::<AuditSlot>().cloned();
        if let Some(slot) = &slot {
            slot.set_user(user.id, user.role);
        }
        if user.role < Role::Admin {
            return Err(forbidden(INSUFFICIENT_ROLE));
        }
        if let Some(slot) = &slot {
            slot.set_admin();
        }
        Ok(Self(user))
    }
}

/// `require_admin` then `require_super_admin`, as the routers that chain both.
#[derive(Debug, Clone)]
pub struct SuperAdminUser(pub User);

impl FromRequestParts<AppState> for SuperAdminUser {
    type Rejection = ApiError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let AdminUser(user) = AdminUser::from_request_parts(parts, state).await?;
        if user.role != Role::SuperAdmin {
            return Err(forbidden(INSUFFICIENT_ROLE));
        }
        Ok(Self(user))
    }
}

/// `require_super_admin` alone: no audit identity is recorded.
#[derive(Debug, Clone)]
pub struct OnlySuperAdminUser(pub User);

impl FromRequestParts<AppState> for OnlySuperAdminUser {
    type Rejection = ApiError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let CurrentUser(user) = CurrentUser::from_request_parts(parts, state).await?;
        if user.role != Role::SuperAdmin {
            return Err(forbidden(INSUFFICIENT_ROLE));
        }
        Ok(Self(user))
    }
}
