//! `/game-accounts` on the wire.

use std::sync::LazyLock;

use chrono::{DateTime, Utc};
use regex::Regex;
use serde::{Deserialize, Serialize};
use uuid::Uuid;
use validator::Validate;

use crate::models::game_account_model::GameAccount;

pub static PSEUDO_RE: LazyLock<Regex> = LazyLock::new(|| {
    #[allow(clippy::unwrap_used)]
    Regex::new(r"^[a-zA-Z0-9 ]+$").unwrap()
});

#[derive(Debug, Deserialize, Validate)]
pub struct GameAccountCreateRequest {
    #[validate(length(min = 2, max = 16), regex(path = *PSEUDO_RE))]
    pub game_pseudo: String,
    #[serde(default)]
    pub is_primary: bool,
}

#[derive(Debug, Serialize)]
pub struct GameAccountResponse {
    pub id: Uuid,
    pub user_id: Uuid,
    pub alliance_id: Option<Uuid>,
    pub alliance_group: Option<i32>,
    pub alliance_tag: Option<String>,
    pub alliance_name: Option<String>,
    pub game_pseudo: String,
    pub is_primary: bool,
    pub created_at: DateTime<Utc>,
}

impl GameAccountResponse {
    /// `alliance` is `(tag, name)` when the alliance was loaded alongside.
    pub fn new(account: GameAccount, alliance: Option<(String, String)>) -> Self {
        let (alliance_tag, alliance_name) = alliance.unzip();
        Self {
            id: account.id,
            user_id: account.user_id,
            alliance_id: account.alliance_id,
            alliance_group: account.alliance_group,
            alliance_tag,
            alliance_name,
            game_pseudo: account.game_pseudo,
            is_primary: account.is_primary,
            created_at: account.created_at,
        }
    }
}

#[derive(Debug, Serialize)]
pub struct DeletedGameAccountResponse {
    pub id: Uuid,
    pub game_pseudo: String,
    pub created_at: DateTime<Utc>,
    pub deleted_at: Option<DateTime<Utc>>,
    pub restorable_until: Option<DateTime<Utc>>,
}

#[derive(Debug, Deserialize, Validate)]
pub struct MasteryUpsertItem {
    pub mastery_id: Uuid,
    #[validate(range(min = 0))]
    pub unlocked: i64,
    #[validate(range(min = 0))]
    pub attack: i64,
    #[validate(range(min = 0))]
    pub defense: i64,
}

/// A JSON array body.
#[derive(Debug, Deserialize)]
#[serde(transparent)]
pub struct MasteryUpsertBody(pub Vec<MasteryUpsertItem>);

impl Validate for MasteryUpsertBody {
    fn validate(&self) -> Result<(), validator::ValidationErrors> {
        self.0.iter().try_for_each(Validate::validate)
    }
}

#[derive(Debug, Serialize)]
pub struct GameAccountMasteryResponse {
    pub id: Option<Uuid>,
    pub mastery_id: Uuid,
    pub mastery_name: String,
    pub mastery_max_value: i32,
    pub mastery_order: i32,
    pub unlocked: i32,
    pub attack: i32,
    pub defense: i32,
}
