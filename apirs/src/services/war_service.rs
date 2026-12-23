//! Wars: the core, the defense map, the fight records frozen at the end (`WarService` part 1).

use std::collections::HashMap;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;
use validator::Validate;

use crate::dto::champion_dto::ChampionResponse;
use crate::enums::game::{AttackPreference, FightStatus, SeasonFormat, WarBoost, WarStatus, rarity};
use crate::models::champion_model::Champion;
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

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct War {
    pub id: Uuid,
    pub alliance_id: Uuid,
    pub season_id: Option<Uuid>,
    pub opponent_name: String,
    pub status: WarStatus,
    pub created_by_id: Uuid,
    pub win: Option<bool>,
    pub opponent_deaths: Option<i32>,
    pub elo_change: Option<i32>,
    pub tier: Option<i32>,
    pub snapshotted_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    #[sqlx(skip)]
    pub bans: Vec<Uuid>,
    #[sqlx(skip)]
    pub season: Option<Season>,
}

const WAR_COLUMNS: &str = "id, alliance_id, season_id, opponent_name, status, created_by_id, win, \
    opponent_deaths, elo_change, tier, snapshotted_at, created_at";

pub async fn find(pool: &PgPool, id: Uuid) -> sqlx::Result<Option<War>> {
    let war: Option<War> = sqlx::query_as(sqlx::AssertSqlSafe(format!("SELECT {WAR_COLUMNS} FROM war WHERE id = $1")))
        .bind(id)
        .fetch_optional(pool)
        .await?;
    let Some(mut war) = war else { return Ok(None) };
    war.bans = sqlx::query_scalar("SELECT champion_id FROM war_ban WHERE war_id = $1 ORDER BY ctid")
        .bind(id)
        .fetch_all(pool)
        .await?;
    if let Some(season_id) = war.season_id {
        war.season = sqlx::query_as("SELECT id, number, status, format FROM season WHERE id = $1")
            .bind(season_id)
            .fetch_optional(pool)
            .await?;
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
    sqlx::query_as("SELECT id, number, status, format FROM season WHERE status = 'ENDED' ORDER BY number DESC LIMIT 1")
        .fetch_optional(pool)
        .await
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

#[derive(Debug, Deserialize, Validate, utoipa::ToSchema)]
pub struct WarPlacementCreateRequest {
    #[validate(range(min = 1, max = 50))]
    pub node_number: i32,
    pub champion_id: Uuid,
    #[validate(range(min = 6, max = 7))]
    pub stars: i32,
    #[validate(range(min = 1, max = 6))]
    pub rank: i32,
    #[serde(default)]
    #[validate(range(min = 0, max = 4))]
    pub ascension: i32,
}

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
    let created_by: String = sqlx::query_scalar("SELECT game_pseudo FROM game_account WHERE id = $1")
        .bind(war.created_by_id)
        .fetch_one(pool)
        .await?;
    let bans: Vec<Champion> = sqlx::query_as(concat!(
        "SELECT ", crate::champion_columns!("c"), " FROM war_ban b JOIN champion c ON c.id = b.champion_id WHERE b.war_id = $1 ORDER BY b.ctid"
    ))
    .bind(war.id)
    .fetch_all(pool)
    .await?;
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
    let active: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM war WHERE alliance_id = $1 AND status = 'ACTIVE')")
        .bind(alliance_id)
        .fetch_one(pool)
        .await?;
    if active {
        return Err(conflict("An active war already exists for this alliance"));
    }
    let season = season_service::active(pool).await?;
    let id = Uuid::now_v7();
    let mut tx = pool.begin().await?;
    sqlx::query(
        "INSERT INTO war (id, created_at, alliance_id, season_id, opponent_name, status, created_by_id) \
         VALUES ($1, now(), $2, $3, $4, 'ACTIVE', $5)",
    )
    .bind(id).bind(alliance_id).bind(season.map(|s| s.id)).bind(opponent_name).bind(created_by)
    .execute(&mut *tx).await?;
    insert_bans(&mut tx, id, bans).await?;
    tx.commit().await?;
    war_response(pool, &load(pool, id).await?).await
}

