//! Vision rows: an import, its jobs (one per screenshot) and what the model read.

use chrono::{DateTime, Utc};
use uuid::Uuid;

use crate::enums::game::{VisionImportStatus, VisionJobStatus};

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct Import {
    pub id: Uuid,
    pub game_account_id: Uuid,
    pub created_at: DateTime<Utc>,
    pub status: VisionImportStatus,
    pub screens_total: i32,
    pub screens_done: i32,
    pub share_dataset: bool,
}

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct Job {
    pub id: Uuid,
    pub import_id: Uuid,
    pub status: VisionJobStatus,
    pub object_key: String,
    pub filename: Option<String>,
    pub error: Option<String>,
}

#[derive(sqlx::FromRow)]
pub struct PredictionRow {
    pub id: Uuid,
    pub job_id: Uuid,
    pub champion_name: Option<String>,
    pub champion_class: Option<String>,
    pub stars: i32,
    pub rank: i32,
    pub signature: i32,
    pub ascension: i32,
    pub confidence: f64,
    pub preview_left: Option<f64>,
    pub preview_right: Option<f64>,
    pub preview_top: Option<f64>,
    pub preview_bottom: Option<f64>,
}
