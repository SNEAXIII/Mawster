//! Defense plan and template rows, each with its nodes.

use chrono::{DateTime, Utc};
use uuid::Uuid;

use crate::enums::game::{AttackPreference, SeasonFormat};

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct ChampionFields {
    pub champion_id: Uuid,
    pub champion_name: String,
    pub champion_alias: Option<String>,
    pub champion_class: String,
    pub champion_image_url: Option<String>,
    pub champion_is_ascendable: bool,
}

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct PlanNode {
    pub id: Uuid,
    pub node_number: i32,
    pub champion_user_id: Option<Uuid>,
    pub placed_by_id: Option<Uuid>,
    pub placed_by_pseudo: Option<String>,
    #[sqlx(flatten)]
    pub champion: ChampionFields,
    pub cu_game_account_id: Option<Uuid>,
    pub cu_pseudo: Option<String>,
    pub cu_stars: Option<i32>,
    pub cu_rank: Option<i32>,
    pub cu_signature: Option<i32>,
    pub cu_ascension: Option<i32>,
    pub cu_attack_preference: Option<AttackPreference>,
}

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct Plan {
    pub id: Uuid,
    pub alliance_id: Uuid,
    pub battlegroup: i32,
    pub format: SeasonFormat,
    pub name: String,
    pub source_template_id: Option<Uuid>,
    pub created_at: DateTime<Utc>,
    #[sqlx(skip)]
    pub nodes: Vec<PlanNode>,
}

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct TemplateNode {
    pub node_number: i32,
    #[sqlx(flatten)]
    pub champion: ChampionFields,
}

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct Template {
    pub id: Uuid,
    pub alliance_id: Uuid,
    pub format: SeasonFormat,
    pub name: String,
    pub created_at: DateTime<Utc>,
    #[sqlx(skip)]
    pub nodes: Vec<TemplateNode>,
}
