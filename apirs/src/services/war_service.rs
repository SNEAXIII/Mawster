//! Wars: the core, the defense map, the fight records frozen at the end (`WarService` part 1).

use std::collections::HashMap;
use std::hash::BuildHasher;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;
use validator::Validate;

use crate::dto::champion_dto::ChampionResponse;
use crate::enums::game::{AttackPreference, FightStatus, SeasonFormat, WarBoost, WarStatus, rarity};
use crate::models::champion_model::Champion;
use crate::repositories::{alliance_repository, season_repository, war_repository as repo};
use crate::services::access_service::{self, Rank};
use crate::services::roster_service;
use crate::services::season_service::{self, Season, for_format};
use crate::shared::error::{ApiError, ApiResult, conflict, not_found};

pub const MAX_BANNED_CHAMPIONS: usize = 7;
pub const AUTO_BLOCK_THRESHOLD: i64 = 3;
pub const WAR_NOT_FOUND: &str = "War not found";
pub const NO_DEFENDER_ON_NODE: &str = "No defender on this node";

pub fn unprocessable(message: impl Into<String>) -> ApiError {
    ApiError::Detail(http::StatusCode::UNPROCESSABLE_ENTITY, Value::String(message.into()))
}

pub use crate::models::war_model::War;


pub async fn find(pool: &PgPool, id: Uuid) -> sqlx::Result<Option<War>> {
    let Some(mut war) = repo::find(pool, id).await? else { return Ok(None) };
    war.bans = repo::bans(pool, id).await?;
    if let Some(season_id) = war.season_id {
        war.season = season_repository::find(pool, season_id).await?;
    }
    Ok(Some(war))
}

pub async fn load(pool: &PgPool, id: Uuid) -> ApiResult<War> {
    find(pool, id).await?.ok_or_else(|| not_found(WAR_NOT_FOUND))
}

/// `WarService.get_war`: the war of this alliance, else 404.
pub async fn get(pool: &PgPool, war_id: Uuid, alliance_id: Uuid) -> ApiResult<War> {
    find(pool, war_id)
        .await?
        .filter(|w| w.alliance_id == alliance_id)
        .ok_or_else(|| not_found(WAR_NOT_FOUND))
}

/// An ended war keeps its season's format; a live one follows the current season.
pub async fn war_format(pool: &PgPool, war: Option<&War>) -> sqlx::Result<SeasonFormat> {
    if let Some(war) = war
        && war.status == WarStatus::Ended
        && let Some(season) = &war.season
    {
        return Ok(season.format);
    }
    season_service::current_format(pool).await
}

/// `SeasonService.get_display_season`: the active season, else the latest ended one.
pub async fn display_season(pool: &PgPool) -> sqlx::Result<Option<Season>> {
    if let Some(active) = season_service::active(pool).await? {
        return Ok(Some(active));
    }
    repo::latest_ended_season(pool).await
}

// ─── ClosedWarPolicy ───────────────────────────────────────────

pub fn assert_open(war: &War) -> ApiResult<()> {
    if war.status == WarStatus::Ended {
        return Err(conflict("This war is closed — its opponent, bans and result can no longer change"));
    }
    Ok(())
}

pub fn is_map_correctable(war: &War, latest: Option<&Season>) -> bool {
    war.status == WarStatus::Active || latest.is_some_and(|s| war.season_id == Some(s.id))
}

pub async fn require_map_edit(pool: &PgPool, war: &War, user_id: Uuid) -> ApiResult<()> {
    if war.status == WarStatus::Active {
        return Ok(());
    }
    access_service::require_rank(pool, war.alliance_id, user_id, Rank::Strategist).await?;
    if !is_map_correctable(war, display_season(pool).await?.as_ref()) {
        return Err(conflict("This war's season is over — its map can no longer be corrected"));
    }
    Ok(())
}

// ─── Requests ──────────────────────────────────────────────────

#[derive(Debug, Deserialize, Validate, utoipa::ToSchema)]
pub struct WarCreateRequest {
    #[validate(length(min = 1, max = 100))]
    pub opponent_name: String,
    #[serde(default)]
    #[validate(length(max = 7))]
    pub banned_champion_ids: Vec<Uuid>,
}

