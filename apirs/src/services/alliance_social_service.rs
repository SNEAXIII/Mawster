//! Invitations, visitors and the alliance-wide roster.



use sqlx::PgPool;
use uuid::Uuid;

use crate::dto::alliance_dto::{AllianceInvitationResponse, AllianceRosterEntryResponse, AllianceVisitorResponse};
use crate::enums::game::{InvitationStatus, InvitationType};
use crate::repositories::alliance_social_repository as repo;
use crate::services::alliance_service::{assert_not_in_alliance, assert_room_for_member};
use crate::services::{game_account_service, roster_service};
use crate::shared::error::{ApiResult, bad_request, conflict, forbidden, not_found};

pub const MAX_VISITORS_PER_ALLIANCE: i64 = 10;


async fn invitation(pool: &PgPool, id: Uuid) -> sqlx::Result<AllianceInvitationResponse> {
    repo::invitation(pool, id).await
}

pub async fn for_user(pool: &PgPool, user_id: Uuid) -> ApiResult<Vec<AllianceInvitationResponse>> {
    Ok(repo::pending_for_user(pool, user_id).await?)
}

/// `get_invitations_for_user` narrowed to one of the user's accounts.
pub async fn for_player(pool: &PgPool, user_id: Uuid, game_account_id: Uuid) -> ApiResult<Vec<AllianceInvitationResponse>> {
    Ok(repo::pending_for_account(pool, user_id, game_account_id).await?)
}

pub async fn for_alliance(pool: &PgPool, alliance_id: Uuid) -> ApiResult<Vec<AllianceInvitationResponse>> {
    Ok(repo::pending_of_alliance(pool, alliance_id).await?)
}

async fn is_visitor(pool: &PgPool, alliance_id: Uuid, game_account_id: Uuid) -> sqlx::Result<bool> {
    repo::is_visitor(pool, alliance_id, game_account_id).await
}

async fn assert_can_become_visitor(pool: &PgPool, alliance_id: Uuid, game_account_id: Uuid) -> ApiResult<()> {
    if is_visitor(pool, alliance_id, game_account_id).await? {
        return Err(conflict("This game account is already visiting this alliance"));
    }
    let count = repo::visitor_count(pool, alliance_id).await?;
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
    let mut tx = pool.begin().await?;
    if kind == InvitationType::Member {
        assert_not_in_alliance(&account)?;
        assert_room_for_member(&mut tx, alliance_id).await?;
    } else {
        assert_can_become_visitor(pool, alliance_id, game_account_id).await?;
    }
    let pending = repo::has_pending(&mut *tx, alliance_id, game_account_id, kind).await?;
    if pending {
        return Err(conflict("A pending invitation already exists for this game account in this alliance"));
    }
    let inviter = game_account_service::live_accounts(pool, inviter_user_id)
        .await?
        .into_iter()
        .find(|a| a.alliance_id == Some(alliance_id))
        .ok_or_else(|| forbidden("You don't have a game account in this alliance"))?;
    let id = Uuid::now_v7();
    repo::insert_invitation(&mut *tx, id, alliance_id, game_account_id, inviter.id, kind).await?;
    tx.commit().await?;
    Ok(invitation(pool, id).await?)
}

use crate::repositories::alliance_social_repository::PendingInvitation as Pending;

async fn pending(pool: &PgPool, id: Uuid) -> ApiResult<Pending> {
    let invitation = repo::find_invitation(pool, id)
        .await?
        .ok_or_else(|| not_found("Invitation not found"))?;
    if invitation.status != InvitationStatus::Pending {
        return Err(bad_request("This invitation is no longer pending"));
    }
    Ok(invitation)
}

async fn pending_for_user(pool: &PgPool, id: Uuid, user_id: Uuid) -> ApiResult<Pending> {
    let invitation = pending(pool, id).await?;
    let mine = game_account_service::live_accounts(pool, user_id).await?;
    if !mine.iter().any(|a| a.id == invitation.game_account_id) {
        return Err(forbidden("This invitation is not for your game account"));
    }
    Ok(invitation)
}

