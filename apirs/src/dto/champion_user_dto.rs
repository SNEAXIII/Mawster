//! `/champion-users` on the wire.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;
use validator::Validate;

use crate::enums::game::{AttackPreference, MAX_ASCENSION};
use crate::models::champion_model::Champion;
use crate::models::champion_user_model::ChampionUser;

#[derive(Debug, Deserialize, Validate, utoipa::ToSchema)]
pub struct ChampionUserCreateRequest {
    pub rarity: String,
    #[serde(default)]
    #[validate(range(min = 0, max = 200))]
    pub signature: i32,
    #[serde(default)]
    pub attack_preference: AttackPreference,
    #[serde(default)]
    #[validate(range(min = 0, max = MAX_ASCENSION))]
    pub ascension: i32,
    pub game_account_id: Uuid,
    pub champion_id: Uuid,
}

#[derive(Debug, Deserialize, Serialize, Validate, utoipa::ToSchema)]
pub struct ChampionUserBulkEntry {
    pub rarity: String,
    #[serde(default)]
    #[validate(range(min = 0, max = 200))]
    pub signature: i32,
    #[serde(default)]
    pub attack_preference: AttackPreference,
    #[serde(default)]
    #[validate(range(min = 0, max = MAX_ASCENSION))]
    pub ascension: i32,
    pub champion_name: String,
}

#[derive(Debug, Deserialize, Validate, utoipa::ToSchema)]
pub struct ChampionUserBulkRequest {
    pub game_account_id: Uuid,
    #[validate(length(min = 1), nested)]
    pub champions: Vec<ChampionUserBulkEntry>,
}

#[derive(Debug, Deserialize, Validate, utoipa::ToSchema)]
pub struct AttackPreferenceUpdateRequest {
    pub attack_preference: AttackPreference,
}

#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct ChampionUserResponse {
    pub id: Uuid,
    pub game_account_id: Uuid,
    pub champion_id: Uuid,
    pub rarity: String,
    pub signature: i32,
    pub attack_preference: AttackPreference,
    pub ascension: i32,
}

impl From<&ChampionUser> for ChampionUserResponse {
    fn from(entry: &ChampionUser) -> Self {
        Self {
            id: entry.id,
            game_account_id: entry.game_account_id,
            champion_id: entry.champion_id,
            rarity: entry.rarity(),
            signature: entry.signature,
            attack_preference: entry.attack_preference,
            ascension: entry.ascension,
        }
    }
}

#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct ChampionUserDetailResponse {
    #[serde(flatten)]
    pub entry: ChampionUserResponse,
    pub champion_name: String,
    pub champion_class: String,
    pub image_url: Option<String>,
    pub is_saga_attacker: bool,
    pub is_saga_defender: bool,
    pub is_ascendable: bool,
    pub alias: Option<String>,
}

impl ChampionUserDetailResponse {
    pub fn new(entry: &ChampionUser, champion: Champion, saga: (bool, bool)) -> Self {
        Self {
            entry: entry.into(),
            champion_name: champion.name,
            champion_class: champion.champion_class,
            image_url: champion.image_url,
            is_saga_attacker: saga.0,
            is_saga_defender: saga.1,
            is_ascendable: champion.is_ascendable,
            alias: champion.alias,
        }
    }
}

#[derive(Debug, Deserialize, Validate, utoipa::ToSchema)]
pub struct UpgradeRequestCreate {
    pub champion_user_id: Uuid,
    #[validate(length(min = 3, max = 3))]
    pub requested_rarity: String,
}

#[derive(Debug, Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct UpgradeRequestResponse {
    pub champion_name: String,
    pub champion_class: String,
    pub image_url: Option<String>,
    pub id: Uuid,
    pub champion_user_id: Uuid,
    pub requester_game_account_id: Uuid,
    pub requester_pseudo: String,
    pub requested_rarity: String,
    pub current_rarity: String,
    pub created_at: DateTime<Utc>,
    pub done_at: Option<DateTime<Utc>>,
}