#[derive(Debug, Deserialize, Validate, utoipa::ToSchema)]
pub struct WarOpponentDeathsRequest {
    #[serde(default)]
    #[validate(range(min = 0))]
    pub opponent_deaths: Option<i32>,
}

#[derive(Debug, Deserialize, Validate, utoipa::ToSchema)]
pub struct WarEndRequest {
    #[serde(default)]
    #[validate(range(min = 0))]
    pub opponent_deaths: Option<i32>,
    pub win: bool,
    #[serde(default)]
    pub elo_change: Option<i32>,
}

pub use crate::dto::war_dto::WarPlacementCreateRequest;

#[derive(Debug, Deserialize, Validate, utoipa::ToSchema)]
pub struct WarBgReadyRequest {
    pub ready: bool,
}

// ─── War response ──────────────────────────────────────────────

#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct WarResponse {
    pub id: Uuid,
    pub alliance_id: Uuid,
    pub opponent_name: String,
    pub status: WarStatus,
    pub created_by_pseudo: String,
    pub created_at: DateTime<Utc>,
    pub banned_champions: Vec<ChampionResponse>,
    pub season_id: Option<Uuid>,
    pub season_number: Option<i32>,
    pub win: Option<bool>,
    pub opponent_deaths: Option<i32>,
    pub elo_change: Option<i32>,
    pub tier: Option<i32>,
    pub is_map_correctable: bool,
    pub format: SeasonFormat,
    pub node_count: i32,
    pub max_attackers_per_member: i64,
    pub max_ko_count: i32,
}

pub async fn war_response(pool: &PgPool, war: &War) -> ApiResult<WarResponse> {
    let latest = display_season(pool).await?;
    let format = war_format(pool, Some(war)).await?;
    war_dto(pool, war, latest.as_ref(), format).await
}

async fn war_dto(pool: &PgPool, war: &War, latest: Option<&Season>, format: SeasonFormat) -> ApiResult<WarResponse> {
    let params = for_format(format);
    let created_by = repo::pseudo(pool, war.created_by_id).await?;
    let bans = repo::banned_champions(pool, war.id).await?;
    Ok(WarResponse {
        id: war.id,
        alliance_id: war.alliance_id,
        opponent_name: war.opponent_name.clone(),
        status: war.status,
        created_by_pseudo: created_by,
        created_at: war.created_at,
        banned_champions: bans.into_iter().map(|c| ChampionResponse::new(c, (false, false))).collect(),
        season_id: war.season_id,
        season_number: war.season.as_ref().map(|s| s.number),
        win: war.win,
        opponent_deaths: war.opponent_deaths,
        elo_change: war.elo_change,
        tier: war.tier,
        is_map_correctable: is_map_correctable(war, latest),
        format,
        node_count: params.node_count,
        max_attackers_per_member: params.max_attackers_per_member,
        max_ko_count: params.max_ko_count,
    })
}

async fn check_bans(pool: &PgPool, bans: &[Uuid]) -> ApiResult<()> {
    if bans.len() > MAX_BANNED_CHAMPIONS {
        // ponytail: the message says 6 while the cap is 7, as in Python.
        return Err(unprocessable("Banned champion list cannot exceed 6 champions"));
    }
    let mut seen = std::collections::HashSet::new();
    if !bans.iter().all(|id| seen.insert(*id)) {
        return Err(unprocessable("Banned champion list contains duplicates"));
    }
    for id in bans {
        if crate::services::champion_service::find(pool, *id).await?.is_none() {
            return Err(not_found(format!("Champion {id} not found")));
        }
    }
    Ok(())
}

pub async fn create(pool: &PgPool, alliance_id: Uuid, opponent_name: &str, created_by: Uuid, bans: &[Uuid]) -> ApiResult<WarResponse> {
    check_bans(pool, bans).await?;
    let active = repo::has_active(pool, alliance_id).await?;
    if active {
        return Err(conflict("An active war already exists for this alliance"));
    }
    let season = season_service::active(pool).await?;
    let id = Uuid::now_v7();
    let mut tx = pool.begin().await?;
    repo::insert(&mut *tx, id, alliance_id, season.map(|s| s.id), opponent_name, created_by).await?;
    repo::insert_bans(&mut tx, id, bans).await?;
    tx.commit().await?;
    war_response(pool, &load(pool, id).await?).await
}


