//! SQL of fight notes, their reports and revisions, mutes and warnings.

use chrono::{DateTime, Utc};
use sqlx::PgExecutor;
use uuid::Uuid;

use crate::dto::moderation_dto::{MuteResponse, NoteReportResponse, ReportsQuery, WarnResponse};
use crate::enums::game::NoteReportStatus;
use crate::models::war_model::War;

pub struct ActiveMute {
    pub reason: String,
    pub expires_at: Option<DateTime<Utc>>,
}

pub async fn active_mute(
    executor: impl PgExecutor<'_>,
    user_id: Uuid,
) -> sqlx::Result<Option<ActiveMute>> {
    sqlx::query_as!(
        ActiveMute,
        r"
        SELECT
            reason,
            expires_at
        FROM user_mute
        WHERE
            user_id = $1
            AND lifted_at IS NULL
            AND (expires_at IS NULL OR expires_at > now())
        LIMIT 1
        ",
        user_id
    )
    .fetch_optional(executor)
    .await
}

/// A node's note, deleted or not.
#[derive(Debug, sqlx::FromRow)]
pub struct NodeNote {
    pub id: Uuid,
    pub content: String,
    pub deleted_at: Option<DateTime<Utc>>,
}

pub async fn placement_id(
    executor: impl PgExecutor<'_>,
    war_id: Uuid,
    bg: i32,
    node: i32,
) -> sqlx::Result<Option<Uuid>> {
    sqlx::query_scalar!(
        r"
        SELECT id
        FROM war_defense_placement
        WHERE war_id = $1 AND battlegroup = $2 AND node_number = $3
        ",
        war_id,
        bg,
        node
    )
    .fetch_optional(executor)
    .await
}

/// The node's note, deleted or not.
pub async fn node_note(
    executor: impl PgExecutor<'_>,
    war_id: Uuid,
    bg: i32,
    node: i32,
) -> sqlx::Result<Option<NodeNote>> {
    sqlx::query_as!(
        NodeNote,
        r"
        SELECT
            id,
            content,
            deleted_at
        FROM war_fight_note
        WHERE war_id = $1 AND battlegroup = $2 AND node_number = $3
        ORDER BY ctid
        LIMIT 1
        ",
        war_id,
        bg,
        node
    )
    .fetch_optional(executor)
    .await
}

/// New content: back from deletion, and reviewable again.
pub async fn rewrite_note(
    executor: impl PgExecutor<'_>,
    id: Uuid,
    content: &str,
    account: Uuid,
) -> sqlx::Result<()> {
    sqlx::query!(
        r"
        UPDATE war_fight_note SET
            content = $2,
            updated_by_game_account_id = $3,
            updated_at = now(),
            whitelisted_at = NULL,
            whitelisted_by_id = NULL,
            deleted_at = NULL,
            deleted_by_id = NULL
        WHERE id = $1
        ",
        id,
        content,
        account
    )
    .execute(executor)
    .await?;
    Ok(())
}

pub async fn insert_note(
    executor: impl PgExecutor<'_>,
    id: Uuid,
    placement: Uuid,
    war: &War,
    (bg, node): (i32, i32),
    content: &str,
    account: Uuid,
) -> sqlx::Result<()> {
    sqlx::query!(
        r"
        INSERT INTO
            war_fight_note (
                id,
                war_defense_placement_id,
                war_id,
                alliance_id,
                battlegroup,
                node_number,
                content,
                created_by_game_account_id,
                updated_by_game_account_id,
                created_at,
                updated_at
            )
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $8, now(), now())
        ",
        id,
        placement,
        war.id,
        war.alliance_id,
        bg,
        node,
        content,
        account
    )
    .execute(executor)
    .await?;
    Ok(())
}

