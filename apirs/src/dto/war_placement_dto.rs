//! `WarPlacementResponse`: a node of the war map. Flat on the wire, one struct per subject here.

use chrono::{DateTime, Utc};
use serde::Serialize;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::enums::game::{AttackPreference, FightStatus, WarBoost, rarity};
use crate::models::champion_model::Champion;
use crate::models::war_model::{Fighter, Placement};

#[derive(Debug, Serialize, ToSchema)]
pub struct WarPlacementResponse {
    pub id: Uuid,
    pub war_id: Uuid,
    pub battlegroup: i32,
    pub node_number: i32,
    pub placed_by_pseudo: Option<String>,
    pub created_at: DateTime<Utc>,
    #[serde(flatten)]
    pub defender: PlacementDefender,
    #[serde(flatten)]
    pub note: PlacementNote,
    #[serde(flatten)]
    pub fight: PlacementFight,
    #[serde(flatten)]
    pub attacker: PlacementAttacker,
    #[serde(flatten)]
    pub assistor: PlacementAssistor,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PlacementDefender {
    pub champion_id: Uuid,
    pub champion_name: String,
    pub champion_class: String,
    pub image_url: Option<String>,
    pub is_saga_attacker: bool,
    pub is_saga_defender: bool,
    pub rarity: String,
    pub ascension: i32,
}

impl PlacementDefender {
    pub fn new(placement: &Placement, champion: Option<&Champion>, saga: (bool, bool)) -> Self {
        Self {
            champion_id: placement.champion_id,
            champion_name: champion.map_or_else(String::new, |champion| champion.name.clone()),
            champion_class: champion
                .map_or_else(String::new, |champion| champion.champion_class.clone()),
            image_url: champion.and_then(|champion| champion.image_url.clone()),
            is_saga_attacker: saga.0,
            is_saga_defender: saga.1,
            rarity: rarity(placement.stars, placement.rank),
            ascension: placement.ascension,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, ToSchema)]
pub struct PlacementNote {
    /// `null` while the note is blocked by reports.
    #[serde(rename = "note")]
    pub content: Option<String>,
    #[serde(rename = "note_id")]
    pub id: Option<Uuid>,
    #[serde(rename = "note_blocked")]
    pub blocked: bool,
}

#[derive(Debug, Serialize, ToSchema)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "the wire shape of api/'s WarPlacementResponse"
)]
pub struct PlacementFight {
    pub ko_count: i32,
    pub assist_ko_count: i32,
    pub fight_status: FightStatus,
    pub is_planning_error: bool,
    pub is_assisted: bool,
    /// An ended war's fight by a player who left the battlegroup.
    pub is_attacker_locked: bool,
    pub war_boost: Option<WarBoost>,
    pub has_defense_boost: bool,
    pub has_power_boost: bool,
    pub has_specials_boost: bool,
}

impl PlacementFight {
    pub const fn new(placement: &Placement, is_attacker_locked: bool) -> Self {
        Self {
            ko_count: placement.ko_count,
            assist_ko_count: placement.assist_ko_count,
            fight_status: placement.fight_status,
            is_planning_error: placement.is_planning_error,
            is_assisted: placement.assist_champion_user_id.is_some(),
            is_attacker_locked,
            war_boost: placement.war_boost,
            has_defense_boost: placement.has_defense_boost,
            has_power_boost: placement.has_power_boost,
            has_specials_boost: placement.has_specials_boost,
        }
    }
}

/// Every key is sent, `null` without an attacker: an `Option` of this struct would drop them.
#[derive(Debug, Default, Serialize, ToSchema)]
pub struct PlacementAttacker {
    #[serde(rename = "attacker_champion_user_id")]
    pub champion_user_id: Option<Uuid>,
    #[serde(rename = "attacker_champion_id")]
    pub champion_id: Option<Uuid>,
    #[serde(rename = "attacker_game_account_id")]
    pub game_account_id: Option<Uuid>,
    #[serde(rename = "attacker_pseudo")]
    pub pseudo: Option<String>,
    #[serde(rename = "attacker_champion_name")]
    pub champion_name: Option<String>,
    #[serde(rename = "attacker_champion_class")]
    pub champion_class: Option<String>,
    #[serde(rename = "attacker_image_url")]
    pub image_url: Option<String>,
    #[serde(rename = "attacker_rarity")]
    pub rarity: Option<String>,
    #[serde(rename = "attacker_ascension")]
    pub ascension: Option<i32>,
    #[serde(rename = "attacker_attack_preference")]
    pub attack_preference: Option<AttackPreference>,
    #[serde(rename = "attacker_is_saga_attacker")]
    pub is_saga_attacker: Option<bool>,
    #[serde(rename = "attacker_is_saga_defender")]
    pub is_saga_defender: Option<bool>,
}

impl PlacementAttacker {
    pub fn new(fighter: &Fighter, saga: (bool, bool)) -> Self {
        Self {
            champion_user_id: Some(fighter.cu_id),
            champion_id: Some(fighter.champion_id),
            game_account_id: Some(fighter.game_account_id),
            pseudo: Some(fighter.pseudo.clone()),
            champion_name: Some(fighter.champion_name.clone()),
            champion_class: Some(fighter.champion_class.clone()),
            image_url: fighter.image_url.clone(),
            rarity: Some(rarity(fighter.stars, fighter.rank)),
            ascension: Some(fighter.ascension),
            attack_preference: Some(fighter.attack_preference),
            is_saga_attacker: Some(saga.0),
            is_saga_defender: Some(saga.1),
        }
    }
}

/// Every key is sent, `null` without an assistor.
#[derive(Debug, Default, Serialize, ToSchema)]
pub struct PlacementAssistor {
    #[serde(rename = "assistor_champion_user_id")]
    pub champion_user_id: Option<Uuid>,
    #[serde(rename = "assistor_game_account_id")]
    pub game_account_id: Option<Uuid>,
    #[serde(rename = "assistor_pseudo")]
    pub pseudo: Option<String>,
    #[serde(rename = "assistor_champion_name")]
    pub champion_name: Option<String>,
    #[serde(rename = "assistor_champion_class")]
    pub champion_class: Option<String>,
    #[serde(rename = "assistor_image_url")]
    pub image_url: Option<String>,
    #[serde(rename = "assistor_rarity")]
    pub rarity: Option<String>,
    #[serde(rename = "assistor_ascension")]
    pub ascension: Option<i32>,
}

impl From<&Fighter> for PlacementAssistor {
    fn from(fighter: &Fighter) -> Self {
        Self {
            champion_user_id: Some(fighter.cu_id),
            game_account_id: Some(fighter.game_account_id),
            pseudo: Some(fighter.pseudo.clone()),
            champion_name: Some(fighter.champion_name.clone()),
            champion_class: Some(fighter.champion_class.clone()),
            image_url: fighter.image_url.clone(),
            rarity: Some(rarity(fighter.stars, fighter.rank)),
            ascension: Some(fighter.ascension),
        }
    }
}
