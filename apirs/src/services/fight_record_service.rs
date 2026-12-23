//! `/fight-records`: the frozen war fights and the imported ones, in one listing.

use std::collections::HashMap;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::{PgPool, Postgres, QueryBuilder};
use uuid::Uuid;
use validator::Validate;

use crate::dto::champion_dto::SortOrder;
use crate::enums::game::{SeasonFormat, SeasonStatus, WarBoost};
use crate::services::war_service::AUTO_BLOCK_THRESHOLD;
use crate::shared::error::ApiResult;

#[derive(Debug, Clone, Copy, Deserialize, PartialEq, Eq, Default, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    #[default]
    All,
    Imported,
    NonImported,
}

#[derive(Debug, Clone, Copy, Deserialize, PartialEq, Eq, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum SeasonSelector {
    All,
    AllSeasons,
    Current,
    OffSeason,
    Specific,
}

#[derive(Debug, Clone, Copy, Deserialize, PartialEq, Eq, Default, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum SortField {
    #[default]
    CreatedAt,
    SeasonNumber,
    KoCount,
    Tier,
    NodeNumber,
    Battlegroup,
    ChampionName,
    DefenderChampionName,
    AllianceName,
}

#[derive(Debug, Deserialize, Validate, utoipa::IntoParams)]
pub struct FightRecordsQuery {
    pub champion_id: Option<Uuid>,
    pub defender_champion_id: Option<Uuid>,
    #[validate(range(min = 1, max = 50))]
    pub node_number: Option<i32>,
    pub tier: Option<i32>,
    pub season_selector: Option<SeasonSelector>,
    pub season_id: Option<Uuid>,
    pub season_format: Option<SeasonFormat>,
    pub alliance_id: Option<Uuid>,
    #[validate(range(min = 1, max = 3))]
    pub battlegroup: Option<i32>,
    pub game_account_pseudo: Option<String>,
    #[serde(default, deserialize_with = "crate::shared::extract::py_bool::option")]
    pub planning_error_only: Option<bool>,
    #[serde(default = "one")]
    #[validate(range(min = 1))]
    pub page: i64,
    #[serde(default = "twenty")]
    #[validate(range(min = 1, max = 100))]
    pub size: i64,
    #[serde(default)]
    pub source: Source,
    #[serde(default)]
    pub sort_by: SortField,
    #[serde(default = "desc")]
    pub sort_order: SortOrder,
}

const fn one() -> i64 {
    1
}
const fn twenty() -> i64 {
    20
}
const fn desc() -> SortOrder {
    SortOrder::Desc
}

/// Alliances the user belongs to (any account) or visits (any account).
pub async fn accessible_alliance_ids(pool: &PgPool, user_id: Uuid) -> sqlx::Result<Vec<Uuid>> {
    sqlx::query_scalar(
        "SELECT alliance_id FROM game_account WHERE user_id = $1 AND alliance_id IS NOT NULL \
         UNION SELECT v.alliance_id FROM alliance_visitor v JOIN game_account g ON g.id = v.game_account_id WHERE g.user_id = $1",
    )
    .bind(user_id)
    .fetch_all(pool)
    .await
}

fn push_season(sql: &mut QueryBuilder<Postgres>, table: &str, q: &FightRecordsQuery) {
    match q.season_selector {
        Some(SeasonSelector::AllSeasons) => {
            sql.push(format_args!(" AND {table}.season_id IS NOT NULL"));
        }
        Some(SeasonSelector::OffSeason) => {
            sql.push(format_args!(" AND {table}.season_id IS NULL"));
        }
        Some(SeasonSelector::Current) => {
            sql.push(format_args!(" AND {table}.season_id IN (SELECT id FROM season WHERE status = 'ACTIVE')"));
        }
        _ => {
            if let Some(id) = q.season_id {
                sql.push(format_args!(" AND {table}.season_id = ")).push_bind(id);
            }
        }
    }
    if let Some(format) = q.season_format {
        sql.push(format_args!(" AND {table}.season_id IN (SELECT id FROM season WHERE format = ")).push_bind(format).push(")");
    }
}

