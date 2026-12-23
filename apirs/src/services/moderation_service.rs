//! War fight notes, their reports, revisions, mutes and warns.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Deserializer, Serialize};

use sqlx::PgPool;
use uuid::Uuid;
use validator::Validate;

use crate::enums::game::{NoteReportStatus, WarStatus};
use crate::repositories::moderation_repository as repo;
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



pub use crate::dto::moderation_dto::{MuteResponse, NoteReportResponse, ReportsQuery, WarnResponse};


pub async fn active_mute(pool: &PgPool, user_id: Uuid) -> sqlx::Result<Option<repo::ActiveMute>> {
    repo::active_mute(pool, user_id).await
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
    let placement = repo::placement_id(pool, war.id, bg, node).await?;
    let placement = placement.ok_or_else(|| not_found("No defender placement on this node"))?;
    let existing = repo::node_note(pool, war.id, bg, node).await?;
    let mut tx = pool.begin().await?;
    let id = if let Some(note) = existing {
        if note.deleted_at.is_none() && note.content == content {
            return Err(conflict("Note content is identical to the current one"));
        }
        repo::rewrite_note(&mut *tx, note.id, content, account).await?;
        note.id
    } else {
        let id = Uuid::now_v7();
        repo::insert_note(&mut *tx, id, placement, war, (bg, node), content, account).await?;
        id
    };
    repo::insert_revision(&mut *tx, id, content, account).await?;
    tx.commit().await?;
    let stamp = repo::note_stamp(pool, id, account).await?;
    Ok(WarFightNoteResponse {
        battlegroup: bg,
        node_number: node,
        id,
        war_id: war.id,
        content: content.to_owned(),
        updated_by_pseudo: Some(stamp.game_pseudo),
        updated_at: stamp.updated_at,
    })
}

/// Soft delete, with a deletion snapshot in the revision history.
pub async fn delete_note(pool: &PgPool, war: &War, bg: i32, node: i32, user_id: Uuid) -> ApiResult<()> {
    assert_can_edit(pool, war, user_id).await?;
    let current = repo::live_node_note(pool, war.id, bg, node).await?.ok_or_else(|| not_found("No note on this node"))?;
    let mut tx = pool.begin().await?;
    repo::soft_delete_note(&mut *tx, current.id, user_id).await?;
    repo::insert_deletion_revision(&mut *tx, current.id, &current.content, user_id).await?;
    tx.commit().await?;
    Ok(())
}


pub async fn report_note(pool: &PgPool, note_id: Uuid, user_id: Uuid, reason: Option<&str>) -> ApiResult<NoteReportResponse> {
    let note = repo::reported_note(pool, note_id).await?;
    let note = note.filter(|n| n.deleted_at.is_none()).ok_or_else(|| not_found("Note not found"))?;
    crate::services::access_service::require_visitor(pool, note.alliance_id, user_id).await?;
    let in_alliance = repo::account_in_alliance(pool, user_id, note.alliance_id).await?;
    let account = match in_alliance {
        Some(id) => id,
        None => repo::first_account(pool, user_id)
            .await?
            .ok_or_else(|| forbidden("No game account"))?,
    };
    if active_mute(pool, user_id).await?.is_some() {
        return Err(forbidden("You are muted and cannot report"));
    }
    if note.whitelisted_at.is_some() {
        return Err(conflict("Note already reviewed; cannot report until it is edited"));
    }
    let already = repo::has_pending_report(pool, note_id, account).await?;
    if already {
        return Err(conflict("You already reported this note"));
    }
    let report = repo::insert_report(pool, note_id, account, reason).await?;
    Ok(NoteReportResponse {
        battlegroup: note.battlegroup,
        node_number: note.node_number,
        id: report.id,
        note_id: note.id,
        alliance_id: note.alliance_id,
        alliance_name: None,
        note_content: note.content,
        note_deleted: false,
        reporter_pseudo: None,
        reason: reason.map(str::to_owned),
        status: NoteReportStatus::Pending,
        created_at: report.created_at,
    })
}

pub async fn resolve_report(pool: &PgPool, report_id: Uuid, admin: Uuid, action: &str) -> ApiResult<()> {
    let note_id = repo::report_note_id(pool, report_id).await?;
    let note_id = note_id.ok_or_else(|| not_found("Report not found"))?;
    let mut tx = pool.begin().await?;
    let status = if action == "delete" {
        repo::soft_delete_note(&mut *tx, note_id, admin).await?;
        repo::snapshot_deletion(&mut *tx, note_id, admin).await?;
        NoteReportStatus::Resolved
    } else {
        repo::whitelist_note(&mut *tx, note_id, admin).await?;
        NoteReportStatus::Dismissed
    };
    repo::resolve_reports(&mut *tx, note_id, status, admin).await?;
    tx.commit().await?;
    Ok(())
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
    let total = repo::count_reports(pool, q).await?;
    let items = repo::reports_page(pool, q).await?;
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
    let reported = repo::was_reported(pool, note_id).await?;
    if !reported {
        return Err(not_found("Note not found"));
    }
    let rows = repo::revisions(pool, note_id).await?;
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


/// A new mute lifts the active one first.
pub async fn mute(pool: &PgPool, user_id: Uuid, admin: Uuid, body: &MuteCreateRequest) -> ApiResult<MuteResponse> {
    let mut tx = pool.begin().await?;
    repo::lift_mutes(&mut *tx, user_id, admin).await?;
    let id = Uuid::now_v7();
    repo::insert_mute(&mut *tx, id, user_id, &body.reason, admin, body.expires_at).await?;
    tx.commit().await?;
    Ok(repo::mute(pool, id).await?)
}

pub async fn lift_mute(pool: &PgPool, user_id: Uuid, admin: Uuid) -> ApiResult<()> {
    repo::lift_mutes(pool, user_id, admin).await?;
    Ok(())
}

pub async fn warn(pool: &PgPool, user_id: Uuid, admin: Uuid, reason: &str) -> ApiResult<WarnResponse> {
    let id = Uuid::now_v7();
    repo::insert_warn(pool, id, user_id, reason, admin).await?;
    Ok(repo::warns_where(pool, "w.id = $1", Some(id)).await?.remove(0))
}


pub async fn mutes(pool: &PgPool, active_only: bool) -> ApiResult<Vec<MuteResponse>> {
    Ok(repo::mutes(pool, active_only).await?)
}

pub async fn warns(pool: &PgPool, user_id: Option<Uuid>) -> ApiResult<Vec<WarnResponse>> {
    Ok(repo::warns_where(pool, "($1::uuid IS NULL OR w.user_id = $1)", user_id).await?)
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
        mute: mute.map(|m| MyMuteInfo { reason: m.reason, expires_at: m.expires_at }),
        warns: warns.into_iter().map(|w| MyWarnInfo { reason: w.reason, created_at: w.created_at }).collect(),
    })
}
