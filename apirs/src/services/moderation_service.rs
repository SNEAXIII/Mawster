//! War fight notes, their reports, revisions, mutes and warns.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Deserializer, Serialize};

use sqlx::PgPool;
use uuid::Uuid;
use validator::Validate;

use crate::enums::game::{NoteReportStatus, WarStatus};
use crate::repositories::moderation_repository;
use crate::services::access_service;
use crate::services::war_service::War;
use crate::shared::error::{ApiResult, conflict, forbidden, not_found};
use crate::shared::extract::{py_bool, py_datetime, sanitize_text};

fn sanitized<'de, D: Deserializer<'de>>(deserializer: D) -> Result<String, D::Error> {
    let raw = String::deserialize(deserializer)?;
    sanitize_text(&raw).map_err(|_| serde::de::Error::custom("text is nested too deeply"))
}

fn sanitized_optional<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<String>, D::Error> {
    let raw: Option<String> = Option::deserialize(deserializer)?;
    raw.map(|r| {
        sanitize_text(&r).map_err(|_| serde::de::Error::custom("text is nested too deeply"))
    })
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
    #[serde(default = "yes", deserialize_with = "py_bool::required")]
    pub active_only: bool,
}

const fn yes() -> bool {
    true
}

#[derive(Debug, Deserialize, Validate, utoipa::IntoParams)]
pub struct WarnsQuery {
    pub user_id: Option<Uuid>,
}

pub use crate::dto::moderation_dto::{
    MuteResponse, NoteReportResponse, ReportsQuery, WarnResponse,
};

