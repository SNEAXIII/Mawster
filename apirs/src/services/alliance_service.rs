//! Alliances: the core, members and ranks (`AllianceService`).

use std::collections::{BTreeMap, HashMap, HashSet};

use chrono::{DateTime, Utc};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use crate::dto::alliance_dto::{
    AllianceListingResponse, AllianceMemberResponse, AllianceMyRolesResponse, AllianceOfficerResponse,
    AllianceResponse, AllianceRoleEntry, InvitableAccountResponse,
};
use crate::dto::game_account_dto::GameAccountResponse;
use crate::models::game_account_model::GameAccount;
use crate::services::access_service::{self, ALLIANCE_NOT_FOUND, OWNER_OR_OFFICER_REQUIRED};
use crate::services::game_account_service;
use crate::shared::error::{ApiResult, bad_request, conflict, forbidden, not_found};

pub const MAX_MEMBERS_PER_GROUP: i64 = 10;
pub const MAX_MEMBERS_PER_ALLIANCE: i64 = 30;
pub const GAME_ACCOUNT_NOT_MEMBER_OF_ALLIANCE: &str = "Game account is not a member of this alliance";

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct Alliance {
    pub id: Uuid,
    pub name: String,
    pub tag: String,
    pub owner_id: Uuid,
    pub elo: i32,
    pub tier: i32,
    pub created_at: DateTime<Utc>,
    pub deleted_at: Option<DateTime<Utc>>,
}

pub async fn find_row(pool: &PgPool, id: Uuid, include_deleted: bool) -> sqlx::Result<Option<Alliance>> {
    let row: Option<Alliance> = sqlx::query_as(
        "SELECT id, name, tag, owner_id, elo, tier, created_at, deleted_at FROM alliance WHERE id = $1",
    )
    .bind(id)
    .fetch_optional(pool)
    .await?;
    Ok(row.filter(|a| include_deleted || a.deleted_at.is_none()))
}

/// The live alliance or 404.
pub async fn require_live(pool: &PgPool, id: Uuid) -> ApiResult<Alliance> {
    find_row(pool, id, false).await?.ok_or_else(|| not_found(ALLIANCE_NOT_FOUND))
}

