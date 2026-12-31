//! Invitations to join or to visit an alliance.

use sqlx::PgPool;
use uuid::Uuid;

use crate::dto::alliance_dto::AllianceInvitationResponse;
use crate::enums::game::{InvitationStatus, InvitationType};
use crate::repositories::invitation_repository::{self, PendingInvitation};
use crate::repositories::{alliance_repository, game_account_repository, visitor_repository};
use crate::services::alliance_service::{assert_not_in_alliance, assert_room_for_member};
use crate::services::game_account_service;
use crate::services::visitor_service::assert_can_become_visitor;
use crate::shared::error::{ApiResult, bad_request, conflict, forbidden, not_found};

pub async fn for_user(pool: &PgPool, user_id: Uuid) -> ApiResult<Vec<AllianceInvitationResponse>> {
    Ok(invitation_repository::pending_for_user(pool, user_id).await?)
}

/// `get_invitations_for_user` narrowed to one of the user's accounts.
pub async fn for_player(
    pool: &PgPool,
    user_id: Uuid,
    game_account_id: Uuid,
) -> ApiResult<Vec<AllianceInvitationResponse>> {
    Ok(invitation_repository::pending_for_account(pool, user_id, game_account_id).await?)
}

pub async fn for_alliance(
    pool: &PgPool,
    alliance_id: Uuid,
) -> ApiResult<Vec<AllianceInvitationResponse>> {
    Ok(invitation_repository::pending_of_alliance(pool, alliance_id).await?)
}

pub async fn create(
    pool: &PgPool,
    alliance_id: Uuid,
    game_account_id: Uuid,
    inviter_user_id: Uuid,
    kind: InvitationType,
) -> ApiResult<AllianceInvitationResponse> {
    let account = game_account_service::find(pool, game_account_id, false)
        .await?
        .ok_or_else(|| not_found("Game account not found"))?;
    let inviter = game_account_repository::live_of_user(pool, inviter_user_id)
        .await?
        .into_iter()
        .find(|a| a.alliance_id == Some(alliance_id));
    let mut transaction = pool.begin().await?;
    if kind == InvitationType::Member {
        assert_not_in_alliance(&account)?;
        assert_room_for_member(&mut transaction, alliance_id).await?;
    } else {
        assert_can_become_visitor(&mut transaction, alliance_id, game_account_id).await?;
    }
    let pending =
        invitation_repository::has_pending(&mut *transaction, alliance_id, game_account_id, kind)
            .await?;
    if pending {
        return Err(conflict(
            "A pending invitation already exists for this game account in this alliance",
        ));
    }
    let inviter =
        inviter.ok_or_else(|| forbidden("You don't have a game account in this alliance"))?;
    let id = Uuid::now_v7();
    invitation_repository::insert(
        &mut *transaction,
        id,
        alliance_id,
        game_account_id,
        inviter.id,
        kind,
    )
    .await?;
    transaction.commit().await?;
    Ok(invitation_repository::get(pool, id).await?)
}

async fn pending(pool: &PgPool, id: Uuid) -> ApiResult<PendingInvitation> {
    let invitation = invitation_repository::find(pool, id)
        .await?
        .ok_or_else(|| not_found("Invitation not found"))?;
    if invitation.status != InvitationStatus::Pending {
        return Err(bad_request("This invitation is no longer pending"));
    }
    Ok(invitation)
}

async fn pending_for_user(pool: &PgPool, id: Uuid, user_id: Uuid) -> ApiResult<PendingInvitation> {
    let invitation = pending(pool, id).await?;
    let mine = game_account_repository::live_of_user(pool, user_id).await?;
    if !mine.iter().any(|a| a.id == invitation.game_account_id) {
        return Err(forbidden("This invitation is not for your game account"));
    }
    Ok(invitation)
}

pub async fn accept(
    pool: &PgPool,
    id: Uuid,
    user_id: Uuid,
) -> ApiResult<AllianceInvitationResponse> {
    let invitation = pending_for_user(pool, id, user_id).await?;
    if invitation.kind == InvitationType::Visitor {
        let mut transaction = pool.begin().await?;
        assert_can_become_visitor(
            &mut transaction,
            invitation.alliance_id,
            invitation.game_account_id,
        )
        .await?;
        visitor_repository::insert(
            &mut *transaction,
            invitation.alliance_id,
            invitation.game_account_id,
        )
        .await?;
        invitation_repository::respond(&mut *transaction, id, InvitationStatus::Accepted).await?;
        transaction.commit().await?;
        return Ok(invitation_repository::get(pool, id).await?);
    }
    let account = game_account_service::find(pool, invitation.game_account_id, true)
        .await?
        .ok_or_else(|| not_found("Game account not found"))?;
    assert_not_in_alliance(&account)?;
    let mut transaction = pool.begin().await?;
    assert_room_for_member(&mut transaction, invitation.alliance_id).await?;
    // ponytail: Python commits the visitor removal on its own, before the rest of the acceptance.
    visitor_repository::delete_all(
        &mut *transaction,
        invitation.alliance_id,
        invitation.game_account_id,
    )
    .await?;
    alliance_repository::set_member_alliance(
        &mut *transaction,
        invitation.game_account_id,
        invitation.alliance_id,
    )
    .await?;
    invitation_repository::decline_other_member_invitations(
        &mut *transaction,
        invitation.game_account_id,
        id,
    )
    .await?;
    invitation_repository::respond(&mut *transaction, id, InvitationStatus::Accepted).await?;
    transaction.commit().await?;
    Ok(invitation_repository::get(pool, id).await?)
}

pub async fn decline(
    pool: &PgPool,
    id: Uuid,
    user_id: Uuid,
) -> ApiResult<AllianceInvitationResponse> {
    pending_for_user(pool, id, user_id).await?;
    invitation_repository::respond(pool, id, InvitationStatus::Declined).await?;
    Ok(invitation_repository::get(pool, id).await?)
}

pub async fn cancel(pool: &PgPool, id: Uuid, alliance_id: Uuid) -> ApiResult<()> {
    let invitation = pending(pool, id).await?;
    if invitation.alliance_id != alliance_id {
        return Err(forbidden(
            "This invitation does not belong to this alliance",
        ));
    }
    invitation_repository::delete(pool, invitation.id).await?;
    Ok(())
}
