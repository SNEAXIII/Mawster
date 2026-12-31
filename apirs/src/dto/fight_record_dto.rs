//! `/fight-records` query on the wire.

use serde::Deserialize;
use uuid::Uuid;
use validator::Validate;

use crate::dto::champion_dto::SortOrder;
use crate::enums::game::SeasonFormat;
use crate::shared::extract::py_bool;

#[derive(Debug, Clone, Copy, Deserialize, PartialEq, Eq, Default, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    #[default]
    All,
    Imported,
    NonImported,
}

#[derive(Debug, Clone, Copy, Deserialize, PartialEq, Eq, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum SeasonSelector {
    All,
    AllSeasons,
    Current,
    OffSeason,
    Specific,
}

#[derive(Debug, Clone, Copy, Deserialize, PartialEq, Eq, Default, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum SortField {
    #[default]
    CreatedAt,
    SeasonNumber,
    KoCount,
    Tier,
    NodeNumber,
    Battlegroup,
    ChampionName,
    DefenderChampionName,
    AllianceName,
}

#[derive(Debug, Deserialize, Validate, utoipa::IntoParams)]
pub struct FightRecordsQuery {
    pub champion_id: Option<Uuid>,
    pub defender_champion_id: Option<Uuid>,
    #[validate(range(min = 1, max = 50))]
    pub node_number: Option<i32>,
    pub tier: Option<i32>,
    pub season_selector: Option<SeasonSelector>,
    pub season_id: Option<Uuid>,
    pub season_format: Option<SeasonFormat>,
    pub alliance_id: Option<Uuid>,
    #[validate(range(min = 1, max = 3))]
    pub battlegroup: Option<i32>,
    pub game_account_pseudo: Option<String>,
    #[serde(default, deserialize_with = "py_bool::option")]
    pub planning_error_only: Option<bool>,
    #[serde(default, deserialize_with = "py_bool::option")]
    pub assisted: Option<bool>,
    pub exclude_war_id: Option<Uuid>,
    #[serde(default = "one")]
    #[validate(range(min = 1))]
    pub page: i64,
    #[serde(default = "twenty")]
    #[validate(range(min = 1, max = 100))]
    pub size: i64,
    #[serde(default)]
    pub source: Source,
    #[serde(default)]
    pub sort_by: SortField,
    #[serde(default = "desc")]
    pub sort_order: SortOrder,
}

const fn one() -> i64 {
    1
}
const fn twenty() -> i64 {
    20
}
const fn desc() -> SortOrder {
    SortOrder::Desc
}