/// Live alliances with owner, members, officers and strategists, in heap order.
pub async fn load_many(pool: &PgPool, ids: &[Uuid]) -> sqlx::Result<Vec<AllianceResponse>> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let alliances: Vec<Alliance> = sqlx::query_as(
        "SELECT id, name, tag, owner_id, elo, tier, created_at, deleted_at FROM alliance \
         WHERE id = ANY($1) AND deleted_at IS NULL ORDER BY ctid",
    )
    .bind(ids)
    .fetch_all(pool)
    .await?;
    let ids: Vec<Uuid> = alliances.iter().map(|a| a.id).collect();
    let members: Vec<(Uuid, Uuid, String, Option<i32>)> = sqlx::query_as(
        "SELECT alliance_id, id, game_pseudo, alliance_group FROM game_account WHERE alliance_id = ANY($1) ORDER BY ctid",
    )
    .bind(&ids)
    .fetch_all(pool)
    .await?;
    #[derive(sqlx::FromRow)]
    struct Officer {
        alliance_id: Uuid,
        #[sqlx(flatten)]
        officer: AllianceOfficerResponse,
    }
    let officers: Vec<Officer> = sqlx::query_as(
        "SELECT o.alliance_id, o.game_account_id, g.game_pseudo, o.id, o.assigned_at FROM alliance_officer o \
         JOIN game_account g ON g.id = o.game_account_id WHERE o.alliance_id = ANY($1) ORDER BY o.ctid",
    )
    .bind(&ids)
    .fetch_all(pool)
    .await?;
    let strategists: Vec<(Uuid, Uuid)> = sqlx::query_as(
        "SELECT alliance_id, game_account_id FROM alliance_strategist WHERE alliance_id = ANY($1)",
    )
    .bind(&ids)
    .fetch_all(pool)
    .await?;
    let owners: HashMap<Uuid, String> = sqlx::query_as::<_, (Uuid, String)>(
        "SELECT id, game_pseudo FROM game_account WHERE id = ANY($1)",
    )
    .bind(alliances.iter().map(|a| a.owner_id).collect::<Vec<_>>())
    .fetch_all(pool)
    .await?
    .into_iter()
    .collect();

    Ok(alliances
        .into_iter()
        .map(|alliance| {
            let officer_rows: Vec<AllianceOfficerResponse> = officers
                .iter()
                .filter(|o| o.alliance_id == alliance.id)
                .map(|o| o.officer.clone())
                .collect();
            let officer_ids: HashSet<Uuid> = officer_rows.iter().map(|o| o.game_account_id).collect();
            let strategist_ids: HashSet<Uuid> = strategists
                .iter()
                .filter(|(a, _)| *a == alliance.id)
                .map(|(_, g)| *g)
                .collect();
            let member_rows: Vec<AllianceMemberResponse> = members
                .iter()
                .filter(|(a, ..)| *a == alliance.id)
                .map(|(_, id, pseudo, group)| AllianceMemberResponse {
                    id: *id,
                    game_pseudo: pseudo.clone(),
                    alliance_group: *group,
                    is_owner: *id == alliance.owner_id,
                    is_officer: officer_ids.contains(id),
                    is_strategist: strategist_ids.contains(id),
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
    load(pool, id).await?.ok_or_else(|| not_found(ALLIANCE_NOT_FOUND))
}

pub async fn create(pool: &PgPool, name: &str, tag: &str, owner_id: Uuid, user_id: Uuid) -> ApiResult<AllianceResponse> {
    let owner = game_account_service::find(pool, owner_id, false)
        .await?
        .ok_or_else(|| not_found("Owner game account not found"))?;
    if owner.user_id != user_id {
        return Err(forbidden("This game account does not belong to you"));
    }
    assert_not_in_alliance(&owner)?;
    let id = Uuid::now_v7();
    let mut tx = pool.begin().await?;
    sqlx::query("INSERT INTO alliance (id, created_at, name, tag, owner_id, elo, tier) VALUES ($1, now(), $2, $3, $4, 0, 20)")
        .bind(id)
        .bind(name)
        .bind(tag)
        .bind(owner_id)
        .execute(&mut *tx)
        .await?;
    sqlx::query("UPDATE game_account SET alliance_id = $2 WHERE id = $1")
        .bind(owner_id)
        .bind(id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    load_or_404(pool, id).await
}

pub fn assert_not_in_alliance(account: &GameAccount) -> ApiResult<()> {
    if account.alliance_id.is_some() {
        return Err(conflict("This game account is already in an alliance"));
    }
    Ok(())
}

pub async fn list_all(pool: &PgPool) -> ApiResult<Vec<AllianceListingResponse>> {
    let ids: Vec<Uuid> = sqlx::query_scalar("SELECT id FROM alliance WHERE deleted_at IS NULL ORDER BY ctid")
        .fetch_all(pool)
        .await?;
    Ok(load_many(pool, &ids).await?.into_iter().map(|a| a.public).collect())
}

/// Alliances of any account of the user, deleted accounts included (as Python).
async fn member_alliance_ids(pool: &PgPool, user_id: Uuid) -> sqlx::Result<Vec<Uuid>> {
    sqlx::query_scalar("SELECT DISTINCT alliance_id FROM game_account WHERE user_id = $1 AND alliance_id IS NOT NULL")
        .bind(user_id)
        .fetch_all(pool)
        .await
}

async fn visited_alliance_ids(pool: &PgPool, user_id: Uuid) -> sqlx::Result<Vec<Uuid>> {
    sqlx::query_scalar(
        "SELECT DISTINCT v.alliance_id FROM alliance_visitor v JOIN game_account g ON g.id = v.game_account_id \
         WHERE g.user_id = $1 AND g.deleted_at IS NULL",
    )
    .bind(user_id)
    .fetch_all(pool)
    .await
}

pub async fn mine(pool: &PgPool, user_id: Uuid) -> ApiResult<Vec<AllianceResponse>> {
    Ok(load_many(pool, &member_alliance_ids(pool, user_id).await?).await?)
}

pub async fn my_visited(pool: &PgPool, user_id: Uuid) -> ApiResult<Vec<AllianceResponse>> {
    Ok(load_many(pool, &visited_alliance_ids(pool, user_id).await?).await?)
}

/// Member alliances first, then visited ones, by name inside each group.
pub async fn accessible(pool: &PgPool, user_id: Uuid) -> ApiResult<Vec<AllianceResponse>> {
    let members = member_alliance_ids(pool, user_id).await?;
    let mut ids = members.clone();
    ids.extend(visited_alliance_ids(pool, user_id).await?);
    let mut alliances = load_many(pool, &ids).await?;
    alliances.sort_by(|a, b| {
        (!members.contains(&a.public.id), &a.public.name).cmp(&(!members.contains(&b.public.id), &b.public.name))
    });
    Ok(alliances)
}

pub async fn my_roles(pool: &PgPool, user_id: Uuid) -> ApiResult<AllianceMyRolesResponse> {
    let accounts = game_account_service::live_accounts(pool, user_id).await?;
    let account_ids: HashSet<Uuid> = accounts.iter().map(|a| a.id).collect();
    let my_account_ids = accounts.iter().map(|a| a.id.to_string()).collect();
    let alliance_ids: Vec<Uuid> = accounts.iter().filter_map(|a| a.alliance_id).collect();
    let mut roles = BTreeMap::new();
    let mut roles_by_account = BTreeMap::new();
    if alliance_ids.is_empty() {
        return Ok(AllianceMyRolesResponse { roles, roles_by_account, my_account_ids });
    }
    let alliances: Vec<(Uuid, Uuid)> = sqlx::query_as("SELECT id, owner_id FROM alliance WHERE id = ANY($1) AND deleted_at IS NULL")
        .bind(&alliance_ids)
        .fetch_all(pool)
        .await?;
    let officers: Vec<(Uuid, Uuid)> = sqlx::query_as("SELECT alliance_id, game_account_id FROM alliance_officer WHERE alliance_id = ANY($1)")
        .bind(&alliance_ids)
        .fetch_all(pool)
        .await?;
    let strategists: Vec<(Uuid, Uuid)> = sqlx::query_as("SELECT alliance_id, game_account_id FROM alliance_strategist WHERE alliance_id = ANY($1)")
        .bind(&alliance_ids)
        .fetch_all(pool)
        .await?;
    let role = |alliance: Uuid, owner: Uuid, ids: &HashSet<Uuid>| {
        let is_owner = ids.contains(&owner);
        let is_officer = officers.iter().any(|(a, g)| *a == alliance && ids.contains(g));
        let is_strategist = strategists.iter().any(|(a, g)| *a == alliance && ids.contains(g));
        AllianceRoleEntry {
            is_owner,
            is_officer,
            can_manage: is_owner || is_officer,
            is_strategist,
            can_place: is_owner || is_officer || is_strategist,
        }
    };
    for (alliance, owner) in &alliances {
        roles.insert(alliance.to_string(), role(*alliance, *owner, &account_ids));
    }
    for account in &accounts {
        if let Some((alliance, owner)) = alliances.iter().find(|(a, _)| Some(*a) == account.alliance_id) {
            roles_by_account.insert(account.id.to_string(), role(*alliance, *owner, &HashSet::from([account.id])));
        }
    }
    Ok(AllianceMyRolesResponse { roles, roles_by_account, my_account_ids })
}

pub async fn update_name_tag(pool: &PgPool, id: Uuid, name: &str, tag: &str) -> ApiResult<AllianceResponse> {
    sqlx::query("UPDATE alliance SET name = $2, tag = $3 WHERE id = $1").bind(id).bind(name).bind(tag).execute(pool).await?;
    load_or_404(pool, id).await
}

pub async fn update_elo(pool: &PgPool, id: Uuid, elo: i32) -> ApiResult<AllianceResponse> {
    sqlx::query("UPDATE alliance SET elo = $2 WHERE id = $1").bind(id).bind(elo).execute(pool).await?;
    load_or_404(pool, id).await
}

pub async fn update_tier(pool: &PgPool, id: Uuid, tier: i32) -> ApiResult<AllianceResponse> {
    sqlx::query("UPDATE alliance SET tier = $2 WHERE id = $1").bind(id).bind(tier).execute(pool).await?;
    load_or_404(pool, id).await
}

/// Soft delete, the owner alone left; ranks, visitors and pending invitations go with it.
pub async fn delete(pool: &PgPool, alliance: &Alliance, confirmation: &str) -> ApiResult<()> {
    if confirmation.trim() != alliance.name {
        return Err(bad_request("The confirmation name does not match the alliance name"));
    }
    let others: i64 = sqlx::query_scalar("SELECT count(*) FROM game_account WHERE alliance_id = $1 AND id <> $2")
        .bind(alliance.id)
        .bind(alliance.owner_id)
        .fetch_one(pool)
        .await?;
    if others > 0 {
        return Err(conflict("The alliance still has other members: remove them all before deleting it"));
    }
    let mut tx = pool.begin().await?;
    sqlx::query("UPDATE game_account SET alliance_id = NULL, alliance_group = NULL WHERE alliance_id = $1")
        .bind(alliance.id)
        .execute(&mut *tx)
        .await?;
    sqlx::query("DELETE FROM alliance_officer WHERE alliance_id = $1").bind(alliance.id).execute(&mut *tx).await?;
    sqlx::query("DELETE FROM alliance_strategist WHERE alliance_id = $1").bind(alliance.id).execute(&mut *tx).await?;
    // Visitors are not members: an "owner only" alliance can still have some.
    sqlx::query("DELETE FROM alliance_visitor WHERE alliance_id = $1").bind(alliance.id).execute(&mut *tx).await?;
    sqlx::query("UPDATE alliance_invitation SET status = 'DECLINED', responded_at = now() WHERE alliance_id = $1 AND status = 'PENDING'")
        .bind(alliance.id)
        .execute(&mut *tx)
        .await?;
    sqlx::query("UPDATE alliance SET deleted_at = now() WHERE id = $1").bind(alliance.id).execute(&mut *tx).await?;
    tx.commit().await?;
    Ok(())
}

/// 409 once the alliance is full; locks the alliance row until the transaction ends.
pub async fn assert_room_for_member(tx: &mut PgConnection, alliance_id: Uuid) -> ApiResult<()> {
    sqlx::query("SELECT id FROM alliance WHERE id = $1 FOR UPDATE").bind(alliance_id).execute(&mut *tx).await?;
    let count: i64 = sqlx::query_scalar("SELECT count(id) FROM game_account WHERE alliance_id = $1")
        .bind(alliance_id)
        .fetch_one(&mut *tx)
        .await?;
    if count >= MAX_MEMBERS_PER_ALLIANCE {
        return Err(conflict(format!(
            "This alliance already has {MAX_MEMBERS_PER_ALLIANCE} members (maximum reached)"
        )));
    }
    Ok(())
}

/// Leaving is always allowed; the owner removes anyone; an officer removes plain members.
pub async fn assert_can_remove_member(pool: &PgPool, alliance: &Alliance, user_id: Uuid, target: Uuid) -> ApiResult<()> {
    let mine: HashSet<Uuid> = game_account_service::live_accounts(pool, user_id).await?.iter().map(|a| a.id).collect();
    if mine.contains(&target) || mine.contains(&alliance.owner_id) {
        return Ok(());
    }
    let officers: HashSet<Uuid> = sqlx::query_scalar::<_, Uuid>("SELECT game_account_id FROM alliance_officer WHERE alliance_id = $1")
        .bind(alliance.id)
        .fetch_all(pool)
        .await?
        .into_iter()
        .collect();
    if mine.is_disjoint(&officers) {
        return Err(access_service::refuse_rank(pool, alliance.id, user_id, OWNER_OR_OFFICER_REQUIRED).await);
    }
    if officers.contains(&target) {
        return Err(forbidden("An officer cannot remove another officer"));
    }
    Ok(())
}

/// Champions stay on the defense plans; only the player leaves them.
pub async fn release_member(tx: &mut PgConnection, alliance_id: Uuid, game_account_id: Uuid) -> sqlx::Result<()> {
    sqlx::query(
        "UPDATE defense_plan_node n SET champion_user_id = NULL FROM defense_plan p, champion_user cu \
         WHERE p.id = n.plan_id AND cu.id = n.champion_user_id AND p.alliance_id = $1 AND cu.game_account_id = $2",
    )
    .bind(alliance_id)
    .bind(game_account_id)
    .execute(&mut *tx)
    .await?;
    Ok(())
}

pub async fn member_of(pool: &PgPool, game_account_id: Uuid, alliance_id: Uuid) -> ApiResult<GameAccount> {
    game_account_service::find(pool, game_account_id, true)
        .await?
        .filter(|a| a.alliance_id == Some(alliance_id))
        .ok_or_else(|| not_found(GAME_ACCOUNT_NOT_MEMBER_OF_ALLIANCE))
}

pub async fn remove_member(pool: &PgPool, alliance_id: Uuid, game_account_id: Uuid) -> ApiResult<AllianceResponse> {
    let alliance = require_live(pool, alliance_id).await?;
    if alliance.owner_id == game_account_id {
        return Err(bad_request("Cannot remove the owner from the alliance"));
    }
    member_of(pool, game_account_id, alliance_id).await?;
    let mut tx = pool.begin().await?;
    sqlx::query("DELETE FROM alliance_officer WHERE alliance_id = $1 AND game_account_id = $2")
        .bind(alliance_id).bind(game_account_id).execute(&mut *tx).await?;
    sqlx::query("DELETE FROM alliance_strategist WHERE alliance_id = $1 AND game_account_id = $2")
        .bind(alliance_id).bind(game_account_id).execute(&mut *tx).await?;
    release_member(&mut tx, alliance_id, game_account_id).await?;
    // The rank-ups the alliance was waiting on: nobody could even cancel them any more.
    sqlx::query(
        "DELETE FROM requested_upgrade r USING champion_user cu WHERE cu.id = r.champion_user_id \
         AND cu.game_account_id = $1 AND r.done_at IS NULL",
    )
    .bind(game_account_id)
    .execute(&mut *tx)
    .await?;
    sqlx::query("UPDATE game_account SET alliance_id = NULL, alliance_group = NULL WHERE id = $1")
        .bind(game_account_id).execute(&mut *tx).await?;
    tx.commit().await?;
    load_or_404(pool, alliance_id).await
}

async fn has_rank_row(pool: &PgPool, officer: bool, alliance_id: Uuid, game_account_id: Uuid) -> sqlx::Result<bool> {
    let sql = if officer {
        "SELECT EXISTS(SELECT 1 FROM alliance_officer WHERE alliance_id = $1 AND game_account_id = $2)"
    } else {
        "SELECT EXISTS(SELECT 1 FROM alliance_strategist WHERE alliance_id = $1 AND game_account_id = $2)"
    };
    sqlx::query_scalar(sql).bind(alliance_id).bind(game_account_id).fetch_one(pool).await
}

// ponytail: Python answers add/remove officer from the identity map, possibly with the officers
// list as it was before the change; apirs answers the fresh state.
pub async fn add_officer(pool: &PgPool, alliance_id: Uuid, game_account_id: Uuid) -> ApiResult<AllianceResponse> {
    let account = game_account_service::find(pool, game_account_id, true)
        .await?
        .ok_or_else(|| not_found("Game account not found"))?;
    if account.alliance_id != Some(alliance_id) {
        return Err(bad_request("Game account must be a member of the alliance to become an officer"));
    }
    if has_rank_row(pool, true, alliance_id, game_account_id).await? {
        return Err(conflict("Game account is already an officer of this alliance"));
    }
    let mut tx = pool.begin().await?;
    sqlx::query("DELETE FROM alliance_strategist WHERE alliance_id = $1 AND game_account_id = $2")
        .bind(alliance_id).bind(game_account_id).execute(&mut *tx).await?;
    sqlx::query("INSERT INTO alliance_officer (id, alliance_id, game_account_id, assigned_at) VALUES ($1, $2, $3, now())")
        .bind(Uuid::now_v7()).bind(alliance_id).bind(game_account_id).execute(&mut *tx).await?;
    tx.commit().await?;
    load_or_404(pool, alliance_id).await
}

pub async fn remove_officer(pool: &PgPool, alliance_id: Uuid, game_account_id: Uuid) -> ApiResult<AllianceResponse> {
    let deleted = sqlx::query("DELETE FROM alliance_officer WHERE id = (SELECT id FROM alliance_officer WHERE alliance_id = $1 AND game_account_id = $2 LIMIT 1)")
        .bind(alliance_id).bind(game_account_id).execute(pool).await?;
    if deleted.rows_affected() == 0 {
        return Err(not_found("This game account is not an officer of this alliance"));
    }
    load_or_404(pool, alliance_id).await
}

pub async fn add_strategist(pool: &PgPool, alliance_id: Uuid, game_account_id: Uuid) -> ApiResult<AllianceResponse> {
    let account = game_account_service::find(pool, game_account_id, true)
        .await?
        .ok_or_else(|| not_found("Game account not found"))?;
    if account.alliance_id != Some(alliance_id) {
        return Err(bad_request("Game account must be a member of the alliance to become a strategist"));
    }
    if has_rank_row(pool, true, alliance_id, game_account_id).await? {
        return Err(conflict("An officer already outranks a strategist"));
    }
    if has_rank_row(pool, false, alliance_id, game_account_id).await? {
        return Err(conflict("Game account is already a strategist of this alliance"));
    }
    sqlx::query("INSERT INTO alliance_strategist (id, alliance_id, game_account_id, assigned_at) VALUES ($1, $2, $3, now())")
        .bind(Uuid::now_v7()).bind(alliance_id).bind(game_account_id).execute(pool).await?;
    load_or_404(pool, alliance_id).await
}

pub async fn remove_strategist(pool: &PgPool, alliance_id: Uuid, game_account_id: Uuid) -> ApiResult<AllianceResponse> {
    let deleted = sqlx::query("DELETE FROM alliance_strategist WHERE id = (SELECT id FROM alliance_strategist WHERE alliance_id = $1 AND game_account_id = $2 LIMIT 1)")
        .bind(alliance_id).bind(game_account_id).execute(pool).await?;
    if deleted.rows_affected() == 0 {
        return Err(not_found("This game account is not a strategist of this alliance"));
    }
    load_or_404(pool, alliance_id).await
}

/// The target officer becomes the owner; the former owner becomes an officer.
pub async fn transfer_ownership(pool: &PgPool, alliance_id: Uuid, new_owner: Uuid) -> ApiResult<AllianceResponse> {
    let alliance = find_row(pool, alliance_id, true).await?.ok_or_else(|| not_found(ALLIANCE_NOT_FOUND))?;
    let officer_row: Option<Uuid> = sqlx::query_scalar("SELECT id FROM alliance_officer WHERE alliance_id = $1 AND game_account_id = $2 LIMIT 1")
        .bind(alliance_id).bind(new_owner).fetch_optional(pool).await?;
    let Some(officer_row) = officer_row else {
        return Err(forbidden("This game account is not an officer of this alliance"));
    };
    let mut tx = pool.begin().await?;
    sqlx::query("DELETE FROM alliance_officer WHERE id = $1").bind(officer_row).execute(&mut *tx).await?;
    sqlx::query("INSERT INTO alliance_officer (id, alliance_id, game_account_id, assigned_at) VALUES ($1, $2, $3, now())")
        .bind(Uuid::now_v7()).bind(alliance_id).bind(alliance.owner_id).execute(&mut *tx).await?;
    sqlx::query("UPDATE alliance SET owner_id = $2 WHERE id = $1").bind(alliance_id).bind(new_owner).execute(&mut *tx).await?;
    tx.commit().await?;
    load_or_404(pool, alliance_id).await
}

pub async fn set_member_group(pool: &PgPool, alliance_id: Uuid, game_account_id: Uuid, group: Option<i32>) -> ApiResult<AllianceResponse> {
    let account = member_of(pool, game_account_id, alliance_id).await?;
    if let Some(group) = group {
        if !(1..=3).contains(&group) {
            return Err(bad_request("Group must be 1, 2, 3 or null"));
        }
        let count: i64 = sqlx::query_scalar(
            "SELECT count(id) FROM game_account WHERE alliance_id = $1 AND alliance_group = $2 AND id <> $3",
        )
        .bind(alliance_id).bind(group).bind(game_account_id).fetch_one(pool).await?;
        if count >= MAX_MEMBERS_PER_GROUP {
            return Err(conflict(format!("Group {group} already has {MAX_MEMBERS_PER_GROUP} members (maximum reached)")));
        }
    }
    let mut tx = pool.begin().await?;
    if group != account.alliance_group {
        release_member(&mut tx, alliance_id, game_account_id).await?;
    }
    sqlx::query("UPDATE game_account SET alliance_group = $2 WHERE id = $1").bind(game_account_id).bind(group).execute(&mut *tx).await?;
    tx.commit().await?;
    load_or_404(pool, alliance_id).await
}

pub async fn eligible_owners(pool: &PgPool, user_id: Uuid) -> ApiResult<Vec<GameAccountResponse>> {
    let accounts: Vec<GameAccount> = sqlx::query_as(concat!(
        "SELECT ", crate::game_account_columns!(), " FROM game_account WHERE user_id = $1 AND alliance_id IS NULL AND deleted_at IS NULL ORDER BY ctid"
    ))
    .bind(user_id)
    .fetch_all(pool)
    .await?;
    Ok(accounts.into_iter().map(|a| GameAccountResponse::new(a, None)).collect())
}

/// Every live account outside an alliance and without a pending invitation (of any alliance).
pub async fn eligible_members(pool: &PgPool) -> ApiResult<Vec<InvitableAccountResponse>> {
    Ok(sqlx::query_as(
        "SELECT id, game_pseudo FROM game_account WHERE alliance_id IS NULL AND deleted_at IS NULL \
         AND id NOT IN (SELECT game_account_id FROM alliance_invitation WHERE status = 'PENDING') ORDER BY ctid",
    )
    .fetch_all(pool)
    .await?)
}

pub async fn eligible_visitors(pool: &PgPool, alliance_id: Uuid) -> ApiResult<Vec<InvitableAccountResponse>> {
    Ok(sqlx::query_as(
        "SELECT id, game_pseudo FROM game_account WHERE deleted_at IS NULL \
         AND id NOT IN (SELECT id FROM game_account WHERE alliance_id = $1) \
         AND id NOT IN (SELECT game_account_id FROM alliance_visitor WHERE alliance_id = $1) \
         AND id NOT IN (SELECT game_account_id FROM alliance_invitation WHERE alliance_id = $1 AND status = 'PENDING' AND type = 'VISITOR') \
         ORDER BY ctid",
    )
    .bind(alliance_id)
    .fetch_all(pool)
    .await?)
}
