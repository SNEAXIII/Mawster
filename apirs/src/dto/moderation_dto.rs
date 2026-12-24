//! Moderation queries and rows on the wire.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;
use validator::Validate;

use crate::enums::game::NoteReportStatus;

#[derive(Debug, Deserialize, Validate, utoipa::IntoParams)]
pub struct ReportsQuery {
    pub status: Option<NoteReportStatus>,
    pub alliance_id: Option<Uuid>,
    #[serde(default = "one")]
    pub page: i64,
    #[serde(default = "twenty")]
    pub size: i64,
}

const fn one() -> i64 {
    1
}

const fn twenty() -> i64 {
    20
}

#[derive(Debug, Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct MuteResponse {
    pub id: Uuid,
    pub user_id: Uuid,
    pub user_login: Option<String>,
    pub reason: String,
    pub created_at: DateTime<Utc>,
    pub expires_at: Option<DateTime<Utc>>,
    pub lifted_at: Option<DateTime<Utc>>,
    pub muted_by_login: Option<String>,
}

#[derive(Debug, Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct WarnResponse {
    pub id: Uuid,
    pub user_id: Uuid,
    pub user_login: Option<String>,
    pub reason: String,
    pub created_at: DateTime<Utc>,
    pub warned_by_login: Option<String>,
}

#[derive(Debug, sqlx::FromRow, Serialize, utoipa::ToSchema)]
pub struct NoteReportResponse {
    pub battlegroup: i32,
    pub node_number: i32,
    pub id: Uuid,
    pub note_id: Uuid,
    pub alliance_id: Uuid,
    pub alliance_name: Option<String>,
    pub note_content: String,
    pub note_deleted: bool,
    pub reporter_pseudo: Option<String>,
    pub reason: Option<String>,
    pub status: NoteReportStatus,
    pub created_at: DateTime<Utc>,
}