#[derive(Debug, sqlx::FromRow)]
struct Row {
    id: Uuid,
    alliance_id: Uuid,
    season_id: Option<Uuid>,
    season_number: Option<i32>,
    season_format: Option<SeasonFormat>,
    node_number: i32,
    champion_id: Uuid,
    defender_champion_id: Uuid,
    ko_count: i32,
    assist_ko_count: i32,
    created_at: Option<DateTime<Utc>>,
    war_id: Option<Uuid>,
    battlegroup: Option<i32>,
    tier: Option<i32>,
    stars: Option<i32>,
    rank: Option<i32>,
    ascension: Option<i32>,
    attacker_champion_user_id: Option<Uuid>,
    defender_stars: Option<i32>,
    defender_rank: Option<i32>,
    defender_ascension: Option<i32>,
    is_planning_error: bool,
    assisted: bool,
    war_boost: Option<WarBoost>,
    has_defense_boost: bool,
    has_power_boost: bool,
    has_specials_boost: bool,
    is_imported: bool,
    alliance_name: String,
    alliance_tag: Option<String>,
    champion_name: String,
    champion_class: String,
    image_url: Option<String>,
    defender_champion_name: String,
    defender_champion_class: String,
    defender_image_url: Option<String>,
    game_account_pseudo: Option<String>,
}

fn push_union(sql: &mut QueryBuilder<Postgres>, ids: &[Uuid], q: &FightRecordsQuery) -> bool {
    let regular = matches!(q.source, Source::NonImported | Source::All);
    let imported = matches!(q.source, Source::Imported | Source::All) && q.game_account_pseudo.is_none() && q.tier.is_none();
    if !regular && !imported {
        return false;
    }
    if regular {
        sql.push(
            "SELECT r.id, w.alliance_id, w.season_id, s.number AS season_number, s.format AS season_format, p.node_number, \
             cu.champion_id, p.champion_id AS defender_champion_id, p.ko_count, p.assist_ko_count, r.created_at, w.id AS war_id, \
             p.battlegroup, w.tier, cu.stars, r.rank, r.ascension, cu.id AS attacker_champion_user_id, p.stars AS defender_stars, \
             p.rank AS defender_rank, p.ascension AS defender_ascension, p.is_planning_error, \
             (p.assist_champion_user_id IS NOT NULL) AS assisted, p.war_boost, p.has_defense_boost, p.has_power_boost, \
             p.has_specials_boost, false AS is_imported, a.name AS alliance_name, a.tag AS alliance_tag, ac.name AS champion_name, \
             ac.champion_class, ac.image_url, dc.name AS defender_champion_name, dc.champion_class AS defender_champion_class, \
             dc.image_url AS defender_image_url, g.game_pseudo AS game_account_pseudo \
             FROM war_fight_record r JOIN war_defense_placement p ON p.id = r.war_defense_placement_id JOIN war w ON w.id = p.war_id \
             JOIN champion_user cu ON cu.id = p.attacker_champion_user_id JOIN alliance a ON a.id = w.alliance_id \
             JOIN champion ac ON ac.id = cu.champion_id JOIN champion dc ON dc.id = p.champion_id \
             JOIN game_account g ON g.id = cu.game_account_id LEFT JOIN season s ON s.id = w.season_id \
             WHERE p.fight_status <> 'NOT_DONE' AND w.alliance_id = ANY(",
        )
        .push_bind(ids.to_vec())
        .push(")");
        if let Some(id) = q.champion_id {
            sql.push(" AND cu.champion_id = ").push_bind(id);
        }
        if let Some(id) = q.defender_champion_id {
            sql.push(" AND p.champion_id = ").push_bind(id);
        }
        if let Some(n) = q.node_number {
            sql.push(" AND p.node_number = ").push_bind(n);
        }
        if let Some(t) = q.tier {
            sql.push(" AND w.tier = ").push_bind(t);
        }
        if let Some(bg) = q.battlegroup {
            sql.push(" AND p.battlegroup = ").push_bind(bg);
        }
        if let Some(pe) = q.planning_error_only {
            sql.push(" AND p.is_planning_error = ").push_bind(pe);
        }
        if let Some(pseudo) = &q.game_account_pseudo {
            sql.push(" AND g.game_pseudo ILIKE ").push_bind(format!("%{pseudo}%"));
        }
        if let Some(id) = q.alliance_id {
            sql.push(" AND w.alliance_id = ").push_bind(id);
        }
        push_season(sql, "w", q);
    }
    if regular && imported {
        sql.push(" UNION ALL ");
    }
    if imported {
        // ponytail: battlegroup and planning_error_only never filter the imported rows, as in Python.
        sql.push(
            "SELECT i.id, i.alliance_id, i.season_id, s.number AS season_number, s.format AS season_format, i.node_number, \
             i.champion_id, i.defender_champion_id, i.ko_count, 0 AS assist_ko_count, i.created_at, NULL::uuid AS war_id, \
             NULL::int AS battlegroup, NULL::int AS tier, NULL::int AS stars, NULL::int AS rank, NULL::int AS ascension, \
             NULL::uuid AS attacker_champion_user_id, NULL::int AS defender_stars, NULL::int AS defender_rank, \
             NULL::int AS defender_ascension, false AS is_planning_error, false AS assisted, NULL::warboost AS war_boost, \
             false AS has_defense_boost, false AS has_power_boost, false AS has_specials_boost, true AS is_imported, \
             a.name AS alliance_name, a.tag AS alliance_tag, ac.name AS champion_name, ac.champion_class, ac.image_url, \
             dc.name AS defender_champion_name, dc.champion_class AS defender_champion_class, dc.image_url AS defender_image_url, \
             NULL::varchar AS game_account_pseudo \
             FROM war_fight_record_import i JOIN alliance a ON a.id = i.alliance_id JOIN champion ac ON ac.id = i.champion_id \
             JOIN champion dc ON dc.id = i.defender_champion_id LEFT JOIN season s ON s.id = i.season_id WHERE i.alliance_id = ANY(",
        )
        .push_bind(ids.to_vec())
        .push(")");
        if let Some(id) = q.champion_id {
            sql.push(" AND i.champion_id = ").push_bind(id);
        }
        if let Some(id) = q.defender_champion_id {
            sql.push(" AND i.defender_champion_id = ").push_bind(id);
        }
        if let Some(n) = q.node_number {
            sql.push(" AND i.node_number = ").push_bind(n);
        }
        if let Some(id) = q.alliance_id {
            sql.push(" AND i.alliance_id = ").push_bind(id);
        }
        push_season(sql, "i", q);
    }
    true
}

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
#[allow(clippy::struct_excessive_bools)] // the wire shape of `api/`'s WarFightRecordResponse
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

