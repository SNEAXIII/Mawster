//! A war row, with its bans and season loaded alongside.

use chrono::{DateTime, Utc};
use uuid::Uuid;

use crate::enums::game::WarStatus;
use crate::models::season_model::Season;

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct War {
    pub id: Uuid,
    pub alliance_id: Uuid,
    pub season_id: Option<Uuid>,
    pub opponent_name: String,
    pub status: WarStatus,
    pub created_by_id: Uuid,
    pub win: Option<bool>,
    pub opponent_deaths: Option<i32>,
    pub elo_change: Option<i32>,
    pub tier: Option<i32>,
    pub snapshotted_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    #[sqlx(skip)]
    pub bans: Vec<Uuid>,
    #[sqlx(skip)]
    pub season: Option<Season>,
}