async fn guard_can_edit_note(pool: &PgPool, war: &War, user_id: Uuid) -> ApiResult<()> {
    if moderation_repository::active_mute(pool, user_id)
        .await?
        .is_some()
    {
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

pub async fn upsert_note(
    pool: &PgPool,
    war: &War,
    bg: i32,
    node: i32,
    content: &str,
    account: Uuid,
    user_id: Uuid,
) -> ApiResult<WarFightNoteResponse> {
    guard_can_edit_note(pool, war, user_id).await?;
    let placement = moderation_repository::placement_id(pool, war.id, bg, node).await?;
    let placement = placement.ok_or_else(|| not_found("No defender placement on this node"))?;
    let existing = moderation_repository::node_note(pool, war.id, bg, node).await?;
    let mut transaction = pool.begin().await?;
    let id = if let Some(note) = existing {
        if note.deleted_at.is_none() && note.content == content {
            return Err(conflict("Note content is identical to the current one"));
        }
        moderation_repository::rewrite_note(&mut *transaction, note.id, content, account).await?;
        note.id
    } else {
        let id = Uuid::now_v7();
        moderation_repository::insert_note(
            &mut *transaction,
            id,
            placement,
            war,
            (bg, node),
            content,
            account,
        )
        .await?;
        id
    };
    moderation_repository::insert_revision(&mut *transaction, id, content, account).await?;
    transaction.commit().await?;
    let stamp = moderation_repository::note_stamp(pool, id, account).await?;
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
pub async fn delete_note(
    pool: &PgPool,
    war: &War,
    bg: i32,
    node: i32,
    user_id: Uuid,
) -> ApiResult<()> {
    guard_can_edit_note(pool, war, user_id).await?;
    let current = moderation_repository::live_node_note(pool, war.id, bg, node)
        .await?
        .ok_or_else(|| not_found("No note on this node"))?;
    let mut transaction = pool.begin().await?;
    moderation_repository::soft_delete_note(&mut *transaction, current.id, user_id).await?;
    moderation_repository::insert_deletion_revision(
        &mut *transaction,
        current.id,
        &current.content,
        user_id,
    )
    .await?;
    transaction.commit().await?;
    Ok(())
}

pub async fn report_note(
    pool: &PgPool,
    note_id: Uuid,
    user_id: Uuid,
    reason: Option<&str>,
) -> ApiResult<NoteReportResponse> {
    let note = moderation_repository::reported_note(pool, note_id).await?;
    let note = note
        .filter(|n| n.deleted_at.is_none())
        .ok_or_else(|| not_found("Note not found"))?;
    access_service::guard_visitor(pool, note.alliance_id, user_id).await?;
    let in_alliance =
        moderation_repository::account_in_alliance(pool, user_id, note.alliance_id).await?;
    let account = match in_alliance {
        Some(id) => id,
        None => moderation_repository::first_account(pool, user_id)
            .await?
            .ok_or_else(|| forbidden("No game account"))?,
    };
    if moderation_repository::active_mute(pool, user_id)
        .await?
        .is_some()
    {
        return Err(forbidden("You are muted and cannot report"));
    }
    if note.whitelisted_at.is_some() {
        return Err(conflict(
            "Note already reviewed; cannot report until it is edited",
        ));
    }
    let already = moderation_repository::has_pending_report(pool, note_id, account).await?;
    if already {
        return Err(conflict("You already reported this note"));
    }
    let report = moderation_repository::insert_report(pool, note_id, account, reason).await?;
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

pub async fn resolve_report(
    pool: &PgPool,
    report_id: Uuid,
    admin: Uuid,
    action: &str,
) -> ApiResult<()> {
    let note_id = moderation_repository::report_note_id(pool, report_id).await?;
    let note_id = note_id.ok_or_else(|| not_found("Report not found"))?;
    let mut transaction = pool.begin().await?;
    let status = if action == "delete" {
        moderation_repository::soft_delete_note(&mut *transaction, note_id, admin).await?;
        moderation_repository::snapshot_deletion(&mut *transaction, note_id, admin).await?;
        NoteReportStatus::Resolved
    } else {
        moderation_repository::whitelist_note(&mut *transaction, note_id, admin).await?;
        NoteReportStatus::Dismissed
    };
    moderation_repository::resolve_reports(&mut *transaction, note_id, status, admin).await?;
    transaction.commit().await?;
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

pub async fn list_reports(pool: &PgPool, query: &ReportsQuery) -> ApiResult<PaginatedNoteReports> {
    let total = moderation_repository::count_reports(pool, query).await?;
    let items = moderation_repository::reports_page(pool, query).await?;
    // ponytail: page/size carry no bounds: page=0 or size=0 is a 500 (negative OFFSET, division by zero) in Python.
    let pages = if query.size == 0 {
        1
    } else {
        ((total + query.size - 1) / query.size).max(1)
    };
    Ok(PaginatedNoteReports {
        items,
        total,
        page: query.page,
        size: query.size,
        pages,
    })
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
    let reported = moderation_repository::was_reported(pool, note_id).await?;
    if !reported {
        return Err(not_found("Note not found"));
    }
    let rows = moderation_repository::revisions(pool, note_id).await?;
    Ok(rows
        .into_iter()
        .map(|r| NoteRevisionResponse {
            edited_by_pseudo: if r.is_deletion && r.admin_login.is_some() {
                r.admin_login
            } else {
                r.account_pseudo
            },
            edited_by_user_id: if r.is_deletion {
                None
            } else {
                r.account_user_id
            },
            id: r.id,
            content: r.content,
            is_deletion: r.is_deletion,
            edited_at: r.edited_at,
        })
        .collect())
}

/// A new mute lifts the active one first.
pub async fn mute(
    pool: &PgPool,
    user_id: Uuid,
    admin: Uuid,
    body: &MuteCreateRequest,
) -> ApiResult<MuteResponse> {
    let mut transaction = pool.begin().await?;
    moderation_repository::lift_mutes(&mut *transaction, user_id, admin).await?;
    let id = Uuid::now_v7();
    moderation_repository::insert_mute(
        &mut *transaction,
        id,
        user_id,
        &body.reason,
        admin,
        body.expires_at,
    )
    .await?;
    transaction.commit().await?;
    Ok(moderation_repository::mute(pool, id).await?)
}

pub async fn lift_mute(pool: &PgPool, user_id: Uuid, admin: Uuid) -> ApiResult<()> {
    moderation_repository::lift_mutes(pool, user_id, admin).await?;
    Ok(())
}

pub async fn warn(
    pool: &PgPool,
    user_id: Uuid,
    admin: Uuid,
    reason: &str,
) -> ApiResult<WarnResponse> {
    let id = Uuid::now_v7();
    moderation_repository::insert_warn(pool, id, user_id, reason, admin).await?;
    Ok(moderation_repository::warn(pool, id).await?)
}

pub async fn mutes(pool: &PgPool, active_only: bool) -> ApiResult<Vec<MuteResponse>> {
    Ok(moderation_repository::mutes(pool, active_only).await?)
}

pub async fn warns(pool: &PgPool, user_id: Option<Uuid>) -> ApiResult<Vec<WarnResponse>> {
    Ok(moderation_repository::warns(pool, user_id).await?)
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
    let mute = moderation_repository::active_mute(pool, user_id).await?;
    let warns = warns(pool, Some(user_id)).await?;
    Ok(MyModerationResponse {
        mute: mute.map(|m| MyMuteInfo {
            reason: m.reason,
            expires_at: m.expires_at,
        }),
        warns: warns
            .into_iter()
            .map(|w| MyWarnInfo {
                reason: w.reason,
                created_at: w.created_at,
            })
            .collect(),
    })
}
