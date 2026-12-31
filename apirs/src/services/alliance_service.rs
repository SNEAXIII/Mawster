//! Alliances: the core, members and ranks (`AllianceService`).

use std::collections::{BTreeMap, HashMap, HashSet};

use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use crate::dto::alliance_dto::{
    AllianceListingResponse, AllianceMemberResponse, AllianceMyRolesResponse,
    AllianceOfficerResponse, AllianceResponse, AllianceRoleEntry, InvitableAccountResponse,
};
use crate::dto::game_account_dto::GameAccountResponse;
use crate::models::game_account_model::GameAccount;
use crate::repositories::alliance_repository;
use crate::repositories::game_account_repository;
use crate::services::access_service::{self, ALLIANCE_NOT_FOUND, OWNER_OR_OFFICER_REQUIRED};
use crate::services::game_account_service;
use crate::shared::error::{ApiResult, bad_request, conflict, forbidden, not_found};

pub const MAX_MEMBERS_PER_GROUP: i64 = 10;
pub const MAX_MEMBERS_PER_ALLIANCE: i64 = 30;
pub const GAME_ACCOUNT_NOT_MEMBER_OF_ALLIANCE: &str =
    "Game account is not a member of this alliance";

pub use crate::models::alliance_model::Alliance;

pub async fn find_row(
    pool: &PgPool,
    id: Uuid,
    include_deleted: bool,
) -> sqlx::Result<Option<Alliance>> {
    let row = alliance_repository::find(pool, id).await?;
    Ok(row.filter(|a| include_deleted || a.deleted_at.is_none()))
}

/// The live alliance or 404.
pub async fn get_live(pool: &PgPool, id: Uuid) -> ApiResult<Alliance> {
    find_row(pool, id, false)
        .await?
        .ok_or_else(|| not_found(ALLIANCE_NOT_FOUND))
}

/// Live alliances with owner, members, officers and strategists, in heap order.
pub async fn load_many(pool: &PgPool, ids: &[Uuid]) -> sqlx::Result<Vec<AllianceResponse>> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let alliances = alliance_repository::live_many(pool, ids).await?;
    let ids: Vec<Uuid> = alliances.iter().map(|a| a.id).collect();
    let members = alliance_repository::members_of(pool, &ids).await?;
    let officers = alliance_repository::officers_of(pool, &ids).await?;
    let strategists = alliance_repository::strategists_of(pool, &ids).await?;
    let owner_ids: Vec<Uuid> = alliances.iter().map(|a| a.owner_id).collect();
    let owners: HashMap<Uuid, String> = alliance_repository::pseudos(pool, &owner_ids)
        .await?
        .into_iter()
        .map(|p| (p.id, p.game_pseudo))
        .collect();

    Ok(alliances
        .into_iter()
        .map(|alliance| {
            let officer_rows: Vec<AllianceOfficerResponse> = officers
                .iter()
                .filter(|o| o.alliance_id == alliance.id)
                .map(|o| o.officer.clone())
                .collect();
            let officer_ids: HashSet<Uuid> =
                officer_rows.iter().map(|o| o.game_account_id).collect();
            let strategist_ids: HashSet<Uuid> = strategists
                .iter()
                .filter(|s| s.alliance_id == alliance.id)
                .map(|s| s.game_account_id)
                .collect();
            let member_rows: Vec<AllianceMemberResponse> = members
                .iter()
                .filter(|m| m.alliance_id == alliance.id)
                .map(|m| AllianceMemberResponse {
                    id: m.id,
                    game_pseudo: m.game_pseudo.clone(),
                    alliance_group: m.alliance_group,
                    is_owner: m.id == alliance.owner_id,
                    is_officer: officer_ids.contains(&m.id),
                    is_strategist: strategist_ids.contains(&m.id),
                })
                .collect();
            AllianceResponse {
                public: AllianceListingResponse {
                    id: alliance.id,
                    name: alliance.name,
                    tag: alliance.tag,
                    created_at: alliance.created_at,
                    elo: alliance.elo,
                    tier: alliance.tier,
                    member_count: member_rows.len(),
                },
                owner_id: alliance.owner_id,
                owner_pseudo: owners.get(&alliance.owner_id).cloned().unwrap_or_default(),
                officers: officer_rows,
                members: member_rows,
            }
        })
        .collect())
}

