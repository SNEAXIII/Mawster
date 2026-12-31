//! `/suggested-attackers` query and response types.

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;
use validator::Validate;

use crate::{enums::game::AttackPreference, shared::extract::py_bool};

#[derive(Debug, Deserialize, Validate, utoipa::IntoParams)]
pub struct SuggestedAttackersQuery {
    /// Count the fights of every node, not only this one.
    #[serde(default, deserialize_with = "py_bool::default_false")]
    pub all_nodes: bool,
}

/// Declared in order of precedence: an entry reports the first reason that applies.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum AttackerUnavailableReason {
    Banned,
    OnDefense,
    Lane,
    MaxFights,
    TeamFull,
}

/// Who beat whom, for display. An imported fight carries no ranks.
#[derive(Debug, Clone, Default, Serialize, ToSchema)]
pub struct MatchupReferenceFightResponse {
    pub is_imported: bool,
    pub attacker_stars: Option<i32>,
    pub attacker_rank: Option<i32>,
    pub attacker_ascension: Option<i32>,
    pub defender_stars: Option<i32>,
    pub defender_rank: Option<i32>,
    pub defender_ascension: Option<i32>,
}

/// A synergy or prefight champion, and how many of the counted fights had it.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct SupportUseResponse {
    pub champion_id: Uuid,
    pub champion_name: String,
    pub champion_class: String,
    pub image_url: Option<String>,
    pub fight_count: usize,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct SuggestedPlayerResponse {
    pub game_account_id: Uuid,
    pub game_pseudo: String,
    pub champion_user_id: Uuid,
    pub rarity: String,
    pub ascension: i32,
    pub attack_preference: AttackPreference,
    pub has_fought: bool,
    pub unavailable_reason: Option<AttackerUnavailableReason>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct SuggestedAttackerResponse {
    pub champion_id: Uuid,
    pub champion_name: String,
    pub champion_alias: Option<String>,
    pub champion_class: String,
    pub image_url: Option<String>,
    pub is_saga_attacker: bool,
    pub is_saga_defender: bool,
    pub success_rate: f64,
    pub fight_count: usize,
    pub ko_count: i32,
    pub node_fight_count: usize,
    pub seasons: Vec<i32>,
    pub tiers: Vec<i32>,
    pub reference_fight: MatchupReferenceFightResponse,
    pub synergy_carriers: Vec<SupportUseResponse>,
    pub prefights: Vec<SupportUseResponse>,
    pub players: Vec<SuggestedPlayerResponse>,
}

/// `all_nodes` is what was applied: also true when `is_fallback` widened the search.
#[derive(Debug, Serialize, ToSchema)]
pub struct SuggestedAttackersResponse {
    pub all_nodes: bool,
    pub is_fallback: bool,
    pub items: Vec<SuggestedAttackerResponse>,
}
