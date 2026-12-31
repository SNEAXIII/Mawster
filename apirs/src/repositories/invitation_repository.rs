//! SQL of the alliance invitations, for members and visitors.

use sqlx::PgExecutor;
use uuid::Uuid;

use crate::dto::alliance_dto::AllianceInvitationResponse;
use crate::enums::game::{InvitationStatus, InvitationType};

pub async fn get(
    executor: impl PgExecutor<'_>,
    id: Uuid,
) -> sqlx::Result<AllianceInvitationResponse> {
    sqlx::query_as!(
        AllianceInvitationResponse,
        r"
        SELECT
            i.id,
            i.alliance_id,
            a.name AS alliance_name,
            a.tag AS alliance_tag,
            i.game_account_id,
            g.game_pseudo AS game_account_pseudo,
            i.invited_by_game_account_id,
            b.game_pseudo AS invited_by_pseudo,
            i.status,
            i.type AS kind,
            i.created_at,
            i.responded_at
        FROM alliance_invitation i
        JOIN alliance a ON a.id = i.alliance_id
        JOIN game_account g ON g.id = i.game_account_id
        JOIN game_account b ON b.id = i.invited_by_game_account_id
        WHERE i.id = $1
        ",
        id
    )
    .fetch_one(executor)
    .await
}

/// Pending invitations to the user's live accounts.
pub async fn pending_for_user(
    executor: impl PgExecutor<'_>,
    user_id: Uuid,
) -> sqlx::Result<Vec<AllianceInvitationResponse>> {
    sqlx::query_as!(
        AllianceInvitationResponse,
        r"
        SELECT
            i.id,
            i.alliance_id,
            a.name AS alliance_name,
            a.tag AS alliance_tag,
            i.game_account_id,
            g.game_pseudo AS game_account_pseudo,
            i.invited_by_game_account_id,
            b.game_pseudo AS invited_by_pseudo,
            i.status,
            i.type AS kind,
            i.created_at,
            i.responded_at
        FROM alliance_invitation i
        JOIN alliance a ON a.id = i.alliance_id
        JOIN game_account g ON g.id = i.game_account_id
        JOIN game_account b ON b.id = i.invited_by_game_account_id
        WHERE g.user_id = $1 AND g.deleted_at IS NULL AND i.status = 'PENDING'
        ORDER BY i.ctid
        ",
        user_id
    )
    .fetch_all(executor)
    .await
}

pub async fn pending_for_account(
    executor: impl PgExecutor<'_>,
    user_id: Uuid,
    game_account_id: Uuid,
) -> sqlx::Result<Vec<AllianceInvitationResponse>> {
    sqlx::query_as!(
        AllianceInvitationResponse,
        r"
        SELECT
            i.id,
            i.alliance_id,
            a.name AS alliance_name,
            a.tag AS alliance_tag,
            i.game_account_id,
            g.game_pseudo AS game_account_pseudo,
            i.invited_by_game_account_id,
            b.game_pseudo AS invited_by_pseudo,
            i.status,
            i.type AS kind,
            i.created_at,
            i.responded_at
        FROM alliance_invitation i
        JOIN alliance a ON a.id = i.alliance_id
        JOIN game_account g ON g.id = i.game_account_id
        JOIN game_account b ON b.id = i.invited_by_game_account_id
        WHERE
            g.user_id = $1
            AND g.deleted_at IS NULL
            AND i.status = 'PENDING'
            AND i.game_account_id = $2
        ORDER BY i.ctid
        ",
        user_id,
        game_account_id
    )
    .fetch_all(executor)
    .await
}