pub async fn load(pool: &PgPool, id: Uuid) -> sqlx::Result<Option<AllianceResponse>> {
    Ok(load_many(pool, &[id]).await?.into_iter().next())
}

pub async fn load_or_404(pool: &PgPool, id: Uuid) -> ApiResult<AllianceResponse> {
    load(pool, id)
        .await?
        .ok_or_else(|| not_found(ALLIANCE_NOT_FOUND))
}

pub async fn create(
    pool: &PgPool,
    name: &str,
    tag: &str,
    owner_id: Uuid,
    user_id: Uuid,
) -> ApiResult<AllianceResponse> {
    let owner = game_account_service::find(pool, owner_id, false)
        .await?
        .ok_or_else(|| not_found("Owner game account not found"))?;
    if owner.user_id != user_id {
        return Err(forbidden("This game account does not belong to you"));
    }
    assert_not_in_alliance(&owner)?;
    let id = Uuid::now_v7();
    let mut transaction = pool.begin().await?;
    alliance_repository::insert(&mut *transaction, id, name, tag, owner_id).await?;
    alliance_repository::set_member_alliance(&mut *transaction, owner_id, id).await?;
    transaction.commit().await?;
    load_or_404(pool, id).await
}

pub fn assert_not_in_alliance(account: &GameAccount) -> ApiResult<()> {
    if account.alliance_id.is_some() {
        return Err(conflict("This game account is already in an alliance"));
    }
    Ok(())
}

pub async fn list_all(pool: &PgPool) -> ApiResult<Vec<AllianceListingResponse>> {
    let ids = alliance_repository::live_ids(pool).await?;
    Ok(load_many(pool, &ids)
        .await?
        .into_iter()
        .map(|a| a.public)
        .collect())
}

pub async fn mine(pool: &PgPool, user_id: Uuid) -> ApiResult<Vec<AllianceResponse>> {
    Ok(load_many(
        pool,
        &alliance_repository::member_alliance_ids(pool, user_id).await?,
    )
    .await?)
}

pub async fn my_visited(pool: &PgPool, user_id: Uuid) -> ApiResult<Vec<AllianceResponse>> {
    Ok(load_many(
        pool,
        &alliance_repository::visited_alliance_ids(pool, user_id).await?,
    )
    .await?)
}

/// Member alliances first, then visited ones, by name inside each group.
pub async fn accessible(pool: &PgPool, user_id: Uuid) -> ApiResult<Vec<AllianceResponse>> {
    let members = alliance_repository::member_alliance_ids(pool, user_id).await?;
    let mut ids = members.clone();
    ids.extend(alliance_repository::visited_alliance_ids(pool, user_id).await?);
    let mut alliances = load_many(pool, &ids).await?;
    alliances.sort_by(|a, b| {
        (!members.contains(&a.public.id), &a.public.name)
            .cmp(&(!members.contains(&b.public.id), &b.public.name))
    });
    Ok(alliances)
}