pub async fn update(pool: &PgPool, war_id: Uuid, alliance_id: Uuid, opponent_name: &str, bans: &[Uuid]) -> ApiResult<WarResponse> {
    let war = get(pool, war_id, alliance_id).await?;
    assert_open(&war)?;
    check_bans(pool, bans).await?;
    let mut tx = pool.begin().await?;
    repo::set_opponent(&mut *tx, war_id, opponent_name).await?;
    repo::delete_bans(&mut *tx, war_id).await?;
    repo::insert_bans(&mut tx, war_id, bans).await?;
    tx.commit().await?;
    war_response(pool, &load(pool, war_id).await?).await
}

pub async fn list(pool: &PgPool, alliance_id: Uuid) -> ApiResult<Vec<WarResponse>> {
    let ids = repo::ids_of_alliance(pool, alliance_id).await?;
    let latest = display_season(pool).await?;
    let current = season_service::current_format(pool).await?;
    let mut out = Vec::with_capacity(ids.len());
    for id in ids {
        let war = load(pool, id).await?;
        let format = match (&war.status, &war.season) {
            (WarStatus::Ended, Some(season)) => season.format,
            _ => current,
        };
        out.push(war_dto(pool, &war, latest.as_ref(), format).await?);
    }
    Ok(out)
}

pub async fn current(pool: &PgPool, alliance_id: Uuid) -> ApiResult<WarResponse> {
    let id = repo::active_id(pool, alliance_id).await?;
    let id = id.ok_or_else(|| not_found("No active war for this alliance"))?;
    war_response(pool, &load(pool, id).await?).await
}

/// Correctable on an ended war too: nothing tracked it before the field existed.
pub async fn set_opponent_deaths(pool: &PgPool, war_id: Uuid, alliance_id: Uuid, deaths: Option<i32>) -> ApiResult<WarResponse> {
    get(pool, war_id, alliance_id).await?;
    repo::set_opponent_deaths(pool, war_id, deaths).await?;
    war_response(pool, &load(pool, war_id).await?).await
}

pub async fn end(pool: &PgPool, war_id: Uuid, alliance_id: Uuid, body: &WarEndRequest) -> ApiResult<WarResponse> {
    let war = get(pool, war_id, alliance_id).await?;
    assert_open(&war)?;
    let repo::EloTier { elo, tier } = repo::alliance_elo_tier(pool, alliance_id).await?;
    let mut tx = pool.begin().await?;
    if war.season_id.is_some() {
        let Some(change) = body.elo_change else {
            return Err(unprocessable("elo_change is required during an active season"));
        };
        if body.win && change < 0 {
            return Err(unprocessable("elo_change must be positive on a win"));
        }
        if !body.win && change > 0 {
            return Err(unprocessable("elo_change must be negative on a loss"));
        }
        repo::set_elo_change(&mut *tx, war_id, change).await?;
        alliance_repository::set_elo(&mut *tx, alliance_id, (elo + change).clamp(0, 4500)).await?;
    }
    repo::close(&mut *tx, war_id, body.win, body.opponent_deaths, tier).await?;
    tx.commit().await?;
    snapshot(pool, &load(pool, war_id).await?).await?;
    war_response(pool, &load(pool, war_id).await?).await
}

// ─── Fight records ─────────────────────────────────────────────

/// Freeze one record per fought placement once the war ends.
pub async fn snapshot(pool: &PgPool, war: &War) -> ApiResult<()> {
    if war.snapshotted_at.is_some() {
        return Ok(());
    }
    let ids = repo::fought_placements(pool, war.id).await?;
    let mut tx = pool.begin().await?;
    for id in ids {
        repo::create_record(&mut tx, id).await?;
    }
    repo::mark_snapshotted(&mut *tx, war.id).await?;
    tx.commit().await?;
    Ok(())
}


pub async fn drop_node_record(tx: &mut PgConnection, placement_id: Uuid) -> sqlx::Result<()> {
    repo::drop_node_record(tx, placement_id).await
}

