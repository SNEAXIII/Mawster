//! A season row.

use uuid::Uuid;

use crate::enums::game::{SeasonFormat, SeasonStatus};

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct Season {
    pub id: Uuid,
    pub number: i32,
    pub status: SeasonStatus,
    pub format: SeasonFormat,
}
