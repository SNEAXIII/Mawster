//! An alliance row.

use chrono::{DateTime, Utc};
use uuid::Uuid;

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct Alliance {
    pub id: Uuid,
    pub name: String,
    pub tag: String,
    pub owner_id: Uuid,
    pub elo: i32,
    pub tier: i32,
    pub created_at: DateTime<Utc>,
    pub deleted_at: Option<DateTime<Utc>>,
}