/// A player's edit in the note's history.
pub async fn insert_revision(
    executor: impl PgExecutor<'_>,
    id: Uuid,
    content: &str,
    account: Uuid,
) -> sqlx::Result<()> {
    sqlx::query!(
        r"
        INSERT INTO
            war_fight_note_revision (
                id, note_id, content, edited_by_game_account_id, is_deletion, edited_at
            )
        VALUES ($1, $2, $3, $4, false, now())
        ",
        Uuid::now_v7(),
        id,
        content,
        account
    )
    .execute(executor)
    .await?;
    Ok(())
}

pub struct NoteStamp {
    pub updated_at: DateTime<Utc>,
    pub game_pseudo: String,
}

pub async fn note_stamp(
    executor: impl PgExecutor<'_>,
    id: Uuid,
    account: Uuid,
) -> sqlx::Result<NoteStamp> {
    sqlx::query_as!(
        NoteStamp,
        r"
        SELECT
            n.updated_at,
            g.game_pseudo
        FROM war_fight_note n
        JOIN game_account g ON g.id = $2
        WHERE n.id = $1
        ",
        id,
        account
    )
    .fetch_one(executor)
    .await
}

pub async fn live_node_note(
    executor: impl PgExecutor<'_>,
    war_id: Uuid,
    bg: i32,
    node: i32,
) -> sqlx::Result<Option<NodeNote>> {
    sqlx::query_as!(
        NodeNote,
        r"
        SELECT
            id,
            content,
            deleted_at
        FROM war_fight_note
        WHERE
            war_id = $1 AND battlegroup = $2 AND node_number = $3 AND deleted_at IS NULL
        ORDER BY ctid
        LIMIT 1
        ",
        war_id,
        bg,
        node
    )
    .fetch_optional(executor)
    .await
}

pub async fn soft_delete_note(
    executor: impl PgExecutor<'_>,
    id: Uuid,
    by: Uuid,
) -> sqlx::Result<()> {
    sqlx::query!(
        r"
        UPDATE war_fight_note SET deleted_at = now(), deleted_by_id = $2
        WHERE id = $1
        ",
        id,
        by
    )
    .execute(executor)
    .await?;
    Ok(())
}

/// A deletion snapshot in the note's history.
pub async fn insert_deletion_revision(
    executor: impl PgExecutor<'_>,
    id: Uuid,
    content: &str,
    by: Uuid,
) -> sqlx::Result<()> {
    sqlx::query!(
        r"
        INSERT INTO
            war_fight_note_revision (
                id, note_id, content, edited_by_user_id, is_deletion, edited_at
            )
        VALUES ($1, $2, $3, $4, true, now())
        ",
        Uuid::now_v7(),
        id,
        content,
        by
    )
    .execute(executor)
    .await?;
    Ok(())
}

#[derive(Debug, sqlx::FromRow)]
pub struct ReportedNote {
    pub id: Uuid,
    pub alliance_id: Uuid,
    pub battlegroup: i32,
    pub node_number: i32,
    pub content: String,
    pub deleted_at: Option<DateTime<Utc>>,
    pub whitelisted_at: Option<DateTime<Utc>>,
}

pub async fn reported_note(
    executor: impl PgExecutor<'_>,
    note_id: Uuid,
) -> sqlx::Result<Option<ReportedNote>> {
    sqlx::query_as!(
        ReportedNote,
        r"
        SELECT
            id,
            alliance_id,
            battlegroup,
            node_number,
            content,
            deleted_at,
            whitelisted_at
        FROM war_fight_note
        WHERE id = $1
        ",
        note_id
    )
    .fetch_optional(executor)
    .await
}

/// The user's first account in the alliance, deleted ones included.
pub async fn account_in_alliance(
    executor: impl PgExecutor<'_>,
    user_id: Uuid,
    alliance_id: Uuid,
) -> sqlx::Result<Option<Uuid>> {
    sqlx::query_scalar!(
        r"
        SELECT id
        FROM game_account
        WHERE user_id = $1 AND alliance_id = $2
        ORDER BY ctid
        LIMIT 1
        ",
        user_id,
        alliance_id
    )
    .fetch_optional(executor)
    .await
}

