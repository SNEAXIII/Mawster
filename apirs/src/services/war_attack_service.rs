//! War attackers: quotas, lanes, assists, synergies, prefights (`WarService` part 2).

use std::collections::{HashMap, HashSet};

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use uuid::Uuid;

use validator::{Validate, ValidationError};

use crate::dto::attacker_suggestion_dto::AttackerUnavailableReason;
use crate::dto::war_placement_dto::WarPlacementResponse;
use crate::enums::game::{AttackPreference, FightStatus, SeasonFormat};
use crate::models::game_account_model::AccountPseudo;
use crate::repositories::champion_repository;
use crate::repositories::war_attack_repository::{
    self, AccountNode, AttackerCopy, Entry, RosterCopy,
};
use crate::repositories::war_repository;
use crate::services::game_account_service;
use crate::services::roster_service::{self, CHAMPION_USER_NOT_FOUND};
use crate::services::season_service::for_format;
use crate::services::war_service::{
    self, Placement, War, assert_attacker_unlocked, get_placement, placement_response, sync_node,
};
use crate::shared::error::{ApiResult, bad_request, conflict, forbidden, not_found, unprocessable};
use crate::shared::extract::py_bool;

const CHAMPION_NOT_IN_ALLIANCE_BG: &str =
    "This champion does not belong to a member of this alliance battlegroup";
const NO_ATTACKER_ASSIGNED_ON_NODE: &str = "No attacker assigned to this node";
const KO_COUNT_NO_ATTACKER_ASSIGNED: &str =
    "Cannot update KO count: no attacker assigned to this node";

// ─── Requests ──────────────────────────────────────────────────

#[derive(Debug, Deserialize, Validate, utoipa::ToSchema)]
pub struct WarAttackerAssignRequest {
    pub champion_user_id: Uuid,
}

pub use crate::dto::war_dto::WarBoostUpdateRequest;

#[derive(Debug, Deserialize, Validate, utoipa::ToSchema)]
pub struct WarKoUpdateRequest {
    #[validate(range(min = 0, max = 10))]
    pub ko_count: i32,
}

fn exactly_one(
    champion_user_id: Option<Uuid>,
    champion_id: Option<Uuid>,
) -> Result<(), ValidationError> {
    if champion_user_id.is_none() == champion_id.is_none() {
        return Err(ValidationError::new("value_error")
            .with_message("Give exactly one of champion_user_id or champion_id".into()));
    }
    Ok(())
}

#[derive(Debug, Deserialize, Validate, utoipa::ToSchema)]
#[validate(schema(function = "synergy_provider"))]
pub struct WarSynergyCreateRequest {
    #[serde(default)]
    pub champion_user_id: Option<Uuid>,
    #[serde(default)]
    pub champion_id: Option<Uuid>,
    pub target_champion_user_id: Uuid,
}

fn synergy_provider(body: &WarSynergyCreateRequest) -> Result<(), ValidationError> {
    exactly_one(body.champion_user_id, body.champion_id)
}

#[derive(Debug, Deserialize, Validate, utoipa::ToSchema)]
#[validate(schema(function = "prefight_provider"))]
pub struct WarPrefightCreateRequest {
    #[serde(default)]
    pub champion_user_id: Option<Uuid>,
    #[serde(default)]
    pub champion_id: Option<Uuid>,
    #[validate(range(min = 1, max = 50))]
    pub target_node_number: i32,
    #[serde(default)]
    pub game_account_id: Option<Uuid>,
}

fn prefight_provider(body: &WarPrefightCreateRequest) -> Result<(), ValidationError> {
    exactly_one(body.champion_user_id, body.champion_id)?;
    if body.champion_id.is_some() && body.game_account_id.is_none() {
        return Err(ValidationError::new("value_error").with_message(
            "An unrecorded pre-fight needs the game_account_id of its owner".into(),
        ));
    }
    Ok(())
}

#[derive(Debug, Default, Deserialize, Validate, utoipa::IntoParams)]
pub struct AvailableAttackersQuery {
    pub attacker_id: Option<Uuid>,
    pub node_number: Option<i32>,
    #[serde(default, deserialize_with = "py_bool::default_false")]
    pub include_defense: bool,
    pub assist_node_number: Option<i32>,
}

#[derive(Debug, Deserialize, Validate, utoipa::IntoParams)]
pub struct AvailablePrefightQuery {
    #[serde(default, deserialize_with = "py_bool::default_false")]
    pub include_defense: bool,
    pub node_number: Option<i32>,
}

// ─── Lanes & quotas ────────────────────────────────────────────

/// `regular_node_slot`: zone and lane / group / pattern indexes of a regular node.
fn slot(node: i32) -> Option<(u8, HashSet<i32>)> {
    let tier1: Vec<HashSet<i32>> = (1..10).map(|k| HashSet::from([k, k + 9])).collect();
    let tier2: Vec<HashSet<i32>> = (1..10).map(|k| HashSet::from([k + 18, k + 27])).collect();
    let mini: Vec<HashSet<i32>> = vec![
        HashSet::from([37, 38, 39]),
        HashSet::from([40, 41, 42]),
        HashSet::from([43, 44, 45]),
    ];
    let boss: Vec<HashSet<i32>> = vec![HashSet::from([46, 48, 50]), HashSet::from([47, 49, 50])];
    for (zone, groups) in [(1u8, tier1), (2, tier2), (3, mini), (4, boss)] {
        let idx: HashSet<i32> = groups
            .iter()
            .enumerate()
            .filter(|(_, g)| g.contains(&node))
            .filter_map(|(i, _)| i32::try_from(i + 1).ok())
            .collect();
        if !idx.is_empty() {
            return Some((zone, idx));
        }
    }
    None
}