/// Keep a snapshotted war's record of a node in step with its placement.
pub async fn sync_node(pool: &PgPool, placement_id: Uuid, refreeze: bool) -> ApiResult<()> {
    let repo::PlacementFight { war_id, attacker_champion_user_id: attacker, fight_status: status } =
        repo::placement_fight(pool, placement_id).await?;
    let snapshotted = repo::snapshotted_at(pool, war_id).await?;
    if snapshotted.flatten().is_none() {
        return Ok(());
    }
    let mut tx = pool.begin().await?;
    if attacker.is_none() || status == FightStatus::NotDone {
        drop_node_record(&mut tx, placement_id).await?;
    } else {
        let exists = repo::has_record(&mut *tx, placement_id).await?;
        if !exists {
            repo::create_record(&mut tx, placement_id).await?;
        } else if refreeze {
            repo::refreeze_record(&mut *tx, placement_id).await?;
        }
    }
    tx.commit().await?;
    Ok(())
}

// ─── Placements ────────────────────────────────────────────────

pub use crate::models::war_model::Placement;

async fn fighters(pool: &PgPool, ids: &[Uuid]) -> sqlx::Result<HashMap<Uuid, Fighter>> {
    Ok(repo::fighters(pool, ids).await?.into_iter().map(|f| (f.cu_id, f)).collect())
}


pub async fn placement_by_node(pool: &PgPool, war_id: Uuid, battlegroup: i32, node: i32) -> sqlx::Result<Option<Placement>> {
    repo::placement_by_node(pool, war_id, battlegroup, node).await
}

pub async fn require_placement(pool: &PgPool, war_id: Uuid, battlegroup: i32, node: i32) -> ApiResult<Placement> {
    placement_by_node(pool, war_id, battlegroup, node).await?.ok_or_else(|| not_found(NO_DEFENDER_ON_NODE))
}

use crate::models::war_model::Fighter;


/// `ClosedWarPolicy.is_attacker_locked`: an ended war's fight by a player who left the battlegroup.
fn locked(war: &War, placement: &Placement, attacker: Option<&Fighter>) -> bool {
    war.status == WarStatus::Ended
        && attacker.is_some_and(|a| a.alliance_id != Some(war.alliance_id) || a.alliance_group != Some(placement.battlegroup))
}

pub async fn assert_attacker_unlocked(pool: &PgPool, placement: &Placement) -> ApiResult<()> {
    let war = load(pool, placement.war_id).await?;
    let ids: Vec<Uuid> = placement.attacker_champion_user_id.into_iter().collect();
    let attackers = fighters(pool, &ids).await?;
    let attacker = placement.attacker_champion_user_id.and_then(|id| attackers.get(&id));
    if locked(&war, placement, attacker) {
        return Err(conflict("This fight belongs to a player no longer in this battlegroup — it cannot be changed"));
    }
    Ok(())
}

#[derive(Default)]
pub struct NoteInfo {
    pub content: Option<String>,
    pub id: Option<Uuid>,
    pub blocked: bool,
}

#[derive(Debug, Serialize, utoipa::ToSchema)]
#[allow(clippy::struct_excessive_bools, reason = "the wire shape of api/'s WarPlacementResponse")]
pub struct WarPlacementResponse {
    pub battlegroup: i32,
    pub node_number: i32,
    pub champion_name: String,
    pub champion_class: String,
    pub image_url: Option<String>,
    pub champion_id: Uuid,
    pub is_saga_attacker: bool,
    pub is_saga_defender: bool,
    pub id: Uuid,
    pub war_id: Uuid,
    pub rarity: String,
    pub ascension: i32,
    pub placed_by_pseudo: Option<String>,
    pub created_at: DateTime<Utc>,
    /// `null` while the note is blocked by reports.
    pub note: Option<String>,
    pub note_id: Option<Uuid>,
    pub note_blocked: bool,
    pub ko_count: i32,
    pub fight_status: FightStatus,
    pub is_planning_error: bool,
    pub war_boost: Option<WarBoost>,
    pub has_defense_boost: bool,
    pub has_power_boost: bool,
    pub has_specials_boost: bool,
    pub attacker_champion_user_id: Option<Uuid>,
    pub attacker_champion_id: Option<Uuid>,
    pub attacker_game_account_id: Option<Uuid>,
    pub attacker_pseudo: Option<String>,
    pub attacker_champion_name: Option<String>,
    pub attacker_champion_class: Option<String>,
    pub attacker_image_url: Option<String>,
    pub attacker_rarity: Option<String>,
    pub attacker_ascension: Option<i32>,
    pub assistor_game_account_id: Option<Uuid>,
    pub assistor_pseudo: Option<String>,
    pub assistor_champion_name: Option<String>,
    pub assistor_champion_class: Option<String>,
    pub assistor_image_url: Option<String>,
    pub assistor_rarity: Option<String>,
    pub assistor_ascension: Option<i32>,
    pub attacker_attack_preference: Option<AttackPreference>,
    pub attacker_is_saga_attacker: Option<bool>,
    pub attacker_is_saga_defender: Option<bool>,
    /// An ended war's fight by a player who left the battlegroup.
    pub is_attacker_locked: bool,
    pub is_assisted: bool,
    pub assistor_champion_user_id: Option<Uuid>,
    pub assist_ko_count: i32,
}

