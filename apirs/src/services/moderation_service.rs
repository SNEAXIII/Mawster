//! War fight notes, their reports, revisions, mutes and warns.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Deserializer, Serialize};

use sqlx::PgPool;
use uuid::Uuid;
use validator::Validate;

use crate::enums::game::{NoteReportStatus, WarStatus};
use crate::services::war_service::War;
use crate::shared::error::{ApiResult, conflict, forbidden, not_found};
use crate::shared::extract::{py_datetime, sanitize_text};

fn sanitized<'de, D: Deserializer<'de>>(deserializer: D) -> Result<String, D::Error> {
    let raw = String::deserialize(deserializer)?;
    sanitize_text(&raw).map_err(|_| serde::de::Error::custom("text is nested too deeply"))
}

fn sanitized_optional<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<String>, D::Error> {
    let raw: Option<String> = Option::deserialize(deserializer)?;
    raw.map(|r| sanitize_text(&r).map_err(|_| serde::de::Error::custom("text is nested too deeply")))
        .transpose()
        .map(|v| v.filter(|s| !s.is_empty()))
}

#[derive(Debug, Deserialize, Serialize, Validate, utoipa::ToSchema)]
pub struct WarFightNoteUpsertRequest {
    #[serde(deserialize_with = "sanitized")]
    #[validate(length(min = 1, max = 2000))]
    pub content: String,
}

#[derive(Debug, Deserialize, Serialize, Validate, utoipa::ToSchema)]
pub struct NoteReportCreateRequest {
    #[serde(default, deserialize_with = "sanitized_optional")]
    #[validate(length(max = 500))]
    pub reason: Option<String>,
}

#[derive(Debug, Deserialize, Serialize, Validate, utoipa::ToSchema)]
pub struct ReportResolveRequest {
    #[validate(regex(path = *RESOLVE_RE))]
    pub action: String,
}

static RESOLVE_RE: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
    #[allow(clippy::unwrap_used)]
    regex::Regex::new("^(delete|dismiss)$").unwrap()
});

#[derive(Debug, Deserialize, Serialize, Validate, utoipa::ToSchema)]
pub struct MuteCreateRequest {
    #[serde(deserialize_with = "sanitized")]
    #[validate(length(min = 1, max = 500))]
    pub reason: String,
    #[serde(default, deserialize_with = "py_datetime::option")]
    pub expires_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Deserialize, Serialize, Validate, utoipa::ToSchema)]
pub struct WarnCreateRequest {
    #[serde(deserialize_with = "sanitized")]
    #[validate(length(min = 1, max = 500))]
    pub reason: String,
}

#[derive(Debug, Deserialize, Validate, utoipa::IntoParams)]
pub struct ReportsQuery {
    pub status: Option<NoteReportStatus>,
    pub alliance_id: Option<Uuid>,
    #[serde(default = "one")]
    pub page: i64,
    #[serde(default = "twenty")]
    pub size: i64,
}

const fn one() -> i64 {
    1
}
const fn twenty() -> i64 {
    20
}

#[derive(Debug, Deserialize, Validate, utoipa::IntoParams)]
pub struct MutesQuery {
    #[serde(default = "yes", deserialize_with = "crate::shared::extract::py_bool::required")]
    pub active_only: bool,
}

const fn yes() -> bool {
    true
}

#[derive(Debug, Deserialize, Validate, utoipa::IntoParams)]
pub struct WarnsQuery {
    pub user_id: Option<Uuid>,
}

#[derive(Debug, Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct MuteResponse {
    pub id: Uuid,
    pub user_id: Uuid,
    pub user_login: Option<String>,
    pub reason: String,
    pub created_at: DateTime<Utc>,
    pub expires_at: Option<DateTime<Utc>>,
    pub lifted_at: Option<DateTime<Utc>>,
    pub muted_by_login: Option<String>,
}

#[derive(Debug, Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct WarnResponse {
    pub id: Uuid,
    pub user_id: Uuid,
    pub user_login: Option<String>,
    pub reason: String,
    pub created_at: DateTime<Utc>,
    pub warned_by_login: Option<String>,
}

const ACTIVE_MUTE: &str = "lifted_at IS NULL AND (expires_at IS NULL OR expires_at > now())";

pub async fn active_mute(pool: &PgPool, user_id: Uuid) -> sqlx::Result<Option<(String, Option<DateTime<Utc>>)>> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT reason, expires_at FROM user_mute WHERE user_id = $1 AND {ACTIVE_MUTE} LIMIT 1"
    )))
    .bind(user_id)
    .fetch_optional(pool)
    .await
}

