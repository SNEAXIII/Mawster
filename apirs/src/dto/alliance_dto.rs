//! `/alliances/*` on the wire.

use std::collections::BTreeMap;
use std::sync::LazyLock;

use chrono::{DateTime, Utc};
use regex::Regex;
use serde::{Deserialize, Deserializer, Serialize};
use uuid::Uuid;
use validator::Validate;

use crate::enums::game::{AttackPreference, InvitationStatus, InvitationType};

/// Control chars and emoji; FE0F and 20E3 turn a text symbol into one, 200D joins sequences.
pub static NAME_RE: LazyLock<Regex> = LazyLock::new(|| {
    #[allow(clippy::unwrap_used)]
    Regex::new(r"^[^\x00-\x1f\x7f\p{Emoji_Presentation}\x{200D}\x{FE0F}\x{20E3}]+$").unwrap()
});

/// `str_strip_whitespace=True`.
pub fn trimmed<'de, D: Deserializer<'de>>(deserializer: D) -> Result<String, D::Error> {
    Ok(String::deserialize(deserializer)?.trim().to_owned())
}

#[derive(Debug, Deserialize, Serialize, Validate, utoipa::ToSchema)]
pub struct AllianceUpdateRequest {
    #[serde(deserialize_with = "trimmed")]
    #[validate(length(min = 3, max = 25), regex(path = *NAME_RE))]
    pub name: String,
    #[serde(deserialize_with = "trimmed")]
    #[validate(length(min = 1, max = 5), regex(path = *NAME_RE))]
    pub tag: String,
}

#[derive(Debug, Deserialize, Serialize, Validate, utoipa::ToSchema)]
pub struct AllianceCreateRequest {
    #[serde(deserialize_with = "trimmed")]
    #[validate(length(min = 3, max = 25), regex(path = *NAME_RE))]
    pub name: String,
    #[serde(deserialize_with = "trimmed")]
    #[validate(length(min = 1, max = 5), regex(path = *NAME_RE))]
    pub tag: String,
    pub owner_id: Uuid,
}

#[derive(Debug, Deserialize, Validate, utoipa::ToSchema)]
pub struct GameAccountIdRequest {
    pub game_account_id: Uuid,
}

#[derive(Debug, Deserialize, Validate, utoipa::ToSchema)]
pub struct AllianceSetGroupRequest {
    #[serde(default)]
    #[validate(range(min = 1, max = 3))]
    pub group: Option<i32>,
}

#[derive(Debug, Deserialize, Validate, utoipa::ToSchema)]
pub struct AllianceUpdateEloRequest {
    #[validate(range(min = 0, max = 4500))]
    pub elo: i32,
}

#[derive(Debug, Deserialize, Validate, utoipa::ToSchema)]
pub struct AllianceUpdateTierRequest {
    #[validate(range(min = 1, max = 20))]
    pub tier: i32,
}

#[derive(Debug, Deserialize, Validate, utoipa::ToSchema)]
pub struct AllianceDeleteRequest {
    #[validate(length(min = 3, max = 50))]
    pub name: String,
}

#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct AllianceMemberResponse {
    pub id: Uuid,
    pub game_pseudo: String,
    pub alliance_group: Option<i32>,
    pub is_owner: bool,
    pub is_officer: bool,
    pub is_strategist: bool,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct AllianceOfficerResponse {
    pub game_account_id: Uuid,
    pub game_pseudo: String,
    pub id: Uuid,
    pub assigned_at: DateTime<Utc>,
}

/// What an alliance shows to whoever holds no rank in it.
#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct AllianceListingResponse {
    pub id: Uuid,
    pub name: String,
    pub tag: String,
    pub created_at: DateTime<Utc>,
    pub elo: i32,
    pub tier: i32,
    pub member_count: usize,
}

