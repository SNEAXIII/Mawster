//! War requests on the wire.

use serde::Deserialize;
use uuid::Uuid;
use validator::Validate;

#[derive(Debug, Deserialize, Validate, utoipa::ToSchema)]
pub struct WarPlacementCreateRequest {
    #[validate(range(min = 1, max = 50))]
    pub node_number: i32,
    pub champion_id: Uuid,
    #[validate(range(min = 6, max = 7))]
    pub stars: i32,
    #[validate(range(min = 1, max = 6))]
    pub rank: i32,
    #[serde(default)]
    #[validate(range(min = 0, max = 4))]
    pub ascension: i32,
}