/// `WarPlacementResponse`, saga roles and the attacker lock filled in.
pub async fn placement_dtos<S: BuildHasher + Sync>(pool: &PgPool, placements: &[Placement], notes: &HashMap<i32, NoteInfo, S>) -> ApiResult<Vec<WarPlacementResponse>> {
    if placements.is_empty() {
        return Ok(Vec::new());
    }
    let saga = roster_service::current_saga(pool).await?;
    let war = load(pool, placements[0].war_id).await?;
    let champion_ids: Vec<Uuid> = placements.iter().map(|p| p.champion_id).collect();
    let champions: HashMap<Uuid, Champion> = repo::champions(pool, &champion_ids)
    .await?
    .into_iter()
    .map(|c| (c.id, c))
    .collect();
    let placed_by_ids: Vec<Uuid> = placements.iter().filter_map(|p| p.placed_by_id).collect();
    let pseudos: HashMap<Uuid, String> = alliance_repository::pseudos(pool, &placed_by_ids).await?.into_iter().map(|p| (p.id, p.game_pseudo)).collect();
    let cu_ids: Vec<Uuid> = placements
        .iter()
        .flat_map(|p| [p.attacker_champion_user_id, p.assist_champion_user_id])
        .flatten()
        .collect();
    let fighters = fighters(pool, &cu_ids).await?;
    let mut out = Vec::with_capacity(placements.len());
    for p in placements {
        let champion = champions.get(&p.champion_id);
        let attacker = p.attacker_champion_user_id.and_then(|id| fighters.get(&id));
        let assistor = p.assist_champion_user_id.and_then(|id| fighters.get(&id));
        let (sa, sd) = saga.get(&p.champion_id).copied().unwrap_or_default();
        let note = notes.get(&p.node_number);
        let attacker_saga = attacker.map(|a| saga.get(&a.champion_id).copied().unwrap_or_default());
        out.push(WarPlacementResponse {
            battlegroup: p.battlegroup,
            node_number: p.node_number,
            champion_name: champion.map_or_else(String::new, |c| c.name.clone()),
            champion_class: champion.map_or_else(String::new, |c| c.champion_class.clone()),
            image_url: champion.and_then(|c| c.image_url.clone()),
            champion_id: p.champion_id,
            is_saga_attacker: sa,
            is_saga_defender: sd,
            id: p.id,
            war_id: p.war_id,
            rarity: rarity(p.stars, p.rank),
            ascension: p.ascension,
            placed_by_pseudo: p.placed_by_id.and_then(|id| pseudos.get(&id).cloned()),
            created_at: p.created_at,
            note: note.and_then(|n| n.content.clone()),
            note_id: note.and_then(|n| n.id),
            note_blocked: note.is_some_and(|n| n.blocked),
            ko_count: p.ko_count,
            fight_status: p.fight_status,
            is_planning_error: p.is_planning_error,
            war_boost: p.war_boost,
            has_defense_boost: p.has_defense_boost,
            has_power_boost: p.has_power_boost,
            has_specials_boost: p.has_specials_boost,
            attacker_champion_user_id: p.attacker_champion_user_id,
            attacker_champion_id: attacker.map(|a| a.champion_id),
            attacker_game_account_id: attacker.map(|f| f.game_account_id),
            attacker_pseudo: attacker.map(|f| f.pseudo.clone()),
            attacker_champion_name: attacker.map(|f| f.champion_name.clone()),
            attacker_champion_class: attacker.map(|f| f.champion_class.clone()),
            attacker_image_url: attacker.and_then(|f| f.image_url.clone()),
            attacker_rarity: attacker.map(|f| rarity(f.stars, f.rank)),
            attacker_ascension: attacker.map(|f| f.ascension),
            assistor_game_account_id: assistor.map(|f| f.game_account_id),
            assistor_pseudo: assistor.map(|f| f.pseudo.clone()),
            assistor_champion_name: assistor.map(|f| f.champion_name.clone()),
            assistor_champion_class: assistor.map(|f| f.champion_class.clone()),
            assistor_image_url: assistor.and_then(|f| f.image_url.clone()),
            assistor_rarity: assistor.map(|f| rarity(f.stars, f.rank)),
            assistor_ascension: assistor.map(|f| f.ascension),
            attacker_attack_preference: attacker.map(|a| a.attack_preference),
            attacker_is_saga_attacker: attacker_saga.map(|s| s.0),
            attacker_is_saga_defender: attacker_saga.map(|s| s.1),
            is_attacker_locked: locked(&war, p, attacker),
            is_assisted: p.assist_champion_user_id.is_some(),
            assistor_champion_user_id: p.assist_champion_user_id,
            assist_ko_count: p.assist_ko_count,
        });
    }
    Ok(out)
}

