//! `GET /me/dashboard` (`PlayerDashboardService`): what one Player has to act on right now.

use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;
use validator::Validate;

use crate::dto::alliance_dto::AllianceInvitationResponse;
use crate::dto::champion_user_dto::UpgradeRequestResponse;
use crate::models::game_account_model::GameAccount;
use crate::services::defense_service::DefensePlanNodeResponse;
use crate::services::{alliance_social_service, defense_service, game_account_service, roster_service, season_service};
use crate::shared::error::{ApiResult, not_found};

#[derive(Debug, Deserialize, Validate, IntoParams)]
pub struct DashboardQuery {
    pub game_account_id: Uuid,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PlayerDashboardAlliance {
    pub alliance_id: Uuid,
    pub battlegroup: Option<i32>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PlayerDashboardWar {
    pub opponent_name: String,
    pub battlegroup: i32,
    pub is_ready: bool,
}

/// What one Player has to act on right now.
#[derive(Debug, Serialize, ToSchema)]
pub struct PlayerDashboardResponse {
    pub invitations: Vec<AllianceInvitationResponse>,
    pub upgrade_requests: Vec<UpgradeRequestResponse>,
    pub alliance: Option<PlayerDashboardAlliance>,
    /// The player's nodes on the battlegroup's active plan.
    pub defense: Vec<DefensePlanNodeResponse>,
    pub war: Option<PlayerDashboardWar>,
}

pub async fn dashboard(pool: &PgPool, user_id: Uuid, game_account_id: Uuid) -> ApiResult<PlayerDashboardResponse> {
    let player = game_account_service::find(pool, game_account_id, false)
        .await?
        .filter(|p| p.user_id == user_id)
        .ok_or_else(|| not_found("Game account not found"))?;
    let invitations = alliance_social_service::for_player(pool, user_id, player.id).await?;
    let upgrade_requests = roster_service::pending_upgrades(pool, player.id).await?;
    let mut alliance = None;
    let mut defense = vec![];
    let mut war = None;
    if let Some(alliance_id) = player.alliance_id {
        alliance = Some(PlayerDashboardAlliance { alliance_id, battlegroup: player.alliance_group });
        if let Some(battlegroup) = player.alliance_group {
            defense = player_defense(pool, &player, alliance_id, battlegroup).await?;
            war = player_war(pool, alliance_id, battlegroup).await?;
        }
    }
    Ok(PlayerDashboardResponse { invitations, upgrade_requests, alliance, defense, war })
}

async fn player_defense(
    pool: &PgPool,
    player: &GameAccount,
    alliance_id: Uuid,
    battlegroup: i32,
) -> ApiResult<Vec<DefensePlanNodeResponse>> {
    let format = season_service::current_format(pool).await?;
    let Some(plan) = defense_service::active_plan(pool, alliance_id, battlegroup, format).await? else {
        return Ok(vec![]);
    };
    let response = defense_service::plan_response(pool, &plan).await?;
    Ok(response.nodes.into_iter().filter(|n| n.game_account_id == Some(player.id)).collect())
}

async fn player_war(pool: &PgPool, alliance_id: Uuid, battlegroup: i32) -> ApiResult<Option<PlayerDashboardWar>> {
    let war: Option<(Uuid, String)> = sqlx::query_as(
        "SELECT id, opponent_name FROM war WHERE alliance_id = $1 AND status = 'ACTIVE' ORDER BY ctid LIMIT 1",
    )
    .bind(alliance_id)
    .fetch_optional(pool)
    .await?;
    let Some((war_id, opponent_name)) = war else {
        return Ok(None);
    };
    let is_ready: bool =
        sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM war_ready_battlegroup WHERE war_id = $1 AND battlegroup = $2)")
            .bind(war_id)
            .bind(battlegroup)
            .fetch_one(pool)
            .await?;
    Ok(Some(PlayerDashboardWar { opponent_name, battlegroup, is_ready }))
}
