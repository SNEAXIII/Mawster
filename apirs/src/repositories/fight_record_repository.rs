//! SQL of the knowledge base (fight records), imports and ranking history.

use chrono::{DateTime, Utc};
use sqlx::{PgExecutor, Postgres, QueryBuilder};
use uuid::Uuid;

use crate::dto::champion_dto::SortOrder;
use crate::dto::fight_record_dto::{FightRecordsQuery, SeasonSelector, SortField, Source};
use crate::enums::game::{SeasonFormat, WarBoost};

/// Alliances the user belongs to (any account) or visits (any account).
pub async fn accessible_alliance_ids(
    executor: impl PgExecutor<'_>,
    user_id: Uuid,
) -> sqlx::Result<Vec<Uuid>> {
    sqlx::query_scalar!(
        r#"
        SELECT alliance_id AS "alliance_id!"
        FROM game_account
        WHERE user_id = $1 AND alliance_id IS NOT NULL
        UNION
        SELECT v.alliance_id
        FROM alliance_visitor v
        JOIN game_account g ON g.id = v.game_account_id
        WHERE g.user_id = $1
        "#,
        user_id
    )
    .fetch_all(executor)
    .await
}

fn push_season(sql: &mut QueryBuilder<Postgres>, table: &str, query: &FightRecordsQuery) {
    match query.season_selector {
        Some(SeasonSelector::AllSeasons) => {
            sql.push(format_args!(" AND {table}.season_id IS NOT NULL"));
        }
        Some(SeasonSelector::OffSeason) => {
            sql.push(format_args!(" AND {table}.season_id IS NULL"));
        }
        Some(SeasonSelector::Current) => {
            sql.push(format_args!(
                " AND {table}.season_id IN (SELECT id FROM season WHERE status = 'ACTIVE')"
            ));
        }
        _ => {
            if let Some(id) = query.season_id {
                sql.push(format_args!(" AND {table}.season_id = "))
                    .push_bind(id);
            }
        }
    }
    if let Some(format) = query.season_format {
        sql.push(format_args!(
            " AND {table}.season_id IN (SELECT id FROM season WHERE format = "
        ))
        .push_bind(format)
        .push(")");
    }
}

/// One fight, regular or imported, as the knowledge base lists it.
#[derive(Debug, sqlx::FromRow)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "the columns of the knowledge-base union"
)]
pub struct FightRecordRow {
    pub id: Uuid,
    pub alliance_id: Uuid,
    pub season_id: Option<Uuid>,
    pub season_number: Option<i32>,
    pub season_format: Option<SeasonFormat>,
    pub node_number: i32,
    pub champion_id: Uuid,
    pub defender_champion_id: Uuid,
    pub ko_count: i32,
    pub assist_ko_count: i32,
    pub created_at: Option<DateTime<Utc>>,
    pub war_id: Option<Uuid>,
    pub battlegroup: Option<i32>,
    pub tier: Option<i32>,
    pub stars: Option<i32>,
    pub rank: Option<i32>,
    pub ascension: Option<i32>,
    pub attacker_champion_user_id: Option<Uuid>,
    pub defender_stars: Option<i32>,
    pub defender_rank: Option<i32>,
    pub defender_ascension: Option<i32>,
    pub is_planning_error: bool,
    pub assisted: bool,
    pub war_boost: Option<WarBoost>,
    pub has_defense_boost: bool,
    pub has_power_boost: bool,
    pub has_specials_boost: bool,
    pub is_imported: bool,
    pub alliance_name: String,
    pub alliance_tag: Option<String>,
    pub champion_name: String,
    pub champion_class: String,
    pub image_url: Option<String>,
    pub defender_champion_name: String,
    pub defender_champion_class: String,
    pub defender_image_url: Option<String>,
    pub game_account_pseudo: Option<String>,
}