/// The user's first account, deleted ones included.
pub async fn first_account(
    executor: impl PgExecutor<'_>,
    user_id: Uuid,
) -> sqlx::Result<Option<Uuid>> {
    sqlx::query_scalar!(
        r"
        SELECT id FROM game_account
        WHERE user_id = $1
        ORDER BY ctid LIMIT 1
        ",
        user_id
    )
    .fetch_optional(executor)
    .await
}

pub async fn has_pending_report(
    executor: impl PgExecutor<'_>,
    note_id: Uuid,
    account: Uuid,
) -> sqlx::Result<bool> {
    sqlx::query_scalar!(
        r#"
        SELECT
            EXISTS(
                SELECT 1 FROM note_report
                WHERE
                    note_id = $1
                    AND reporter_game_account_id = $2
                    AND status = 'PENDING'
            ) AS "value!"
        "#,
        note_id,
        account
    )
    .fetch_one(executor)
    .await
}

pub struct InsertedReport {
    pub id: Uuid,
    pub created_at: DateTime<Utc>,
}

pub async fn insert_report(
    executor: impl PgExecutor<'_>,
    note_id: Uuid,
    account: Uuid,
    reason: Option<&str>,
) -> sqlx::Result<InsertedReport> {
    sqlx::query_as!(
        InsertedReport,
        r"
        INSERT INTO
            note_report (
                id, created_at, note_id, reporter_game_account_id, reason, status
            )
        VALUES ($1, now(), $2, $3, $4, 'PENDING') RETURNING id, created_at
        ",
        Uuid::now_v7(),
        note_id,
        account,
        reason
    )
    .fetch_one(executor)
    .await
}

pub async fn report_note_id(
    executor: impl PgExecutor<'_>,
    report_id: Uuid,
) -> sqlx::Result<Option<Uuid>> {
    sqlx::query_scalar!(
        r"
        SELECT note_id FROM note_report
        WHERE id = $1
        ",
        report_id
    )
    .fetch_optional(executor)
    .await
}

/// The note's current content as an admin's deletion revision.
pub async fn snapshot_deletion(
    executor: impl PgExecutor<'_>,
    note_id: Uuid,
    admin: Uuid,
) -> sqlx::Result<()> {
    sqlx::query!(
        r"
        INSERT INTO
            war_fight_note_revision (
                id, note_id, content, edited_by_user_id, is_deletion, edited_at
            )
        SELECT
            $1,
            id,
            content,
            $2,
            true,
            now()
        FROM war_fight_note
        WHERE id = $3
        ",
        Uuid::now_v7(),
        admin,
        note_id
    )
    .execute(executor)
    .await?;
    Ok(())
}

/// Reviewed: unreportable until its next edit.
pub async fn whitelist_note(
    executor: impl PgExecutor<'_>,
    note_id: Uuid,
    admin: Uuid,
) -> sqlx::Result<()> {
    sqlx::query!(
        r"
        UPDATE war_fight_note SET whitelisted_at = now(), whitelisted_by_id = $2
        WHERE id = $1
        ",
        note_id,
        admin
    )
    .execute(executor)
    .await?;
    Ok(())
}

/// Close every pending report of the note.
pub async fn resolve_reports(
    executor: impl PgExecutor<'_>,
    note_id: Uuid,
    status: NoteReportStatus,
    admin: Uuid,
) -> sqlx::Result<()> {
    sqlx::query!(
        r"
        UPDATE note_report SET status = $2, resolved_by_id = $3, resolved_at = now()
        WHERE note_id = $1 AND status = 'PENDING'
        ",
        note_id,
        status,
        admin
    )
    .execute(executor)
    .await?;
    Ok(())
}

