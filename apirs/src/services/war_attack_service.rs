//! War attackers: quotas, lanes, assists, synergies, prefights (`WarService` part 2).

use std::collections::{HashMap, HashSet};

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use uuid::Uuid;
use validator::{Validate, ValidationError};

use crate::enums::game::{AttackPreference, FightStatus, SeasonFormat, WarBoost};
use crate::services::roster_service;
use crate::services::season_service::for_format;
use crate::services::war_service::{
    self as war, Placement, War, WarPlacementResponse, assert_attacker_unlocked, cleanup_attacker_associations, placement_response,
    require_placement, sync_node, unprocessable,
};
use crate::shared::error::{ApiResult, bad_request, conflict, forbidden, not_found};

const CHAMPION_USER_NOT_FOUND: &str = "Champion user not found";
const CHAMPION_NOT_IN_ALLIANCE_BG: &str = "This champion does not belong to a member of this alliance battlegroup";
const NO_ATTACKER_ASSIGNED_ON_NODE: &str = "No attacker assigned to this node";
const KO_COUNT_NO_ATTACKER_ASSIGNED: &str = "Cannot update KO count: no attacker assigned to this node";

// ─── Requests ──────────────────────────────────────────────────

#[derive(Debug, Deserialize, Validate, utoipa::ToSchema)]
pub struct WarAttackerAssignRequest {
    pub champion_user_id: Uuid,
}

#[derive(Debug, Deserialize, Validate, utoipa::ToSchema)]
pub struct WarBoostUpdateRequest {
    #[serde(default)]
    pub war_boost: Option<WarBoost>,
    #[serde(default)]
    pub has_defense_boost: bool,
    #[serde(default)]
    pub has_power_boost: bool,
    #[serde(default)]
    pub has_specials_boost: bool,
}

#[derive(Debug, Deserialize, Validate, utoipa::ToSchema)]
pub struct WarKoUpdateRequest {
    #[validate(range(min = 0, max = 10))]
    pub ko_count: i32,
}

fn exactly_one(champion_user_id: Option<Uuid>, champion_id: Option<Uuid>) -> Result<(), ValidationError> {
    if champion_user_id.is_none() == champion_id.is_none() {
        return Err(ValidationError::new("value_error").with_message("Give exactly one of champion_user_id or champion_id".into()));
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
        return Err(ValidationError::new("value_error")
            .with_message("An unrecorded pre-fight needs the game_account_id of its owner".into()));
    }
    Ok(())
}

#[derive(Debug, Deserialize, Validate, utoipa::IntoParams)]
pub struct AvailableAttackersQuery {
    pub attacker_id: Option<Uuid>,
    pub node_number: Option<i32>,
    #[serde(default, deserialize_with = "crate::shared::extract::py_bool::default_false")]
    pub include_defense: bool,
    pub assist_node_number: Option<i32>,
}

#[derive(Debug, Deserialize, Validate, utoipa::IntoParams)]
pub struct AvailablePrefightQuery {
    #[serde(default, deserialize_with = "crate::shared::extract::py_bool::default_false")]
    pub include_defense: bool,
    pub node_number: Option<i32>,
}

// ─── Lanes & quotas ────────────────────────────────────────────

/// `regular_node_slot`: zone and lane / group / pattern indexes of a regular node.
fn slot(node: i32) -> Option<(u8, HashSet<i32>)> {
    let tier1: Vec<HashSet<i32>> = (1..10).map(|k| HashSet::from([k, k + 9])).collect();
    let tier2: Vec<HashSet<i32>> = (1..10).map(|k| HashSet::from([k + 18, k + 27])).collect();
    let mini: Vec<HashSet<i32>> = vec![HashSet::from([37, 38, 39]), HashSet::from([40, 41, 42]), HashSet::from([43, 44, 45])];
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
        let sets: Vec<&HashSet<i32>> = slots.iter().filter(|(z, _)| *z == zone).map(|(_, s)| s).collect();
        if let Some((first, rest)) = sets.split_first() {
            let inter = rest.iter().fold((*first).clone(), |acc, s| acc.intersection(s).copied().collect());
            if inter.is_empty() {
                return false;
            }
        }
    }
    let groups: Vec<i32> = slots.iter().filter(|(z, _)| *z == 3).flat_map(|(_, s)| s.iter().copied()).collect();
    groups.len() == groups.iter().collect::<HashSet<_>>().len()
}

fn assert_lanes_compatible(others: &HashSet<i32>, node: i32) -> ApiResult<()> {
    let mut all = others.clone();
    all.insert(node);
    if !regular_lanes_compatible(&all) {
        return Err(conflict(format!("Node {node} is outside the lanes this member already uses in this battlegroup")));
    }
    Ok(())
}

async fn nodes_by_account(pool: &PgPool, war_id: Uuid, bg: i32, column: &'static str) -> sqlx::Result<HashMap<Uuid, HashSet<i32>>> {
    let sql = match column {
        "assist" => "SELECT cu.game_account_id, p.node_number FROM war_defense_placement p JOIN champion_user cu ON cu.id = p.assist_champion_user_id WHERE p.war_id = $1 AND p.battlegroup = $2",
        "prefight" => "SELECT game_account_id, target_node_number FROM war_prefight_attacker WHERE war_id = $1 AND battlegroup = $2",
        _ => "SELECT cu.game_account_id, p.node_number FROM war_defense_placement p JOIN champion_user cu ON cu.id = p.attacker_champion_user_id WHERE p.war_id = $1 AND p.battlegroup = $2",
    };
    let rows: Vec<(Uuid, i32)> = sqlx::query_as(sql).bind(war_id).bind(bg).fetch_all(pool).await?;
    let mut map: HashMap<Uuid, HashSet<i32>> = HashMap::new();
    for (account, node) in rows {
        map.entry(account).or_default().insert(node);
    }
    Ok(map)
}