async fn insert_bans(tx: &mut PgConnection, war_id: Uuid, bans: &[Uuid]) -> sqlx::Result<()> {
    for champion_id in bans {
        sqlx::query("INSERT INTO war_ban (id, war_id, champion_id) VALUES ($1, $2, $3)")
            .bind(Uuid::now_v7()).bind(war_id).bind(champion_id).execute(&mut *tx).await?;
    }
    Ok(())
}

pub async fn update(pool: &PgPool, war_id: Uuid, alliance_id: Uuid, opponent_name: &str, bans: &[Uuid]) -> ApiResult<WarResponse> {
    let war = get(pool, war_id, alliance_id).await?;
    assert_open(&war)?;
    check_bans(pool, bans).await?;
    let mut tx = pool.begin().await?;
    sqlx::query("UPDATE war SET opponent_name = $2 WHERE id = $1").bind(war_id).bind(opponent_name).execute(&mut *tx).await?;
    sqlx::query("DELETE FROM war_ban WHERE war_id = $1").bind(war_id).execute(&mut *tx).await?;
    insert_bans(&mut tx, war_id, bans).await?;
    tx.commit().await?;
    war_response(pool, &load(pool, war_id).await?).await
}

pub async fn list(pool: &PgPool, alliance_id: Uuid) -> ApiResult<Vec<WarResponse>> {
    let ids: Vec<Uuid> = sqlx::query_scalar("SELECT id FROM war WHERE alliance_id = $1 ORDER BY created_at DESC")
        .bind(alliance_id)
        .fetch_all(pool)
        .await?;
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
    let id: Option<Uuid> = sqlx::query_scalar("SELECT id FROM war WHERE alliance_id = $1 AND status = 'ACTIVE' LIMIT 1")
        .bind(alliance_id)
        .fetch_optional(pool)
        .await?;
    let id = id.ok_or_else(|| not_found("No active war for this alliance"))?;
    war_response(pool, &load(pool, id).await?).await
}

/// Correctable on an ended war too: nothing tracked it before the field existed.
pub async fn set_opponent_deaths(pool: &PgPool, war_id: Uuid, alliance_id: Uuid, deaths: Option<i32>) -> ApiResult<WarResponse> {
    get(pool, war_id, alliance_id).await?;
    sqlx::query("UPDATE war SET opponent_deaths = $2 WHERE id = $1").bind(war_id).bind(deaths).execute(pool).await?;
    war_response(pool, &load(pool, war_id).await?).await
}

pub async fn end(pool: &PgPool, war_id: Uuid, alliance_id: Uuid, body: &WarEndRequest) -> ApiResult<WarResponse> {
    let war = get(pool, war_id, alliance_id).await?;
    assert_open(&war)?;
    let (elo, tier): (i32, i32) = sqlx::query_as("SELECT elo, tier FROM alliance WHERE id = $1")
        .bind(alliance_id)
        .fetch_one(pool)
        .await?;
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
        sqlx::query("UPDATE war SET elo_change = $2 WHERE id = $1").bind(war_id).bind(change).execute(&mut *tx).await?;
        sqlx::query("UPDATE alliance SET elo = $2 WHERE id = $1")
            .bind(alliance_id)
            .bind((elo + change).clamp(0, 4500))
            .execute(&mut *tx)
            .await?;
    }
    sqlx::query("UPDATE war SET status = 'ENDED', win = $2, opponent_deaths = $3, tier = $4 WHERE id = $1")
        .bind(war_id).bind(body.win).bind(body.opponent_deaths).bind(tier).execute(&mut *tx).await?;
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
    let ids: Vec<Uuid> = sqlx::query_scalar(
        "SELECT id FROM war_defense_placement WHERE war_id = $1 AND attacker_champion_user_id IS NOT NULL \
         AND fight_status <> 'NOT_DONE' ORDER BY ctid",
    )
    .bind(war.id)
    .fetch_all(pool)
    .await?;
    let mut tx = pool.begin().await?;
    for id in ids {
        create_record(&mut tx, id).await?;
    }
    sqlx::query("UPDATE war SET snapshotted_at = now() WHERE id = $1").bind(war.id).execute(&mut *tx).await?;
    tx.commit().await?;
    Ok(())
}

