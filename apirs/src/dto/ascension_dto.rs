//! `/admin/ascension-requests` on the wire.

use serde::Serialize;
use uuid::Uuid;

#[derive(Debug, Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct AscensionRequestResponse {
    pub id: Uuid,
    pub champion_name: String,
    pub image_url: Option<String>,
    pub requester_login: String,
}
