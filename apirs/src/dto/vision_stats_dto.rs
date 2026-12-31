//! `/admin/vision/*` queries on the wire.

use serde::Deserialize;
use uuid::Uuid;
use validator::Validate;

use crate::dto::champion_dto::SortOrder;
use crate::enums::game::VisionImportStatus;

const fn thirty() -> i64 {
    30
}
const fn first_page() -> i64 {
    1
}
const fn twenty() -> i64 {
    20
}
const fn desc() -> SortOrder {
    SortOrder::Desc
}

#[derive(Debug, Deserialize, Validate, utoipa::IntoParams)]
pub struct StatsQuery {
    #[serde(default = "thirty")]
    #[validate(range(min = 0, max = 365))]
    pub days: i64,
}

#[derive(Debug, Clone, Copy, Default, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum UserSortField {
    #[default]
    ImportsTotal,
    ImportsConfirmed,
    ImportsCancelled,
    ImportsFailed,
    ScreensTotal,
    LastImportAt,
}


#[derive(Debug, Deserialize, Validate, utoipa::IntoParams)]
pub struct VisionUsersQuery {
    #[serde(default = "thirty")]
    #[validate(range(min = 0, max = 365))]
    pub days: i64,
    #[serde(default = "first_page")]
    #[validate(range(min = 1))]
    pub page: i64,
    #[serde(default = "twenty")]
    #[validate(range(min = 1, max = 100))]
    pub size: i64,
    #[serde(default)]
    pub sort_by: UserSortField,
    #[serde(default = "desc")]
    pub sort_order: SortOrder,
}

#[derive(Debug, Deserialize, Validate, utoipa::IntoParams)]
pub struct ImportsQuery {
    #[serde(default = "thirty")]
    #[validate(range(min = 0, max = 365))]
    pub days: i64,
    #[serde(default = "first_page")]
    #[validate(range(min = 1))]
    pub page: i64,
    #[serde(default = "twenty")]
    #[validate(range(min = 1, max = 100))]
    pub size: i64,
    pub status: Option<VisionImportStatus>,
    pub user_id: Option<Uuid>,
}

