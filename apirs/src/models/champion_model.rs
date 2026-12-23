//! The `champion` catalog row.

use serde::Serialize;
use sqlx::FromRow;
use uuid::Uuid;

#[derive(Debug, Clone, FromRow, Serialize)]
pub struct Champion {
    pub id: Uuid,
    pub name: String,
    pub champion_class: String,
    pub image_url: Option<String>,
    pub is_7_stars_available: bool,
    pub is_ascendable: bool,
    pub has_prefight: bool,
    pub alias: Option<String>,
}

#[macro_export]
macro_rules! champion_columns {
    ($p:literal) => {
        concat!(
            $p, ".id, ", $p, ".name, ", $p, ".champion_class, ", $p, ".image_url, ",
            $p, ".is_7_stars_available, ", $p, ".is_ascendable, ", $p, ".has_prefight, ", $p, ".alias"
        )
    };
}