#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct AllianceResponse {
    #[serde(flatten)]
    pub public: AllianceListingResponse,
    pub owner_id: Uuid,
    pub owner_pseudo: String,
    pub officers: Vec<AllianceOfficerResponse>,
    pub members: Vec<AllianceMemberResponse>,
}

#[derive(Debug, Clone, Copy, Default, Serialize, utoipa::ToSchema)]
#[allow(clippy::struct_excessive_bools, reason = "the wire shape of api/'s AllianceRoleEntry")]
pub struct AllianceRoleEntry {
    pub is_owner: bool,
    pub is_officer: bool,
    pub can_manage: bool,
    pub is_strategist: bool,
    pub can_place: bool,
}

#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct AllianceMyRolesResponse {
    pub roles: BTreeMap<String, AllianceRoleEntry>,
    pub roles_by_account: BTreeMap<String, AllianceRoleEntry>,
    pub my_account_ids: Vec<String>,
}

#[derive(Debug, Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct InvitableAccountResponse {
    pub id: Uuid,
    pub game_pseudo: String,
}

#[derive(Debug, Deserialize, Validate, utoipa::ToSchema)]
pub struct AllianceInvitationCreateRequest {
    pub game_account_id: Uuid,
    #[serde(default = "member", rename = "type")]
    pub kind: InvitationType,
}

const fn member() -> InvitationType {
    InvitationType::Member
}

#[derive(Debug, Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct AllianceInvitationResponse {
    pub id: Uuid,
    pub alliance_id: Uuid,
    pub alliance_name: String,
    pub alliance_tag: String,
    pub game_account_id: Uuid,
    pub game_account_pseudo: String,
    pub invited_by_game_account_id: Uuid,
    pub invited_by_pseudo: String,
    pub status: InvitationStatus,
    #[serde(rename = "type")]
    #[sqlx(rename = "type")]
    pub kind: InvitationType,
    pub created_at: DateTime<Utc>,
    pub responded_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct AllianceVisitorResponse {
    pub game_account_id: Uuid,
    pub game_pseudo: String,
    pub id: Uuid,
    pub alliance_id: Uuid,
    pub visited_at: DateTime<Utc>,
}

#[derive(Debug, Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct AllianceRosterEntryResponse {
    pub game_account_id: Uuid,
    pub game_pseudo: String,
    pub champion_name: String,
    pub champion_class: String,
    pub image_url: Option<String>,
    pub champion_id: Uuid,
    #[sqlx(default)]
    pub is_saga_attacker: bool,
    #[sqlx(default)]
    pub is_saga_defender: bool,
    pub id: Uuid,
    pub alliance_group: Option<i32>,
    pub alias: Option<String>,
    pub rarity: String,
    pub signature: i32,
    pub ascension: i32,
    pub attack_preference: AttackPreference,
    pub is_ascendable: bool,
}

#[derive(Debug, Default, serde::Deserialize, validator::Validate, utoipa::IntoParams)]
#[allow(clippy::struct_excessive_bools, reason = "the query flags of api/'s roster filters")]
pub struct RosterFilters {
    pub name: Option<String>,
    pub champion_class: Option<String>,
    #[serde(default)]
    pub ranks: Vec<String>,
    #[serde(default)]
    pub ascensions: Vec<i32>,
    #[serde(default, deserialize_with = "crate::shared::extract::py_bool::default_false")]
    pub saga_attacker: bool,
    #[serde(default, deserialize_with = "crate::shared::extract::py_bool::default_false")]
    pub saga_defender: bool,
    #[serde(default, deserialize_with = "crate::shared::extract::py_bool::default_false")]
    pub preferred_attacker: bool,
    pub alliance_group: Option<i32>,
    #[serde(default, deserialize_with = "crate::shared::extract::py_bool::default_false")]
    pub no_group: bool,
    #[validate(range(min = 0))]
    pub min_signature: Option<i32>,
    #[validate(range(min = 0))]
    pub max_signature: Option<i32>,
    pub distinct_champion_limit: Option<i64>,
}
