//! Invitations, visitors and the alliance-wide roster.

use std::collections::HashMap;

use sqlx::{PgPool, Postgres, QueryBuilder};
use uuid::Uuid;

use crate::dto::alliance_dto::{AllianceInvitationResponse, AllianceRosterEntryResponse, AllianceVisitorResponse};
use crate::enums::game::{InvitationStatus, InvitationType};
use crate::services::alliance_service::{assert_not_in_alliance, assert_room_for_member};
use crate::services::{game_account_service, roster_service};
use crate::shared::error::{ApiResult, bad_request, conflict, forbidden, not_found};

pub const MAX_VISITORS_PER_ALLIANCE: i64 = 10;

const INVITATION_SELECT: &str = "SELECT i.id, i.alliance_id, a.name AS alliance_name, a.tag AS alliance_tag, \
    i.game_account_id, g.game_pseudo AS game_account_pseudo, i.invited_by_game_account_id, \
    b.game_pseudo AS invited_by_pseudo, i.status, i.type, i.created_at, i.responded_at \
    FROM alliance_invitation i JOIN alliance a ON a.id = i.alliance_id \
    JOIN game_account g ON g.id = i.game_account_id JOIN game_account b ON b.id = i.invited_by_game_account_id";

async fn invitation(pool: &PgPool, id: Uuid) -> sqlx::Result<AllianceInvitationResponse> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!("{INVITATION_SELECT} WHERE i.id = $1")))
        .bind(id)
        .fetch_one(pool)
        .await
}

pub async fn for_user(pool: &PgPool, user_id: Uuid) -> ApiResult<Vec<AllianceInvitationResponse>> {
    Ok(sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{INVITATION_SELECT} WHERE g.user_id = $1 AND g.deleted_at IS NULL AND i.status = 'PENDING' ORDER BY i.ctid"
    )))
    .bind(user_id)
    .fetch_all(pool)
    .await?)
}

/// `get_invitations_for_user` narrowed to one of the user's accounts.
pub async fn for_player(pool: &PgPool, user_id: Uuid, game_account_id: Uuid) -> ApiResult<Vec<AllianceInvitationResponse>> {
    Ok(sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{INVITATION_SELECT} WHERE g.user_id = $1 AND g.deleted_at IS NULL AND i.status = 'PENDING' \
         AND i.game_account_id = $2 ORDER BY i.ctid"
    )))
    .bind(user_id)
    .bind(game_account_id)
    .fetch_all(pool)
    .await?)
}

pub async fn for_alliance(pool: &PgPool, alliance_id: Uuid) -> ApiResult<Vec<AllianceInvitationResponse>> {
    Ok(sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{INVITATION_SELECT} WHERE i.alliance_id = $1 AND i.status = 'PENDING' ORDER BY i.ctid"
    )))
    .bind(alliance_id)
    .fetch_all(pool)
    .await?)
}

async fn is_visitor(pool: &PgPool, alliance_id: Uuid, game_account_id: Uuid) -> sqlx::Result<bool> {
    sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM alliance_visitor WHERE alliance_id = $1 AND game_account_id = $2)")
        .bind(alliance_id)
        .bind(game_account_id)
        .fetch_one(pool)
        .await
}

async fn assert_can_become_visitor(pool: &PgPool, alliance_id: Uuid, game_account_id: Uuid) -> ApiResult<()> {
    if is_visitor(pool, alliance_id, game_account_id).await? {
        return Err(conflict("This game account is already visiting this alliance"));
    }
    let count: i64 = sqlx::query_scalar("SELECT count(id) FROM alliance_visitor WHERE alliance_id = $1")
        .bind(alliance_id)
        .fetch_one(pool)
        .await?;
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
    let pending: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM alliance_invitation WHERE alliance_id = $1 AND game_account_id = $2 AND status = 'PENDING' AND type = $3)",
    )
    .bind(alliance_id)
    .bind(game_account_id)
    .bind(kind)
    .fetch_one(&mut *tx)
    .await?;
    if pending {
        return Err(conflict("A pending invitation already exists for this game account in this alliance"));
    }
    let inviter = game_account_service::live_accounts(pool, inviter_user_id)
        .await?
        .into_iter()
        .find(|a| a.alliance_id == Some(alliance_id))
        .ok_or_else(|| forbidden("You don't have a game account in this alliance"))?;
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO alliance_invitation (id, created_at, alliance_id, game_account_id, invited_by_game_account_id, status, type) \
         VALUES ($1, now(), $2, $3, $4, 'PENDING', $5)",
    )
    .bind(id)
    .bind(alliance_id)
    .bind(game_account_id)
    .bind(inviter.id)
    .bind(kind)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(invitation(pool, id).await?)
}

