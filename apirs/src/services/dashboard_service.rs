//! `GET /me/dashboard` (`PlayerDashboardService`): what one Player has to act on right now.

use serde::Deserialize;
use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;
use validator::Validate;

use crate::models::game_account_model::GameAccount;
use crate::services::{alliance_social_service, defense_service, game_account_service, roster_service, season_service};
use crate::shared::error::{ApiResult, not_found};

#[derive(Debug, Deserialize, Validate)]
pub struct DashboardQuery {
    pub game_account_id: Uuid,
}

pub async fn dashboard(pool: &PgPool, user_id: Uuid, game_account_id: Uuid) -> ApiResult<Value> {
    let player = game_account_service::find(pool, game_account_id, false)
        .await?
        .filter(|p| p.user_id == user_id)
        .ok_or_else(|| not_found("Game account not found"))?;
    let invitations = alliance_social_service::for_player(pool, user_id, player.id).await?;
    let upgrades = roster_service::pending_upgrades(pool, player.id).await?;
    let mut alliance = Value::Null;
    let mut defense = Value::Array(vec![]);
    let mut war = Value::Null;
    if let Some(alliance_id) = player.alliance_id {
        alliance = json!({ "alliance_id": alliance_id, "battlegroup": player.alliance_group });
        if let Some(battlegroup) = player.alliance_group {
            defense = player_defense(pool, &player, alliance_id, battlegroup).await?;
            war = player_war(pool, alliance_id, battlegroup).await?;
        }
    }
    Ok(json!({
        "invitations": invitations,
        "upgrade_requests": upgrades,
        "alliance": alliance,
        "defense": defense,
        "war": war,
    }))
}

async fn player_defense(pool: &PgPool, player: &GameAccount, alliance_id: Uuid, battlegroup: i32) -> ApiResult<Value> {
    let format = season_service::current_format(pool).await?;
    let Some(plan) = defense_service::active_plan(pool, alliance_id, battlegroup, format).await? else {
        return Ok(Value::Array(vec![]));
    };
    let mut response = defense_service::plan_response(pool, &plan).await?;
    let mine = json!(player.id);
    let nodes = match response.get_mut("nodes").map(Value::take) {
        Some(Value::Array(nodes)) => nodes.into_iter().filter(|n| n.get("game_account_id") == Some(&mine)).collect(),
        _ => vec![],
    };
    Ok(Value::Array(nodes))
}

async fn player_war(pool: &PgPool, alliance_id: Uuid, battlegroup: i32) -> ApiResult<Value> {
    let war: Option<(Uuid, String)> = sqlx::query_as(
        "SELECT id, opponent_name FROM war WHERE alliance_id = $1 AND status = 'ACTIVE' ORDER BY ctid LIMIT 1",
    )
    .bind(alliance_id)
    .fetch_optional(pool)
    .await?;
    let Some((war_id, opponent_name)) = war else {
        return Ok(Value::Null);
    };
    let is_ready: bool =
        sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM war_ready_battlegroup WHERE war_id = $1 AND battlegroup = $2)")
            .bind(war_id)
            .bind(battlegroup)
            .fetch_one(pool)
            .await?;
    Ok(json!({ "opponent_name": opponent_name, "battlegroup": battlegroup, "is_ready": is_ready }))
}