async fn create_record(tx: &mut PgConnection, placement_id: Uuid) -> sqlx::Result<()> {
    let record_id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO war_fight_record (id, created_at, war_defense_placement_id, rank, ascension) \
         SELECT $1, now(), p.id, cu.rank, cu.ascension FROM war_defense_placement p \
         JOIN champion_user cu ON cu.id = p.attacker_champion_user_id WHERE p.id = $2",
    )
    .bind(record_id)
    .bind(placement_id)
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "UPDATE war_fight_note n SET war_fight_record_id = $1 FROM war_defense_placement p \
         WHERE p.id = $2 AND n.id = (SELECT n2.id FROM war_fight_note n2 WHERE n2.war_id = p.war_id \
         AND n2.battlegroup = p.battlegroup AND n2.node_number = p.node_number ORDER BY n2.ctid LIMIT 1)",
    )
    .bind(record_id)
    .bind(placement_id)
    .execute(&mut *tx)
    .await?;
    Ok(())
}

pub async fn drop_node_record(tx: &mut PgConnection, placement_id: Uuid) -> sqlx::Result<()> {
    let record: Option<Uuid> = sqlx::query_scalar("SELECT id FROM war_fight_record WHERE war_defense_placement_id = $1")
        .bind(placement_id)
        .fetch_optional(&mut *tx)
        .await?;
    if let Some(record) = record {
        sqlx::query("UPDATE war_fight_note SET war_fight_record_id = NULL WHERE war_fight_record_id = $1")
            .bind(record).execute(&mut *tx).await?;
        sqlx::query("DELETE FROM war_fight_record WHERE id = $1").bind(record).execute(&mut *tx).await?;
    }
    Ok(())
}

/// Keep a snapshotted war's record of a node in step with its placement.
pub async fn sync_node(pool: &PgPool, placement_id: Uuid, refreeze: bool) -> ApiResult<()> {
    let (war_id, attacker, status): (Uuid, Option<Uuid>, FightStatus) =
        sqlx::query_as("SELECT war_id, attacker_champion_user_id, fight_status FROM war_defense_placement WHERE id = $1")
            .bind(placement_id)
            .fetch_one(pool)
            .await?;
    let snapshotted: Option<Option<DateTime<Utc>>> = sqlx::query_scalar("SELECT snapshotted_at FROM war WHERE id = $1")
        .bind(war_id)
        .fetch_optional(pool)
        .await?;
    if snapshotted.flatten().is_none() {
        return Ok(());
    }
    let mut tx = pool.begin().await?;
    if attacker.is_none() || status == FightStatus::NotDone {
        drop_node_record(&mut tx, placement_id).await?;
    } else {
        let exists: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM war_fight_record WHERE war_defense_placement_id = $1)")
            .bind(placement_id).fetch_one(&mut *tx).await?;
        if !exists {
            create_record(&mut tx, placement_id).await?;
        } else if refreeze {
            sqlx::query(
                "UPDATE war_fight_record r SET rank = cu.rank, ascension = cu.ascension FROM war_defense_placement p \
                 JOIN champion_user cu ON cu.id = p.attacker_champion_user_id WHERE p.id = $1 AND r.war_defense_placement_id = p.id",
            )
            .bind(placement_id).execute(&mut *tx).await?;
        }
    }
    tx.commit().await?;
    Ok(())
}

// ─── Placements ────────────────────────────────────────────────

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct Placement {
    pub id: Uuid,
    pub war_id: Uuid,
    pub battlegroup: i32,
    pub node_number: i32,
    pub champion_id: Uuid,
    pub stars: i32,
    pub rank: i32,
    pub ascension: i32,
    pub placed_by_id: Option<Uuid>,
    pub created_at: DateTime<Utc>,
    pub attacker_champion_user_id: Option<Uuid>,
    pub assist_champion_user_id: Option<Uuid>,
    pub ko_count: i32,
    pub assist_ko_count: i32,
    pub war_boost: Option<WarBoost>,
    pub has_defense_boost: bool,
    pub has_power_boost: bool,
    pub has_specials_boost: bool,
    pub is_planning_error: bool,
    pub fight_status: FightStatus,
}

