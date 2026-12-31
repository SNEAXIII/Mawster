//! A war row, with its bans and season loaded alongside.

use chrono::{DateTime, Utc};
use uuid::Uuid;

use crate::enums::game::{AttackPreference, FightStatus, WarBoost, WarStatus};
use crate::models::season_model::Season;

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct War {
    pub id: Uuid,
    pub alliance_id: Uuid,
    pub season_id: Option<Uuid>,
    pub opponent_name: String,
    pub status: WarStatus,
    pub created_by_id: Uuid,
    pub win: Option<bool>,
    pub opponent_deaths: Option<i32>,
    pub elo_change: Option<i32>,
    pub tier: Option<i32>,
    pub snapshotted_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    #[sqlx(skip)]
    pub bans: Vec<Uuid>,
    #[sqlx(skip)]
    pub season: Option<Season>,
}

/// A defender on a node, with its attack.
#[derive(Debug, Clone, sqlx::FromRow)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "the columns of war_defense_placement"
)]
pub struct Placement {
    pub id: Uuid,
    pub war_id: Uuid,
    pub battlegroup: i32,
    pub node_number: i32,
    pub champion_id: Uuid,
    pub stars: i32,
    pub rank: i32,
    pub ascension: i32,
    pub placed_by_id: Option<Uuid>,
    pub created_at: DateTime<Utc>,
    pub attacker_champion_user_id: Option<Uuid>,
    pub assist_champion_user_id: Option<Uuid>,
    pub ko_count: i32,
    pub assist_ko_count: i32,
    pub war_boost: Option<WarBoost>,
    pub has_defense_boost: bool,
    pub has_power_boost: bool,
    pub has_specials_boost: bool,
    pub is_planning_error: bool,
    pub fight_status: FightStatus,
}

/// A roster copy fighting on a node, with its player and champion.
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct Fighter {
    pub cu_id: Uuid,
    pub champion_id: Uuid,
    pub game_account_id: Uuid,
    pub pseudo: String,
    pub alliance_id: Option<Uuid>,
    pub alliance_group: Option<i32>,
    pub champion_name: String,
    pub champion_class: String,
    pub image_url: Option<String>,
    pub stars: i32,
    pub rank: i32,
    pub ascension: i32,
    pub attack_preference: AttackPreference,
}