pub async fn count_reports(
    executor: impl PgExecutor<'_>,
    query: &ReportsQuery,
) -> sqlx::Result<i64> {
    sqlx::query_scalar!(
        r#"
        SELECT count(*) AS "value!"
        FROM note_report r
        JOIN war_fight_note n ON n.id = r.note_id
        JOIN alliance a ON a.id = n.alliance_id
        JOIN game_account g ON g.id = r.reporter_game_account_id
        WHERE
            ($1::notereportstatus IS NULL OR r.status = $1)
            AND ($2::uuid IS NULL OR n.alliance_id = $2)
        "#,
        query.status,
        query.alliance_id
    )
    .fetch_one(executor)
    .await
}

pub async fn reports_page(
    executor: impl PgExecutor<'_>,
    query: &ReportsQuery,
) -> sqlx::Result<Vec<NoteReportResponse>> {
    sqlx::query_as!(
        NoteReportResponse,
        r#"
        SELECT
            n.battlegroup,
            n.node_number,
            r.id,
            n.id AS note_id,
            n.alliance_id,
            a.name AS alliance_name,
            n.content AS note_content,
            (n.deleted_at IS NOT NULL) AS "note_deleted!",
            g.game_pseudo AS reporter_pseudo,
            r.reason,
            r.status,
            r.created_at
        FROM note_report r
        JOIN war_fight_note n ON n.id = r.note_id
        JOIN alliance a ON a.id = n.alliance_id
        JOIN game_account g ON g.id = r.reporter_game_account_id
        WHERE
            ($1::notereportstatus IS NULL OR r.status = $1)
            AND ($2::uuid IS NULL OR n.alliance_id = $2)
        ORDER BY r.created_at DESC
        LIMIT $4 OFFSET $3
        "#,
        query.status,
        query.alliance_id,
        (query.page - 1) * query.size,
        query.size
    )
    .fetch_all(executor)
    .await
}

pub async fn was_reported(executor: impl PgExecutor<'_>, note_id: Uuid) -> sqlx::Result<bool> {
    sqlx::query_scalar!(
        r#"
        SELECT EXISTS(
            SELECT 1 FROM note_report
            WHERE note_id = $1
        ) AS "value!"
        "#,
        note_id
    )
    .fetch_one(executor)
    .await
}

/// One revision with who made it: a player's account or an admin.
#[derive(sqlx::FromRow)]
pub struct RevisionRow {
    pub id: Uuid,
    pub content: String,
    pub is_deletion: bool,
    pub edited_at: DateTime<Utc>,
    pub account_user_id: Option<Uuid>,
    pub account_pseudo: Option<String>,
    pub admin_login: Option<String>,
}

/// Newest first.
pub async fn revisions(
    executor: impl PgExecutor<'_>,
    note_id: Uuid,
) -> sqlx::Result<Vec<RevisionRow>> {
    sqlx::query_as!(
        RevisionRow,
        r#"
        SELECT
            v.id,
            v.content,
            v.is_deletion,
            v.edited_at,
            g.user_id AS "account_user_id?",
            g.game_pseudo AS "account_pseudo?",
            u.login AS "admin_login?"
        FROM war_fight_note_revision v
        LEFT JOIN game_account g ON g.id = v.edited_by_game_account_id
        LEFT JOIN "user" u ON u.id = v.edited_by_user_id
        WHERE v.note_id = $1
        ORDER BY v.edited_at DESC
        "#,
        note_id
    )
    .fetch_all(executor)
    .await
}

/// Lift the user's active mute, if any.
pub async fn lift_mutes(
    executor: impl PgExecutor<'_>,
    user_id: Uuid,
    admin: Uuid,
) -> sqlx::Result<()> {
    sqlx::query!(
        r"
        UPDATE user_mute SET lifted_at = now(), lifted_by_id = $2
        WHERE
            user_id = $1
            AND lifted_at IS NULL
            AND (expires_at IS NULL OR expires_at > now())
        ",
        user_id,
        admin
    )
    .execute(executor)
    .await?;
    Ok(())
}