fn push_union(sql: &mut QueryBuilder<Postgres>, ids: &[Uuid], query: &FightRecordsQuery) -> bool {
    let regular = matches!(query.source, Source::NonImported | Source::All);
    // An import has no player, tier or assistor: those filters never match it.
    let imported = matches!(query.source, Source::Imported | Source::All)
        && query.game_account_pseudo.is_none()
        && query.tier.is_none()
        && query.assisted != Some(true);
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
        if let Some(id) = query.champion_id {
            sql.push(" AND cu.champion_id = ").push_bind(id);
        }
        if let Some(id) = query.defender_champion_id {
            sql.push(" AND p.champion_id = ").push_bind(id);
        }
        if let Some(node_number) = query.node_number {
            sql.push(" AND p.node_number = ").push_bind(node_number);
        }
        if let Some(tier) = query.tier {
            sql.push(" AND w.tier = ").push_bind(tier);
        }
        if let Some(bg) = query.battlegroup {
            sql.push(" AND p.battlegroup = ").push_bind(bg);
        }
        if let Some(pe) = query.planning_error_only {
            sql.push(" AND p.is_planning_error = ").push_bind(pe);
        }
        if let Some(assisted) = query.assisted {
            sql.push(" AND (p.assist_champion_user_id IS NOT NULL) = ")
                .push_bind(assisted);
        }
        if let Some(id) = query.exclude_war_id {
            sql.push(" AND w.id <> ").push_bind(id);
        }
        if let Some(pseudo) = &query.game_account_pseudo {
            sql.push(" AND g.game_pseudo ILIKE ")
                .push_bind(format!("%{pseudo}%"));
        }
        if let Some(id) = query.alliance_id {
            sql.push(" AND w.alliance_id = ").push_bind(id);
        }
        push_season(sql, "w", query);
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
        if let Some(id) = query.champion_id {
            sql.push(" AND i.champion_id = ").push_bind(id);
        }
        if let Some(id) = query.defender_champion_id {
            sql.push(" AND i.defender_champion_id = ").push_bind(id);
        }
        if let Some(node_number) = query.node_number {
            sql.push(" AND i.node_number = ").push_bind(node_number);
        }
        if let Some(id) = query.alliance_id {
            sql.push(" AND i.alliance_id = ").push_bind(id);
        }
        push_season(sql, "i", query);
    }
    true
}

/// `None` when the query can match nothing (an imported-only search with player filters).
pub async fn count(
    executor: impl PgExecutor<'_>,
    ids: &[Uuid],
    query: &FightRecordsQuery,
) -> sqlx::Result<Option<i64>> {
    let mut count = QueryBuilder::<Postgres>::new("SELECT count(*) FROM (");
    if !push_union(&mut count, ids, query) {
        return Ok(None);
    }
    count.push(") base");
    Ok(Some(count.build_query_scalar().fetch_one(executor).await?))
}

pub async fn page(
    executor: impl PgExecutor<'_>,
    ids: &[Uuid],
    query: &FightRecordsQuery,
) -> sqlx::Result<Vec<FightRecordRow>> {
    let mut sql = QueryBuilder::<Postgres>::new("SELECT * FROM (");
    push_union(&mut sql, ids, query);
    let column = match query.sort_by {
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
    let dir = if query.sort_order == SortOrder::Desc {
        "DESC"
    } else {
        "ASC"
    };
    sql.push(format_args!(") base ORDER BY {column} {dir} OFFSET "))
        .push_bind((query.page - 1) * query.size)
        .push(" LIMIT ")
        .push_bind(query.size);
    sql.build_query_as().fetch_all(executor).await
}

/// A synergy or pre-fight champion of a war, keyed by node (pre-fight) or target attacker (synergy).
#[derive(sqlx::FromRow)]
pub struct TeamRow {
    pub war_id: Uuid,
    pub battlegroup: i32,
    pub key: Uuid,
    pub node: Option<i32>,
    pub champion_id: Uuid,
    pub champion_name: String,
    pub champion_class: String,
    pub image_url: Option<String>,
    pub stars: Option<i32>,
    pub ascension: Option<i32>,
    pub unrecorded: bool,
}

pub async fn team_prefights(
    executor: impl PgExecutor<'_>,
    war_ids: &[Uuid],
) -> sqlx::Result<Vec<TeamRow>> {
    sqlx::query_as!(
        TeamRow,
        r#"
        SELECT
            x.war_id,
            x.battlegroup,
            x.id AS key,
            x.target_node_number AS node,
            c.id AS champion_id,
            c.name AS champion_name,
            c.champion_class,
            c.image_url,
            cu.stars AS "stars?",
            cu.ascension AS "ascension?",
            (cu.id IS NULL) AS "unrecorded!"
        FROM war_prefight_attacker x
        JOIN champion c ON c.id = x.champion_id
        LEFT JOIN champion_user cu ON cu.id = x.champion_user_id
        WHERE x.war_id = ANY($1)
        ORDER BY x.ctid
        "#,
        war_ids
    )
    .fetch_all(executor)
    .await
}

pub async fn team_synergies(
    executor: impl PgExecutor<'_>,
    war_ids: &[Uuid],
) -> sqlx::Result<Vec<TeamRow>> {
    sqlx::query_as!(
        TeamRow,
        r#"
        SELECT
            x.war_id,
            x.battlegroup,
            x.target_champion_user_id AS key,
            NULL::int AS node,
            c.id AS champion_id,
            c.name AS champion_name,
            c.champion_class,
            c.image_url,
            cu.stars AS "stars?",
            cu.ascension AS "ascension?",
            (cu.id IS NULL) AS "unrecorded!"
        FROM war_synergy_attacker x
        JOIN champion c ON c.id = x.champion_id
        LEFT JOIN champion_user cu ON cu.id = x.champion_user_id
        WHERE x.war_id = ANY($1)
        ORDER BY x.ctid
        "#,
        war_ids
    )
    .fetch_all(executor)
    .await
}

/// The live note of a fight record, with its author and pending reports.
#[derive(sqlx::FromRow)]
pub struct RecordNote {
    pub record: Uuid,
    pub id: Uuid,
    pub content: String,
    pub author: Option<String>,
    pub reports: i64,
}

pub async fn record_notes(
    executor: impl PgExecutor<'_>,
    record_ids: &[Uuid],
) -> sqlx::Result<Vec<RecordNote>> {
    sqlx::query_as!(
        RecordNote,
        r#"
        SELECT
            n.war_fight_record_id AS "record!",
            n.id,
            n.content,
            g.game_pseudo AS "author?",
            (
                SELECT count(*) FROM note_report r
                WHERE r.note_id = n.id AND r.status = 'PENDING'
            ) AS "reports!"
        FROM war_fight_note n
        LEFT JOIN game_account g ON g.id = n.updated_by_game_account_id
        WHERE n.war_fight_record_id = any($1) AND n.deleted_at IS NULL
        ORDER BY n.ctid
        "#,
        record_ids
    )
    .fetch_all(executor)
    .await
}

/// What makes an imported fight a duplicate.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct ImportKey {
    pub champion_id: Uuid,
    pub defender_champion_id: Uuid,
    pub node_number: i32,
    pub season_id: Option<Uuid>,
}