pub async fn pending_of_alliance(
    executor: impl PgExecutor<'_>,
    alliance_id: Uuid,
) -> sqlx::Result<Vec<AllianceInvitationResponse>> {
    sqlx::query_as!(
        AllianceInvitationResponse,
        r"
        SELECT
            i.id,
            i.alliance_id,
            a.name AS alliance_name,
            a.tag AS alliance_tag,
            i.game_account_id,
            g.game_pseudo AS game_account_pseudo,
            i.invited_by_game_account_id,
            b.game_pseudo AS invited_by_pseudo,
            i.status,
            i.type AS kind,
            i.created_at,
            i.responded_at
        FROM alliance_invitation i
        JOIN alliance a ON a.id = i.alliance_id
        JOIN game_account g ON g.id = i.game_account_id
        JOIN game_account b ON b.id = i.invited_by_game_account_id
        WHERE i.alliance_id = $1 AND i.status = 'PENDING'
        ORDER BY i.ctid
        ",
        alliance_id
    )
    .fetch_all(executor)
    .await
}

pub async fn has_pending(
    executor: impl PgExecutor<'_>,
    alliance_id: Uuid,
    game_account_id: Uuid,
    kind: InvitationType,
) -> sqlx::Result<bool> {
    sqlx::query_scalar!(
        r#"
        SELECT
            EXISTS(
                SELECT 1 FROM alliance_invitation
                WHERE
                    alliance_id = $1
                    AND game_account_id = $2
                    AND status = 'PENDING'
                    AND type = $3
            ) AS "value!"
        "#,
        alliance_id,
        game_account_id,
        kind
    )
    .fetch_one(executor)
    .await
}

pub async fn insert(
    executor: impl PgExecutor<'_>,
    id: Uuid,
    alliance_id: Uuid,
    game_account_id: Uuid,
    inviter_id: Uuid,
    kind: InvitationType,
) -> sqlx::Result<()> {
    sqlx::query!(
        r"
        INSERT INTO
            alliance_invitation (
                id,
                created_at,
                alliance_id,
                game_account_id,
                invited_by_game_account_id,
                status,
                type
            )
        VALUES ($1, now(), $2, $3, $4, 'PENDING', $5)
        ",
        id,
        alliance_id,
        game_account_id,
        inviter_id,
        kind
    )
    .execute(executor)
    .await?;
    Ok(())
}

#[derive(sqlx::FromRow)]
pub struct PendingInvitation {
    pub id: Uuid,
    pub alliance_id: Uuid,
    pub game_account_id: Uuid,
    pub status: InvitationStatus,
    pub kind: InvitationType,
}

pub async fn find(
    executor: impl PgExecutor<'_>,
    id: Uuid,
) -> sqlx::Result<Option<PendingInvitation>> {
    sqlx::query_as!(
        PendingInvitation,
        r"
        SELECT
            id,
            alliance_id,
            game_account_id,
            status,
            type AS kind
        FROM alliance_invitation
        WHERE id = $1
        ",
        id
    )
    .fetch_optional(executor)
    .await
}

pub async fn respond(
    executor: impl PgExecutor<'_>,
    id: Uuid,
    status: InvitationStatus,
) -> sqlx::Result<()> {
    sqlx::query!(
        r"
        UPDATE alliance_invitation SET status = $2, responded_at = now()
        WHERE id = $1
        ",
        id,
        status
    )
    .execute(executor)
    .await?;
    Ok(())
}

pub async fn decline_other_member_invitations(
    executor: impl PgExecutor<'_>,
    game_account_id: Uuid,
    kept: Uuid,
) -> sqlx::Result<()> {
    sqlx::query!(
        r"
        UPDATE alliance_invitation SET status = 'DECLINED', responded_at = now()
        WHERE
            game_account_id = $1 AND status = 'PENDING' AND id <> $2 AND type = 'MEMBER'
        ",
        game_account_id,
        kept
    )
    .execute(executor)
    .await?;
    Ok(())
}

pub async fn delete(executor: impl PgExecutor<'_>, id: Uuid) -> sqlx::Result<()> {
    sqlx::query!(
        r"
        DELETE FROM alliance_invitation
        WHERE id = $1
        ",
        id
    )
    .execute(executor)
    .await?;
    Ok(())
}