fn regular_lanes_compatible(nodes: &HashSet<i32>) -> bool {
    let slots: Vec<(u8, HashSet<i32>)> = nodes.iter().filter_map(|n| slot(*n)).collect();
    for zone in [1u8, 2, 4] {
        let sets: Vec<&HashSet<i32>> = slots
            .iter()
            .filter(|(z, _)| *z == zone)
            .map(|(_, s)| s)
            .collect();
        if let Some((first, rest)) = sets.split_first() {
            let inter = rest.iter().fold((*first).clone(), |acc, s| {
                acc.intersection(s).copied().collect()
            });
            if inter.is_empty() {
                return false;
            }
        }
    }
    let groups: Vec<i32> = slots
        .iter()
        .filter(|(z, _)| *z == 3)
        .flat_map(|(_, s)| s.iter().copied())
        .collect();
    groups.len() == groups.iter().collect::<HashSet<_>>().len()
}

fn assert_lanes_compatible(others: &HashSet<i32>, node: i32) -> ApiResult<()> {
    let mut all = others.clone();
    all.insert(node);
    if !regular_lanes_compatible(&all) {
        return Err(conflict(format!(
            "Node {node} is outside the lanes this member already uses in this battlegroup"
        )));
    }
    Ok(())
}

fn by_account(rows: Vec<AccountNode>) -> HashMap<Uuid, HashSet<i32>> {
    let mut nodes: HashMap<Uuid, HashSet<i32>> = HashMap::new();
    for row in rows {
        nodes
            .entry(row.game_account_id)
            .or_default()
            .insert(row.node_number);
    }
    nodes
}

async fn nodes_by_account(
    pool: &PgPool,
    war_id: Uuid,
    bg: i32,
) -> sqlx::Result<HashMap<Uuid, HashSet<i32>>> {
    Ok(by_account(
        war_attack_repository::attacked_nodes(pool, war_id, bg).await?,
    ))
}

async fn provider_nodes_by_account(
    pool: &PgPool,
    war_id: Uuid,
    bg: i32,
) -> sqlx::Result<HashMap<Uuid, HashSet<i32>>> {
    Ok(by_account(
        war_attack_repository::provided_nodes(pool, war_id, bg).await?,
    ))
}

/// Copies (or unrecorded champions) each account already brings to this battlegroup.
async fn taken_attackers(
    pool: &PgPool,
    war_id: Uuid,
    bg: i32,
    exclude_node: Option<i32>,
) -> sqlx::Result<HashMap<Uuid, HashSet<Uuid>>> {
    let mut taken: HashMap<Uuid, HashSet<Uuid>> = HashMap::new();
    let nodes = war_attack_repository::attacks(pool, war_id, bg).await?;
    for attack in nodes {
        if Some(attack.node_number) != exclude_node {
            taken
                .entry(attack.game_account_id)
                .or_default()
                .insert(attack.attacker_champion_user_id);
        }
    }
    for rows in [
        war_attack_repository::synergy_slots(pool, war_id, bg).await?,
        war_attack_repository::prefight_slots(pool, war_id, bg).await?,
    ] {
        for row in rows {
            taken
                .entry(row.game_account_id)
                .or_default()
                .insert(row.slot);
        }
    }
    Ok(taken)
}

async fn assert_quota(
    pool: &PgPool,
    war: &War,
    format: SeasonFormat,
    bg: i32,
    account: Uuid,
    slot: Uuid,
    exclude_node: Option<i32>,
) -> ApiResult<()> {
    let max = for_format(format).max_attackers_per_member;
    let taken = taken_attackers(pool, war.id, bg, exclude_node).await?;
    let mut used = taken.get(&account).cloned().unwrap_or_default();
    used.insert(slot);
    if i64::try_from(used.len()).unwrap_or(i64::MAX) > max {
        return Err(conflict(format!(
            "This member already has {max} attackers assigned in this battlegroup"
        )));
    }
    Ok(())
}

/// Roster entries on an active defense plan of this battlegroup.
async fn defender_ids(
    pool: &PgPool,
    alliance_id: Uuid,
    format: SeasonFormat,
    bg: i32,
) -> sqlx::Result<HashSet<Uuid>> {
    Ok(
        war_attack_repository::defender_ids(pool, alliance_id, format, bg)
            .await?
            .into_iter()
            .collect(),
    )
}

async fn load_copy(pool: &PgPool, id: Uuid, missing: &str) -> ApiResult<RosterCopy> {
    war_attack_repository::copy(pool, id)
        .await?
        .ok_or_else(|| not_found(missing.to_owned()))
}

fn assert_in_bg(
    alliance: Option<Uuid>,
    group: Option<i32>,
    alliance_id: Uuid,
    bg: i32,
) -> ApiResult<()> {
    if alliance != Some(alliance_id) || group != Some(bg) {
        return Err(forbidden(CHAMPION_NOT_IN_ALLIANCE_BG));
    }
    Ok(())
}

fn assert_not_banned(war: &War, champion_id: Uuid) -> ApiResult<()> {
    if war.bans.contains(&champion_id) {
        return Err(conflict("This champion is banned for this war"));
    }
    Ok(())
}

