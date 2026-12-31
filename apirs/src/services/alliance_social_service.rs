//! Invitations, visitors and the alliance-wide roster.



use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use crate::dto::alliance_dto::{AllianceInvitationResponse, AllianceRosterEntryResponse, AllianceVisitorResponse};
use crate::enums::game::{InvitationStatus, InvitationType};
use crate::repositories::alliance_repository;
use crate::repositories::alliance_social_repository::{self, PendingInvitation};
use crate::services::alliance_service::{assert_not_in_alliance, assert_room_for_member};
use crate::services::{game_account_service, roster_service};
use crate::shared::error::{ApiResult, bad_request, conflict, forbidden, not_found};

pub const MAX_VISITORS_PER_ALLIANCE: i64 = 10;


async fn invitation(pool: &PgPool, id: Uuid) -> sqlx::Result<AllianceInvitationResponse> {
    alliance_social_repository::invitation(pool, id).await
}

pub async fn for_user(pool: &PgPool, user_id: Uuid) -> ApiResult<Vec<AllianceInvitationResponse>> {
    Ok(alliance_social_repository::pending_for_user(pool, user_id).await?)
}

/// `get_invitations_for_user` narrowed to one of the user's accounts.
pub async fn for_player(pool: &PgPool, user_id: Uuid, game_account_id: Uuid) -> ApiResult<Vec<AllianceInvitationResponse>> {
    Ok(alliance_social_repository::pending_for_account(pool, user_id, game_account_id).await?)
}

pub async fn for_alliance(pool: &PgPool, alliance_id: Uuid) -> ApiResult<Vec<AllianceInvitationResponse>> {
    Ok(alliance_social_repository::pending_of_alliance(pool, alliance_id).await?)
}

/// ponytail: Python counts without a lock, so two concurrent acceptances can pass its cap.
async fn assert_can_become_visitor(transaction: &mut PgConnection, alliance_id: Uuid, game_account_id: Uuid) -> ApiResult<()> {
    alliance_repository::lock(&mut *transaction, alliance_id).await?;
    if alliance_social_repository::is_visitor(&mut *transaction, alliance_id, game_account_id).await? {
        return Err(conflict("This game account is already visiting this alliance"));
    }
    let count = alliance_social_repository::visitor_count(transaction, alliance_id).await?;
    if count >= MAX_VISITORS_PER_ALLIANCE {
        return Err(conflict(format!(
            "This alliance already has {MAX_VISITORS_PER_ALLIANCE} visitors (maximum reached)"
        )));
    }
    Ok(())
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
    let inviter = game_account_service::live_accounts(pool, inviter_user_id)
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
    let pending = alliance_social_repository::has_pending(&mut *transaction, alliance_id, game_account_id, kind).await?;
    if pending {
        return Err(conflict("A pending invitation already exists for this game account in this alliance"));
    }
    let inviter = inviter.ok_or_else(|| forbidden("You don't have a game account in this alliance"))?;
    let id = Uuid::now_v7();
    alliance_social_repository::insert_invitation(&mut *transaction, id, alliance_id, game_account_id, inviter.id, kind).await?;
    transaction.commit().await?;
    Ok(invitation(pool, id).await?)
}

async fn pending(pool: &PgPool, id: Uuid) -> ApiResult<PendingInvitation> {
    let invitation = alliance_social_repository::find_invitation(pool, id)
        .await?
        .ok_or_else(|| not_found("Invitation not found"))?;
    if invitation.status != InvitationStatus::Pending {
        return Err(bad_request("This invitation is no longer pending"));
    }
    Ok(invitation)
}

async fn pending_for_user(pool: &PgPool, id: Uuid, user_id: Uuid) -> ApiResult<PendingInvitation> {
    let invitation = pending(pool, id).await?;
    let mine = game_account_service::live_accounts(pool, user_id).await?;
    if !mine.iter().any(|a| a.id == invitation.game_account_id) {
        return Err(forbidden("This invitation is not for your game account"));
    }
    Ok(invitation)
}