async fn assert_can_edit(pool: &PgPool, war: &War, user_id: Uuid) -> ApiResult<()> {
    if active_mute(pool, user_id).await?.is_some() {
        return Err(forbidden("You are muted and cannot edit notes"));
    }
    if war.status == WarStatus::Ended {
        return Err(conflict("Cannot edit a note on a war that has ended"));
    }
    Ok(())
}

#[derive(Debug, sqlx::FromRow)]
struct Note {
    id: Uuid,
    content: String,
    deleted_at: Option<DateTime<Utc>>,
}

/// The node's note is written over in place; every write appends a revision.
#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct WarFightNoteResponse {
    pub battlegroup: i32,
    pub node_number: i32,
    pub id: Uuid,
    pub war_id: Uuid,
    pub content: String,
    pub updated_by_pseudo: Option<String>,
    pub updated_at: DateTime<Utc>,
}

pub async fn upsert_note(pool: &PgPool, war: &War, bg: i32, node: i32, content: &str, account: Uuid, user_id: Uuid) -> ApiResult<WarFightNoteResponse> {
    assert_can_edit(pool, war, user_id).await?;
    let placement: Option<Uuid> = sqlx::query_scalar(
        "SELECT id FROM war_defense_placement WHERE war_id = $1 AND battlegroup = $2 AND node_number = $3",
    )
    .bind(war.id).bind(bg).bind(node).fetch_optional(pool).await?;
    let placement = placement.ok_or_else(|| not_found("No defender placement on this node"))?;
    let existing: Option<Note> = sqlx::query_as(
        "SELECT id, content, deleted_at FROM war_fight_note WHERE war_id = $1 AND battlegroup = $2 AND node_number = $3 ORDER BY ctid LIMIT 1",
    )
    .bind(war.id).bind(bg).bind(node).fetch_optional(pool).await?;
    let mut tx = pool.begin().await?;
    let id = if let Some(note) = existing {
        if note.deleted_at.is_none() && note.content == content {
            return Err(conflict("Note content is identical to the current one"));
        }
        sqlx::query(
            "UPDATE war_fight_note SET content = $2, updated_by_game_account_id = $3, updated_at = now(), whitelisted_at = NULL, \
             whitelisted_by_id = NULL, deleted_at = NULL, deleted_by_id = NULL WHERE id = $1",
        )
        .bind(note.id).bind(content).bind(account).execute(&mut *tx).await?;
        note.id
    } else {
        let id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO war_fight_note (id, war_defense_placement_id, war_id, alliance_id, battlegroup, node_number, content, \
             created_by_game_account_id, updated_by_game_account_id, created_at, updated_at) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $8, now(), now())",
        )
        .bind(id).bind(placement).bind(war.id).bind(war.alliance_id).bind(bg).bind(node).bind(content).bind(account)
        .execute(&mut *tx).await?;
        id
    };
    sqlx::query(
        "INSERT INTO war_fight_note_revision (id, note_id, content, edited_by_game_account_id, is_deletion, edited_at) \
         VALUES ($1, $2, $3, $4, false, now())",
    )
    .bind(Uuid::now_v7()).bind(id).bind(content).bind(account).execute(&mut *tx).await?;
    tx.commit().await?;
    let (updated_at, pseudo): (DateTime<Utc>, String) = sqlx::query_as(
        "SELECT n.updated_at, g.game_pseudo FROM war_fight_note n JOIN game_account g ON g.id = $2 WHERE n.id = $1",
    )
    .bind(id).bind(account).fetch_one(pool).await?;
    Ok(WarFightNoteResponse {
        battlegroup: bg,
        node_number: node,
        id,
        war_id: war.id,
        content: content.to_owned(),
        updated_by_pseudo: Some(pseudo),
        updated_at,
    })
}

/// Soft delete, with a deletion snapshot in the revision history.
pub async fn delete_note(pool: &PgPool, war: &War, bg: i32, node: i32, user_id: Uuid) -> ApiResult<()> {
    assert_can_edit(pool, war, user_id).await?;
    let note: Option<Note> = sqlx::query_as(
        "SELECT id, content, deleted_at FROM war_fight_note WHERE war_id = $1 AND battlegroup = $2 AND node_number = $3 \
         AND deleted_at IS NULL ORDER BY ctid LIMIT 1",
    )
    .bind(war.id).bind(bg).bind(node).fetch_optional(pool).await?;
    let note = note.ok_or_else(|| not_found("No note on this node"))?;
    let mut tx = pool.begin().await?;
    sqlx::query("UPDATE war_fight_note SET deleted_at = now(), deleted_by_id = $2 WHERE id = $1")
        .bind(note.id).bind(user_id).execute(&mut *tx).await?;
    sqlx::query(
        "INSERT INTO war_fight_note_revision (id, note_id, content, edited_by_user_id, is_deletion, edited_at) VALUES ($1, $2, $3, $4, true, now())",
    )
    .bind(Uuid::now_v7()).bind(note.id).bind(&note.content).bind(user_id).execute(&mut *tx).await?;
    tx.commit().await?;
    Ok(())
}