async fn assert_can_attack(
    pool: &PgPool,
    war: &War,
    format: SeasonFormat,
    alliance_id: Uuid,
    bg: i32,
    copy: &RosterCopy,
    exclude_node: Option<i32>,
) -> ApiResult<()> {
    assert_not_banned(war, copy.champion_id)?;
    if defender_ids(pool, alliance_id, format, bg)
        .await?
        .contains(&copy.id)
    {
        return Err(conflict(
            "This champion is already placed in the alliance defense",
        ));
    }
    assert_quota(
        pool,
        war,
        format,
        bg,
        copy.game_account_id,
        copy.id,
        exclude_node,
    )
    .await
}

async fn assert_can_bring_unrecorded(
    pool: &PgPool,
    war: &War,
    format: SeasonFormat,
    alliance_id: Uuid,
    bg: i32,
    account: Uuid,
    champion_id: Uuid,
) -> ApiResult<()> {
    assert_not_banned(war, champion_id)?;
    let on_defense = defender_ids(pool, alliance_id, format, bg).await?;
    let copies = war_attack_repository::copies_of(pool, account, champion_id).await?;
    if copies.iter().any(|c| !on_defense.contains(c)) {
        return Err(conflict(
            "This player has a recorded copy of this champion available — use it",
        ));
    }
    assert_quota(pool, war, format, bg, account, champion_id, None).await
}

fn assert_not_completed(placement: &Placement) -> ApiResult<()> {
    if placement.fight_status == FightStatus::Completed {
        return Err(conflict(
            "Combat is locked — mark it as not done first to modify it",
        ));
    }
    Ok(())
}

pub fn assert_node_on_map(format: SeasonFormat, node: i32) -> ApiResult<()> {
    let count = for_format(format).node_count;
    if !(1..=count).contains(&node) {
        return Err(unprocessable(format!(
            "Node number must be between 1 and {count} for the current format"
        )));
    }
    Ok(())
}

// ─── Available attackers ───────────────────────────────────────

#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct AvailableAttackerResponse {
    pub game_account_id: Uuid,
    pub game_pseudo: String,
    pub champion_name: String,
    pub champion_class: String,
    pub image_url: Option<String>,
    pub champion_id: Uuid,
    pub is_saga_attacker: bool,
    pub is_saga_defender: bool,
    pub champion_user_id: Uuid,
    pub champion_alias: Option<String>,
    pub rarity: String,
    pub ascension: i32,
    pub signature: i32,
    pub attack_preference: AttackPreference,
    pub is_on_defense: bool,
}

/// One roster entry of a battlegroup, with why it cannot attack (`None` when it can).
pub struct AttackerAvailability {
    pub game_pseudo: String,
    pub copy: AttackerCopy,
    pub is_on_defense: bool,
    pub reason: Option<AttackerUnavailableReason>,
}

/// Regular format only: the node shares a lane with the player's other nodes.
fn lane_fits(format: SeasonFormat, nodes: &HashSet<i32>, node: Option<i32>) -> bool {
    let Some(node) = node else { return true };
    if format != SeasonFormat::Regular {
        return true;
    }
    let mut all = nodes.clone();
    all.insert(node);
    regular_lanes_compatible(&all)
}

fn fights_fit(nodes: &HashSet<i32>, node: Option<i32>, max: i64) -> bool {
    let Some(node) = node else { return true };
    let mut all = nodes.clone();
    all.insert(node);
    count(&all) <= max
}

fn count<T>(set: &HashSet<T>) -> i64 {
    i64::try_from(set.len()).unwrap_or(i64::MAX)
}

/// Every roster entry of the battlegroup, each with its first unavailable reason.
pub async fn attacker_availability(
    pool: &PgPool,
    alliance_id: Uuid,
    bg: i32,
    war: &War,
    format: SeasonFormat,
    query: &AvailableAttackersQuery,
) -> ApiResult<Vec<AttackerAvailability>> {
    let limits = for_format(format);
    let members =
        war_attack_repository::bg_members(pool, alliance_id, bg, query.attacker_id).await?;
    let on_defense = defender_ids(pool, alliance_id, format, bg).await?;

    let mut teams = taken_attackers(pool, war.id, bg, query.node_number).await?;
    let mut attacked = if query.node_number.is_some() {
        nodes_by_account(pool, war.id, bg).await?
    } else {
        HashMap::new()
    };
    let mut provided = if query.assist_node_number.is_some() {
        provider_nodes_by_account(pool, war.id, bg).await?
    } else {
        HashMap::new()
    };
    let mut rosters = rosters_by_account(pool, &members).await?;

    let mut entries = Vec::new();
    for member in members {
        let team = teams.remove(&member.id).unwrap_or_default();
        let attacked = attacked.remove(&member.id).unwrap_or_default();
        let provided = provided.remove(&member.id).unwrap_or_default();
        let roster = rosters.remove(&member.id).unwrap_or_default();

        let team_full = count(&team) >= limits.max_attackers_per_member;
        let fights_blocked =
            !fights_fit(&attacked, query.node_number, limits.max_fights_per_member);
        let attack_lane_fits = lane_fits(format, &attacked, query.node_number);
        let assist_lane_fits = lane_fits(format, &provided, query.assist_node_number);
        let lane_blocked = !(attack_lane_fits && assist_lane_fits);

        for copy in roster {
            let banned = war.bans.contains(&copy.champion_id);
            let is_on_defense = on_defense.contains(&copy.id);
            let defense_blocked = is_on_defense && !query.include_defense;
            // Brought without a known copy, the team holds the champion's id instead.
            let brought_unrecorded = is_on_defense && team.contains(&copy.champion_id);
            let already_in_team = team.contains(&copy.id) || brought_unrecorded;

            let reasons = [
                (banned, AttackerUnavailableReason::Banned),
                (defense_blocked, AttackerUnavailableReason::OnDefense),
                (lane_blocked, AttackerUnavailableReason::Lane),
                (fights_blocked, AttackerUnavailableReason::MaxFights),
                (
                    team_full && !already_in_team,
                    AttackerUnavailableReason::TeamFull,
                ),
            ];
            let first = reasons.into_iter().find(|(applies, _)| *applies);

            entries.push(AttackerAvailability {
                game_pseudo: member.game_pseudo.clone(),
                copy,
                is_on_defense,
                reason: first.map(|(_, reason)| reason),
            });
        }
    }
    Ok(entries)
}