async fn provider_nodes_by_account(pool: &PgPool, war_id: Uuid, bg: i32) -> sqlx::Result<HashMap<Uuid, HashSet<i32>>> {
    let mut merged: HashMap<Uuid, HashSet<i32>> = HashMap::new();
    for kind in ["attacker", "prefight", "assist"] {
        for (account, nodes) in nodes_by_account(pool, war_id, bg, kind).await? {
            merged.entry(account).or_default().extend(nodes);
        }
    }
    Ok(merged)
}

/// Copies (or unrecorded champions) each account already brings to this battlegroup.
async fn taken_attackers(pool: &PgPool, war_id: Uuid, bg: i32, exclude_node: Option<i32>) -> sqlx::Result<HashMap<Uuid, HashSet<Uuid>>> {
    let mut taken: HashMap<Uuid, HashSet<Uuid>> = HashMap::new();
    let nodes: Vec<(Uuid, Uuid, i32)> = sqlx::query_as(
        "SELECT cu.game_account_id, p.attacker_champion_user_id, p.node_number FROM war_defense_placement p \
         JOIN champion_user cu ON cu.id = p.attacker_champion_user_id WHERE p.war_id = $1 AND p.battlegroup = $2",
    )
    .bind(war_id).bind(bg).fetch_all(pool).await?;
    for (account, cu, node) in nodes {
        if Some(node) != exclude_node {
            taken.entry(account).or_default().insert(cu);
        }
    }
    for sql in [
        "SELECT game_account_id, COALESCE(champion_user_id, champion_id) FROM war_synergy_attacker WHERE war_id = $1 AND battlegroup = $2",
        "SELECT game_account_id, COALESCE(champion_user_id, champion_id) FROM war_prefight_attacker WHERE war_id = $1 AND battlegroup = $2",
    ] {
        let rows: Vec<(Uuid, Uuid)> = sqlx::query_as(sql).bind(war_id).bind(bg).fetch_all(pool).await?;
        for (account, slot) in rows {
            taken.entry(account).or_default().insert(slot);
        }
    }
    Ok(taken)
}

async fn assert_quota(pool: &PgPool, war: &War, bg: i32, account: Uuid, slot: Uuid, exclude_node: Option<i32>) -> ApiResult<()> {
    let max = for_format(war::war_format(pool, Some(war)).await?).max_attackers_per_member;
    let taken = taken_attackers(pool, war.id, bg, exclude_node).await?;
    let mut used = taken.get(&account).cloned().unwrap_or_default();
    used.insert(slot);
    if i64::try_from(used.len()).unwrap_or(i64::MAX) > max {
        return Err(conflict(format!("This member already has {max} attackers assigned in this battlegroup")));
    }
    Ok(())
}

/// Roster entries on an active defense plan of this battlegroup.
async fn defender_ids(pool: &PgPool, alliance_id: Uuid, format: SeasonFormat, bg: i32) -> sqlx::Result<HashSet<Uuid>> {
    Ok(sqlx::query_scalar::<_, Uuid>(
        "SELECT n.champion_user_id FROM defense_plan_node n JOIN defense_active_plan a ON a.plan_id = n.plan_id \
         WHERE a.alliance_id = $1 AND a.format = $2 AND a.battlegroup = $3 AND n.champion_user_id IS NOT NULL",
    )
    .bind(alliance_id).bind(format).bind(bg).fetch_all(pool).await?.into_iter().collect())
}

#[derive(Debug, Clone, sqlx::FromRow)]
struct Copy {
    id: Uuid,
    champion_id: Uuid,
    game_account_id: Uuid,
    user_id: Uuid,
    alliance_id: Option<Uuid>,
    alliance_group: Option<i32>,
    has_prefight: bool,
}

async fn load_copy(pool: &PgPool, id: Uuid, missing: &str) -> ApiResult<Copy> {
    sqlx::query_as(
        "SELECT cu.id, cu.champion_id, cu.game_account_id, g.user_id, g.alliance_id, g.alliance_group, c.has_prefight \
         FROM champion_user cu JOIN game_account g ON g.id = cu.game_account_id JOIN champion c ON c.id = cu.champion_id WHERE cu.id = $1",
    )
    .bind(id)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| not_found(missing.to_owned()))
}