/// The knowledge base: fights of every alliance, for anyone who belongs to or visits one.
/// The row as stored; saga roles, team and note are filled in afterwards for regular records.
impl From<Row> for WarFightRecordResponse {
    fn from(r: Row) -> Self {
        Self {
        champion_name: r.champion_name,
        champion_class: r.champion_class,
        image_url: r.image_url,
        champion_id: r.champion_id,
        id: r.id,
        is_imported: r.is_imported,
        war_id: r.war_id,
        alliance_id: r.alliance_id,
        season_id: r.season_id,
        season_number: r.season_number,
        season_format: r.season_format,
        game_account_pseudo: r.game_account_pseudo,
        battlegroup: r.battlegroup,
        node_number: r.node_number,
        tier: r.tier,
        alliance_name: r.alliance_name,
        alliance_tag: r.alliance_tag,
        stars: r.stars,
        rank: r.rank,
        ascension: r.ascension,
        is_saga_attacker: None,
        defender_champion_id: r.defender_champion_id,
        defender_champion_name: r.defender_champion_name,
        defender_champion_class: r.defender_champion_class,
        defender_image_url: r.defender_image_url,
        defender_stars: r.defender_stars,
        defender_rank: r.defender_rank,
        defender_ascension: r.defender_ascension,
        defender_is_saga_defender: None,
        ko_count: r.ko_count,
        assist_ko_count: r.assist_ko_count,
        is_planning_error: r.is_planning_error,
        assisted: r.assisted,
        war_boost: r.war_boost,
        has_defense_boost: r.has_defense_boost,
        has_power_boost: r.has_power_boost,
        has_specials_boost: r.has_specials_boost,
        synergies: vec![],
        prefights: vec![],
        created_at: r.created_at,
        note: None,
        note_id: None,
        note_blocked: false,
        note_author: None,
        }
    }
}