async fn rosters_by_account(
    pool: &PgPool,
    members: &[AccountPseudo],
) -> sqlx::Result<HashMap<Uuid, Vec<AttackerCopy>>> {
    let ids: Vec<Uuid> = members.iter().map(|member| member.id).collect();
    let copies = war_attack_repository::attacker_copies(pool, &ids).await?;

    let mut rosters: HashMap<Uuid, Vec<AttackerCopy>> = HashMap::new();
    for copy in copies {
        rosters.entry(copy.game_account_id).or_default().push(copy);
    }
    Ok(rosters)
}

pub async fn available_attackers(
    pool: &PgPool,
    alliance_id: Uuid,
    bg: i32,
    war: &War,
    query: &AvailableAttackersQuery,
) -> ApiResult<Vec<AvailableAttackerResponse>> {
    let format = war_service::war_format(pool, Some(war)).await?;
    let entries = attacker_availability(pool, alliance_id, bg, war, format, query).await?;
    let saga = roster_service::current_saga(pool).await?;

    let mut available = Vec::new();
    for entry in entries {
        if entry.reason.is_some() {
            continue;
        }
        let copy = entry.copy;
        let roles = saga.get(&copy.champion_id).copied();
        let (is_saga_attacker, is_saga_defender) = roles.unwrap_or_default();
        available.push(AvailableAttackerResponse {
            game_account_id: copy.game_account_id,
            game_pseudo: entry.game_pseudo,
            champion_name: copy.name,
            champion_class: copy.champion_class,
            image_url: copy.image_url,
            champion_id: copy.champion_id,
            is_saga_attacker,
            is_saga_defender,
            champion_user_id: copy.id,
            champion_alias: copy.alias,
            rarity: format!("{}r{}", copy.stars, copy.rank),
            ascension: copy.ascension,
            signature: copy.signature,
            attack_preference: copy.attack_preference,
            is_on_defense: entry.is_on_defense,
        });
    }
    Ok(available)
}

/// One copy per player and prefight champion: off defense first, then the strongest.
#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct AvailablePrefightAttackerResponse {
    pub game_account_id: Uuid,
    pub game_pseudo: String,
    pub is_saga_attacker: bool,
    pub is_saga_defender: bool,
    pub champion_user_id: Uuid,
    pub champion_id: Uuid,
    pub champion_name: String,
    pub champion_class: String,
    pub champion_alias: Option<String>,
    pub image_url: Option<String>,
    pub attack_preference: AttackPreference,
    pub is_on_defense: bool,
}

pub async fn available_prefight(
    pool: &PgPool,
    alliance_id: Uuid,
    bg: i32,
    war: &War,
    query: &AvailablePrefightQuery,
) -> ApiResult<Vec<AvailablePrefightAttackerResponse>> {
    let format = war_service::war_format(pool, Some(war)).await?;
    let providing = if query.node_number.is_some() {
        provider_nodes_by_account(pool, war.id, bg).await?
    } else {
        HashMap::new()
    };
    let on_defense = defender_ids(pool, alliance_id, format, bg).await?;
    let rows = war_attack_repository::prefight_copies(pool, alliance_id, bg, &war.bans).await?;
    let strength = |r: &war_attack_repository::PrefightCopy| {
        (!on_defense.contains(&r.id), r.stars, r.rank, r.ascension)
    };
    let mut order: Vec<(Uuid, Uuid)> = Vec::new();
    let mut best: HashMap<(Uuid, Uuid), war_attack_repository::PrefightCopy> = HashMap::new();
    for row in rows {
        if !query.include_defense && on_defense.contains(&row.id) {
            continue;
        }
        let key = (row.game_account_id, row.champion_id);
        match best.get(&key) {
            None => {
                order.push(key);
                best.insert(key, row);
            }
            Some(kept) if strength(&row) > strength(kept) => {
                best.insert(key, row);
            }
            Some(_) => {}
        }
    }
    let saga = roster_service::current_saga(pool).await?;
    let mut out = Vec::new();
    for key in order {
        let Some(row) = best.remove(&key) else {
            continue;
        };
        if let Some(node) = query.node_number {
            let mut all = providing
                .get(&row.game_account_id)
                .cloned()
                .unwrap_or_default();
            all.insert(node);
            if format == SeasonFormat::Regular && !regular_lanes_compatible(&all) {
                continue;
            }
        }
        let (is_saga_attacker, is_saga_defender) =
            saga.get(&row.champion_id).copied().unwrap_or_default();
        out.push(AvailablePrefightAttackerResponse {
            game_account_id: row.game_account_id,
            game_pseudo: row.game_pseudo.clone(),
            is_saga_attacker,
            is_saga_defender,
            champion_user_id: row.id,
            champion_id: row.champion_id,
            champion_name: row.name.clone(),
            champion_class: row.champion_class.clone(),
            champion_alias: row.alias.clone(),
            image_url: row.image_url.clone(),
            attack_preference: row.attack_preference,
            is_on_defense: on_defense.contains(&row.id),
        });
    }
    Ok(out)
}

