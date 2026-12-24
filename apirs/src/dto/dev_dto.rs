//! `/dev` rows read straight from SQL.

use serde::Serialize;
use uuid::Uuid;

use crate::enums::role::Role;

#[derive(Debug, sqlx::FromRow, Serialize, utoipa::ToSchema)]
#[schema(as = DevUser)]
pub struct DevUserResponse {
    pub id: Uuid,
    pub login: String,
    pub email_hash: Option<String>,
    pub role: Role,
}