const PLACEMENT_COLUMNS: &str = "p.id, p.war_id, p.battlegroup, p.node_number, p.champion_id, p.stars, p.rank, \
    p.ascension, p.placed_by_id, p.created_at, p.attacker_champion_user_id, p.assist_champion_user_id, p.ko_count, \
    p.assist_ko_count, p.war_boost, p.has_defense_boost, p.has_power_boost, p.has_specials_boost, \
    p.is_planning_error, p.fight_status";

pub async fn placement_by_node(pool: &PgPool, war_id: Uuid, battlegroup: i32, node: i32) -> sqlx::Result<Option<Placement>> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {PLACEMENT_COLUMNS} FROM war_defense_placement p WHERE p.war_id = $1 AND p.battlegroup = $2 AND p.node_number = $3"
    )))
    .bind(war_id)
    .bind(battlegroup)
    .bind(node)
    .fetch_optional(pool)
    .await
}

pub async fn require_placement(pool: &PgPool, war_id: Uuid, battlegroup: i32, node: i32) -> ApiResult<Placement> {
    placement_by_node(pool, war_id, battlegroup, node).await?.ok_or_else(|| not_found(NO_DEFENDER_ON_NODE))
}

#[derive(Debug, Clone, sqlx::FromRow)]
struct Fighter {
    cu_id: Uuid,
    champion_id: Uuid,
    game_account_id: Uuid,
    pseudo: String,
    alliance_id: Option<Uuid>,
    alliance_group: Option<i32>,
    champion_name: String,
    champion_class: String,
    image_url: Option<String>,
    stars: i32,
    rank: i32,
    ascension: i32,
    attack_preference: AttackPreference,
}

