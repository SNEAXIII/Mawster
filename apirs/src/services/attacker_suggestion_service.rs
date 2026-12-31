//! Attackers suggested on a war node: the champions the alliance already sent against its defender.

use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};

use sqlx::PgPool;
use uuid::Uuid;

use crate::{
    dto::attacker_suggestion_dto::{
        MatchupReferenceFightResponse, SuggestedAttackerResponse, SuggestedAttackersResponse,
        SuggestedPlayerResponse,
    },
    enums::game::{AttackPreference, SeasonFormat},
    models::war_model::War,
    repositories::{
        attacker_suggestion_repository::{self, ImportedFight, RecordedFight},
        fight_record_repository::{self, TeamRow},
        war_repository,
    },
    services::{
        matchup_ranking::{CountedFight, MatchupChampion, MatchupSuccess, rank_matchups},
        roster_service,
        war_attack_service::{self, AttackerAvailability, AvailableAttackersQuery},
        war_service,
    },
    shared::error::{ApiResult, unprocessable},
};

pub async fn get_one_fight_suggestion(
    pool: &PgPool,
    war: &War,
    bg: i32,
    node: i32,
    all_nodes: bool,
) -> ApiResult<SuggestedAttackersResponse> {
    let format = war_service::war_format(pool, Some(war)).await?;
    war_attack_service::assert_node_on_map(format, node)?;
    let Some(placement) = war_repository::find_placement(pool, war.id, bg, node).await? else {
        return Err(unprocessable(
            "This node has no defender — place a defender first",
        ));
    };
    let mut fights = counted_fights(pool, war, placement.champion_id, format).await?;
    // Before the filter: having fought the defender on any node is enough.
    let fought = accounts_by_champion(&fights);

    let has_fights_on_node = fights.iter().any(|fight| fight.node_number == node);
    let is_fallback = !(all_nodes || has_fights_on_node);

    if !(all_nodes || is_fallback) {
        fights.retain(|fight| fight.node_number == node);
    }
    let items = if fights.is_empty() {
        Vec::new()
    } else {
        suggestions(pool, war, format, bg, node, fights, &fought).await?
    };
    Ok(SuggestedAttackersResponse {
        items,
        all_nodes: all_nodes || is_fallback,
        is_fallback,
    })
}

/// Accounts that already fought the defender, by attacking champion.
type Fought = HashMap<Uuid, HashSet<Uuid>>;

fn accounts_by_champion(fights: &[CountedFight]) -> Fought {
    let mut fought = Fought::new();
    for fight in fights {
        if let Some(account) = fight.game_account_id {
            fought.entry(fight.champion.id).or_default().insert(account);
        }
    }
    fought
}

/// Recorded and imported fights against the defender, on every node.
async fn counted_fights(
    pool: &PgPool,
    war: &War,
    defender_id: Uuid,
    format: SeasonFormat,
) -> sqlx::Result<Vec<CountedFight>> {
    let alliance_id = war.alliance_id;
    let recorded = attacker_suggestion_repository::recorded_fights(
        pool,
        alliance_id,
        war.id,
        defender_id,
        format,
    )
    .await?;
    let imported =
        attacker_suggestion_repository::imported_fights(pool, alliance_id, defender_id, format)
            .await?;

    let war_ids: HashSet<Uuid> = recorded.iter().map(|fight| fight.war_id).collect();
    let war_ids = Vec::from_iter(war_ids);
    let synergies = fight_record_repository::team_synergies(pool, &war_ids).await?;
    let prefights = fight_record_repository::team_prefights(pool, &war_ids).await?;
    // A synergy follows its attacker on every node, a prefight targets one node.
    let synergies = supports_by(synergies, |row| Some(row.key));
    let prefights = supports_by(prefights, |row| row.node);

    let mut fights = Vec::new();
    for fight in recorded {
        let attacker = (fight.war_id, fight.battlegroup, fight.attacker_id);
        let node = (fight.war_id, fight.battlegroup, fight.node_number);
        let mut counted = from_record(fight);
        counted.synergy_carriers = synergies.get(&attacker).cloned().unwrap_or_default();
        counted.prefights = prefights.get(&node).cloned().unwrap_or_default();
        fights.push(counted);
    }
    for fight in imported {
        fights.push(from_import(fight));
    }
    Ok(fights)
}

type Supports<T> = HashMap<(Uuid, i32, T), Vec<MatchupChampion>>;

/// The distinct champions brought for each (war, battlegroup, target).
fn supports_by<T: Eq + std::hash::Hash>(
    rows: Vec<TeamRow>,
    target: impl Fn(&TeamRow) -> Option<T>,
) -> Supports<T> {
    let mut supports = Supports::new();
    for row in rows {
        let Some(target) = target(&row) else { continue };
        let key = (row.war_id, row.battlegroup, target);
        let champions: &mut Vec<MatchupChampion> = supports.entry(key).or_default();
        let already_there = champions
            .iter()
            .any(|champion| champion.id == row.champion_id);
        if !already_there {
            champions.push(MatchupChampion {
                id: row.champion_id,
                name: row.champion_name,
                alias: None,
                champion_class: row.champion_class,
                image_url: row.image_url,
            });
        }
    }
    supports
}