pub async fn placement_response(pool: &PgPool, placement_id: Uuid) -> ApiResult<WarPlacementResponse> {
    let placement = repo::placement(pool, placement_id).await?;
    Ok(placement_dtos(pool, &[placement], &HashMap::new()).await?.remove(0))
}

#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct WarBgProgressResponse {
    pub battlegroup: i32,
    pub completed: i64,
    pub total: i32,
    pub ko_count: i64,
}

/// `completed` counts a node once validated or flagged as not fought.
#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct WarProgressResponse {
    pub completed: i64,
    pub total: i32,
    pub ko_count: i64,
    pub battlegroups: Vec<WarBgProgressResponse>,
}

#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct WarDefenseSummaryResponse {
    pub war_id: Uuid,
    pub battlegroup: i32,
    pub placements: Vec<WarPlacementResponse>,
    pub progress: Option<WarProgressResponse>,
    pub is_ready: bool,
}

pub async fn war_defense(pool: &PgPool, war_id: Uuid, battlegroup: i32) -> ApiResult<WarDefenseSummaryResponse> {
    // ponytail: no ORDER BY in Python either; heap order.
    let placements = repo::placements_of_bg(pool, war_id, battlegroup).await?;
    let notes = repo::bg_notes(pool, war_id, battlegroup).await?;
    let mut by_node = HashMap::new();
    for note in notes {
        let blocked = note.reports >= AUTO_BLOCK_THRESHOLD;
        by_node.insert(note.node_number, NoteInfo { content: (!blocked).then_some(note.content), id: Some(note.id), blocked });
    }
    let ready = repo::bg_ready(pool, war_id, battlegroup).await?;
    Ok(WarDefenseSummaryResponse {
        war_id,
        battlegroup,
        placements: placement_dtos(pool, &placements, &by_node).await?,
        progress: Some(progress(pool, war_id).await?),
        is_ready: ready,
    })
}

/// A node counts as handled once validated or flagged as not fought.
pub async fn progress(pool: &PgPool, war_id: Uuid) -> ApiResult<WarProgressResponse> {
    let war = load(pool, war_id).await?;
    let node_count = for_format(war_format(pool, Some(&war)).await?).node_count;
    let rows = repo::progress(pool, war_id).await?;
    let totals: HashMap<i32, (i64, i64)> = rows.into_iter().map(|r| (r.battlegroup, (r.fought, r.kos))).collect();
    let battlegroups: Vec<WarBgProgressResponse> = (1..=3)
        .map(|bg| {
            let (completed, ko_count) = totals.get(&bg).copied().unwrap_or_default();
            WarBgProgressResponse { battlegroup: bg, completed, total: node_count, ko_count }
        })
        .collect();
    let completed: i64 = (1..=3).map(|bg| totals.get(&bg).map_or(0, |t| t.0)).sum();
    let ko: i64 = (1..=3).map(|bg| totals.get(&bg).map_or(0, |t| t.1)).sum();
    Ok(WarProgressResponse { completed, total: node_count * 3, ko_count: ko, battlegroups })
}