async fn fighters(pool: &PgPool, ids: &[Uuid]) -> sqlx::Result<HashMap<Uuid, Fighter>> {
    let rows: Vec<Fighter> = sqlx::query_as(
        "SELECT cu.id AS cu_id, cu.champion_id, cu.game_account_id, g.game_pseudo AS pseudo, g.alliance_id, g.alliance_group, \
         c.name AS champion_name, c.champion_class, c.image_url, cu.stars, cu.rank, cu.ascension, cu.attack_preference \
         FROM champion_user cu JOIN game_account g ON g.id = cu.game_account_id JOIN champion c ON c.id = cu.champion_id \
         WHERE cu.id = ANY($1)",
    )
    .bind(ids)
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(|f| (f.cu_id, f)).collect())
}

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
#[allow(clippy::struct_excessive_bools)] // the wire shape of `api/`'s WarPlacementResponse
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
pub async fn placement_dtos(pool: &PgPool, placements: &[Placement], notes: &HashMap<i32, NoteInfo>) -> ApiResult<Vec<WarPlacementResponse>> {
    if placements.is_empty() {
        return Ok(Vec::new());
    }
    let saga = roster_service::current_saga(pool).await?;
    let war = load(pool, placements[0].war_id).await?;
    let champion_ids: Vec<Uuid> = placements.iter().map(|p| p.champion_id).collect();
    let champions: HashMap<Uuid, Champion> = sqlx::query_as::<_, Champion>(concat!(
        "SELECT ", crate::champion_columns!("c"), " FROM champion c WHERE c.id = ANY($1)"
    ))
    .bind(&champion_ids)
    .fetch_all(pool)
    .await?
    .into_iter()
    .map(|c| (c.id, c))
    .collect();
    let placed_by_ids: Vec<Uuid> = placements.iter().filter_map(|p| p.placed_by_id).collect();
    let pseudos: HashMap<Uuid, String> = sqlx::query_as::<_, (Uuid, String)>("SELECT id, game_pseudo FROM game_account WHERE id = ANY($1)")
        .bind(&placed_by_ids)
        .fetch_all(pool)
        .await?
        .into_iter()
        .collect();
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
    let placement: Placement = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {PLACEMENT_COLUMNS} FROM war_defense_placement p WHERE p.id = $1"
    )))
    .bind(placement_id)
    .fetch_one(pool)
    .await?;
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
    let placements: Vec<Placement> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {PLACEMENT_COLUMNS} FROM war_defense_placement p WHERE p.war_id = $1 AND p.battlegroup = $2 ORDER BY p.ctid"
    )))
    .bind(war_id)
    .bind(battlegroup)
    .fetch_all(pool)
    .await?;
    let notes: Vec<(Uuid, i32, String, i64)> = sqlx::query_as(
        "SELECT n.id, n.node_number, n.content, (SELECT count(*) FROM note_report r WHERE r.note_id = n.id AND r.status = 'PENDING') \
         FROM war_fight_note n WHERE n.war_id = $1 AND n.battlegroup = $2 AND n.deleted_at IS NULL ORDER BY n.ctid",
    )
    .bind(war_id)
    .bind(battlegroup)
    .fetch_all(pool)
    .await?;
    let mut by_node = HashMap::new();
    for (id, node, content, reports) in notes {
        let blocked = reports >= AUTO_BLOCK_THRESHOLD;
        by_node.insert(node, NoteInfo { content: (!blocked).then_some(content), id: Some(id), blocked });
    }
    let ready: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM war_ready_battlegroup WHERE war_id = $1 AND battlegroup = $2)")
        .bind(war_id)
        .bind(battlegroup)
        .fetch_one(pool)
        .await?;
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
    let rows: Vec<(i32, i64, i64)> = sqlx::query_as(
        "SELECT battlegroup, COALESCE(SUM(CASE WHEN fight_status <> 'PENDING' THEN 1 ELSE 0 END), 0)::bigint, \
         COALESCE(SUM(ko_count + assist_ko_count), 0)::bigint FROM war_defense_placement WHERE war_id = $1 GROUP BY battlegroup",
    )
    .bind(war_id)
    .fetch_all(pool)
    .await?;
    let totals: HashMap<i32, (i64, i64)> = rows.into_iter().map(|(bg, c, k)| (bg, (c, k))).collect();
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
        sqlx::query(
            "INSERT INTO war_ready_battlegroup (id, war_id, battlegroup) SELECT $1, $2, $3 \
             WHERE NOT EXISTS (SELECT 1 FROM war_ready_battlegroup WHERE war_id = $2 AND battlegroup = $3)",
        )
        .bind(Uuid::now_v7()).bind(war.id).bind(battlegroup).execute(pool).await?;
    } else {
        sqlx::query("DELETE FROM war_ready_battlegroup WHERE war_id = $1 AND battlegroup = $2")
            .bind(war.id).bind(battlegroup).execute(pool).await?;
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
    if let Some(cu) = attacker {
        let still: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM war_defense_placement WHERE war_id = $1 AND battlegroup = $2 AND attacker_champion_user_id = $3)",
        )
        .bind(war_id).bind(battlegroup).bind(cu).fetch_one(&mut *tx).await?;
        if !still {
            sqlx::query(
                "DELETE FROM war_synergy_attacker WHERE war_id = $1 AND battlegroup = $2 \
                 AND (champion_user_id = $3 OR target_champion_user_id = $3)",
            )
            .bind(war_id).bind(battlegroup).bind(cu).execute(&mut *tx).await?;
        }
    }
    if let Some(node) = node {
        sqlx::query("DELETE FROM war_prefight_attacker WHERE war_id = $1 AND battlegroup = $2 AND target_node_number = $3")
            .bind(war_id).bind(battlegroup).bind(node).execute(&mut *tx).await?;
    }
    Ok(())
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
            sqlx::query("UPDATE war_defense_placement SET stars = $2, rank = $3, ascension = $4, placed_by_id = $5 WHERE id = $1")
                .bind(old.id).bind(body.stars).bind(body.rank).bind(body.ascension).bind(placed_by)
                .execute(&mut *tx).await?;
            tx.commit().await?;
            return placement_response(pool, old.id).await;
        }
        old_attacker = old.attacker_champion_user_id;
        drop_node_record(&mut tx, old.id).await?;
        sqlx::query("DELETE FROM war_defense_placement WHERE id = $1").bind(old.id).execute(&mut *tx).await?;
    }
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO war_defense_placement (id, created_at, war_id, battlegroup, node_number, champion_id, stars, rank, ascension, \
         placed_by_id, ko_count, assist_ko_count, has_defense_boost, has_power_boost, has_specials_boost, is_planning_error, fight_status) \
         VALUES ($1, now(), $2, $3, $4, $5, $6, $7, $8, $9, 0, 0, false, false, false, false, 'PENDING')",
    )
    .bind(id).bind(war_id).bind(battlegroup).bind(body.node_number).bind(body.champion_id)
    .bind(body.stars).bind(body.rank).bind(body.ascension).bind(placed_by)
    .execute(&mut *tx).await?;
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
    sqlx::query("DELETE FROM war_defense_placement WHERE id = $1").bind(placement.id).execute(&mut *tx).await?;
    cleanup_attacker_associations(&mut tx, war_id, battlegroup, Some(node), placement.attacker_champion_user_id).await?;
    tx.commit().await?;
    Ok(())
}