pub async fn import_keys(
    executor: impl PgExecutor<'_>,
    alliance_id: Uuid,
) -> sqlx::Result<Vec<ImportKey>> {
    sqlx::query_as!(
        ImportKey,
        r"
        SELECT
            champion_id,
            defender_champion_id,
            node_number,
            season_id
        FROM war_fight_record_import
        WHERE alliance_id = $1
        ",
        alliance_id
    )
    .fetch_all(executor)
    .await
}

pub async fn insert_import(
    executor: impl PgExecutor<'_>,
    alliance_id: Uuid,
    key: ImportKey,
    ko_count: i32,
    imported_by: Uuid,
) -> sqlx::Result<()> {
    sqlx::query!(
        r"
        INSERT INTO
            war_fight_record_import (
                id,
                created_at,
                alliance_id,
                season_id,
                node_number,
                champion_id,
                defender_champion_id,
                ko_count,
                imported_by_id
            )
        VALUES ($1, now(), $2, $3, $4, $5, $6, $7, $8)
        ",
        Uuid::now_v7(),
        alliance_id,
        key.season_id,
        key.node_number,
        key.champion_id,
        key.defender_champion_id,
        ko_count,
        imported_by
    )
    .execute(executor)
    .await?;
    Ok(())
}

pub struct SeasonWar {
    pub opponent_name: String,
    pub tier: Option<i32>,
    pub elo_change: Option<i32>,
    pub win: Option<bool>,
}

pub async fn ended_wars_of_season(
    executor: impl PgExecutor<'_>,
    alliance_id: Uuid,
    season_id: Uuid,
) -> sqlx::Result<Vec<SeasonWar>> {
    sqlx::query_as!(
        SeasonWar,
        r"
        SELECT
            opponent_name,
            tier,
            elo_change,
            win
        FROM war
        WHERE alliance_id = $1 AND season_id = $2 AND status = 'ENDED'
        ORDER BY created_at
        ",
        alliance_id,
        season_id
    )
    .fetch_all(executor)
    .await
}

/// Elo the alliance won or lost in later seasons.
pub async fn elo_after_season(
    executor: impl PgExecutor<'_>,
    alliance_id: Uuid,
    season_number: i32,
) -> sqlx::Result<i64> {
    sqlx::query_scalar!(
        r#"
        SELECT COALESCE(SUM(w.elo_change), 0)::bigint AS "value!"
        FROM war w
        JOIN season s ON s.id = w.season_id
        WHERE w.alliance_id = $1 AND w.status = 'ENDED' AND s.number > $2
        "#,
        alliance_id,
        season_number
    )
    .fetch_one(executor)
    .await
}
