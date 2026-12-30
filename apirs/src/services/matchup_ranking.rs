//! How well each champion did against one defender: pure functions over its counted fights.

use std::{
    cmp::Reverse,
    collections::{BTreeSet, HashMap},
};

use chrono::{DateTime, Utc};
use uuid::Uuid;

use crate::dto::attacker_suggestion_dto::{MatchupReferenceFightResponse, SupportUseResponse};

#[derive(Debug, Clone)]
pub struct MatchupChampion {
    pub id: Uuid,
    pub name: String,
    pub alias: Option<String>,
    pub champion_class: String,
    pub image_url: Option<String>,
}

/// One fight against the defender. An import has no player and no tier.
#[derive(Debug, Clone)]
pub struct CountedFight {
    pub champion: MatchupChampion,
    pub node_number: i32,
    pub ko_count: i32,
    pub season_number: i32,
    pub created_at: DateTime<Utc>,
    pub game_account_id: Option<Uuid>,
    pub tier: Option<i32>,
    /// What the front shows when this fight is the reference one.
    pub display: MatchupReferenceFightResponse,
    /// Distinct champions: two players can bring the same prefight to one node.
    pub synergy_carriers: Vec<MatchupChampion>,
    pub prefights: Vec<MatchupChampion>,
}

/// Every counted fight of one champion, summed up.
#[derive(Debug)]
pub struct MatchupSuccess {
    pub champion: MatchupChampion,
    pub success_rate: f64,
    pub fight_count: usize,
    pub ko_count: i32,
    pub node_fight_count: usize,
    pub seasons: Vec<i32>,
    pub tiers: Vec<i32>,
    pub reference_fight: MatchupReferenceFightResponse,
    pub synergy_carriers: Vec<SupportUseResponse>,
    pub prefights: Vec<SupportUseResponse>,
}

/// How many fights each champion supported, most used first, then by name.
/// `supports_of` picks the list to count: `|fight| &fight.prefights`.
pub fn support_uses(
    fights: &[CountedFight],
    supports_of: impl Fn(&CountedFight) -> &[MatchupChampion],
) -> Vec<SupportUseResponse> {
    let mut by_champion: HashMap<Uuid, SupportUseResponse> = HashMap::new();
    for fight in fights {
        for champion in supports_of(fight) {
            let first_use = SupportUseResponse {
                champion_id: champion.id,
                champion_name: champion.name.clone(),
                champion_class: champion.champion_class.clone(),
                image_url: champion.image_url.clone(),
                fight_count: 0,
            };
            let entry = by_champion.entry(champion.id).or_insert(first_use);
            entry.fight_count += 1;
        }
    }

    let mut uses = Vec::from_iter(by_champion.into_values());
    uses.sort_by_cached_key(|entry| (Reverse(entry.fight_count), entry.champion_name.clone()));
    uses
}

/// Deathless fights over deathless fights plus every KO, as a percentage.
/// Multiply by 100 first: 29 / 100 * 100 is 28.999..., which the front would round down.
pub fn success_rate(fights: &[CountedFight]) -> f64 {
    let mut ko_count = 0;
    let mut deathless_count = 0;
    for fight in fights {
        if fight.ko_count == 0 {
            deathless_count += 1;
        } else {
            ko_count += fight.ko_count;
        }
    }
    f64::from(deathless_count * 100) / f64::from(deathless_count + ko_count)
}

/// The latest deathless fight, otherwise the latest one. `None` when there is no fight.
/// Latest is by season first: an import is created long after it was fought.
pub fn reference_fight(fights: &[CountedFight]) -> Option<&CountedFight> {
    // `max_by_key` keeps the last of equal fights, Python the first.
    fights
        .iter()
        .rev()
        .max_by_key(|fight| (fight.ko_count == 0, fight.season_number, fight.created_at))
}

/// One entry per attacking champion: best success rate first, then most fights, then name.
pub fn rank_matchups(fights: Vec<CountedFight>, node: i32) -> Vec<MatchupSuccess> {
    let mut by_champion: HashMap<Uuid, Vec<CountedFight>> = HashMap::new();
    for fight in fights {
        by_champion
            .entry(fight.champion.id)
            .or_default()
            .push(fight);
    }

    let mut matchups = Vec::new();
    for group in by_champion.into_values() {
        let Some(reference) = reference_fight(&group) else {
            continue;
        };
        // A `BTreeSet` keeps its values distinct and sorted.
        let seasons: BTreeSet<i32> = group.iter().map(|fight| fight.season_number).collect();
        let tiers: BTreeSet<i32> = group.iter().filter_map(|fight| fight.tier).collect();
        let on_node = group.iter().filter(|fight| fight.node_number == node);

        matchups.push(MatchupSuccess {
            champion: reference.champion.clone(),
            success_rate: success_rate(&group),
            fight_count: group.len(),
            ko_count: group.iter().map(|fight| fight.ko_count).sum(),
            node_fight_count: on_node.count(),
            seasons: Vec::from_iter(seasons),
            tiers: Vec::from_iter(tiers),
            reference_fight: reference.display.clone(),
            synergy_carriers: support_uses(&group, |fight| &fight.synergy_carriers),
            prefights: support_uses(&group, |fight| &fight.prefights),
        });
    }

    matchups.sort_by(|a, b| {
        b.success_rate
            .total_cmp(&a.success_rate)
            .then_with(|| b.fight_count.cmp(&a.fight_count))
            .then_with(|| a.champion.name.cmp(&b.champion.name))
    });
    matchups
}