// ─── Attackers on a node ───────────────────────────────────────

pub async fn assign_attacker(
    pool: &PgPool,
    war: &War,
    alliance_id: Uuid,
    bg: i32,
    node: i32,
    cu_id: Uuid,
) -> ApiResult<WarPlacementResponse> {
    let format = war_service::war_format(pool, Some(war)).await?;
    assert_node_on_map(format, node)?;
    let placement = war_repository::find_placement(pool, war.id, bg, node)
        .await?
        .ok_or_else(|| unprocessable("This node has no defender — place a defender first"))?;
    assert_not_completed(&placement)?;
    if placement.attacker_champion_user_id.is_some() {
        assert_attacker_unlocked(pool, war, &placement).await?;
    }
    let copy = load_copy(pool, cu_id, CHAMPION_USER_NOT_FOUND).await?;
    assert_in_bg(copy.alliance_id, copy.alliance_group, alliance_id, bg)?;
    assert_can_attack(pool, war, format, alliance_id, bg, &copy, Some(node)).await?;
    let attacked = nodes_by_account(pool, war.id, bg).await?;
    let others: HashSet<i32> = attacked
        .get(&copy.game_account_id)
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .filter(|n| *n != node)
        .collect();
    if format == SeasonFormat::Regular {
        assert_lanes_compatible(&others, node)?;
    }
    let max_fights = for_format(format).max_fights_per_member;
    if i64::try_from(others.len() + 1).unwrap_or(i64::MAX) > max_fights {
        return Err(conflict(format!(
            "This member already has {max_fights} fights assigned in this battlegroup"
        )));
    }
    let previous = placement.attacker_champion_user_id;
    let changed = previous != Some(cu_id);
    war_attack_repository::set_attacker(pool, placement.id, cu_id).await?;
    sync_node(pool, placement.id, changed).await?;
    if changed {
        let mut transaction = pool.begin().await?;
        war_repository::cleanup_attacker_associations(&mut transaction, war.id, bg, None, previous)
            .await?;
        transaction.commit().await?;
    }
    placement_response(pool, war, placement.id).await
}

pub async fn remove_attacker(
    pool: &PgPool,
    war: &War,
    bg: i32,
    node: i32,
) -> ApiResult<WarPlacementResponse> {
    let placement = get_placement(pool, war.id, bg, node).await?;
    let Some(removed) = placement.attacker_champion_user_id else {
        return Err(not_found(NO_ATTACKER_ASSIGNED_ON_NODE));
    };
    assert_not_completed(&placement)?;
    assert_attacker_unlocked(pool, war, &placement).await?;
    war_attack_repository::clear_attack(pool, placement.id).await?;
    sync_node(pool, placement.id, false).await?;
    let mut transaction = pool.begin().await?;
    war_repository::cleanup_attacker_associations(
        &mut transaction,
        war.id,
        bg,
        Some(node),
        Some(removed),
    )
    .await?;
    transaction.commit().await?;
    placement_response(pool, war, placement.id).await
}

async fn get_attacked_placement(
    pool: &PgPool,
    war_id: Uuid,
    bg: i32,
    node: i32,
    missing: &str,
) -> ApiResult<Placement> {
    let placement = get_placement(pool, war_id, bg, node).await?;
    if placement.attacker_champion_user_id.is_none() {
        return Err(bad_request(missing.to_owned()));
    }
    assert_not_completed(&placement)?;
    Ok(placement)
}

pub async fn update_boosts(
    pool: &PgPool,
    war: &War,
    bg: i32,
    node: i32,
    body: &WarBoostUpdateRequest,
) -> ApiResult<WarPlacementResponse> {
    let placement = get_attacked_placement(
        pool,
        war.id,
        bg,
        node,
        "Cannot set boosts: no attacker assigned to this node",
    )
    .await?;
    war_attack_repository::set_boosts(pool, placement.id, body).await?;
    placement_response(pool, war, placement.id).await
}

async fn assert_ko_total_fits(pool: &PgPool, war: &War, total: i32) -> ApiResult<()> {
    let max = for_format(war_service::war_format(pool, Some(war)).await?).max_ko_count;
    if total > max {
        return Err(unprocessable(format!(
            "Attacker and assistor KOs together cannot exceed {max}"
        )));
    }
    Ok(())
}

pub async fn update_ko(
    pool: &PgPool,
    war: &War,
    bg: i32,
    node: i32,
    ko: i32,
) -> ApiResult<WarPlacementResponse> {
    let placement =
        get_attacked_placement(pool, war.id, bg, node, KO_COUNT_NO_ATTACKER_ASSIGNED).await?;
    assert_ko_total_fits(pool, war, ko + placement.assist_ko_count).await?;
    war_attack_repository::set_ko(pool, placement.id, ko).await?;
    placement_response(pool, war, placement.id).await
}

pub async fn update_assist_ko(
    pool: &PgPool,
    war: &War,
    bg: i32,
    node: i32,
    ko: i32,
) -> ApiResult<WarPlacementResponse> {
    let placement =
        get_attacked_placement(pool, war.id, bg, node, KO_COUNT_NO_ATTACKER_ASSIGNED).await?;
    if placement.assist_champion_user_id.is_none() {
        return Err(bad_request(
            "Cannot update assist KO count: no assistor on this node",
        ));
    }
    assert_ko_total_fits(pool, war, placement.ko_count + ko).await?;
    war_attack_repository::set_assist_ko(pool, placement.id, ko).await?;
    placement_response(pool, war, placement.id).await
}

