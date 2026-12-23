//! A roster entry: one player's copy of a champion.

use sqlx::FromRow;
use uuid::Uuid;

use crate::enums::game::{AttackPreference, rarity};

#[derive(Debug, Clone, FromRow)]
pub struct ChampionUser {
    pub id: Uuid,
    pub game_account_id: Uuid,
    pub champion_id: Uuid,
    pub stars: i32,
    pub rank: i32,
    pub signature: i32,
    pub ascension: i32,
    pub attack_preference: AttackPreference,
}

impl ChampionUser {
    pub fn rarity(&self) -> String {
        rarity(self.stars, self.rank)
    }
}

#[macro_export]
macro_rules! champion_user_columns {
    ($p:literal) => {
        concat!(
            $p, ".id, ", $p, ".game_account_id, ", $p, ".champion_id, ", $p, ".stars, ",
            $p, ".rank, ", $p, ".signature, ", $p, ".ascension, ", $p, ".attack_preference"
        )
    };
}