#[derive(sqlx::FromRow)]
struct Pending {
    id: Uuid,
    alliance_id: Uuid,
    game_account_id: Uuid,
    status: InvitationStatus,
    #[sqlx(rename = "type")]
    kind: InvitationType,
}

async fn pending(pool: &PgPool, id: Uuid) -> ApiResult<Pending> {
    let invitation: Pending = sqlx::query_as("SELECT id, alliance_id, game_account_id, status, type FROM alliance_invitation WHERE id = $1")
        .bind(id)
        .fetch_optional(pool)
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
    sqlx::query("UPDATE alliance_invitation SET status = $2, responded_at = now() WHERE id = $1")
        .bind(id)
        .bind(status)
        .execute(&mut *tx)
        .await?;
    Ok(())
}

pub async fn accept(pool: &PgPool, id: Uuid, user_id: Uuid) -> ApiResult<AllianceInvitationResponse> {
    let invitation = pending_for_user(pool, id, user_id).await?;
    if invitation.kind == InvitationType::Visitor {
        assert_can_become_visitor(pool, invitation.alliance_id, invitation.game_account_id).await?;
        let mut tx = pool.begin().await?;
        sqlx::query("INSERT INTO alliance_visitor (id, alliance_id, game_account_id, visited_at) VALUES ($1, $2, $3, now())")
            .bind(Uuid::now_v7())
            .bind(invitation.alliance_id)
            .bind(invitation.game_account_id)
            .execute(&mut *tx)
            .await?;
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
    sqlx::query("DELETE FROM alliance_visitor WHERE alliance_id = $1 AND game_account_id = $2")
        .bind(invitation.alliance_id)
        .bind(invitation.game_account_id)
        .execute(&mut *tx)
        .await?;
    sqlx::query("UPDATE game_account SET alliance_id = $2 WHERE id = $1")
        .bind(invitation.game_account_id)
        .bind(invitation.alliance_id)
        .execute(&mut *tx)
        .await?;
    sqlx::query(
        "UPDATE alliance_invitation SET status = 'DECLINED', responded_at = now() \
         WHERE game_account_id = $1 AND status = 'PENDING' AND id <> $2 AND type = 'MEMBER'",
    )
    .bind(invitation.game_account_id)
    .bind(id)
    .execute(&mut *tx)
    .await?;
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
    sqlx::query("DELETE FROM alliance_invitation WHERE id = $1").bind(invitation.id).execute(pool).await?;
    Ok(())
}

pub async fn visitors(pool: &PgPool, alliance_id: Uuid) -> ApiResult<Vec<AllianceVisitorResponse>> {
    Ok(sqlx::query_as(
        "SELECT v.game_account_id, g.game_pseudo, v.id, v.alliance_id, v.visited_at FROM alliance_visitor v \
         JOIN game_account g ON g.id = v.game_account_id WHERE v.alliance_id = $1 ORDER BY v.ctid",
    )
    .bind(alliance_id)
    .fetch_all(pool)
    .await?)
}

pub async fn remove_visitor(pool: &PgPool, alliance_id: Uuid, game_account_id: Uuid) -> ApiResult<()> {
    let deleted = sqlx::query(
        "DELETE FROM alliance_visitor WHERE id = (SELECT id FROM alliance_visitor WHERE alliance_id = $1 AND game_account_id = $2 LIMIT 1)",
    )
    .bind(alliance_id)
    .bind(game_account_id)
    .execute(pool)
    .await?;
    if deleted.rows_affected() == 0 {
        return Err(not_found("This game account is not visiting this alliance"));
    }
    Ok(())
}

#[derive(Debug, Default, serde::Deserialize, validator::Validate, utoipa::IntoParams)]
pub struct RosterFilters {
    pub name: Option<String>,
    pub champion_class: Option<String>,
    #[serde(default)]
    pub ranks: Vec<String>,
    #[serde(default)]
    pub ascensions: Vec<i32>,
    #[serde(default, deserialize_with = "crate::shared::extract::py_bool::default_false")]
    pub saga_attacker: bool,
    #[serde(default, deserialize_with = "crate::shared::extract::py_bool::default_false")]
    pub saga_defender: bool,
    #[serde(default, deserialize_with = "crate::shared::extract::py_bool::default_false")]
    pub preferred_attacker: bool,
    pub alliance_group: Option<i32>,
    #[serde(default, deserialize_with = "crate::shared::extract::py_bool::default_false")]
    pub no_group: bool,
    #[validate(range(min = 0))]
    pub min_signature: Option<i32>,
    #[validate(range(min = 0))]
    pub max_signature: Option<i32>,
    pub distinct_champion_limit: Option<i64>,
}

fn push_roster_filters(sql: &mut QueryBuilder<Postgres>, alliance_id: Uuid, f: &RosterFilters, saga: &HashMap<Uuid, (bool, bool)>) {
    sql.push(" FROM champion_user cu JOIN game_account g ON g.id = cu.game_account_id JOIN champion c ON c.id = cu.champion_id WHERE g.alliance_id = ")
        .push_bind(alliance_id);
    if let Some(name) = f.name.as_ref().filter(|n| !n.is_empty()) {
        let like = format!("%{}%", name.trim());
        sql.push(" AND (c.name ILIKE ").push_bind(like.clone()).push(" OR c.alias ILIKE ").push_bind(like).push(")");
    }
    if let Some(class) = f.champion_class.as_ref().filter(|c| !c.is_empty()) {
        sql.push(" AND c.champion_class = ").push_bind(class.clone());
    }
    let pairs: Vec<(i32, i32)> = f
        .ranks
        .iter()
        .filter_map(|code| {
            let (s, r) = code.split_once('r')?;
            let digits = |x: &str| !x.is_empty() && x.chars().all(|ch| ch.is_ascii_digit());
            (digits(s) && digits(r)).then(|| Some((s.parse().ok()?, r.parse().ok()?)))?
        })
        .collect();
    if !pairs.is_empty() {
        let stars: Vec<i32> = pairs.iter().map(|p| p.0).collect();
        let ranks: Vec<i32> = pairs.iter().map(|p| p.1).collect();
        sql.push(" AND (cu.stars, cu.rank) IN (SELECT * FROM unnest(").push_bind(stars).push("::int[], ").push_bind(ranks).push("::int[]))");
    }
    if !f.ascensions.is_empty() {
        sql.push(" AND cu.ascension = ANY(").push_bind(f.ascensions.clone()).push(")");
    }
    if f.preferred_attacker {
        sql.push(" AND cu.attack_preference = 'PREFERRED'");
    }
    if f.no_group {
        sql.push(" AND g.alliance_group IS NULL");
    } else if let Some(group) = f.alliance_group {
        sql.push(" AND g.alliance_group = ").push_bind(group);
    }
    if let Some(min) = f.min_signature {
        sql.push(" AND cu.signature >= ").push_bind(min);
    }
    if let Some(max) = f.max_signature {
        sql.push(" AND cu.signature <= ").push_bind(max);
    }
    if f.saga_attacker {
        let ids: Vec<Uuid> = saga.iter().filter(|(_, (a, _))| *a).map(|(id, _)| *id).collect();
        sql.push(" AND cu.champion_id = ANY(").push_bind(ids).push(")");
    }
    if f.saga_defender {
        let ids: Vec<Uuid> = saga.iter().filter(|(_, (_, d))| *d).map(|(id, _)| *id).collect();
        sql.push(" AND cu.champion_id = ANY(").push_bind(ids).push(")");
    }
}

/// Every matching champion instance of the alliance, by champion name.
pub async fn roster(pool: &PgPool, alliance_id: Uuid, f: &RosterFilters) -> ApiResult<Vec<AllianceRosterEntryResponse>> {
    let saga = roster_service::current_saga(pool).await?;
    let mut sql = QueryBuilder::<Postgres>::new(
        "SELECT cu.game_account_id, g.game_pseudo, c.name AS champion_name, c.champion_class, c.image_url, \
         cu.champion_id, cu.id, g.alliance_group, c.alias, cu.stars::text || 'r' || cu.rank::text AS rarity, \
         cu.signature, cu.ascension, cu.attack_preference, c.is_ascendable",
    );
    push_roster_filters(&mut sql, alliance_id, f, &saga);
    if let Some(limit) = f.distinct_champion_limit {
        // The first N champions by name, with every matching instance of each.
        sql.push(" AND cu.champion_id IN (SELECT champion_id FROM (SELECT cu.champion_id, c.name");
        push_roster_filters(&mut sql, alliance_id, f, &saga);
        sql.push(" GROUP BY cu.champion_id, c.name ORDER BY c.name LIMIT ").push_bind(limit).push(") capped)");
    }
    // ponytail: Python orders by name only; ties fall in heap order.
    sql.push(" ORDER BY c.name, cu.ctid");
    let mut rows: Vec<AllianceRosterEntryResponse> = sql.build_query_as().fetch_all(pool).await?;
    for row in &mut rows {
        let (a, d) = saga.get(&row.champion_id).copied().unwrap_or_default();
        row.is_saga_attacker = a;
        row.is_saga_defender = d;
    }
    Ok(rows)
}