pub async fn my_roles(pool: &PgPool, user_id: Uuid) -> ApiResult<AllianceMyRolesResponse> {
    let accounts = game_account_repository::live_of_user(pool, user_id).await?;
    let account_ids: HashSet<Uuid> = accounts.iter().map(|a| a.id).collect();
    let my_account_ids = accounts.iter().map(|a| a.id.to_string()).collect();
    let alliance_ids: Vec<Uuid> = accounts.iter().filter_map(|a| a.alliance_id).collect();
    let mut roles = BTreeMap::new();
    let mut roles_by_account = BTreeMap::new();
    if alliance_ids.is_empty() {
        return Ok(AllianceMyRolesResponse {
            roles,
            roles_by_account,
            my_account_ids,
        });
    }
    let alliances = alliance_repository::live_owners(pool, &alliance_ids).await?;
    let officers: Vec<(Uuid, Uuid)> = alliance_repository::officers_of(pool, &alliance_ids)
        .await?
        .into_iter()
        .map(|o| (o.alliance_id, o.officer.game_account_id))
        .collect();
    let strategists = alliance_repository::strategists_of(pool, &alliance_ids).await?;
    let role = |alliance: Uuid, owner: Uuid, ids: &HashSet<Uuid>| {
        let is_owner = ids.contains(&owner);
        let is_officer = officers
            .iter()
            .any(|(a, g)| *a == alliance && ids.contains(g));
        let is_strategist = strategists
            .iter()
            .any(|s| s.alliance_id == alliance && ids.contains(&s.game_account_id));
        AllianceRoleEntry {
            is_owner,
            is_officer,
            can_manage: is_owner || is_officer,
            is_strategist,
            can_place: is_owner || is_officer || is_strategist,
        }
    };
    for alliance in &alliances {
        roles.insert(
            alliance.id.to_string(),
            role(alliance.id, alliance.owner_id, &account_ids),
        );
    }
    for account in &accounts {
        if let Some(alliance) = alliances.iter().find(|a| Some(a.id) == account.alliance_id) {
            roles_by_account.insert(
                account.id.to_string(),
                role(alliance.id, alliance.owner_id, &HashSet::from([account.id])),
            );
        }
    }
    Ok(AllianceMyRolesResponse {
        roles,
        roles_by_account,
        my_account_ids,
    })
}

pub async fn update_name_tag(
    pool: &PgPool,
    id: Uuid,
    name: &str,
    tag: &str,
) -> ApiResult<AllianceResponse> {
    alliance_repository::set_name_tag(pool, id, name, tag).await?;
    load_or_404(pool, id).await
}

pub async fn update_elo(pool: &PgPool, id: Uuid, elo: i32) -> ApiResult<AllianceResponse> {
    alliance_repository::set_elo(pool, id, elo).await?;
    load_or_404(pool, id).await
}

pub async fn update_tier(pool: &PgPool, id: Uuid, tier: i32) -> ApiResult<AllianceResponse> {
    alliance_repository::set_tier(pool, id, tier).await?;
    load_or_404(pool, id).await
}

/// Soft delete, the owner alone left; ranks, visitors and pending invitations go with it.
pub async fn delete(pool: &PgPool, alliance: &Alliance, confirmation: &str) -> ApiResult<()> {
    if confirmation.trim() != alliance.name {
        return Err(bad_request(
            "The confirmation name does not match the alliance name",
        ));
    }
    let others = alliance_repository::members_besides(pool, alliance.id, alliance.owner_id).await?;
    if others > 0 {
        return Err(conflict(
            "The alliance still has other members: remove them all before deleting it",
        ));
    }
    let mut transaction = pool.begin().await?;
    alliance_repository::soft_delete(&mut transaction, alliance.id).await?;
    transaction.commit().await?;
    Ok(())
}

/// 409 once the alliance is full; locks the alliance row until the transaction ends.
pub async fn assert_room_for_member(
    transaction: &mut PgConnection,
    alliance_id: Uuid,
) -> ApiResult<()> {
    let count = alliance_repository::lock_and_count_members(&mut *transaction, alliance_id).await?;
    if count >= MAX_MEMBERS_PER_ALLIANCE {
        return Err(conflict(format!(
            "This alliance already has {MAX_MEMBERS_PER_ALLIANCE} members (maximum reached)"
        )));
    }
    Ok(())
}

