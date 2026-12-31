//! `/champions` and `/admin/champions` on the wire.

use serde::{Deserialize, Serialize};
use uuid::Uuid;
use validator::Validate;

use crate::models::champion_model::Champion;
use crate::shared::extract::py_bool;

pub const CHAMPION_CLASSES: [&str; 6] = ["Science", "Cosmic", "Mutant", "Skill", "Tech", "Mystic"];

#[derive(Debug, Serialize, utoipa::ToSchema)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "the wire shape of api/'s ChampionResponse"
)]
pub struct ChampionResponse {
    pub is_saga_attacker: bool,
    pub is_saga_defender: bool,
    pub id: Uuid,
    pub name: String,
    pub champion_class: String,
    pub image_url: Option<String>,
    pub is_7_stars_available: bool,
    pub is_ascendable: bool,
    pub has_prefight: bool,
    pub alias: Option<String>,
}

impl ChampionResponse {
    pub fn new(champion: Champion, saga: (bool, bool)) -> Self {
        Self {
            is_saga_attacker: saga.0,
            is_saga_defender: saga.1,
            id: champion.id,
            name: champion.name,
            champion_class: champion.champion_class,
            image_url: champion.image_url,
            is_7_stars_available: champion.is_7_stars_available,
            is_ascendable: champion.is_ascendable,
            has_prefight: champion.has_prefight,
            alias: champion.alias,
        }
    }
}

#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct ChampionPaginatedResponse {
    pub champions: Vec<ChampionResponse>,
    pub total_champions: i64,
    pub total_pages: i64,
    pub current_page: i64,
}

#[derive(Debug, Clone, Copy, Deserialize, PartialEq, Eq, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ChampionOrderBy {
    Name,
    ChampionClass,
}

#[derive(Debug, Clone, Copy, Deserialize, PartialEq, Eq, Default, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum SortOrder {
    #[default]
    Asc,
    Desc,
}

const fn default_page() -> i64 {
    1
}
const fn default_size() -> i64 {
    20
}

#[derive(Debug, Deserialize, Validate, utoipa::IntoParams)]
pub struct ChampionListQuery {
    #[serde(default = "default_page")]
    #[validate(range(min = 1))]
    pub page: i64,
    #[serde(default = "default_size")]
    #[validate(range(min = 1))]
    pub size: i64,
    pub champion_class: Option<String>,
    pub search: Option<String>,
    #[serde(default, deserialize_with = "py_bool::option")]
    pub is_7_stars_available: Option<bool>,
    #[serde(default, deserialize_with = "py_bool::option")]
    pub is_ascendable: Option<bool>,
    #[serde(default, deserialize_with = "py_bool::option")]
    pub has_prefight: Option<bool>,
    pub season_id: Option<Uuid>,
    #[serde(default, deserialize_with = "py_bool::option")]
    pub is_saga_attacker: Option<bool>,
    #[serde(default, deserialize_with = "py_bool::option")]
    pub is_saga_defender: Option<bool>,
    pub order_by: Option<ChampionOrderBy>,
    pub order_dir: Option<SortOrder>,
}

#[derive(Debug, Deserialize, Serialize, Validate, utoipa::ToSchema)]
pub struct ChampionUpdateAliasRequest {
    #[serde(default)]
    #[validate(length(max = 500))]
    pub alias: Option<String>,
}

#[derive(Debug, Deserialize, Serialize, Validate, utoipa::ToSchema)]
pub struct ChampionLoadRequest {
    #[validate(length(max = 100))]
    pub name: String,
    #[validate(length(max = 20))]
    pub champion_class: String,
    #[serde(default)]
    #[validate(length(max = 500))]
    pub image_url: Option<String>,
    #[serde(default)]
    pub is_7_stars_available: Option<bool>,
    #[serde(default)]
    pub is_ascendable: Option<bool>,
    #[serde(default)]
    pub has_prefight: Option<bool>,
    #[serde(default)]
    #[validate(length(max = 500))]
    pub alias: Option<String>,
}

#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct ChampionAscendableResponse {
    pub message: String,
    pub is_ascendable: bool,
}

#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct ChampionSevenStarsResponse {
    pub message: String,
    pub is_7_stars_available: bool,
}

#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct ChampionPrefightResponse {
    pub message: String,
    pub has_prefight: bool,
}

#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct ChampionLoadResponse {
    pub message: String,
    pub created: i64,
    pub updated: i64,
    /// Entries whose class is unknown.
    pub skipped: i64,
}
