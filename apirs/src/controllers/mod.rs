//! HTTP surface: each controller registers its routes with their OpenAPI description.
//!
//! Paths are written in full in each `#[utoipa::path]`, which is what mounts them: nothing is nested.

pub mod admin_controller;
pub mod alliance_controller;
pub mod ascension_controller;
pub mod auth_controller;
pub mod catalog_controller;
pub mod champion_controller;
pub mod champion_user_controller;
pub mod dashboard_controller;
pub mod defense_controller;
pub mod dev_controller;
pub mod fight_record_controller;
pub mod game_account_controller;
pub mod moderation_controller;
pub mod season_controller;
pub mod statistic_controller;
pub mod user_controller;
pub mod vision_controller;
pub mod war_controller;

use utoipa_axum::router::OpenApiRouter;

use crate::shared::audit::Audit;
use crate::state::AppState;

pub fn router(dev_routes_enabled: bool, audit: &Audit) -> OpenApiRouter<AppState> {
    let router = OpenApiRouter::new()
        // Account
        .merge(auth_controller::router(dev_routes_enabled))
        .merge(user_controller::router())
        .merge(game_account_controller::router())
        .merge(dashboard_controller::router())
        // Champions and roster
        .merge(champion_controller::router(audit))
        .merge(champion_user_controller::router())
        .merge(ascension_controller::router(audit))
        .merge(catalog_controller::router())
        .merge(vision_controller::router())
        // Alliance and war
        .merge(alliance_controller::router())
        .merge(defense_controller::router())
        .merge(war_controller::router())
        .merge(season_controller::router(audit))
        .merge(fight_record_controller::router())
        .merge(statistic_controller::router())
        // Administration
        .merge(moderation_controller::router(audit))
        .merge(admin_controller::router(audit));

    if !dev_routes_enabled {
        return router;
    }
    router
        .merge(dev_controller::router())
        .merge(vision_controller::dev_router())
}