/// Its supports are filled in by the caller.
fn from_record(fight: RecordedFight) -> CountedFight {
    CountedFight {
        champion: MatchupChampion {
            id: fight.champion_id,
            name: fight.champion_name,
            alias: fight.champion_alias,
            champion_class: fight.champion_class,
            image_url: fight.image_url,
        },
        node_number: fight.node_number,
        ko_count: fight.ko_count,
        season_number: fight.season_number,
        created_at: fight.created_at,
        game_account_id: Some(fight.game_account_id),
        tier: fight.tier,
        display: MatchupReferenceFightResponse {
            is_imported: false,
            attacker_stars: Some(fight.attacker_stars),
            attacker_rank: Some(fight.attacker_rank),
            attacker_ascension: Some(fight.attacker_ascension),
            defender_stars: Some(fight.defender_stars),
            defender_rank: Some(fight.defender_rank),
            defender_ascension: Some(fight.defender_ascension),
        },
        synergy_carriers: Vec::new(),
        prefights: Vec::new(),
    }
}

fn from_import(fight: ImportedFight) -> CountedFight {
    CountedFight {
        champion: MatchupChampion {
            id: fight.champion_id,
            name: fight.champion_name,
            alias: fight.champion_alias,
            champion_class: fight.champion_class,
            image_url: fight.image_url,
        },
        node_number: fight.node_number,
        ko_count: fight.ko_count,
        season_number: fight.season_number,
        created_at: fight.created_at,
        game_account_id: None,
        tier: None,
        display: MatchupReferenceFightResponse {
            is_imported: true,
            ..Default::default()
        },
        synergy_carriers: Vec::new(),
        prefights: Vec::new(),
    }
}

/// The ranked champions, each with the battlegroup's players who own it.
async fn suggestions(
    pool: &PgPool,
    war: &War,
    format: SeasonFormat,
    bg: i32,
    node: i32,
    fights: Vec<CountedFight>,
    fought: &Fought,
) -> ApiResult<Vec<SuggestedAttackerResponse>> {
    let query = AvailableAttackersQuery {
        node_number: Some(node),
        ..Default::default()
    };
    let entries =
        war_attack_service::attacker_availability(pool, war.alliance_id, bg, war, format, &query)
            .await?;
    let saga = roster_service::current_saga(pool).await?;

    let mut copies: HashMap<Uuid, Vec<AttackerAvailability>> = HashMap::new();
    for entry in entries {
        copies
            .entry(entry.copy.champion_id)
            .or_default()
            .push(entry);
    }

    let mut items = Vec::new();
    for matchup in rank_matchups(fights, node) {
        let id = matchup.champion.id;
        let copies = copies.remove(&id).unwrap_or_default();
        let fought = fought.get(&id).cloned().unwrap_or_default();
        let roles = saga.get(&id).copied().unwrap_or_default();
        items.push(suggestion(matchup, roles, rank_players(copies, &fought)));
    }
    Ok(items)
}

fn suggestion(
    matchup: MatchupSuccess,
    (is_saga_attacker, is_saga_defender): (bool, bool),
    players: Vec<SuggestedPlayerResponse>,
) -> SuggestedAttackerResponse {
    SuggestedAttackerResponse {
        champion_id: matchup.champion.id,
        champion_name: matchup.champion.name,
        champion_alias: matchup.champion.alias,
        champion_class: matchup.champion.champion_class,
        image_url: matchup.champion.image_url,
        is_saga_attacker,
        is_saga_defender,
        success_rate: matchup.success_rate,
        fight_count: matchup.fight_count,
        ko_count: matchup.ko_count,
        node_fight_count: matchup.node_fight_count,
        seasons: matchup.seasons,
        tiers: matchup.tiers,
        reference_fight: matchup.reference_fight,
        synergy_carriers: matchup.synergy_carriers,
        prefights: matchup.prefights,
        players,
    }
}

/// Stars first, then an ascension is worth half a rank (doubled to stay an integer).
const fn copy_strength(entry: &AttackerAvailability) -> (i32, i32) {
    (entry.copy.stars, entry.copy.rank * 2 + entry.copy.ascension)
}

/// One champion's roster entries, cut to each player's best copy and put in proposal order.
fn rank_players(
    entries: Vec<AttackerAvailability>,
    fought: &HashSet<Uuid>,
) -> Vec<SuggestedPlayerResponse> {
    let mut entries = best_copies(entries);
    // `false` sorts before `true`: each line reads "last if".
    entries.sort_by_cached_key(|entry| {
        let preference = entry.copy.attack_preference;
        (
            entry.reason.is_some(),
            preference == AttackPreference::Detested,
            !fought.contains(&entry.copy.game_account_id),
            Reverse(copy_strength(entry)),
            preference != AttackPreference::Preferred,
            entry.game_pseudo.to_lowercase(),
        )
    });

    let mut players = Vec::new();
    for entry in entries {
        let copy = entry.copy;
        players.push(SuggestedPlayerResponse {
            game_account_id: copy.game_account_id,
            game_pseudo: entry.game_pseudo,
            champion_user_id: copy.id,
            rarity: format!("{}r{}", copy.stars, copy.rank),
            ascension: copy.ascension,
            attack_preference: copy.attack_preference,
            has_fought: fought.contains(&copy.game_account_id),
            unavailable_reason: entry.reason,
        });
    }
    players
}

/// Each player's best copy: an available one first, then the strongest.
fn best_copies(mut entries: Vec<AttackerAvailability>) -> Vec<AttackerAvailability> {
    entries.sort_by_key(|entry| {
        let available = entry.reason.is_none();
        Reverse((available, copy_strength(entry), entry.copy.signature))
    });
    let mut seen = HashSet::new();
    entries.retain(|entry| seen.insert(entry.copy.game_account_id));
    entries
}