/// Leaving is always allowed; the owner removes anyone; an officer removes plain members.
pub async fn guard_can_remove_member(
    pool: &PgPool,
    alliance: &Alliance,
    user_id: Uuid,
    target: Uuid,
) -> ApiResult<()> {
    let mine: HashSet<Uuid> = game_account_repository::live_of_user(pool, user_id)
        .await?
        .iter()
        .map(|a| a.id)
        .collect();
    if mine.contains(&target) || mine.contains(&alliance.owner_id) {
        return Ok(());
    }
    let officers: HashSet<Uuid> = alliance_repository::officers(pool, alliance.id)
        .await?
        .into_iter()
        .collect();
    if mine.is_disjoint(&officers) {
        return Err(access_service::rank_refusal(
            pool,
            alliance.id,
            user_id,
            OWNER_OR_OFFICER_REQUIRED,
        )
        .await);
    }
    if officers.contains(&target) {
        return Err(forbidden("An officer cannot remove another officer"));
    }
    Ok(())
}

pub async fn member_of(
    pool: &PgPool,
    game_account_id: Uuid,
    alliance_id: Uuid,
) -> ApiResult<GameAccount> {
    game_account_service::find(pool, game_account_id, true)
        .await?
        .filter(|a| a.alliance_id == Some(alliance_id))
        .ok_or_else(|| not_found(GAME_ACCOUNT_NOT_MEMBER_OF_ALLIANCE))
}

pub async fn remove_member(
    pool: &PgPool,
    alliance_id: Uuid,
    game_account_id: Uuid,
) -> ApiResult<AllianceResponse> {
    let alliance = get_live(pool, alliance_id).await?;
    if alliance.owner_id == game_account_id {
        return Err(bad_request("Cannot remove the owner from the alliance"));
    }
    member_of(pool, game_account_id, alliance_id).await?;
    let mut transaction = pool.begin().await?;
    alliance_repository::drop_ranks(&mut transaction, alliance_id, game_account_id).await?;
    alliance_repository::release_member(&mut transaction, alliance_id, game_account_id).await?;
    // The rank-ups the alliance was waiting on: nobody could even cancel them any more.
    alliance_repository::drop_pending_upgrades(&mut *transaction, game_account_id).await?;
    alliance_repository::leave(&mut *transaction, game_account_id).await?;
    transaction.commit().await?;
    load_or_404(pool, alliance_id).await
}

// ponytail: Python answers add/remove officer from the identity map, possibly with the officers
// list as it was before the change; apirs answers the fresh state.
pub async fn add_officer(
    pool: &PgPool,
    alliance_id: Uuid,
    game_account_id: Uuid,
) -> ApiResult<AllianceResponse> {
    let account = game_account_service::find(pool, game_account_id, true)
        .await?
        .ok_or_else(|| not_found("Game account not found"))?;
    if account.alliance_id != Some(alliance_id) {
        return Err(bad_request(
            "Game account must be a member of the alliance to become an officer",
        ));
    }
    if alliance_repository::is_officer(pool, alliance_id, game_account_id).await? {
        return Err(conflict(
            "Game account is already an officer of this alliance",
        ));
    }
    let mut transaction = pool.begin().await?;
    alliance_repository::delete_strategist(&mut *transaction, alliance_id, game_account_id).await?;
    alliance_repository::insert_officer(&mut *transaction, alliance_id, game_account_id).await?;
    transaction.commit().await?;
    load_or_404(pool, alliance_id).await
}

pub async fn remove_officer(
    pool: &PgPool,
    alliance_id: Uuid,
    game_account_id: Uuid,
) -> ApiResult<AllianceResponse> {
    if !alliance_repository::delete_one_officer(pool, alliance_id, game_account_id).await? {
        return Err(not_found(
            "This game account is not an officer of this alliance",
        ));
    }
    load_or_404(pool, alliance_id).await
}

