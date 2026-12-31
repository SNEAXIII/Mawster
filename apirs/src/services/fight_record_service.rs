//! `/fight-records`: the frozen war fights and the imported ones, in one listing.

use std::collections::HashMap;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use uuid::Uuid;
use validator::Validate;

use crate::enums::game::{SeasonFormat, SeasonStatus, WarBoost};
use crate::repositories::fight_record_repository::{self, ImportKey};
use crate::repositories::{alliance_repository, season_repository};
use crate::services::access_service::{ALLIANCE_NOT_FOUND, Rank, guard_rank_account, is_visitor};
use crate::services::season_service::{self, Season};
use crate::services::war_service::{self, AUTO_BLOCK_THRESHOLD};
use crate::shared::error::{ApiResult, forbidden, not_found, unprocessable};

pub use crate::dto::fight_record_dto::{FightRecordsQuery, SeasonSelector, SortField, Source};

/// A synergy or pre-fight champion as it stood in the fight.
#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct ChampionUserSnapshotResponse {
    pub champion_name: String,
    pub champion_class: String,
    pub image_url: Option<String>,
    pub champion_id: Uuid,
    pub stars: Option<i32>,
    pub ascension: Option<i32>,
    /// Brought without a roster copy.
    pub is_unrecorded: bool,
}

#[derive(Debug, Serialize, utoipa::ToSchema)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "the wire shape of api/'s WarFightRecordResponse"
)]
pub struct WarFightRecordResponse {
    pub champion_name: String,
    pub champion_class: String,
    pub image_url: Option<String>,
    pub champion_id: Uuid,
    pub id: Uuid,
    pub is_imported: bool,
    pub war_id: Option<Uuid>,
    pub alliance_id: Uuid,
    pub season_id: Option<Uuid>,
    pub season_number: Option<i32>,
    pub season_format: Option<SeasonFormat>,
    pub game_account_pseudo: Option<String>,
    pub battlegroup: Option<i32>,
    pub node_number: i32,
    pub tier: Option<i32>,
    pub alliance_name: String,
    pub alliance_tag: Option<String>,
    pub stars: Option<i32>,
    pub rank: Option<i32>,
    pub ascension: Option<i32>,
    /// `null` on imported records.
    pub is_saga_attacker: Option<bool>,
    pub defender_champion_id: Uuid,
    pub defender_champion_name: String,
    pub defender_champion_class: String,
    pub defender_image_url: Option<String>,
    pub defender_stars: Option<i32>,
    pub defender_rank: Option<i32>,
    pub defender_ascension: Option<i32>,
    pub defender_is_saga_defender: Option<bool>,
    pub ko_count: i32,
    pub assist_ko_count: i32,
    pub is_planning_error: bool,
    pub assisted: bool,
    pub war_boost: Option<WarBoost>,
    pub has_defense_boost: bool,
    pub has_power_boost: bool,
    pub has_specials_boost: bool,
    pub synergies: Vec<ChampionUserSnapshotResponse>,
    pub prefights: Vec<ChampionUserSnapshotResponse>,
    pub created_at: Option<DateTime<Utc>>,
    pub note: Option<String>,
    pub note_id: Option<Uuid>,
    pub note_blocked: bool,
    pub note_author: Option<String>,
}

#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct PaginatedFightRecordsResponse {
    pub items: Vec<WarFightRecordResponse>,
    pub total: i64,
    pub page: i64,
    pub size: i64,
    pub pages: i64,
}

/// What a regular record adds to its stored row; an imported record has none of it.
#[derive(Default)]
struct RecordExtras {
    is_saga_attacker: Option<bool>,
    defender_is_saga_defender: Option<bool>,
    synergies: Vec<ChampionUserSnapshotResponse>,
    prefights: Vec<ChampionUserSnapshotResponse>,
    note: Option<String>,
    note_id: Option<Uuid>,
    note_blocked: bool,
    note_author: Option<String>,
}

fn record_response(
    record: fight_record_repository::FightRecordRow,
    extras: RecordExtras,
) -> WarFightRecordResponse {
    WarFightRecordResponse {
        champion_name: record.champion_name,
        champion_class: record.champion_class,
        image_url: record.image_url,
        champion_id: record.champion_id,
        id: record.id,
        is_imported: record.is_imported,
        war_id: record.war_id,
        alliance_id: record.alliance_id,
        season_id: record.season_id,
        season_number: record.season_number,
        season_format: record.season_format,
        game_account_pseudo: record.game_account_pseudo,
        battlegroup: record.battlegroup,
        node_number: record.node_number,
        tier: record.tier,
        alliance_name: record.alliance_name,
        alliance_tag: record.alliance_tag,
        stars: record.stars,
        rank: record.rank,
        ascension: record.ascension,
        is_saga_attacker: extras.is_saga_attacker,
        defender_champion_id: record.defender_champion_id,
        defender_champion_name: record.defender_champion_name,
        defender_champion_class: record.defender_champion_class,
        defender_image_url: record.defender_image_url,
        defender_stars: record.defender_stars,
        defender_rank: record.defender_rank,
        defender_ascension: record.defender_ascension,
        defender_is_saga_defender: extras.defender_is_saga_defender,
        ko_count: record.ko_count,
        assist_ko_count: record.assist_ko_count,
        is_planning_error: record.is_planning_error,
        assisted: record.assisted,
        war_boost: record.war_boost,
        has_defense_boost: record.has_defense_boost,
        has_power_boost: record.has_power_boost,
        has_specials_boost: record.has_specials_boost,
        synergies: extras.synergies,
        prefights: extras.prefights,
        created_at: record.created_at,
        note: extras.note,
        note_id: extras.note_id,
        note_blocked: extras.note_blocked,
        note_author: extras.note_author,
    }
}