pub async fn toggle_completed(
    pool: &PgPool,
    war: &War,
    bg: i32,
    node: i32,
) -> ApiResult<WarPlacementResponse> {
    let placement = get_placement(pool, war.id, bg, node).await?;
    if placement.attacker_champion_user_id.is_none() {
        return Err(unprocessable(NO_ATTACKER_ASSIGNED_ON_NODE));
    }
    if placement.fight_status == FightStatus::NotDone {
        return Err(conflict(
            "Cannot mark as completed: fight is marked as not done — untoggle it first",
        ));
    }
    let next = if placement.fight_status == FightStatus::Completed {
        FightStatus::Pending
    } else {
        FightStatus::Completed
    };
    war_attack_repository::set_fight_status(pool, placement.id, next).await?;
    placement_response(pool, war, placement.id).await
}

pub async fn toggle_not_done(
    pool: &PgPool,
    war: &War,
    bg: i32,
    node: i32,
) -> ApiResult<WarPlacementResponse> {
    let placement = get_placement(pool, war.id, bg, node).await?;
    if placement.attacker_champion_user_id.is_none() {
        return Err(unprocessable("Cannot flag this node: no attacker assigned"));
    }
    assert_not_completed(&placement)?;
    let not_done = placement.fight_status == FightStatus::NotDone;
    if !not_done && placement.is_planning_error {
        return Err(conflict(
            "Cannot mark as fight not done: fight is already marked as planning error — untoggle it first",
        ));
    }
    let next = if not_done {
        FightStatus::Pending
    } else {
        FightStatus::NotDone
    };
    war_attack_repository::set_fight_status(pool, placement.id, next).await?;
    sync_node(pool, placement.id, false).await?;
    placement_response(pool, war, placement.id).await
}

pub async fn toggle_planning_error(
    pool: &PgPool,
    war: &War,
    bg: i32,
    node: i32,
) -> ApiResult<WarPlacementResponse> {
    let placement = get_placement(pool, war.id, bg, node).await?;
    if !placement.is_planning_error && placement.fight_status == FightStatus::NotDone {
        return Err(conflict(
            "Cannot mark as planning error: fight is already marked as not done — untoggle it first",
        ));
    }
    war_attack_repository::toggle_planning_error(pool, placement.id).await?;
    placement_response(pool, war, placement.id).await
}

pub async fn assign_assist(
    pool: &PgPool,
    war: &War,
    alliance_id: Uuid,
    bg: i32,
    node: i32,
    cu_id: Uuid,
) -> ApiResult<WarPlacementResponse> {
    let placement = get_placement(pool, war.id, bg, node).await?;
    let Some(attacker) = placement.attacker_champion_user_id else {
        return Err(unprocessable(
            "Cannot assign assist: no attacker assigned to this node",
        ));
    };
    let assistor = load_copy(pool, cu_id, CHAMPION_USER_NOT_FOUND).await?;
    assert_in_bg(
        assistor.alliance_id,
        assistor.alliance_group,
        alliance_id,
        bg,
    )?;
    let attacker_account = war_attack_repository::copy_owner(pool, attacker).await?;
    if attacker_account == Some(assistor.game_account_id) {
        return Err(conflict(
            "Assistor must be a different player than the attacker",
        ));
    }
    if war_service::war_format(pool, Some(war)).await? == SeasonFormat::Regular {
        let providers = provider_nodes_by_account(pool, war.id, bg).await?;
        let others: HashSet<i32> = providers
            .get(&assistor.game_account_id)
            .cloned()
            .unwrap_or_default()
            .into_iter()
            .filter(|n| *n != node)
            .collect();
        assert_lanes_compatible(&others, node)?;
    }
    war_attack_repository::set_assist(pool, placement.id, cu_id).await?;
    placement_response(pool, war, placement.id).await
}

pub async fn remove_assist(
    pool: &PgPool,
    war: &War,
    bg: i32,
    node: i32,
) -> ApiResult<WarPlacementResponse> {
    let placement = get_placement(pool, war.id, bg, node).await?;
    if placement.assist_champion_user_id.is_none() {
        return Err(not_found("No assist assigned to this node"));
    }
    war_attack_repository::clear_assist(pool, placement.id).await?;
    placement_response(pool, war, placement.id).await
}

// ─── Synergies & prefights ─────────────────────────────────────

/// Why an entry has no roster copy: the player lacks it, or the copy sits elsewhere.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum UnrecordedReason {
    NotInRoster,
    OnDefense,
    RecordedCopyFree,
}

/// The part synergies and prefights share (Python's `_WarEntryResponse`).
#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct WarEntryResponse {
    pub game_account_id: Uuid,
    pub game_pseudo: String,
    pub champion_name: String,
    pub champion_class: String,
    pub image_url: Option<String>,
    pub is_saga_attacker: bool,
    pub is_saga_defender: bool,
    pub id: Uuid,
    pub war_id: Uuid,
    pub battlegroup: i32,
    pub champion_id: Uuid,
    /// `null` for a champion brought without a roster copy.
    pub champion_user_id: Option<Uuid>,
    pub rarity: Option<String>,
    pub ascension: Option<i32>,
    pub unrecorded_reason: Option<UnrecordedReason>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct WarSynergyResponse {
    #[serde(flatten)]
    pub entry: WarEntryResponse,
    pub target_champion_user_id: Uuid,
    pub target_champion_name: String,
}