fn assert_in_bg(alliance: Option<Uuid>, group: Option<i32>, alliance_id: Uuid, bg: i32) -> ApiResult<()> {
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

async fn assert_can_attack(pool: &PgPool, war: &War, alliance_id: Uuid, bg: i32, copy: &Copy, exclude_node: Option<i32>) -> ApiResult<()> {
    assert_not_banned(war, copy.champion_id)?;
    let format = war::war_format(pool, Some(war)).await?;
    if defender_ids(pool, alliance_id, format, bg).await?.contains(&copy.id) {
        return Err(conflict("This champion is already placed in the alliance defense"));
    }
    assert_quota(pool, war, bg, copy.game_account_id, copy.id, exclude_node).await
}

async fn assert_can_bring_unrecorded(pool: &PgPool, war: &War, alliance_id: Uuid, bg: i32, account: Uuid, champion_id: Uuid) -> ApiResult<()> {
    assert_not_banned(war, champion_id)?;
    let format = war::war_format(pool, Some(war)).await?;
    let on_defense = defender_ids(pool, alliance_id, format, bg).await?;
    let copies: Vec<Uuid> = sqlx::query_scalar("SELECT id FROM champion_user WHERE game_account_id = $1 AND champion_id = $2")
        .bind(account).bind(champion_id).fetch_all(pool).await?;
    if copies.iter().any(|c| !on_defense.contains(c)) {
        return Err(conflict("This player has a recorded copy of this champion available — use it"));
    }
    assert_quota(pool, war, bg, account, champion_id, None).await
}

fn assert_not_completed(p: &Placement) -> ApiResult<()> {
    if p.fight_status == FightStatus::Completed {
        return Err(conflict("Combat is locked — mark it as not done first to modify it"));
    }
    Ok(())
}

async fn assert_node_on_map(pool: &PgPool, war: &War, node: i32) -> ApiResult<()> {
    let count = for_format(war::war_format(pool, Some(war)).await?).node_count;
    if !(1..=count).contains(&node) {
        return Err(unprocessable(format!("Node number must be between 1 and {count} for the current format")));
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

pub async fn available_attackers(pool: &PgPool, alliance_id: Uuid, bg: i32, war: &War, q: &AvailableAttackersQuery) -> ApiResult<Vec<AvailableAttackerResponse>> {
    let format = war::war_format(pool, Some(war)).await?;
    let params = for_format(format);
    let members: Vec<(Uuid, String)> = sqlx::query_as(
        "SELECT id, game_pseudo FROM game_account WHERE alliance_id = $1 AND alliance_group = $2 AND ($3::uuid IS NULL OR id = $3) ORDER BY ctid",
    )
    .bind(alliance_id).bind(bg).bind(q.attacker_id).fetch_all(pool).await?;
    let on_defense = defender_ids(pool, alliance_id, format, bg).await?;
    let banned: HashSet<Uuid> = war.bans.iter().copied().collect();
    let taken = taken_attackers(pool, war.id, bg, q.node_number).await?;
    let attacked = if q.node_number.is_some() { nodes_by_account(pool, war.id, bg, "attacker").await? } else { HashMap::new() };
    let providing = if q.assist_node_number.is_some() { provider_nodes_by_account(pool, war.id, bg).await? } else { HashMap::new() };
    let saga = roster_service::current_saga(pool).await?;
    #[derive(sqlx::FromRow)]
    struct Row {
        id: Uuid,
        game_account_id: Uuid,
        champion_id: Uuid,
        name: String,
        alias: Option<String>,
        champion_class: String,
        image_url: Option<String>,
        stars: i32,
        rank: i32,
        ascension: i32,
        signature: i32,
        attack_preference: AttackPreference,
    }
    let ids: Vec<Uuid> = members.iter().map(|m| m.0).collect();
    let roster: Vec<Row> = sqlx::query_as(
        "SELECT cu.id, cu.game_account_id, cu.champion_id, c.name, c.alias, c.champion_class, c.image_url, cu.stars, cu.rank, \
         cu.ascension, cu.signature, cu.attack_preference FROM champion_user cu JOIN champion c ON c.id = cu.champion_id \
         WHERE cu.game_account_id = ANY($1) ORDER BY cu.ctid",
    )
    .bind(&ids).fetch_all(pool).await?;
    let mut out = Vec::new();
    for (account, pseudo) in &members {
        let used = taken.get(account).cloned().unwrap_or_default();
        let full = i64::try_from(used.len()).unwrap_or(i64::MAX) >= params.max_attackers_per_member;
        if let Some(node) = q.node_number {
            let others: HashSet<i32> = attacked.get(account).cloned().unwrap_or_default().into_iter().filter(|n| *n != node).collect();
            if i64::try_from(others.len() + 1).unwrap_or(i64::MAX) > params.max_fights_per_member {
                continue;
            }
            let mut all = others.clone();
            all.insert(node);
            if format == SeasonFormat::Regular && !regular_lanes_compatible(&all) {
                continue;
            }
        }
        if let Some(node) = q.assist_node_number {
            let mut all = providing.get(account).cloned().unwrap_or_default();
            all.insert(node);
            if format == SeasonFormat::Regular && !regular_lanes_compatible(&all) {
                continue;
            }
        }
        for cu in roster.iter().filter(|r| r.game_account_id == *account) {
            let is_on_defense = on_defense.contains(&cu.id);
            if (is_on_defense && !q.include_defense)
                || banned.contains(&cu.champion_id)
                || (full && !used.contains(&cu.id) && !(is_on_defense && used.contains(&cu.champion_id)))
            {
                continue;
            }
            let (a, d) = saga.get(&cu.champion_id).copied().unwrap_or_default();
            out.push(AvailableAttackerResponse {
                game_account_id: *account,
                game_pseudo: pseudo.clone(),
                champion_name: cu.name.clone(),
                champion_class: cu.champion_class.clone(),
                image_url: cu.image_url.clone(),
                champion_id: cu.champion_id,
                is_saga_attacker: a,
                is_saga_defender: d,
                champion_user_id: cu.id,
                champion_alias: cu.alias.clone(),
                rarity: format!("{}r{}", cu.stars, cu.rank),
                ascension: cu.ascension,
                signature: cu.signature,
                attack_preference: cu.attack_preference,
                is_on_defense,
            });
        }
    }
    Ok(out)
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

pub async fn available_prefight(pool: &PgPool, alliance_id: Uuid, bg: i32, war: &War, q: &AvailablePrefightQuery) -> ApiResult<Vec<AvailablePrefightAttackerResponse>> {
    let format = war::war_format(pool, Some(war)).await?;
    let providing = if q.node_number.is_some() { provider_nodes_by_account(pool, war.id, bg).await? } else { HashMap::new() };
    let on_defense = defender_ids(pool, alliance_id, format, bg).await?;
    #[derive(sqlx::FromRow)]
    struct Row {
        id: Uuid,
        game_account_id: Uuid,
        game_pseudo: String,
        champion_id: Uuid,
        name: String,
        champion_class: String,
        alias: Option<String>,
        image_url: Option<String>,
        stars: i32,
        rank: i32,
        ascension: i32,
        attack_preference: AttackPreference,
    }
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT cu.id, cu.game_account_id, g.game_pseudo, cu.champion_id, c.name, c.champion_class, c.alias, c.image_url, \
         cu.stars, cu.rank, cu.ascension, cu.attack_preference FROM champion_user cu JOIN game_account g ON g.id = cu.game_account_id \
         JOIN champion c ON c.id = cu.champion_id WHERE g.alliance_id = $1 AND g.alliance_group = $2 AND c.has_prefight \
         AND NOT (cu.champion_id = ANY($3)) ORDER BY cu.ctid",
    )
    .bind(alliance_id).bind(bg).bind(&war.bans).fetch_all(pool).await?;
    let strength = |r: &Row| (!on_defense.contains(&r.id), r.stars, r.rank, r.ascension);
    let mut order: Vec<(Uuid, Uuid)> = Vec::new();
    let mut best: HashMap<(Uuid, Uuid), Row> = HashMap::new();
    for row in rows {
        if !q.include_defense && on_defense.contains(&row.id) {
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
        let Some(r) = best.remove(&key) else { continue };
        if let Some(node) = q.node_number {
            let mut all = providing.get(&r.game_account_id).cloned().unwrap_or_default();
            all.insert(node);
            if format == SeasonFormat::Regular && !regular_lanes_compatible(&all) {
                continue;
            }
        }
        let (a, d) = saga.get(&r.champion_id).copied().unwrap_or_default();
        out.push(AvailablePrefightAttackerResponse {
            game_account_id: r.game_account_id,
            game_pseudo: r.game_pseudo.clone(),
            is_saga_attacker: a,
            is_saga_defender: d,
            champion_user_id: r.id,
            champion_id: r.champion_id,
            champion_name: r.name.clone(),
            champion_class: r.champion_class.clone(),
            champion_alias: r.alias.clone(),
            image_url: r.image_url.clone(),
            attack_preference: r.attack_preference,
            is_on_defense: on_defense.contains(&r.id),
        });
    }
    Ok(out)
}

// ─── Attackers on a node ───────────────────────────────────────

pub async fn assign_attacker(pool: &PgPool, war_id: Uuid, alliance_id: Uuid, bg: i32, node: i32, cu_id: Uuid) -> ApiResult<WarPlacementResponse> {
    let war = war::load(pool, war_id).await?;
    assert_node_on_map(pool, &war, node).await?;
    let placement = war::placement_by_node(pool, war_id, bg, node)
        .await?
        .ok_or_else(|| unprocessable("This node has no defender — place a defender first"))?;
    assert_not_completed(&placement)?;
    if placement.attacker_champion_user_id.is_some() {
        assert_attacker_unlocked(pool, &placement).await?;
    }
    let copy = load_copy(pool, cu_id, CHAMPION_USER_NOT_FOUND).await?;
    assert_in_bg(copy.alliance_id, copy.alliance_group, alliance_id, bg)?;
    assert_can_attack(pool, &war, alliance_id, bg, &copy, Some(node)).await?;
    let format = war::war_format(pool, Some(&war)).await?;
    let attacked = nodes_by_account(pool, war_id, bg, "attacker").await?;
    let others: HashSet<i32> = attacked.get(&copy.game_account_id).cloned().unwrap_or_default().into_iter().filter(|n| *n != node).collect();
    if format == SeasonFormat::Regular {
        assert_lanes_compatible(&others, node)?;
    }
    let max_fights = for_format(format).max_fights_per_member;
    if i64::try_from(others.len() + 1).unwrap_or(i64::MAX) > max_fights {
        return Err(conflict(format!("This member already has {max_fights} fights assigned in this battlegroup")));
    }
    let previous = placement.attacker_champion_user_id;
    let changed = previous != Some(cu_id);
    sqlx::query("UPDATE war_defense_placement SET attacker_champion_user_id = $2 WHERE id = $1")
        .bind(placement.id).bind(cu_id).execute(pool).await?;
    sync_node(pool, placement.id, changed).await?;
    if changed {
        let mut tx = pool.begin().await?;
        cleanup_attacker_associations(&mut tx, war_id, bg, None, previous).await?;
        tx.commit().await?;
    }
    placement_response(pool, placement.id).await
}

pub async fn remove_attacker(pool: &PgPool, war_id: Uuid, bg: i32, node: i32) -> ApiResult<WarPlacementResponse> {
    let placement = require_placement(pool, war_id, bg, node).await?;
    let Some(removed) = placement.attacker_champion_user_id else {
        return Err(not_found(NO_ATTACKER_ASSIGNED_ON_NODE));
    };
    assert_not_completed(&placement)?;
    assert_attacker_unlocked(pool, &placement).await?;
    sqlx::query(
        "UPDATE war_defense_placement SET attacker_champion_user_id = NULL, assist_champion_user_id = NULL, ko_count = 0, \
         assist_ko_count = 0, war_boost = NULL, has_defense_boost = false, has_power_boost = false, has_specials_boost = false WHERE id = $1",
    )
    .bind(placement.id).execute(pool).await?;
    sync_node(pool, placement.id, false).await?;
    let mut tx = pool.begin().await?;
    cleanup_attacker_associations(&mut tx, war_id, bg, Some(node), Some(removed)).await?;
    tx.commit().await?;
    placement_response(pool, placement.id).await
}

async fn require_active_attacker(pool: &PgPool, war_id: Uuid, bg: i32, node: i32, missing: &str) -> ApiResult<Placement> {
    let placement = require_placement(pool, war_id, bg, node).await?;
    if placement.attacker_champion_user_id.is_none() {
        return Err(bad_request(missing.to_owned()));
    }
    assert_not_completed(&placement)?;
    Ok(placement)
}

pub async fn update_boosts(pool: &PgPool, war_id: Uuid, bg: i32, node: i32, b: &WarBoostUpdateRequest) -> ApiResult<WarPlacementResponse> {
    let p = require_active_attacker(pool, war_id, bg, node, "Cannot set boosts: no attacker assigned to this node").await?;
    sqlx::query("UPDATE war_defense_placement SET war_boost = $2, has_defense_boost = $3, has_power_boost = $4, has_specials_boost = $5 WHERE id = $1")
        .bind(p.id).bind(b.war_boost).bind(b.has_defense_boost).bind(b.has_power_boost).bind(b.has_specials_boost)
        .execute(pool).await?;
    placement_response(pool, p.id).await
}

async fn assert_ko_total_fits(pool: &PgPool, war_id: Uuid, total: i32) -> ApiResult<()> {
    let war = war::load(pool, war_id).await?;
    let max = for_format(war::war_format(pool, Some(&war)).await?).max_ko_count;
    if total > max {
        return Err(unprocessable(format!("Attacker and assistor KOs together cannot exceed {max}")));
    }
    Ok(())
}

pub async fn update_ko(pool: &PgPool, war_id: Uuid, bg: i32, node: i32, ko: i32) -> ApiResult<WarPlacementResponse> {
    let p = require_active_attacker(pool, war_id, bg, node, KO_COUNT_NO_ATTACKER_ASSIGNED).await?;
    assert_ko_total_fits(pool, war_id, ko + p.assist_ko_count).await?;
    sqlx::query("UPDATE war_defense_placement SET ko_count = $2 WHERE id = $1").bind(p.id).bind(ko).execute(pool).await?;
    placement_response(pool, p.id).await
}

pub async fn update_assist_ko(pool: &PgPool, war_id: Uuid, bg: i32, node: i32, ko: i32) -> ApiResult<WarPlacementResponse> {
    let p = require_active_attacker(pool, war_id, bg, node, KO_COUNT_NO_ATTACKER_ASSIGNED).await?;
    if p.assist_champion_user_id.is_none() {
        return Err(bad_request("Cannot update assist KO count: no assistor on this node"));
    }
    assert_ko_total_fits(pool, war_id, p.ko_count + ko).await?;
    sqlx::query("UPDATE war_defense_placement SET assist_ko_count = $2 WHERE id = $1").bind(p.id).bind(ko).execute(pool).await?;
    placement_response(pool, p.id).await
}

pub async fn toggle_completed(pool: &PgPool, war_id: Uuid, bg: i32, node: i32) -> ApiResult<WarPlacementResponse> {
    let p = require_placement(pool, war_id, bg, node).await?;
    if p.attacker_champion_user_id.is_none() {
        return Err(unprocessable(NO_ATTACKER_ASSIGNED_ON_NODE));
    }
    if p.fight_status == FightStatus::NotDone {
        return Err(conflict("Cannot mark as completed: fight is marked as not done — untoggle it first"));
    }
    let next = if p.fight_status == FightStatus::Completed { FightStatus::Pending } else { FightStatus::Completed };
    sqlx::query("UPDATE war_defense_placement SET fight_status = $2 WHERE id = $1").bind(p.id).bind(next).execute(pool).await?;
    placement_response(pool, p.id).await
}

pub async fn toggle_not_done(pool: &PgPool, war_id: Uuid, bg: i32, node: i32) -> ApiResult<WarPlacementResponse> {
    let p = require_placement(pool, war_id, bg, node).await?;
    if p.attacker_champion_user_id.is_none() {
        return Err(unprocessable("Cannot flag this node: no attacker assigned"));
    }
    assert_not_completed(&p)?;
    let not_done = p.fight_status == FightStatus::NotDone;
    if !not_done && p.is_planning_error {
        return Err(conflict("Cannot mark as fight not done: fight is already marked as planning error — untoggle it first"));
    }
    let next = if not_done { FightStatus::Pending } else { FightStatus::NotDone };
    sqlx::query("UPDATE war_defense_placement SET fight_status = $2 WHERE id = $1").bind(p.id).bind(next).execute(pool).await?;
    sync_node(pool, p.id, false).await?;
    placement_response(pool, p.id).await
}

pub async fn toggle_planning_error(pool: &PgPool, war_id: Uuid, bg: i32, node: i32) -> ApiResult<WarPlacementResponse> {
    let p = require_placement(pool, war_id, bg, node).await?;
    if !p.is_planning_error && p.fight_status == FightStatus::NotDone {
        return Err(conflict("Cannot mark as planning error: fight is already marked as not done — untoggle it first"));
    }
    sqlx::query("UPDATE war_defense_placement SET is_planning_error = NOT is_planning_error WHERE id = $1").bind(p.id).execute(pool).await?;
    placement_response(pool, p.id).await
}

pub async fn assign_assist(pool: &PgPool, war_id: Uuid, alliance_id: Uuid, bg: i32, node: i32, cu_id: Uuid) -> ApiResult<WarPlacementResponse> {
    let p = require_placement(pool, war_id, bg, node).await?;
    let Some(attacker) = p.attacker_champion_user_id else {
        return Err(unprocessable("Cannot assign assist: no attacker assigned to this node"));
    };
    let assistor = load_copy(pool, cu_id, CHAMPION_USER_NOT_FOUND).await?;
    assert_in_bg(assistor.alliance_id, assistor.alliance_group, alliance_id, bg)?;
    let attacker_account: Option<Uuid> = sqlx::query_scalar("SELECT game_account_id FROM champion_user WHERE id = $1")
        .bind(attacker).fetch_optional(pool).await?;
    if attacker_account == Some(assistor.game_account_id) {
        return Err(conflict("Assistor must be a different player than the attacker"));
    }
    let war = war::load(pool, war_id).await?;
    if war::war_format(pool, Some(&war)).await? == SeasonFormat::Regular {
        let providers = provider_nodes_by_account(pool, war_id, bg).await?;
        let others: HashSet<i32> = providers.get(&assistor.game_account_id).cloned().unwrap_or_default().into_iter().filter(|n| *n != node).collect();
        assert_lanes_compatible(&others, node)?;
    }
    sqlx::query(
        "UPDATE war_defense_placement SET assist_ko_count = CASE WHEN assist_champion_user_id IS DISTINCT FROM $2 THEN 0 ELSE assist_ko_count END, \
         assist_champion_user_id = $2 WHERE id = $1",
    )
    .bind(p.id).bind(cu_id).execute(pool).await?;
    placement_response(pool, p.id).await
}

pub async fn remove_assist(pool: &PgPool, war_id: Uuid, bg: i32, node: i32) -> ApiResult<WarPlacementResponse> {
    let p = require_placement(pool, war_id, bg, node).await?;
    if p.assist_champion_user_id.is_none() {
        return Err(not_found("No assist assigned to this node"));
    }
    sqlx::query("UPDATE war_defense_placement SET assist_champion_user_id = NULL, assist_ko_count = 0 WHERE id = $1")
        .bind(p.id).execute(pool).await?;
    placement_response(pool, p.id).await
}

// ─── Synergies & prefights ─────────────────────────────────────

#[derive(Debug, sqlx::FromRow)]
struct Entry {
    id: Uuid,
    war_id: Uuid,
    battlegroup: i32,
    game_account_id: Uuid,
    game_pseudo: String,
    champion_user_id: Option<Uuid>,
    champion_id: Uuid,
    champion_name: String,
    champion_class: String,
    image_url: Option<String>,
    stars: Option<i32>,
    rank: Option<i32>,
    ascension: Option<i32>,
    created_at: DateTime<Utc>,
    #[sqlx(default)]
    target_champion_user_id: Option<Uuid>,
    #[sqlx(default)]
    target_champion_name: Option<String>,
    #[sqlx(default)]
    target_node_number: Option<i32>,
}

const SYNERGY_SELECT: &str = "SELECT s.id, s.war_id, s.battlegroup, s.game_account_id, g.game_pseudo, s.champion_user_id, s.champion_id, \
    c.name AS champion_name, c.champion_class, c.image_url, cu.stars, cu.rank, cu.ascension, s.created_at, s.target_champion_user_id, \
    tc.name AS target_champion_name FROM war_synergy_attacker s JOIN game_account g ON g.id = s.game_account_id \
    JOIN champion c ON c.id = s.champion_id LEFT JOIN champion_user cu ON cu.id = s.champion_user_id \
    JOIN champion_user t ON t.id = s.target_champion_user_id JOIN champion tc ON tc.id = t.champion_id";

const PREFIGHT_SELECT: &str = "SELECT s.id, s.war_id, s.battlegroup, s.game_account_id, g.game_pseudo, s.champion_user_id, s.champion_id, \
    c.name AS champion_name, c.champion_class, c.image_url, cu.stars, cu.rank, cu.ascension, s.created_at, s.target_node_number \
    FROM war_prefight_attacker s JOIN game_account g ON g.id = s.game_account_id \
    JOIN champion c ON c.id = s.champion_id LEFT JOIN champion_user cu ON cu.id = s.champion_user_id";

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
    WarPrefightResponse { entry, target_node_number: row.target_node_number.unwrap_or_default() }
}

async fn entry_dtos(pool: &PgPool, rows: Vec<Entry>, alliance_id: Uuid, war: &War, bg: i32) -> ApiResult<Vec<(WarEntryResponse, Entry)>> {
    let saga = roster_service::current_saga(pool).await?;
    let keys: HashSet<(Uuid, Uuid)> = rows.iter().filter(|r| r.champion_user_id.is_none()).map(|r| (r.game_account_id, r.champion_id)).collect();
    let mut reasons: HashMap<(Uuid, Uuid), UnrecordedReason> = keys.iter().map(|k| (*k, UnrecordedReason::NotInRoster)).collect();
    if !keys.is_empty() {
        let format = war::war_format(pool, Some(war)).await?;
        let on_defense = defender_ids(pool, alliance_id, format, bg).await?;
        let accounts: Vec<Uuid> = keys.iter().map(|k| k.0).collect();
        let champions: Vec<Uuid> = keys.iter().map(|k| k.1).collect();
        let copies: Vec<(Uuid, Uuid, Uuid)> = sqlx::query_as(
            "SELECT id, game_account_id, champion_id FROM champion_user WHERE game_account_id = ANY($1) AND champion_id = ANY($2) ORDER BY ctid",
        )
        .bind(&accounts).bind(&champions).fetch_all(pool).await?;
        for (cu, account, champion) in copies {
            let key = (account, champion);
            match reasons.get(&key) {
                None | Some(UnrecordedReason::RecordedCopyFree) => continue,
                _ => {}
            }
            reasons.insert(key, if on_defense.contains(&cu) { UnrecordedReason::OnDefense } else { UnrecordedReason::RecordedCopyFree });
        }
    }
    Ok(rows
        .into_iter()
        .map(|r| {
            let (a, d) = saga.get(&r.champion_id).copied().unwrap_or_default();
            let reason = r.champion_user_id.is_none().then(|| reasons.get(&(r.game_account_id, r.champion_id)).copied()).flatten();
            let entry = WarEntryResponse {
                game_account_id: r.game_account_id,
                game_pseudo: r.game_pseudo.clone(),
                champion_name: r.champion_name.clone(),
                champion_class: r.champion_class.clone(),
                image_url: r.image_url.clone(),
                is_saga_attacker: a,
                is_saga_defender: d,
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

pub async fn synergies(pool: &PgPool, war_id: Uuid, alliance_id: Uuid, bg: i32) -> ApiResult<Vec<WarSynergyResponse>> {
    let war = war::load(pool, war_id).await?;
    let rows: Vec<Entry> = sqlx::query_as(sqlx::AssertSqlSafe(format!("{SYNERGY_SELECT} WHERE s.war_id = $1 AND s.battlegroup = $2 ORDER BY s.ctid")))
        .bind(war_id).bind(bg).fetch_all(pool).await?;
    Ok(entry_dtos(pool, rows, alliance_id, &war, bg).await?.into_iter().map(synergy_dto).collect())
}

pub async fn prefights(pool: &PgPool, war_id: Uuid, alliance_id: Uuid, bg: i32) -> ApiResult<Vec<WarPrefightResponse>> {
    let war = war::load(pool, war_id).await?;
    let rows: Vec<Entry> = sqlx::query_as(sqlx::AssertSqlSafe(format!("{PREFIGHT_SELECT} WHERE s.war_id = $1 AND s.battlegroup = $2 ORDER BY s.ctid")))
        .bind(war_id).bind(bg).fetch_all(pool).await?;
    Ok(entry_dtos(pool, rows, alliance_id, &war, bg).await?.into_iter().map(prefight_dto).collect())
}

fn is_unique_violation(error: &sqlx::Error) -> bool {
    error.as_database_error().is_some_and(|e| e.code().as_deref() == Some("23505"))
}

pub async fn add_synergy(pool: &PgPool, war_id: Uuid, alliance_id: Uuid, bg: i32, body: &WarSynergyCreateRequest) -> ApiResult<WarSynergyResponse> {
    let target = load_copy(pool, body.target_champion_user_id, "Target champion user not found").await?;
    let (account, alliance, group, champion_id, copy) = if let Some(cu_id) = body.champion_user_id {
        if cu_id == body.target_champion_user_id {
            return Err(conflict("Synergy provider cannot be the same champion as the target attacker"));
        }
        let copy = load_copy(pool, cu_id, CHAMPION_USER_NOT_FOUND).await?;
        if copy.user_id != target.user_id {
            return Err(forbidden("You can only add your own champions as synergy providers"));
        }
        (copy.game_account_id, copy.alliance_id, copy.alliance_group, copy.champion_id, Some(copy))
    } else {
        if body.champion_id == Some(target.champion_id) {
            return Err(conflict("Synergy provider cannot be the same champion as the target attacker"));
        }
        let champion = match body.champion_id {
            Some(id) => crate::services::champion_service::find(pool, id).await?,
            None => None,
        }
        .ok_or_else(|| not_found("Champion not found"))?;
        (target.game_account_id, target.alliance_id, target.alliance_group, champion.id, None)
    };
    assert_in_bg(alliance, group, alliance_id, bg)?;
    let on_node: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM war_defense_placement WHERE war_id = $1 AND battlegroup = $2 AND attacker_champion_user_id = $3)",
    )
    .bind(war_id).bind(bg).bind(body.target_champion_user_id).fetch_one(pool).await?;
    if !on_node {
        return Err(unprocessable("Target champion is not assigned as a node attacker in this war+BG"));
    }
    let war = war::load(pool, war_id).await?;
    match &copy {
        Some(copy) => assert_can_attack(pool, &war, alliance_id, bg, copy, None).await?,
        None => assert_can_bring_unrecorded(pool, &war, alliance_id, bg, account, champion_id).await?,
    }
    let id = Uuid::now_v7();
    let inserted = sqlx::query(
        "INSERT INTO war_synergy_attacker (id, created_at, war_id, battlegroup, game_account_id, champion_user_id, champion_id, target_champion_user_id) \
         VALUES ($1, now(), $2, $3, $4, $5, $6, $7)",
    )
    .bind(id).bind(war_id).bind(bg).bind(account).bind(body.champion_user_id).bind(champion_id).bind(body.target_champion_user_id)
    .execute(pool).await;
    if let Err(error) = inserted {
        return Err(if is_unique_violation(&error) { conflict("This champion is already a synergy provider in this war+BG") } else { error.into() });
    }
    let rows: Vec<Entry> = sqlx::query_as(sqlx::AssertSqlSafe(format!("{SYNERGY_SELECT} WHERE s.id = $1"))).bind(id).fetch_all(pool).await?;
    Ok(synergy_dto(entry_dtos(pool, rows, alliance_id, &war, bg).await?.remove(0)))
}

pub async fn remove_synergy(pool: &PgPool, war_id: Uuid, bg: i32, id: Uuid) -> ApiResult<()> {
    let deleted = sqlx::query("DELETE FROM war_synergy_attacker WHERE id = $1 AND war_id = $2 AND battlegroup = $3")
        .bind(id).bind(war_id).bind(bg).execute(pool).await?;
    if deleted.rows_affected() == 0 {
        return Err(not_found("Synergy attacker not found"));
    }
    Ok(())
}

pub async fn add_prefight(pool: &PgPool, war_id: Uuid, alliance_id: Uuid, bg: i32, body: &WarPrefightCreateRequest) -> ApiResult<WarPrefightResponse> {
    let war = war::load(pool, war_id).await?;
    assert_node_on_map(pool, &war, body.target_node_number).await?;
    let (account, alliance, group, champion_id, has_prefight, copy) = if let Some(cu_id) = body.champion_user_id {
        let copy = load_copy(pool, cu_id, CHAMPION_USER_NOT_FOUND).await?;
        (copy.game_account_id, copy.alliance_id, copy.alliance_group, copy.champion_id, copy.has_prefight, Some(copy))
    } else {
        let champion = match body.champion_id {
            Some(id) => crate::services::champion_service::find(pool, id).await?,
            None => None,
        }
        .ok_or_else(|| not_found("Champion not found"))?;
        let account = match body.game_account_id {
            Some(id) => crate::services::game_account_service::find(pool, id, true).await?,
            None => None,
        }
        .ok_or_else(|| not_found("Game account not found"))?;
        (account.id, account.alliance_id, account.alliance_group, champion.id, champion.has_prefight, None)
    };
    if !has_prefight {
        return Err(unprocessable("This champion does not have a pre-fight ability"));
    }
    assert_in_bg(alliance, group, alliance_id, bg)?;
    let target = war::placement_by_node(pool, war_id, bg, body.target_node_number)
        .await?
        .ok_or_else(|| unprocessable("Target node has no defender placed in this war+BG"))?;
    if target.attacker_champion_user_id.is_none() {
        return Err(unprocessable("Target node has no attacker assigned"));
    }
    match &copy {
        Some(copy) => assert_can_attack(pool, &war, alliance_id, bg, copy, None).await?,
        None => assert_can_bring_unrecorded(pool, &war, alliance_id, bg, account, champion_id).await?,
    }
    if war::war_format(pool, Some(&war)).await? == SeasonFormat::Regular {
        let providers = provider_nodes_by_account(pool, war_id, bg).await?;
        let node = body.target_node_number;
        let others: HashSet<i32> = providers.get(&account).cloned().unwrap_or_default().into_iter().filter(|n| *n != node).collect();
        assert_lanes_compatible(&others, node)?;
    }
    let id = Uuid::now_v7();
    let inserted = sqlx::query(
        "INSERT INTO war_prefight_attacker (id, created_at, war_id, battlegroup, game_account_id, champion_user_id, champion_id, target_node_number) \
         VALUES ($1, now(), $2, $3, $4, $5, $6, $7)",
    )
    .bind(id).bind(war_id).bind(bg).bind(account).bind(body.champion_user_id).bind(champion_id).bind(body.target_node_number)
    .execute(pool).await;
    if let Err(error) = inserted {
        return Err(if is_unique_violation(&error) { conflict("This champion is already assigned as pre-fight on this node") } else { error.into() });
    }
    let rows: Vec<Entry> = sqlx::query_as(sqlx::AssertSqlSafe(format!("{PREFIGHT_SELECT} WHERE s.id = $1"))).bind(id).fetch_all(pool).await?;
    Ok(prefight_dto(entry_dtos(pool, rows, alliance_id, &war, bg).await?.remove(0)))
}

pub async fn remove_prefight(pool: &PgPool, war_id: Uuid, bg: i32, id: Uuid) -> ApiResult<()> {
    let deleted = sqlx::query("DELETE FROM war_prefight_attacker WHERE id = $1 AND war_id = $2 AND battlegroup = $3")
        .bind(id).bind(war_id).bind(bg).execute(pool).await?;
    if deleted.rows_affected() == 0 {
        return Err(not_found("Pre-fight entry not found"));
    }
    Ok(())
}