fn snapshot(team_row: &fight_record_repository::TeamRow) -> ChampionUserSnapshotResponse {
    ChampionUserSnapshotResponse {
        champion_name: team_row.champion_name.clone(),
        champion_class: team_row.champion_class.clone(),
        image_url: team_row.image_url.clone(),
        champion_id: team_row.champion_id,
        stars: team_row.stars,
        ascension: team_row.ascension,
        is_unrecorded: team_row.unrecorded,
    }
}

/// The knowledge base: fights of every alliance, for anyone who belongs to or visits one.
pub async fn list(
    pool: &PgPool,
    user_id: Uuid,
    query: &FightRecordsQuery,
) -> ApiResult<PaginatedFightRecordsResponse> {
    let ids = fight_record_repository::accessible_alliance_ids(pool, user_id).await?;
    if ids.is_empty() {
        return Err(forbidden("User must belong to or visit an alliance"));
    }
    let Some(total) = fight_record_repository::count(pool, &ids, query).await? else {
        return Ok(PaginatedFightRecordsResponse {
            items: vec![],
            total: 0,
            page: query.page,
            size: query.size,
            pages: 1,
        });
    };
    let rows = fight_record_repository::page(pool, &ids, query).await?;
    let regular: Vec<&fight_record_repository::FightRecordRow> =
        rows.iter().filter(|r| !r.is_imported).collect();

    let season_ids: Vec<Uuid> = regular.iter().filter_map(|r| r.season_id).collect();
    let mut saga: HashMap<Uuid, HashMap<Uuid, (bool, bool)>> = HashMap::new();
    for role in season_repository::saga_roles_of(pool, &season_ids).await? {
        saga.entry(role.season_id).or_default().insert(
            role.champion_id,
            (role.is_saga_attacker, role.is_saga_defender),
        );
    }
    let war_ids: Vec<Uuid> = regular.iter().filter_map(|r| r.war_id).collect();
    let prefights = fight_record_repository::team_prefights(pool, &war_ids).await?;
    let synergies = fight_record_repository::team_synergies(pool, &war_ids).await?;
    let record_ids: Vec<Uuid> = regular.iter().map(|r| r.id).collect();
    let notes: HashMap<Uuid, fight_record_repository::RecordNote> =
        fight_record_repository::record_notes(pool, &record_ids)
            .await?
            .into_iter()
            .map(|n| (n.record, n))
            .collect();

    let extras = |r: &fight_record_repository::FightRecordRow| {
        let roles = r.season_id.and_then(|s| saga.get(&s));
        let same_fight = |t: &&fight_record_repository::TeamRow| {
            Some(t.war_id) == r.war_id && Some(t.battlegroup) == r.battlegroup
        };
        let note = notes.get(&r.id);
        let note_blocked = note.is_some_and(|n| n.reports >= AUTO_BLOCK_THRESHOLD);
        RecordExtras {
            is_saga_attacker: Some(
                roles
                    .and_then(|m| m.get(&r.champion_id))
                    .is_some_and(|x| x.0),
            ),
            defender_is_saga_defender: Some(
                roles
                    .and_then(|m| m.get(&r.defender_champion_id))
                    .is_some_and(|x| x.1),
            ),
            prefights: prefights
                .iter()
                .filter(same_fight)
                .filter(|t| t.node == Some(r.node_number))
                .map(snapshot)
                .collect(),
            synergies: synergies
                .iter()
                .filter(same_fight)
                .filter(|t| Some(t.key) == r.attacker_champion_user_id)
                .map(snapshot)
                .collect(),
            note: note.filter(|_| !note_blocked).map(|n| n.content.clone()),
            note_id: note.map(|n| n.id),
            note_blocked,
            note_author: note.and_then(|n| n.author.clone()),
        }
    };
    let items: Vec<WarFightRecordResponse> = rows
        .into_iter()
        .map(|r| {
            let record_extras = if r.is_imported {
                RecordExtras::default()
            } else {
                extras(&r)
            };
            record_response(r, record_extras)
        })
        .collect();
    let pages = ((total + query.size - 1) / query.size).max(1);
    Ok(PaginatedFightRecordsResponse {
        items,
        total,
        page: query.page,
        size: query.size,
        pages,
    })
}

// ─── Import ────────────────────────────────────────────────────