#[derive(Debug, sqlx::FromRow)]
struct ReportedNote {
    id: Uuid,
    alliance_id: Uuid,
    battlegroup: i32,
    node_number: i32,
    content: String,
    deleted_at: Option<DateTime<Utc>>,
    whitelisted_at: Option<DateTime<Utc>>,
}

pub async fn report_note(pool: &PgPool, note_id: Uuid, user_id: Uuid, reason: Option<&str>) -> ApiResult<NoteReportResponse> {
    let note: Option<ReportedNote> = sqlx::query_as(
        "SELECT id, alliance_id, battlegroup, node_number, content, deleted_at, whitelisted_at FROM war_fight_note WHERE id = $1",
    )
    .bind(note_id).fetch_optional(pool).await?;
    let note = note.filter(|n| n.deleted_at.is_none()).ok_or_else(|| not_found("Note not found"))?;
    crate::services::access_service::require_visitor(pool, note.alliance_id, user_id).await?;
    let in_alliance: Option<Uuid> = sqlx::query_scalar("SELECT id FROM game_account WHERE user_id = $1 AND alliance_id = $2 ORDER BY ctid LIMIT 1")
        .bind(user_id).bind(note.alliance_id).fetch_optional(pool).await?;
    let account = match in_alliance {
        Some(id) => id,
        None => sqlx::query_scalar::<_, Uuid>("SELECT id FROM game_account WHERE user_id = $1 ORDER BY ctid LIMIT 1")
            .bind(user_id).fetch_optional(pool).await?
            .ok_or_else(|| forbidden("No game account"))?,
    };
    if active_mute(pool, user_id).await?.is_some() {
        return Err(forbidden("You are muted and cannot report"));
    }
    if note.whitelisted_at.is_some() {
        return Err(conflict("Note already reviewed; cannot report until it is edited"));
    }
    let already: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM note_report WHERE note_id = $1 AND reporter_game_account_id = $2 AND status = 'PENDING')",
    )
    .bind(note_id).bind(account).fetch_one(pool).await?;
    if already {
        return Err(conflict("You already reported this note"));
    }
    let (id, created_at): (Uuid, DateTime<Utc>) = sqlx::query_as(
        "INSERT INTO note_report (id, created_at, note_id, reporter_game_account_id, reason, status) \
         VALUES ($1, now(), $2, $3, $4, 'PENDING') RETURNING id, created_at",
    )
    .bind(Uuid::now_v7()).bind(note_id).bind(account).bind(reason).fetch_one(pool).await?;
    Ok(NoteReportResponse {
        battlegroup: note.battlegroup,
        node_number: note.node_number,
        id,
        note_id: note.id,
        alliance_id: note.alliance_id,
        alliance_name: None,
        note_content: note.content,
        note_deleted: false,
        reporter_pseudo: None,
        reason: reason.map(str::to_owned),
        status: NoteReportStatus::Pending,
        created_at,
    })
}

pub async fn resolve_report(pool: &PgPool, report_id: Uuid, admin: Uuid, action: &str) -> ApiResult<()> {
    let note_id: Option<Uuid> = sqlx::query_scalar("SELECT note_id FROM note_report WHERE id = $1").bind(report_id).fetch_optional(pool).await?;
    let note_id = note_id.ok_or_else(|| not_found("Report not found"))?;
    let mut tx = pool.begin().await?;
    let status = if action == "delete" {
        sqlx::query("UPDATE war_fight_note SET deleted_at = now(), deleted_by_id = $2 WHERE id = $1")
            .bind(note_id).bind(admin).execute(&mut *tx).await?;
        sqlx::query(
            "INSERT INTO war_fight_note_revision (id, note_id, content, edited_by_user_id, is_deletion, edited_at) \
             SELECT $1, id, content, $2, true, now() FROM war_fight_note WHERE id = $3",
        )
        .bind(Uuid::now_v7()).bind(admin).bind(note_id).execute(&mut *tx).await?;
        NoteReportStatus::Resolved
    } else {
        sqlx::query("UPDATE war_fight_note SET whitelisted_at = now(), whitelisted_by_id = $2 WHERE id = $1")
            .bind(note_id).bind(admin).execute(&mut *tx).await?;
        NoteReportStatus::Dismissed
    };
    sqlx::query("UPDATE note_report SET status = $2, resolved_by_id = $3, resolved_at = now() WHERE note_id = $1 AND status = 'PENDING'")
        .bind(note_id).bind(status).bind(admin).execute(&mut *tx).await?;
    tx.commit().await?;
    Ok(())
}