pub async fn clear_bg(pool: &PgPool, war: &War, battlegroup: i32) -> ApiResult<u64> {
    assert_open(war)?;
    let mut tx = pool.begin().await?;
    let deleted = sqlx::query("DELETE FROM war_defense_placement WHERE war_id = $1 AND battlegroup = $2")
        .bind(war.id).bind(battlegroup).execute(&mut *tx).await?.rows_affected();
    sqlx::query("DELETE FROM war_synergy_attacker WHERE war_id = $1 AND battlegroup = $2").bind(war.id).bind(battlegroup).execute(&mut *tx).await?;
    sqlx::query("DELETE FROM war_prefight_attacker WHERE war_id = $1 AND battlegroup = $2").bind(war.id).bind(battlegroup).execute(&mut *tx).await?;
    tx.commit().await?;
    Ok(deleted)
}

/// Detach every attacker whose fight is not completed, with what hangs off it.
pub async fn clear_unfinished_attackers(pool: &PgPool, war: &War, battlegroup: i32) -> ApiResult<usize> {
    assert_open(war)?;
    let rows: Vec<(Uuid, i32, Uuid)> = sqlx::query_as(
        "SELECT id, node_number, attacker_champion_user_id FROM war_defense_placement WHERE war_id = $1 AND battlegroup = $2 \
         AND attacker_champion_user_id IS NOT NULL AND fight_status <> 'COMPLETED'",
    )
    .bind(war.id).bind(battlegroup).fetch_all(pool).await?;
    if rows.is_empty() {
        return Ok(0);
    }
    let mut tx = pool.begin().await?;
    let ids: Vec<Uuid> = rows.iter().map(|r| r.0).collect();
    sqlx::query(
        "UPDATE war_defense_placement SET attacker_champion_user_id = NULL, assist_champion_user_id = NULL, ko_count = 0, \
         assist_ko_count = 0, war_boost = NULL, has_defense_boost = false, has_power_boost = false, has_specials_boost = false \
         WHERE id = ANY($1)",
    )
    .bind(&ids).execute(&mut *tx).await?;
    for (_, _, cu) in &rows {
        cleanup_attacker_associations(&mut tx, war.id, battlegroup, None, Some(*cu)).await?;
    }
    let nodes: Vec<i32> = rows.iter().map(|r| r.1).collect();
    sqlx::query("DELETE FROM war_prefight_attacker WHERE war_id = $1 AND battlegroup = $2 AND target_node_number = ANY($3)")
        .bind(war.id).bind(battlegroup).bind(&nodes).execute(&mut *tx).await?;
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