#[derive(Debug, Deserialize, serde::Serialize, Validate, utoipa::ToSchema)]
pub struct ImportRow {
    pub champion_id: Uuid,
    pub defender_champion_id: Uuid,
    #[validate(range(min = 1, max = 50))]
    pub node_number: i32,
    pub season_name: String,
    #[serde(default)]
    #[validate(range(min = 0, max = 10))]
    pub ko_count: i32,
}

#[derive(Debug, Deserialize, Validate, utoipa::ToSchema)]
pub struct FightRecordImportRequest {
    #[validate(length(min = 1), nested)]
    pub rows: Vec<ImportRow>,
}

async fn resolve_season(pool: &PgPool, name: &str) -> ApiResult<Season> {
    let trimmed = name.trim();
    let cleaned = trimmed.strip_prefix(['S', 's']).unwrap_or(trimmed);
    let unprocessable = |m: String| unprocessable(m);
    // Python's int() also takes surrounding blanks and a sign.
    let number: i32 = cleaned
        .trim()
        .parse()
        .map_err(|_| unprocessable(format!("Cannot parse season name: '{name}'")))?;
    season_repository::by_number(pool, number)
        .await?
        .ok_or_else(|| unprocessable(format!("Season not found: '{name}'")))
}

#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct FightRecordImportResponse {
    pub imported: i64,
    pub skipped: i64,
}

pub async fn import(
    pool: &PgPool,
    alliance_id: Uuid,
    user_id: Uuid,
    rows: &[ImportRow],
) -> ApiResult<FightRecordImportResponse> {
    let account = guard_rank_account(pool, alliance_id, user_id, Rank::Officer).await?;
    let mut seasons = HashMap::new();
    for row in rows {
        if !seasons.contains_key(&row.season_name) {
            seasons.insert(
                row.season_name.clone(),
                resolve_season(pool, &row.season_name).await?,
            );
        }
    }
    for row in rows {
        let max = season_service::for_format(seasons[&row.season_name].format).max_ko_count;
        if row.ko_count > max {
            return Err(unprocessable(format!(
                "KO count must be between 0 and {max} for the current format"
            )));
        }
    }
    let existing = fight_record_repository::import_keys(pool, alliance_id).await?;
    let mut seen: std::collections::HashSet<ImportKey> = existing.into_iter().collect();
    let (mut imported, mut skipped) = (0, 0);
    let mut transaction = pool.begin().await?;
    for row in rows {
        let key = ImportKey {
            champion_id: row.champion_id,
            defender_champion_id: row.defender_champion_id,
            node_number: row.node_number,
            season_id: Some(seasons[&row.season_name].id),
        };
        if !seen.insert(key) {
            skipped += 1;
            continue;
        }
        fight_record_repository::insert_import(
            &mut *transaction,
            alliance_id,
            key,
            row.ko_count,
            account.id,
        )
        .await?;
        imported += 1;
    }
    transaction.commit().await?;
    Ok(FightRecordImportResponse { imported, skipped })
}

// ─── Ranking history ───────────────────────────────────────────

#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct RankingHistoryPoint {
    pub war_number: usize,
    pub opponent_name: String,
    pub tier: Option<i32>,
    pub elo_after: i64,
    pub win: Option<bool>,
}

#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct RankingHistoryResponse {
    pub season_number: Option<i32>,
    pub season_status: Option<SeasonStatus>,
    pub points: Vec<RankingHistoryPoint>,
}

pub async fn ranking_history(
    pool: &PgPool,
    user_id: Uuid,
    alliance_id: Uuid,
    season_id: Option<Uuid>,
) -> ApiResult<RankingHistoryResponse> {
    let elo = alliance_repository::elo(pool, alliance_id).await?;
    let elo = elo.ok_or_else(|| not_found(ALLIANCE_NOT_FOUND))?;
    if !is_visitor(pool, user_id, alliance_id).await? {
        return Err(not_found(ALLIANCE_NOT_FOUND));
    }
    let season: Option<Season> = match season_id {
        Some(id) => Some(
            season_repository::find(pool, id)
                .await?
                .ok_or_else(|| not_found("Season not found"))?,
        ),
        None => war_service::display_season(pool).await?,
    };
    let Some(season) = season else {
        return Ok(RankingHistoryResponse {
            season_number: None,
            season_status: None,
            points: vec![],
        });
    };
    let wars = fight_record_repository::ended_wars_of_season(pool, alliance_id, season.id).await?;
    let later = fight_record_repository::elo_after_season(pool, alliance_id, season.number).await?;
    let mut running = i64::from(elo) - later;
    let mut after = vec![0i64; wars.len()];
    for (index, war) in wars.iter().enumerate().rev() {
        after[index] = running;
        running -= i64::from(war.elo_change.unwrap_or(0));
    }
    let points = wars
        .into_iter()
        .zip(after)
        .enumerate()
        .map(|(i, (w, elo_after))| RankingHistoryPoint {
            war_number: i + 1,
            opponent_name: w.opponent_name,
            tier: w.tier,
            elo_after,
            win: w.win,
        })
        .collect();
    Ok(RankingHistoryResponse {
        season_number: Some(season.number),
        season_status: Some(season.status),
        points,
    })
}