pub async fn list(pool: &PgPool, user_id: Uuid, q: &FightRecordsQuery) -> ApiResult<PaginatedFightRecordsResponse> {
    let ids = accessible_alliance_ids(pool, user_id).await?;
    if ids.is_empty() {
        return Err(crate::shared::error::forbidden("User must belong to or visit an alliance"));
    }
    let ids = ids.as_slice();
    let empty = || PaginatedFightRecordsResponse { items: vec![], total: 0, page: q.page, size: q.size, pages: 1 };
    if ids.is_empty() {
        return Ok(empty());
    }
    let mut count = QueryBuilder::<Postgres>::new("SELECT count(*) FROM (");
    if !push_union(&mut count, ids, q) {
        return Ok(empty());
    }
    count.push(") base");
    let total: i64 = count.build_query_scalar().fetch_one(pool).await?;
    let mut sql = QueryBuilder::<Postgres>::new("SELECT * FROM (");
    push_union(&mut sql, ids, q);
    let column = match q.sort_by {
        SortField::KoCount => "(ko_count + assist_ko_count)",
        SortField::Tier => "tier",
        SortField::NodeNumber => "node_number",
        SortField::Battlegroup => "battlegroup",
        SortField::CreatedAt => "created_at",
        SortField::SeasonNumber => "season_number",
        SortField::ChampionName => "champion_name",
        SortField::DefenderChampionName => "defender_champion_name",
        SortField::AllianceName => "alliance_name",
    };
    let dir = if q.sort_order == SortOrder::Desc { "DESC" } else { "ASC" };
    sql.push(format_args!(") base ORDER BY {column} {dir} OFFSET ")).push_bind((q.page - 1) * q.size).push(" LIMIT ").push_bind(q.size);
    let rows: Vec<Row> = sql.build_query_as().fetch_all(pool).await?;
    let regular: Vec<&Row> = rows.iter().filter(|r| !r.is_imported).collect();

    let mut saga: HashMap<Uuid, HashMap<Uuid, (bool, bool)>> = HashMap::new();
    for season in regular.iter().filter_map(|r| r.season_id) {
        if !saga.contains_key(&season) {
            let roles: Vec<(Uuid, bool, bool)> = sqlx::query_as("SELECT champion_id, is_saga_attacker, is_saga_defender FROM champion_saga_role WHERE season_id = $1")
                .bind(season).fetch_all(pool).await?;
            saga.insert(season, roles.into_iter().map(|(c, a, d)| (c, (a, d))).collect());
        }
    }
    let war_ids: Vec<Uuid> = regular.iter().filter_map(|r| r.war_id).collect();
    #[derive(sqlx::FromRow)]
    struct TeamRow {
        war_id: Uuid,
        battlegroup: i32,
        key: Uuid,
        node: Option<i32>,
        champion_id: Uuid,
        champion_name: String,
        champion_class: String,
        image_url: Option<String>,
        stars: Option<i32>,
        ascension: Option<i32>,
        unrecorded: bool,
    }
    let team_select = "c.id AS champion_id, c.name AS champion_name, c.champion_class, c.image_url, cu.stars, cu.ascension, (cu.id IS NULL) AS unrecorded";
    let prefights: Vec<TeamRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT x.war_id, x.battlegroup, x.id AS key, x.target_node_number AS node, {team_select} FROM war_prefight_attacker x \
         JOIN champion c ON c.id = x.champion_id LEFT JOIN champion_user cu ON cu.id = x.champion_user_id WHERE x.war_id = ANY($1) ORDER BY x.ctid"
    )))
    .bind(&war_ids).fetch_all(pool).await?;
    let synergies: Vec<TeamRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT x.war_id, x.battlegroup, x.target_champion_user_id AS key, NULL::int AS node, {team_select} FROM war_synergy_attacker x \
         JOIN champion c ON c.id = x.champion_id LEFT JOIN champion_user cu ON cu.id = x.champion_user_id WHERE x.war_id = ANY($1) ORDER BY x.ctid"
    )))
    .bind(&war_ids).fetch_all(pool).await?;
    let snapshot = |t: &TeamRow| ChampionUserSnapshotResponse {
        champion_name: t.champion_name.clone(),
        champion_class: t.champion_class.clone(),
        image_url: t.image_url.clone(),
        champion_id: t.champion_id,
        stars: t.stars,
        ascension: t.ascension,
        is_unrecorded: t.unrecorded,
    };
    let record_ids: Vec<Uuid> = regular.iter().map(|r| r.id).collect();
    #[derive(sqlx::FromRow)]
    struct NoteRow {
        record: Uuid,
        id: Uuid,
        content: String,
        author: Option<String>,
        reports: i64,
    }
    let notes: HashMap<Uuid, NoteRow> = sqlx::query_as::<_, NoteRow>(
        "SELECT n.war_fight_record_id AS record, n.id, n.content, g.game_pseudo AS author, \
         (SELECT count(*) FROM note_report r WHERE r.note_id = n.id AND r.status = 'PENDING') AS reports \
         FROM war_fight_note n LEFT JOIN game_account g ON g.id = n.updated_by_game_account_id \
         WHERE n.war_fight_record_id = ANY($1) AND n.deleted_at IS NULL ORDER BY n.ctid",
    )
    .bind(&record_ids).fetch_all(pool).await?.into_iter().map(|n| (n.record, n)).collect();

    let items: Vec<WarFightRecordResponse> = rows
        .into_iter()
        .map(|r| {
            let attacker = r.attacker_champion_user_id;
            let mut item = WarFightRecordResponse::from(r);
            if !item.is_imported {
                let roles = item.season_id.and_then(|s| saga.get(&s));
                item.is_saga_attacker = Some(roles.and_then(|m| m.get(&item.champion_id)).is_some_and(|x| x.0));
                item.defender_is_saga_defender = Some(roles.and_then(|m| m.get(&item.defender_champion_id)).is_some_and(|x| x.1));
                item.prefights = prefights
                    .iter()
                    .filter(|t| Some(t.war_id) == item.war_id && Some(t.battlegroup) == item.battlegroup && t.node == Some(item.node_number))
                    .map(snapshot)
                    .collect();
                item.synergies = synergies
                    .iter()
                    .filter(|t| Some(t.war_id) == item.war_id && Some(t.battlegroup) == item.battlegroup && Some(t.key) == attacker)
                    .map(snapshot)
                    .collect();
                if let Some(n) = notes.get(&item.id) {
                    let blocked = n.reports >= AUTO_BLOCK_THRESHOLD;
                    item.note_id = Some(n.id);
                    item.note_author.clone_from(&n.author);
                    item.note_blocked = blocked;
                    item.note = (!blocked).then(|| n.content.clone());
                }
            }
            item
        })
        .collect();
    let pages = ((total + q.size - 1) / q.size).max(1);
    Ok(PaginatedFightRecordsResponse { items, total, page: q.page, size: q.size, pages })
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

