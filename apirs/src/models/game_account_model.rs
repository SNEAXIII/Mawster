//! The `game_account` and mastery rows.

use chrono::{DateTime, Utc};
use sqlx::FromRow;
use uuid::Uuid;

#[derive(Debug, Clone, FromRow)]
pub struct GameAccount {
    pub id: Uuid,
    pub user_id: Uuid,
    pub alliance_id: Option<Uuid>,
    pub alliance_group: Option<i32>,
    pub game_pseudo: String,
    pub is_primary: bool,
    pub created_at: DateTime<Utc>,
    pub deleted_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, FromRow)]
pub struct Mastery {
    pub id: Uuid,
    pub name: String,
    pub max_value: i32,
    pub order: i32,
}

/// An account's id and in-game name.
pub struct AccountPseudo {
    pub id: Uuid,
    pub game_pseudo: String,
}