async fn respond(tx: &mut sqlx::PgConnection, id: Uuid, status: InvitationStatus) -> sqlx::Result<()> {
    repo::respond(&mut *tx, id, status).await?;
    Ok(())
}

pub async fn accept(pool: &PgPool, id: Uuid, user_id: Uuid) -> ApiResult<AllianceInvitationResponse> {
    let invitation = pending_for_user(pool, id, user_id).await?;
    if invitation.kind == InvitationType::Visitor {
        assert_can_become_visitor(pool, invitation.alliance_id, invitation.game_account_id).await?;
        let mut tx = pool.begin().await?;
        repo::insert_visitor(&mut *tx, invitation.alliance_id, invitation.game_account_id).await?;
        respond(&mut tx, id, InvitationStatus::Accepted).await?;
        tx.commit().await?;
        return Ok(self::invitation(pool, id).await?);
    }
    let account = game_account_service::find(pool, invitation.game_account_id, true)
        .await?
        .ok_or_else(|| not_found("Game account not found"))?;
    assert_not_in_alliance(&account)?;
    let mut tx = pool.begin().await?;
    assert_room_for_member(&mut tx, invitation.alliance_id).await?;
    // ponytail: Python commits the visitor removal on its own, before the rest of the acceptance.
    repo::delete_visits(&mut *tx, invitation.alliance_id, invitation.game_account_id).await?;
    repo::join_alliance(&mut *tx, invitation.game_account_id, invitation.alliance_id).await?;
    repo::decline_other_member_invitations(&mut *tx, invitation.game_account_id, id).await?;
    respond(&mut tx, id, InvitationStatus::Accepted).await?;
    tx.commit().await?;
    Ok(self::invitation(pool, id).await?)
}

pub async fn decline(pool: &PgPool, id: Uuid, user_id: Uuid) -> ApiResult<AllianceInvitationResponse> {
    pending_for_user(pool, id, user_id).await?;
    let mut tx = pool.begin().await?;
    respond(&mut tx, id, InvitationStatus::Declined).await?;
    tx.commit().await?;
    Ok(invitation(pool, id).await?)
}

pub async fn cancel(pool: &PgPool, id: Uuid, alliance_id: Uuid) -> ApiResult<()> {
    let invitation = pending(pool, id).await?;
    if invitation.alliance_id != alliance_id {
        return Err(forbidden("This invitation does not belong to this alliance"));
    }
    repo::delete_invitation(pool, invitation.id).await?;
    Ok(())
}

pub async fn visitors(pool: &PgPool, alliance_id: Uuid) -> ApiResult<Vec<AllianceVisitorResponse>> {
    Ok(repo::visitors(pool, alliance_id).await?)
}

pub async fn remove_visitor(pool: &PgPool, alliance_id: Uuid, game_account_id: Uuid) -> ApiResult<()> {
    let deleted = repo::delete_one_visit(pool, alliance_id, game_account_id).await?;
    if !deleted {
        return Err(not_found("This game account is not visiting this alliance"));
    }
    Ok(())
}

pub use crate::dto::alliance_dto::RosterFilters;


/// Every matching champion instance of the alliance, by champion name.
pub async fn roster(pool: &PgPool, alliance_id: Uuid, f: &RosterFilters) -> ApiResult<Vec<AllianceRosterEntryResponse>> {
    let saga = roster_service::current_saga(pool).await?;
    let mut rows = repo::roster(pool, alliance_id, f, &saga).await?;
    for row in &mut rows {
        let (a, d) = saga.get(&row.champion_id).copied().unwrap_or_default();
        row.is_saga_attacker = a;
        row.is_saga_defender = d;
    }
    Ok(rows)
}
