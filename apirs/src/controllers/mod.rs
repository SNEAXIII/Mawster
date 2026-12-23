//! HTTP surface: each controller registers its routes with their OpenAPI description.
//!
//! Paths are written in full in each `#[utoipa::path]`, which is what mounts them: nothing is nested.

pub mod admin_controller;
pub mod alliance_controller;
pub mod ascension_controller;
pub mod auth_controller;
pub mod champion_controller;
pub mod champion_user_controller;
pub mod defense_controller;
pub mod fight_record_controller;
pub mod game_account_controller;
pub mod moderation_controller;
pub mod season_controller;
pub mod statistic_controller;
pub mod war_controller;
pub mod user_controller;

use utoipa_axum::router::OpenApiRouter;

use crate::shared::audit::Audit;
use crate::state::AppState;

pub fn router(dev_login_enabled: bool, audit: &Audit) -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .merge(auth_controller::router(dev_login_enabled))
        .merge(user_controller::router())
        .merge(OpenApiRouter::from(ported(audit)))
}

/// Routes ported from `api/` without an OpenAPI description yet.
fn ported(audit: &Audit) -> axum::Router<AppState> {
    axum::Router::new()
        .merge(game_account_controller::router())
        .merge(champion_controller::router(audit))
        .merge(ascension_controller::router(audit))
        .merge(champion_user_controller::router())
        .merge(alliance_controller::router())
        .merge(season_controller::router(audit))
        .merge(defense_controller::router())
        .merge(war_controller::router())
        .merge(moderation_controller::router(audit))
        .merge(admin_controller::router(audit))
        .merge(fight_record_controller::router())
        .merge(statistic_controller::router())
}