pub async fn set_ready(pool: &PgPool, war: &War, battlegroup: i32, ready: bool) -> ApiResult<bool> {
    assert_open(war)?;
    if ready {
        repo::mark_ready(pool, war.id, battlegroup).await?;
    } else {
        repo::unmark_ready(pool, war.id, battlegroup).await?;
    }
    Ok(ready)
}

/// Prefights aimed at the node and, when the attacker holds no other node, its synergy rows.
pub async fn cleanup_attacker_associations(
    tx: &mut PgConnection,
    war_id: Uuid,
    battlegroup: i32,
    node: Option<i32>,
    attacker: Option<Uuid>,
) -> sqlx::Result<()> {
    repo::cleanup_attacker_associations(tx, war_id, battlegroup, node, attacker).await
}

pub async fn place_defender(pool: &PgPool, war_id: Uuid, battlegroup: i32, body: &WarPlacementCreateRequest, placed_by: Uuid) -> ApiResult<WarPlacementResponse> {
    if crate::services::champion_service::find(pool, body.champion_id).await?.is_none() {
        return Err(not_found("Champion not found"));
    }
    let old = placement_by_node(pool, war_id, battlegroup, body.node_number).await?;
    let mut tx = pool.begin().await?;
    let mut old_attacker = None;
    if let Some(old) = &old {
        assert_attacker_unlocked(pool, old).await?;
        if old.champion_id == body.champion_id {
            repo::restate_defender(&mut *tx, old.id, body, placed_by).await?;
            tx.commit().await?;
            return placement_response(pool, old.id).await;
        }
        old_attacker = old.attacker_champion_user_id;
        drop_node_record(&mut tx, old.id).await?;
        repo::delete_placement(&mut *tx, old.id).await?;
    }
    let id = Uuid::now_v7();
    repo::insert_defender(&mut *tx, id, (war_id, battlegroup), body, placed_by).await?;
    if old.is_some() {
        cleanup_attacker_associations(&mut tx, war_id, battlegroup, Some(body.node_number), old_attacker).await?;
    }
    tx.commit().await?;
    placement_response(pool, id).await
}

pub async fn remove_defender(pool: &PgPool, war_id: Uuid, battlegroup: i32, node: i32) -> ApiResult<()> {
    let placement = require_placement(pool, war_id, battlegroup, node).await?;
    assert_attacker_unlocked(pool, &placement).await?;
    let mut tx = pool.begin().await?;
    drop_node_record(&mut tx, placement.id).await?;
    repo::delete_placement(&mut *tx, placement.id).await?;
    cleanup_attacker_associations(&mut tx, war_id, battlegroup, Some(node), placement.attacker_champion_user_id).await?;
    tx.commit().await?;
    Ok(())
}

pub async fn clear_bg(pool: &PgPool, war: &War, battlegroup: i32) -> ApiResult<u64> {
    assert_open(war)?;
    let mut tx = pool.begin().await?;
    let deleted = repo::clear_bg(&mut tx, war.id, battlegroup).await?;
    tx.commit().await?;
    Ok(deleted)
}

/// Detach every attacker whose fight is not completed, with what hangs off it.
pub async fn clear_unfinished_attackers(pool: &PgPool, war: &War, battlegroup: i32) -> ApiResult<usize> {
    assert_open(war)?;
    let rows = repo::unfinished_attacks(pool, war.id, battlegroup).await?;
    if rows.is_empty() {
        return Ok(0);
    }
    let mut tx = pool.begin().await?;
    let ids: Vec<Uuid> = rows.iter().map(|r| r.id).collect();
    repo::detach_attacks(&mut *tx, &ids).await?;
    for row in &rows {
        cleanup_attacker_associations(&mut tx, war.id, battlegroup, None, Some(row.attacker_champion_user_id)).await?;
    }
    let nodes: Vec<i32> = rows.iter().map(|r| r.node_number).collect();
    repo::delete_prefights_on(&mut *tx, war.id, battlegroup, &nodes).await?;
    tx.commit().await?;
    for id in &ids {
        sync_node(pool, *id, false).await?;
    }
    Ok(rows.len())
}

#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct WarClearBgResponse {
    /// Defenders removed.
    pub deleted: u64,
}

#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct WarClearAttackersResponse {
    /// Nodes whose unfinished attacker was removed.
    pub cleared: usize,
}

#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct WarBgReadyResponse {
    pub ready: bool,
}
