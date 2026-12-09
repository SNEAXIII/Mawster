//! HTTP surface: each controller registers its routes with their OpenAPI description.
//!
//! Paths are written in full in each `#[utoipa::path]`, which is what mounts them: nothing is nested.

pub mod user_controller;
pub mod auth_controller;

use utoipa_axum::router::OpenApiRouter;

use crate::state::AppState;

pub fn router(dev_login_enabled: bool) -> OpenApiRouter<AppState> {
    OpenApiRouter::new().merge(auth_controller::router(dev_login_enabled))
}