pub async fn insert_mute(
    executor: impl PgExecutor<'_>,
    id: Uuid,
    user_id: Uuid,
    reason: &str,
    admin: Uuid,
    expires_at: Option<DateTime<Utc>>,
) -> sqlx::Result<()> {
    sqlx::query!(
        r"
        INSERT INTO
            user_mute (id, created_at, user_id, reason, muted_by_id, expires_at)
        VALUES ($1, now(), $2, $3, $4, $5)
        ",
        id,
        user_id,
        reason,
        admin,
        expires_at
    )
    .execute(executor)
    .await?;
    Ok(())
}

pub async fn mute(executor: impl PgExecutor<'_>, id: Uuid) -> sqlx::Result<MuteResponse> {
    sqlx::query_as!(
        MuteResponse,
        r#"
        SELECT
            m.id,
            m.user_id,
            u.login AS user_login,
            m.reason,
            m.created_at,
            m.expires_at,
            m.lifted_at,
            a.login AS muted_by_login
        FROM user_mute m
        JOIN "user" u ON u.id = m.user_id
        LEFT JOIN "user" a ON a.id = m.muted_by_id
        WHERE m.id = $1
        "#,
        id
    )
    .fetch_one(executor)
    .await
}

pub async fn insert_warn(
    executor: impl PgExecutor<'_>,
    id: Uuid,
    user_id: Uuid,
    reason: &str,
    admin: Uuid,
) -> sqlx::Result<()> {
    sqlx::query!(
        r"
        INSERT INTO user_warn (id, created_at, user_id, reason, warned_by_id) VALUES
            ($1, now(), $2, $3, $4)
        ",
        id,
        user_id,
        reason,
        admin
    )
    .execute(executor)
    .await?;
    Ok(())
}

pub async fn warn(executor: impl PgExecutor<'_>, id: Uuid) -> sqlx::Result<WarnResponse> {
    sqlx::query_as!(
        WarnResponse,
        r#"
        SELECT
            w.id,
            w.user_id,
            u.login AS user_login,
            w.reason,
            w.created_at,
            a.login AS warned_by_login
        FROM user_warn w
        JOIN "user" u ON u.id = w.user_id
        LEFT JOIN "user" a ON a.id = w.warned_by_id
        WHERE w.id = $1
        "#,
        id
    )
    .fetch_one(executor)
    .await
}

/// Every warn, or one user's. Newest first.
pub async fn warns(
    executor: impl PgExecutor<'_>,
    user_id: Option<Uuid>,
) -> sqlx::Result<Vec<WarnResponse>> {
    sqlx::query_as!(
        WarnResponse,
        r#"
        SELECT
            w.id,
            w.user_id,
            u.login AS user_login,
            w.reason,
            w.created_at,
            a.login AS warned_by_login
        FROM user_warn w
        JOIN "user" u ON u.id = w.user_id
        LEFT JOIN "user" a ON a.id = w.warned_by_id
        WHERE $1::uuid IS NULL OR w.user_id = $1
        ORDER BY w.created_at DESC
        "#,
        user_id
    )
    .fetch_all(executor)
    .await
}

/// Newest first.
pub async fn mutes(
    executor: impl PgExecutor<'_>,
    active_only: bool,
) -> sqlx::Result<Vec<MuteResponse>> {
    sqlx::query_as!(
        MuteResponse,
        r#"
        SELECT
            m.id,
            m.user_id,
            u.login AS user_login,
            m.reason,
            m.created_at,
            m.expires_at,
            m.lifted_at,
            a.login AS muted_by_login
        FROM user_mute m
        JOIN "user" u ON u.id = m.user_id
        LEFT JOIN "user" a ON a.id = m.muted_by_id
        WHERE
            NOT $1
            OR (m.lifted_at IS NULL AND (m.expires_at IS NULL OR m.expires_at > now()))
        ORDER BY m.created_at DESC
        "#,
        active_only
    )
    .fetch_all(executor)
    .await
}
