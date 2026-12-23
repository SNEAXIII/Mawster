//! `/admin/seasons/{id}/saga` on the wire.

use serde::Serialize;
use uuid::Uuid;

#[derive(Debug, Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct SagaRoleResponse {
    pub season_id: Uuid,
    pub champion_id: Uuid,
    pub is_saga_attacker: bool,
    pub is_saga_defender: bool,
}