#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct WarPrefightResponse {
    #[serde(flatten)]
    pub entry: WarEntryResponse,
    pub target_node_number: i32,
}

fn synergy_dto((entry, row): (WarEntryResponse, Entry)) -> WarSynergyResponse {
    WarSynergyResponse {
        entry,
        target_champion_user_id: row.target_champion_user_id.unwrap_or_default(),
        target_champion_name: row.target_champion_name.unwrap_or_default(),
    }
}

fn prefight_dto((entry, row): (WarEntryResponse, Entry)) -> WarPrefightResponse {
    WarPrefightResponse {
        entry,
        target_node_number: row.target_node_number.unwrap_or_default(),
    }
}

async fn entry_dtos(
    pool: &PgPool,
    rows: Vec<Entry>,
    alliance_id: Uuid,
    war: &War,
    bg: i32,
) -> ApiResult<Vec<(WarEntryResponse, Entry)>> {
    let saga = roster_service::current_saga(pool).await?;
    let keys: HashSet<(Uuid, Uuid)> = rows
        .iter()
        .filter(|r| r.champion_user_id.is_none())
        .map(|r| (r.game_account_id, r.champion_id))
        .collect();
    let mut reasons: HashMap<(Uuid, Uuid), UnrecordedReason> = keys
        .iter()
        .map(|k| (*k, UnrecordedReason::NotInRoster))
        .collect();
    if !keys.is_empty() {
        let format = war_service::war_format(pool, Some(war)).await?;
        let on_defense = defender_ids(pool, alliance_id, format, bg).await?;
        let accounts: Vec<Uuid> = keys.iter().map(|k| k.0).collect();
        let champions: Vec<Uuid> = keys.iter().map(|k| k.1).collect();
        let copies = war_attack_repository::copies_among(pool, &accounts, &champions).await?;
        for copy in copies {
            let key = (copy.game_account_id, copy.champion_id);
            match reasons.get(&key) {
                None | Some(UnrecordedReason::RecordedCopyFree) => continue,
                _ => {}
            }
            reasons.insert(
                key,
                if on_defense.contains(&copy.id) {
                    UnrecordedReason::OnDefense
                } else {
                    UnrecordedReason::RecordedCopyFree
                },
            );
        }
    }
    Ok(rows
        .into_iter()
        .map(|r| {
            let (is_saga_attacker, is_saga_defender) =
                saga.get(&r.champion_id).copied().unwrap_or_default();
            let reason = r
                .champion_user_id
                .is_none()
                .then(|| reasons.get(&(r.game_account_id, r.champion_id)).copied())
                .flatten();
            let entry = WarEntryResponse {
                game_account_id: r.game_account_id,
                game_pseudo: r.game_pseudo.clone(),
                champion_name: r.champion_name.clone(),
                champion_class: r.champion_class.clone(),
                image_url: r.image_url.clone(),
                is_saga_attacker,
                is_saga_defender,
                id: r.id,
                war_id: r.war_id,
                battlegroup: r.battlegroup,
                champion_id: r.champion_id,
                champion_user_id: r.champion_user_id,
                rarity: r.stars.zip(r.rank).map(|(s, k)| format!("{s}r{k}")),
                ascension: r.ascension,
                unrecorded_reason: reason,
                created_at: r.created_at,
            };
            (entry, r)
        })
        .collect())
}

pub async fn synergies(
    pool: &PgPool,
    war: &War,
    alliance_id: Uuid,
    bg: i32,
) -> ApiResult<Vec<WarSynergyResponse>> {
    let rows = war_attack_repository::synergies(pool, war.id, bg).await?;
    Ok(entry_dtos(pool, rows, alliance_id, war, bg)
        .await?
        .into_iter()
        .map(synergy_dto)
        .collect())
}

pub async fn prefights(
    pool: &PgPool,
    war: &War,
    alliance_id: Uuid,
    bg: i32,
) -> ApiResult<Vec<WarPrefightResponse>> {
    let rows = war_attack_repository::prefights(pool, war.id, bg).await?;
    Ok(entry_dtos(pool, rows, alliance_id, war, bg)
        .await?
        .into_iter()
        .map(prefight_dto)
        .collect())
}

fn is_unique_violation(error: &sqlx::Error) -> bool {
    error
        .as_database_error()
        .is_some_and(|e| e.code().as_deref() == Some("23505"))
}