pub async fn add_strategist(
    pool: &PgPool,
    alliance_id: Uuid,
    game_account_id: Uuid,
) -> ApiResult<AllianceResponse> {
    let account = game_account_service::find(pool, game_account_id, true)
        .await?
        .ok_or_else(|| not_found("Game account not found"))?;
    if account.alliance_id != Some(alliance_id) {
        return Err(bad_request(
            "Game account must be a member of the alliance to become a strategist",
        ));
    }
    if alliance_repository::is_officer(pool, alliance_id, game_account_id).await? {
        return Err(conflict("An officer already outranks a strategist"));
    }
    if alliance_repository::is_strategist(pool, alliance_id, game_account_id).await? {
        return Err(conflict(
            "Game account is already a strategist of this alliance",
        ));
    }
    alliance_repository::insert_strategist(pool, alliance_id, game_account_id).await?;
    load_or_404(pool, alliance_id).await
}

pub async fn remove_strategist(
    pool: &PgPool,
    alliance_id: Uuid,
    game_account_id: Uuid,
) -> ApiResult<AllianceResponse> {
    if !alliance_repository::delete_one_strategist(pool, alliance_id, game_account_id).await? {
        return Err(not_found(
            "This game account is not a strategist of this alliance",
        ));
    }
    load_or_404(pool, alliance_id).await
}

/// The target officer becomes the owner; the former owner becomes an officer.
pub async fn transfer_ownership(
    pool: &PgPool,
    alliance_id: Uuid,
    new_owner: Uuid,
) -> ApiResult<AllianceResponse> {
    let alliance = find_row(pool, alliance_id, true)
        .await?
        .ok_or_else(|| not_found(ALLIANCE_NOT_FOUND))?;
    let officer_row = alliance_repository::officer_row(pool, alliance_id, new_owner).await?;
    let Some(officer_row) = officer_row else {
        return Err(forbidden(
            "This game account is not an officer of this alliance",
        ));
    };
    let mut transaction = pool.begin().await?;
    alliance_repository::swap_owner(
        &mut transaction,
        alliance_id,
        officer_row,
        alliance.owner_id,
        new_owner,
    )
    .await?;
    transaction.commit().await?;
    load_or_404(pool, alliance_id).await
}

pub async fn set_member_group(
    pool: &PgPool,
    alliance_id: Uuid,
    game_account_id: Uuid,
    group: Option<i32>,
) -> ApiResult<AllianceResponse> {
    let account = member_of(pool, game_account_id, alliance_id).await?;
    if let Some(group) = group {
        if !(1..=3).contains(&group) {
            return Err(bad_request("Group must be 1, 2, 3 or null"));
        }
        let count =
            alliance_repository::group_size_besides(pool, alliance_id, group, game_account_id)
                .await?;
        if count >= MAX_MEMBERS_PER_GROUP {
            return Err(conflict(format!(
                "Group {group} already has {MAX_MEMBERS_PER_GROUP} members (maximum reached)"
            )));
        }
    }
    let mut transaction = pool.begin().await?;
    if group != account.alliance_group {
        alliance_repository::release_member(&mut transaction, alliance_id, game_account_id).await?;
    }
    alliance_repository::set_group(&mut *transaction, game_account_id, group).await?;
    transaction.commit().await?;
    load_or_404(pool, alliance_id).await
}

pub async fn eligible_owners(pool: &PgPool, user_id: Uuid) -> ApiResult<Vec<GameAccountResponse>> {
    let accounts = alliance_repository::accounts_without_alliance(pool, user_id).await?;
    Ok(accounts
        .into_iter()
        .map(|a| GameAccountResponse::new(a, None))
        .collect())
}

/// Every live account outside an alliance and without a pending invitation (of any alliance).
pub async fn eligible_members(pool: &PgPool) -> ApiResult<Vec<InvitableAccountResponse>> {
    Ok(alliance_repository::invitable_members(pool).await?)
}

pub async fn eligible_visitors(
    pool: &PgPool,
    alliance_id: Uuid,
) -> ApiResult<Vec<InvitableAccountResponse>> {
    Ok(alliance_repository::invitable_visitors(pool, alliance_id).await?)
}