async fn resolve_season(pool: &PgPool, name: &str) -> ApiResult<crate::services::season_service::Season> {
    let trimmed = name.trim();
    let cleaned = trimmed.strip_prefix(['S', 's']).unwrap_or(trimmed);
    let unprocessable = |m: String| crate::services::war_service::unprocessable(m);
    // Python's int() also takes surrounding blanks and a sign.
    let number: i32 = cleaned.trim().parse().map_err(|_| unprocessable(format!("Cannot parse season name: '{name}'")))?;
    sqlx::query_as("SELECT id, number, status, format FROM season WHERE number = $1")
        .bind(number)
        .fetch_optional(pool)
        .await?
        .ok_or_else(|| unprocessable(format!("Season not found: '{name}'")))
}

#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct FightRecordImportResponse {
    pub imported: i64,
    pub skipped: i64,
}

pub async fn import(pool: &PgPool, alliance_id: Uuid, user_id: Uuid, rows: &[ImportRow]) -> ApiResult<FightRecordImportResponse> {
    use crate::services::access_service::{Rank, require_rank_account};
    let account = require_rank_account(pool, alliance_id, user_id, Rank::Officer).await?;
    let mut seasons = HashMap::new();
    for row in rows {
        if !seasons.contains_key(&row.season_name) {
            seasons.insert(row.season_name.clone(), resolve_season(pool, &row.season_name).await?);
        }
    }
    for row in rows {
        let max = crate::services::season_service::for_format(seasons[&row.season_name].format).max_ko_count;
        if row.ko_count > max {
            return Err(crate::services::war_service::unprocessable(format!("KO count must be between 0 and {max} for the current format")));
        }
    }
    let existing: Vec<(Uuid, Uuid, i32, Option<Uuid>)> = sqlx::query_as(
        "SELECT champion_id, defender_champion_id, node_number, season_id FROM war_fight_record_import WHERE alliance_id = $1",
    )
    .bind(alliance_id).fetch_all(pool).await?;
    let mut seen: std::collections::HashSet<(Uuid, Uuid, i32, Option<Uuid>)> = existing.into_iter().collect();
    let (mut imported, mut skipped) = (0, 0);
    let mut tx = pool.begin().await?;
    for row in rows {
        let key = (row.champion_id, row.defender_champion_id, row.node_number, Some(seasons[&row.season_name].id));
        if !seen.insert(key) {
            skipped += 1;
            continue;
        }
        sqlx::query(
            "INSERT INTO war_fight_record_import (id, created_at, alliance_id, season_id, node_number, champion_id, defender_champion_id, ko_count, imported_by_id) \
             VALUES ($1, now(), $2, $3, $4, $5, $6, $7, $8)",
        )
        .bind(Uuid::now_v7()).bind(alliance_id).bind(key.3).bind(row.node_number).bind(row.champion_id)
        .bind(row.defender_champion_id).bind(row.ko_count).bind(account.id).execute(&mut *tx).await?;
        imported += 1;
    }
    tx.commit().await?;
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

pub async fn ranking_history(pool: &PgPool, user_id: Uuid, alliance_id: Uuid, season_id: Option<Uuid>) -> ApiResult<RankingHistoryResponse> {
    use crate::services::access_service::{ALLIANCE_NOT_FOUND, is_visitor};
    use crate::shared::error::not_found;
    let elo: Option<i32> = sqlx::query_scalar("SELECT elo FROM alliance WHERE id = $1").bind(alliance_id).fetch_optional(pool).await?;
    let elo = elo.ok_or_else(|| not_found(ALLIANCE_NOT_FOUND))?;
    if !is_visitor(pool, user_id, alliance_id).await? {
        return Err(not_found(ALLIANCE_NOT_FOUND));
    }
    let season: Option<crate::services::season_service::Season> = match season_id {
        Some(id) => Some(
            sqlx::query_as("SELECT id, number, status, format FROM season WHERE id = $1")
                .bind(id).fetch_optional(pool).await?
                .ok_or_else(|| not_found("Season not found"))?,
        ),
        None => crate::services::war_service::display_season(pool).await?,
    };
    let Some(season) = season else {
        return Ok(RankingHistoryResponse { season_number: None, season_status: None, points: vec![] });
    };
    let wars: Vec<(String, Option<i32>, Option<i32>, Option<bool>)> = sqlx::query_as(
        "SELECT opponent_name, tier, elo_change, win FROM war WHERE alliance_id = $1 AND season_id = $2 AND status = 'ENDED' ORDER BY created_at",
    )
    .bind(alliance_id).bind(season.id).fetch_all(pool).await?;
    let later: i64 = sqlx::query_scalar(
        "SELECT COALESCE(SUM(w.elo_change), 0)::bigint FROM war w JOIN season s ON s.id = w.season_id \
         WHERE w.alliance_id = $1 AND w.status = 'ENDED' AND s.number > $2",
    )
    .bind(alliance_id).bind(season.number).fetch_one(pool).await?;
    let mut running = i64::from(elo) - later;
    let mut after = vec![0i64; wars.len()];
    for (i, war) in wars.iter().enumerate().rev() {
        after[i] = running;
        running -= i64::from(war.2.unwrap_or(0));
    }
    let points = wars
        .into_iter()
        .zip(after)
        .enumerate()
        .map(|(i, (w, elo_after))| RankingHistoryPoint { war_number: i + 1, opponent_name: w.0, tier: w.1, elo_after, win: w.3 })
        .collect();
    Ok(RankingHistoryResponse { season_number: Some(season.number), season_status: Some(season.status), points })
}
