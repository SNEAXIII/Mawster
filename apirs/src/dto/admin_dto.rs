//! `/admin/*` queries and rows on the wire.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;
use validator::Validate;

use crate::enums::role::Role;

#[derive(Debug, Deserialize, Validate, utoipa::IntoParams)]
pub struct UsersQuery {
    #[serde(default = "one")]
    #[validate(range(min = 1))]
    pub page: i64,
    #[serde(default = "ten")]
    #[validate(range(min = 1))]
    pub size: i64,
    pub status: Option<String>,
    pub role: Option<Role>,
    pub search: Option<String>,
}

const fn one() -> i64 {
    1
}

const fn ten() -> i64 {
    10
}

#[derive(Debug, sqlx::FromRow, Serialize, utoipa::ToSchema)]
pub struct UserAdminViewSingleUser {
    pub login: String,
    pub role: Role,
    pub id: Uuid,
    pub created_at: DateTime<Utc>,
    pub last_login_date: Option<DateTime<Utc>>,
    pub disabled_at: Option<DateTime<Utc>>,
    pub deleted_at: Option<DateTime<Utc>>,
}

#[derive(Debug, sqlx::FromRow, Serialize, utoipa::ToSchema)]
pub struct AllianceSnapshotStatResponse {
    pub alliance_id: Uuid,
    pub alliance_name: String,
    pub created_at: DateTime<Utc>,
    /// Snapshotted wars.
    pub war_count: i64,
    pub last_war_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Deserialize, Validate, utoipa::IntoParams)]
pub struct AuditQuery {
    pub router: Option<String>,
    pub route: Option<String>,
    pub method: Option<String>,
    pub result: Option<AuditResult>,
    pub user_id: Option<Uuid>,
    #[serde(default, deserialize_with = "aware_option")]
    pub date_from: Option<DateTime<Utc>>,
    #[serde(default, deserialize_with = "aware_option")]
    pub date_to: Option<DateTime<Utc>>,
    #[serde(default = "one")]
    #[validate(range(min = 1))]
    pub page: i64,
    #[serde(default = "twenty")]
    #[validate(range(min = 1, max = 100))]
    pub size: i64,
}

const fn twenty() -> i64 {
    20
}

#[derive(Debug, Clone, Copy, Deserialize, Serialize, PartialEq, Eq, utoipa::ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum AuditResult {
    Success,
    Refused,
    Error,
}

/// `AwareDatetime`: an offset is required.
fn aware_option<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<DateTime<Utc>>, D::Error> {
    let raw: Option<String> = Option::deserialize(deserializer)?;
    raw.map(|r| {
        DateTime::parse_from_rfc3339(&r)
            .map(|v| v.with_timezone(&Utc))
            .map_err(|_| serde::de::Error::custom("Input should have timezone info"))
    })
    .transpose()
}

#[derive(Debug, Deserialize, Validate, utoipa::IntoParams)]
pub struct PurgeQuery {
    #[serde(deserialize_with = "aware")]
    pub before: DateTime<Utc>,
    pub scope: PurgeScope,
}

fn aware<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<DateTime<Utc>, D::Error> {
    aware_option(deserializer)?.ok_or_else(|| serde::de::Error::custom("Field required"))
}

#[derive(Debug, Clone, Copy, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum PurgeScope {
    Anonymous,
    Users,
    Admins,
}