#[derive(Debug, sqlx::FromRow, Serialize, utoipa::ToSchema)]
pub struct NoteReportResponse {
    pub battlegroup: i32,
    pub node_number: i32,
    pub id: Uuid,
    pub note_id: Uuid,
    pub alliance_id: Uuid,
    pub alliance_name: Option<String>,
    pub note_content: String,
    pub note_deleted: bool,
    pub reporter_pseudo: Option<String>,
    pub reason: Option<String>,
    pub status: NoteReportStatus,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct PaginatedNoteReports {
    pub items: Vec<NoteReportResponse>,
    pub total: i64,
    pub page: i64,
    pub size: i64,
    pub pages: i64,
}

pub async fn list_reports(pool: &PgPool, q: &ReportsQuery) -> ApiResult<PaginatedNoteReports> {
    let base = "FROM note_report r JOIN war_fight_note n ON n.id = r.note_id JOIN alliance a ON a.id = n.alliance_id \
        JOIN game_account g ON g.id = r.reporter_game_account_id WHERE ($1::notereportstatus IS NULL OR r.status = $1) \
        AND ($2::uuid IS NULL OR n.alliance_id = $2)";
    let total: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!("SELECT count(*) {base}")))
        .bind(q.status).bind(q.alliance_id).fetch_one(pool).await?;
    let items: Vec<NoteReportResponse> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT n.battlegroup, n.node_number, r.id, n.id AS note_id, n.alliance_id, a.name AS alliance_name, \
         n.content AS note_content, (n.deleted_at IS NOT NULL) AS note_deleted, g.game_pseudo AS reporter_pseudo, r.reason, \
         r.status, r.created_at {base} ORDER BY r.created_at DESC OFFSET $3 LIMIT $4"
    )))
    .bind(q.status).bind(q.alliance_id).bind((q.page - 1) * q.size).bind(q.size).fetch_all(pool).await?;
    // ponytail: page/size carry no bounds: page=0 or size=0 is a 500 (negative OFFSET, division by zero) in Python.
    let pages = if q.size == 0 { 1 } else { ((total + q.size - 1) / q.size).max(1) };
    Ok(PaginatedNoteReports { items, total, page: q.page, size: q.size, pages })
}

#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct NoteRevisionResponse {
    pub id: Uuid,
    pub content: String,
    pub edited_by_user_id: Option<Uuid>,
    /// The admin's login on a moderation deletion, else the editor's pseudo.
    pub edited_by_pseudo: Option<String>,
    pub is_deletion: bool,
    pub edited_at: DateTime<Utc>,
}

pub async fn revisions(pool: &PgPool, note_id: Uuid) -> ApiResult<Vec<NoteRevisionResponse>> {
    let reported: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM note_report WHERE note_id = $1)").bind(note_id).fetch_one(pool).await?;
    if !reported {
        return Err(not_found("Note not found"));
    }
    #[derive(sqlx::FromRow)]
    struct Row {
        id: Uuid,
        content: String,
        is_deletion: bool,
        edited_at: DateTime<Utc>,
        account_user_id: Option<Uuid>,
        account_pseudo: Option<String>,
        admin_login: Option<String>,
    }
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT v.id, v.content, v.is_deletion, v.edited_at, g.user_id AS account_user_id, g.game_pseudo AS account_pseudo, \
         u.login AS admin_login FROM war_fight_note_revision v LEFT JOIN game_account g ON g.id = v.edited_by_game_account_id \
         LEFT JOIN \"user\" u ON u.id = v.edited_by_user_id WHERE v.note_id = $1 ORDER BY v.edited_at DESC",
    )
    .bind(note_id).fetch_all(pool).await?;
    Ok(rows
        .into_iter()
        .map(|r| NoteRevisionResponse {
            edited_by_pseudo: if r.is_deletion && r.admin_login.is_some() { r.admin_login } else { r.account_pseudo },
            edited_by_user_id: if r.is_deletion { None } else { r.account_user_id },
            id: r.id,
            content: r.content,
            is_deletion: r.is_deletion,
            edited_at: r.edited_at,
        })
        .collect())
}