async fn respond(transaction: &mut PgConnection, id: Uuid, status: InvitationStatus) -> sqlx::Result<()> {
    alliance_social_repository::respond(&mut *transaction, id, status).await?;
    Ok(())
}

pub async fn accept(pool: &PgPool, id: Uuid, user_id: Uuid) -> ApiResult<AllianceInvitationResponse> {
    let invitation = pending_for_user(pool, id, user_id).await?;
    if invitation.kind == InvitationType::Visitor {
        let mut transaction = pool.begin().await?;
        assert_can_become_visitor(&mut transaction, invitation.alliance_id, invitation.game_account_id).await?;
        alliance_social_repository::insert_visitor(&mut *transaction, invitation.alliance_id, invitation.game_account_id).await?;
        respond(&mut transaction, id, InvitationStatus::Accepted).await?;
        transaction.commit().await?;
        return Ok(self::invitation(pool, id).await?);
    }
    let account = game_account_service::find(pool, invitation.game_account_id, true)
        .await?
        .ok_or_else(|| not_found("Game account not found"))?;
    assert_not_in_alliance(&account)?;
    let mut transaction = pool.begin().await?;
    assert_room_for_member(&mut transaction, invitation.alliance_id).await?;
    // ponytail: Python commits the visitor removal on its own, before the rest of the acceptance.
    alliance_social_repository::delete_visits(&mut *transaction, invitation.alliance_id, invitation.game_account_id).await?;
    alliance_social_repository::join_alliance(&mut *transaction, invitation.game_account_id, invitation.alliance_id).await?;
    alliance_social_repository::decline_other_member_invitations(&mut *transaction, invitation.game_account_id, id).await?;
    respond(&mut transaction, id, InvitationStatus::Accepted).await?;
    transaction.commit().await?;
    Ok(self::invitation(pool, id).await?)
}

pub async fn decline(pool: &PgPool, id: Uuid, user_id: Uuid) -> ApiResult<AllianceInvitationResponse> {
    pending_for_user(pool, id, user_id).await?;
    let mut transaction = pool.begin().await?;
    respond(&mut transaction, id, InvitationStatus::Declined).await?;
    transaction.commit().await?;
    Ok(invitation(pool, id).await?)
}

pub async fn cancel(pool: &PgPool, id: Uuid, alliance_id: Uuid) -> ApiResult<()> {
    let invitation = pending(pool, id).await?;
    if invitation.alliance_id != alliance_id {
        return Err(forbidden("This invitation does not belong to this alliance"));
    }
    alliance_social_repository::delete_invitation(pool, invitation.id).await?;
    Ok(())
}

pub async fn visitors(pool: &PgPool, alliance_id: Uuid) -> ApiResult<Vec<AllianceVisitorResponse>> {
    Ok(alliance_social_repository::visitors(pool, alliance_id).await?)
}

pub async fn remove_visitor(pool: &PgPool, alliance_id: Uuid, game_account_id: Uuid) -> ApiResult<()> {
    let deleted = alliance_social_repository::delete_one_visit(pool, alliance_id, game_account_id).await?;
    if !deleted {
        return Err(not_found("This game account is not visiting this alliance"));
    }
    Ok(())
}

pub use crate::dto::alliance_dto::RosterFilters;


/// Every matching champion instance of the alliance, by champion name.
pub async fn roster(pool: &PgPool, alliance_id: Uuid, filters: &RosterFilters) -> ApiResult<Vec<AllianceRosterEntryResponse>> {
    let saga = roster_service::current_saga(pool).await?;
    let mut rows = alliance_social_repository::roster(pool, alliance_id, filters, &saga).await?;
    for row in &mut rows {
        let (is_saga_attacker, is_saga_defender) = saga.get(&row.champion_id).copied().unwrap_or_default();
        row.is_saga_attacker = is_saga_attacker;
        row.is_saga_defender = is_saga_defender;
    }
    Ok(rows)
}