pub async fn add_synergy(
    pool: &PgPool,
    war: &War,
    alliance_id: Uuid,
    bg: i32,
    body: &WarSynergyCreateRequest,
) -> ApiResult<WarSynergyResponse> {
    let target = load_copy(
        pool,
        body.target_champion_user_id,
        "Target champion user not found",
    )
    .await?;
    let (account, alliance, group, champion_id, copy) = if let Some(cu_id) = body.champion_user_id {
        if cu_id == body.target_champion_user_id {
            return Err(conflict(
                "Synergy provider cannot be the same champion as the target attacker",
            ));
        }
        let copy = load_copy(pool, cu_id, CHAMPION_USER_NOT_FOUND).await?;
        if copy.user_id != target.user_id {
            return Err(forbidden(
                "You can only add your own champions as synergy providers",
            ));
        }
        (
            copy.game_account_id,
            copy.alliance_id,
            copy.alliance_group,
            copy.champion_id,
            Some(copy),
        )
    } else {
        if body.champion_id == Some(target.champion_id) {
            return Err(conflict(
                "Synergy provider cannot be the same champion as the target attacker",
            ));
        }
        let champion = match body.champion_id {
            Some(id) => champion_repository::find(pool, id).await?,
            None => None,
        }
        .ok_or_else(|| not_found("Champion not found"))?;
        (
            target.game_account_id,
            target.alliance_id,
            target.alliance_group,
            champion.id,
            None,
        )
    };
    assert_in_bg(alliance, group, alliance_id, bg)?;
    let on_node =
        war_attack_repository::attacks_a_node(pool, war.id, bg, body.target_champion_user_id)
            .await?;
    if !on_node {
        return Err(unprocessable(
            "Target champion is not assigned as a node attacker in this war+BG",
        ));
    }
    let format = war_service::war_format(pool, Some(war)).await?;
    match &copy {
        Some(copy) => assert_can_attack(pool, war, format, alliance_id, bg, copy, None).await?,
        None => {
            assert_can_bring_unrecorded(pool, war, format, alliance_id, bg, account, champion_id)
                .await?;
        }
    }
    let id = Uuid::now_v7();
    let inserted = war_attack_repository::insert_synergy(
        pool,
        id,
        (war.id, bg),
        account,
        (body.champion_user_id, champion_id),
        body.target_champion_user_id,
    )
    .await;
    if let Err(error) = inserted {
        return Err(if is_unique_violation(&error) {
            conflict("This champion is already a synergy provider in this war+BG")
        } else {
            error.into()
        });
    }
    let rows = war_attack_repository::synergy(pool, id).await?;
    Ok(synergy_dto(
        entry_dtos(pool, rows, alliance_id, war, bg)
            .await?
            .remove(0),
    ))
}

pub async fn remove_synergy(pool: &PgPool, war_id: Uuid, bg: i32, id: Uuid) -> ApiResult<()> {
    let deleted = war_attack_repository::delete_synergy(pool, id, war_id, bg).await?;
    if !deleted {
        return Err(not_found("Synergy attacker not found"));
    }
    Ok(())
}

pub async fn add_prefight(
    pool: &PgPool,
    war: &War,
    alliance_id: Uuid,
    bg: i32,
    body: &WarPrefightCreateRequest,
) -> ApiResult<WarPrefightResponse> {
    let format = war_service::war_format(pool, Some(war)).await?;
    assert_node_on_map(format, body.target_node_number)?;
    let (account, alliance, group, champion_id, has_prefight, copy) =
        if let Some(cu_id) = body.champion_user_id {
            let copy = load_copy(pool, cu_id, CHAMPION_USER_NOT_FOUND).await?;
            (
                copy.game_account_id,
                copy.alliance_id,
                copy.alliance_group,
                copy.champion_id,
                copy.has_prefight,
                Some(copy),
            )
        } else {
            let champion = match body.champion_id {
                Some(id) => champion_repository::find(pool, id).await?,
                None => None,
            }
            .ok_or_else(|| not_found("Champion not found"))?;
            let account = match body.game_account_id {
                Some(id) => game_account_service::find(pool, id, true).await?,
                None => None,
            }
            .ok_or_else(|| not_found("Game account not found"))?;
            (
                account.id,
                account.alliance_id,
                account.alliance_group,
                champion.id,
                champion.has_prefight,
                None,
            )
        };
    if !has_prefight {
        return Err(unprocessable(
            "This champion does not have a pre-fight ability",
        ));
    }
    assert_in_bg(alliance, group, alliance_id, bg)?;
    let target = war_repository::find_placement(pool, war.id, bg, body.target_node_number)
        .await?
        .ok_or_else(|| unprocessable("Target node has no defender placed in this war+BG"))?;
    if target.attacker_champion_user_id.is_none() {
        return Err(unprocessable("Target node has no attacker assigned"));
    }
    match &copy {
        Some(copy) => assert_can_attack(pool, war, format, alliance_id, bg, copy, None).await?,
        None => {
            assert_can_bring_unrecorded(pool, war, format, alliance_id, bg, account, champion_id)
                .await?;
        }
    }
    if format == SeasonFormat::Regular {
        let providers = provider_nodes_by_account(pool, war.id, bg).await?;
        let node = body.target_node_number;
        let others: HashSet<i32> = providers
            .get(&account)
            .cloned()
            .unwrap_or_default()
            .into_iter()
            .filter(|n| *n != node)
            .collect();
        assert_lanes_compatible(&others, node)?;
    }
    let id = Uuid::now_v7();
    let inserted = war_attack_repository::insert_prefight(
        pool,
        id,
        (war.id, bg),
        account,
        (body.champion_user_id, champion_id),
        body.target_node_number,
    )
    .await;
    if let Err(error) = inserted {
        return Err(if is_unique_violation(&error) {
            conflict("This champion is already assigned as pre-fight on this node")
        } else {
            error.into()
        });
    }
    let rows = war_attack_repository::prefight(pool, id).await?;
    Ok(prefight_dto(
        entry_dtos(pool, rows, alliance_id, war, bg)
            .await?
            .remove(0),
    ))
}

pub async fn remove_prefight(pool: &PgPool, war_id: Uuid, bg: i32, id: Uuid) -> ApiResult<()> {
    let deleted = war_attack_repository::delete_prefight(pool, id, war_id, bg).await?;
    if !deleted {
        return Err(not_found("Pre-fight entry not found"));
    }
    Ok(())
}