const MUTE_SELECT: &str = "SELECT m.id, m.user_id, u.login AS user_login, m.reason, m.created_at, m.expires_at, m.lifted_at, \
    a.login AS muted_by_login FROM user_mute m JOIN \"user\" u ON u.id = m.user_id LEFT JOIN \"user\" a ON a.id = m.muted_by_id";

/// A new mute lifts the active one first.
pub async fn mute(pool: &PgPool, user_id: Uuid, admin: Uuid, body: &MuteCreateRequest) -> ApiResult<MuteResponse> {
    let mut tx = pool.begin().await?;
    sqlx::query(sqlx::AssertSqlSafe(format!(
        "UPDATE user_mute SET lifted_at = now(), lifted_by_id = $2 WHERE user_id = $1 AND {ACTIVE_MUTE}"
    )))
    .bind(user_id).bind(admin).execute(&mut *tx).await?;
    let id = Uuid::now_v7();
    sqlx::query("INSERT INTO user_mute (id, created_at, user_id, reason, muted_by_id, expires_at) VALUES ($1, now(), $2, $3, $4, $5)")
        .bind(id).bind(user_id).bind(&body.reason).bind(admin).bind(body.expires_at).execute(&mut *tx).await?;
    tx.commit().await?;
    Ok(sqlx::query_as(sqlx::AssertSqlSafe(format!("{MUTE_SELECT} WHERE m.id = $1"))).bind(id).fetch_one(pool).await?)
}

pub async fn lift_mute(pool: &PgPool, user_id: Uuid, admin: Uuid) -> ApiResult<()> {
    sqlx::query(sqlx::AssertSqlSafe(format!(
        "UPDATE user_mute SET lifted_at = now(), lifted_by_id = $2 WHERE user_id = $1 AND {ACTIVE_MUTE}"
    )))
    .bind(user_id).bind(admin).execute(pool).await?;
    Ok(())
}

pub async fn warn(pool: &PgPool, user_id: Uuid, admin: Uuid, reason: &str) -> ApiResult<WarnResponse> {
    let id = Uuid::now_v7();
    sqlx::query("INSERT INTO user_warn (id, created_at, user_id, reason, warned_by_id) VALUES ($1, now(), $2, $3, $4)")
        .bind(id).bind(user_id).bind(reason).bind(admin).execute(pool).await?;
    Ok(warns_where(pool, "w.id = $1", Some(id)).await?.remove(0))
}

async fn warns_where(pool: &PgPool, filter: &'static str, id: Option<Uuid>) -> sqlx::Result<Vec<WarnResponse>> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT w.id, w.user_id, u.login AS user_login, w.reason, w.created_at, a.login AS warned_by_login FROM user_warn w \
         JOIN \"user\" u ON u.id = w.user_id LEFT JOIN \"user\" a ON a.id = w.warned_by_id WHERE {filter} ORDER BY w.created_at DESC"
    )))
    .bind(id)
    .fetch_all(pool)
    .await
}

pub async fn mutes(pool: &PgPool, active_only: bool) -> ApiResult<Vec<MuteResponse>> {
    let filter = if active_only {
        "WHERE m.lifted_at IS NULL AND (m.expires_at IS NULL OR m.expires_at > now())"
    } else {
        ""
    };
    Ok(sqlx::query_as(sqlx::AssertSqlSafe(format!("{MUTE_SELECT} {filter} ORDER BY m.created_at DESC"))).fetch_all(pool).await?)
}

pub async fn warns(pool: &PgPool, user_id: Option<Uuid>) -> ApiResult<Vec<WarnResponse>> {
    Ok(warns_where(pool, "($1::uuid IS NULL OR w.user_id = $1)", user_id).await?)
}

#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct MyMuteInfo {
    pub reason: String,
    pub expires_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct MyWarnInfo {
    pub reason: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct MyModerationResponse {
    pub mute: Option<MyMuteInfo>,
    pub warns: Vec<MyWarnInfo>,
}

pub async fn my_moderation(pool: &PgPool, user_id: Uuid) -> ApiResult<MyModerationResponse> {
    let mute = active_mute(pool, user_id).await?;
    let warns = warns(pool, Some(user_id)).await?;
    Ok(MyModerationResponse {
        mute: mute.map(|(reason, expires_at)| MyMuteInfo { reason, expires_at }),
        warns: warns.into_iter().map(|w| MyWarnInfo { reason: w.reason, created_at: w.created_at }).collect(),
    })
}
