//! SQL of invitations, visitors and the alliance roster.

use std::collections::HashMap;
use std::hash::BuildHasher;

use sqlx::{PgExecutor, Postgres, QueryBuilder};
use uuid::Uuid;

use crate::dto::alliance_dto::{AllianceInvitationResponse, AllianceRosterEntryResponse, AllianceVisitorResponse, RosterFilters};
use crate::enums::game::{InvitationStatus, InvitationType};

pub async fn invitation(executor: impl PgExecutor<'_>, id: Uuid) -> sqlx::Result<AllianceInvitationResponse> {
    sqlx::query_as!(
        AllianceInvitationResponse,
        r#"SELECT i.id, i.alliance_id, a.name AS alliance_name, a.tag AS alliance_tag, i.game_account_id, g.game_pseudo AS game_account_pseudo, i.invited_by_game_account_id, b.game_pseudo AS invited_by_pseudo, i.status, i.type AS kind, i.created_at, i.responded_at FROM alliance_invitation i JOIN alliance a ON a.id = i.alliance_id JOIN game_account g ON g.id = i.game_account_id JOIN game_account b ON b.id = i.invited_by_game_account_id WHERE i.id = $1"#,
        id
    )
        .fetch_one(executor)
        .await
}

/// Pending invitations to the user's live accounts.
pub async fn pending_for_user(executor: impl PgExecutor<'_>, user_id: Uuid) -> sqlx::Result<Vec<AllianceInvitationResponse>> {
    sqlx::query_as!(
        AllianceInvitationResponse,
        r#"SELECT i.id, i.alliance_id, a.name AS alliance_name, a.tag AS alliance_tag, i.game_account_id, g.game_pseudo AS game_account_pseudo, i.invited_by_game_account_id, b.game_pseudo AS invited_by_pseudo, i.status, i.type AS kind, i.created_at, i.responded_at FROM alliance_invitation i JOIN alliance a ON a.id = i.alliance_id JOIN game_account g ON g.id = i.game_account_id JOIN game_account b ON b.id = i.invited_by_game_account_id WHERE g.user_id = $1 AND g.deleted_at IS NULL AND i.status = 'PENDING' ORDER BY i.ctid"#,
        user_id
    )
    .fetch_all(executor)
    .await
}

pub async fn pending_for_account(executor: impl PgExecutor<'_>, user_id: Uuid, game_account_id: Uuid) -> sqlx::Result<Vec<AllianceInvitationResponse>> {
    sqlx::query_as!(
        AllianceInvitationResponse,
        r#"SELECT i.id, i.alliance_id, a.name AS alliance_name, a.tag AS alliance_tag, i.game_account_id, g.game_pseudo AS game_account_pseudo, i.invited_by_game_account_id, b.game_pseudo AS invited_by_pseudo, i.status, i.type AS kind, i.created_at, i.responded_at FROM alliance_invitation i JOIN alliance a ON a.id = i.alliance_id JOIN game_account g ON g.id = i.game_account_id JOIN game_account b ON b.id = i.invited_by_game_account_id WHERE g.user_id = $1 AND g.deleted_at IS NULL AND i.status = 'PENDING' AND i.game_account_id = $2 ORDER BY i.ctid"#,
        user_id,
        game_account_id
    )
    .fetch_all(executor)
    .await
}

pub async fn pending_of_alliance(executor: impl PgExecutor<'_>, alliance_id: Uuid) -> sqlx::Result<Vec<AllianceInvitationResponse>> {
    sqlx::query_as!(
        AllianceInvitationResponse,
        r#"SELECT i.id, i.alliance_id, a.name AS alliance_name, a.tag AS alliance_tag, i.game_account_id, g.game_pseudo AS game_account_pseudo, i.invited_by_game_account_id, b.game_pseudo AS invited_by_pseudo, i.status, i.type AS kind, i.created_at, i.responded_at FROM alliance_invitation i JOIN alliance a ON a.id = i.alliance_id JOIN game_account g ON g.id = i.game_account_id JOIN game_account b ON b.id = i.invited_by_game_account_id WHERE i.alliance_id = $1 AND i.status = 'PENDING' ORDER BY i.ctid"#,
        alliance_id
    )
    .fetch_all(executor)
    .await
}

pub async fn is_visitor(executor: impl PgExecutor<'_>, alliance_id: Uuid, game_account_id: Uuid) -> sqlx::Result<bool> {
    sqlx::query_scalar!(
        r#"SELECT EXISTS(SELECT 1 FROM alliance_visitor WHERE alliance_id = $1 AND game_account_id = $2) AS "value!""#,
        alliance_id,
        game_account_id
    )
        .fetch_one(executor)
        .await
}

pub async fn visitor_count(executor: impl PgExecutor<'_>, alliance_id: Uuid) -> sqlx::Result<i64> {
    sqlx::query_scalar!(r#"SELECT count(id) AS "value!" FROM alliance_visitor WHERE alliance_id = $1"#, alliance_id)
        .fetch_one(executor)
        .await
}

pub async fn has_pending(executor: impl PgExecutor<'_>, alliance_id: Uuid, game_account_id: Uuid, kind: InvitationType) -> sqlx::Result<bool> {
    sqlx::query_scalar!(
        r#"SELECT EXISTS(SELECT 1 FROM alliance_invitation WHERE alliance_id = $1 AND game_account_id = $2 AND status = 'PENDING' AND type = $3) AS "value!""#,
        alliance_id,
        game_account_id,
        kind
    )
    .fetch_one(executor)
    .await
}

pub async fn insert_invitation(
    executor: impl PgExecutor<'_>,
    id: Uuid,
    alliance_id: Uuid,
    game_account_id: Uuid,
    inviter_id: Uuid,
    kind: InvitationType,
) -> sqlx::Result<()> {
    sqlx::query!(
        "INSERT INTO alliance_invitation (id, created_at, alliance_id, game_account_id, invited_by_game_account_id, status, type) \
         VALUES ($1, now(), $2, $3, $4, 'PENDING', $5)",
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

pub async fn find_invitation(executor: impl PgExecutor<'_>, id: Uuid) -> sqlx::Result<Option<PendingInvitation>> {
    sqlx::query_as!(
        PendingInvitation,
        "SELECT id, alliance_id, game_account_id, status, type AS kind FROM alliance_invitation WHERE id = $1",
        id
    )
        .fetch_optional(executor)
        .await
}

pub async fn respond(executor: impl PgExecutor<'_>, id: Uuid, status: InvitationStatus) -> sqlx::Result<()> {
    sqlx::query!(
        "UPDATE alliance_invitation SET status = $2, responded_at = now() WHERE id = $1",
        id,
        status
    )
        .execute(executor)
        .await?;
    Ok(())
}

pub async fn insert_visitor(executor: impl PgExecutor<'_>, alliance_id: Uuid, game_account_id: Uuid) -> sqlx::Result<()> {
        sqlx::query!(
            "INSERT INTO alliance_visitor (id, alliance_id, game_account_id, visited_at) VALUES ($1, $2, $3, now())",
            Uuid::now_v7(),
            alliance_id,
            game_account_id
        )
            .execute(executor)
            .await?;
    Ok(())
}

pub async fn delete_visits(executor: impl PgExecutor<'_>, alliance_id: Uuid, game_account_id: Uuid) -> sqlx::Result<()> {
    sqlx::query!(
        "DELETE FROM alliance_visitor WHERE alliance_id = $1 AND game_account_id = $2",
        alliance_id,
        game_account_id
    )
        .execute(executor)
        .await?;
    Ok(())
}

pub async fn join_alliance(executor: impl PgExecutor<'_>, game_account_id: Uuid, alliance_id: Uuid) -> sqlx::Result<()> {
    sqlx::query!(
        "UPDATE game_account SET alliance_id = $2 WHERE id = $1",
        game_account_id,
        alliance_id
    )
        .execute(executor)
        .await?;
    Ok(())
}

pub async fn decline_other_member_invitations(executor: impl PgExecutor<'_>, game_account_id: Uuid, kept: Uuid) -> sqlx::Result<()> {
    sqlx::query!(
        "UPDATE alliance_invitation SET status = 'DECLINED', responded_at = now() \
         WHERE game_account_id = $1 AND status = 'PENDING' AND id <> $2 AND type = 'MEMBER'",
        game_account_id,
        kept
    )
    .execute(executor)
    .await?;
    Ok(())
}

pub async fn delete_invitation(executor: impl PgExecutor<'_>, id: Uuid) -> sqlx::Result<()> {
    sqlx::query!("DELETE FROM alliance_invitation WHERE id = $1", id).execute(executor).await?;
    Ok(())
}

pub async fn visitors(executor: impl PgExecutor<'_>, alliance_id: Uuid) -> sqlx::Result<Vec<AllianceVisitorResponse>> {
    sqlx::query_as!(
        AllianceVisitorResponse,
        "SELECT v.game_account_id, g.game_pseudo, v.id, v.alliance_id, v.visited_at FROM alliance_visitor v \
         JOIN game_account g ON g.id = v.game_account_id WHERE v.alliance_id = $1 ORDER BY v.ctid",
        alliance_id
    )
    .fetch_all(executor)
    .await
}

/// True if a visit was removed.
pub async fn delete_one_visit(executor: impl PgExecutor<'_>, alliance_id: Uuid, game_account_id: Uuid) -> sqlx::Result<bool> {
    sqlx::query!(
        "DELETE FROM alliance_visitor WHERE id = (SELECT id FROM alliance_visitor WHERE alliance_id = $1 AND game_account_id = $2 LIMIT 1)",
        alliance_id,
        game_account_id
    )
    .execute(executor)
    .await
    .map(|r| r.rows_affected() > 0)
}

fn push_roster_filters<S: BuildHasher + Sync>(sql: &mut QueryBuilder<Postgres>, alliance_id: Uuid, filters: &RosterFilters, saga: &HashMap<Uuid, (bool, bool), S>) {
    sql.push(" FROM champion_user cu JOIN game_account g ON g.id = cu.game_account_id JOIN champion c ON c.id = cu.champion_id WHERE g.alliance_id = ")
        .push_bind(alliance_id);
    if let Some(name) = filters.name.as_ref().filter(|n| !n.is_empty()) {
        let like = format!("%{}%", name.trim());
        sql.push(" AND (c.name ILIKE ").push_bind(like.clone()).push(" OR c.alias ILIKE ").push_bind(like).push(")");
    }
    if let Some(class) = filters.champion_class.as_ref().filter(|c| !c.is_empty()) {
        sql.push(" AND c.champion_class = ").push_bind(class.clone());
    }
    let pairs: Vec<(i32, i32)> = filters
        .ranks
        .iter()
        .filter_map(|code| {
            let (stars, rank) = code.split_once('r')?;
            let digits = |x: &str| !x.is_empty() && x.chars().all(|ch| ch.is_ascii_digit());
            (digits(stars) && digits(rank)).then(|| Some((stars.parse().ok()?, rank.parse().ok()?)))?
        })
        .collect();
    if !pairs.is_empty() {
        let stars: Vec<i32> = pairs.iter().map(|p| p.0).collect();
        let ranks: Vec<i32> = pairs.iter().map(|p| p.1).collect();
        sql.push(" AND (cu.stars, cu.rank) IN (SELECT * FROM unnest(").push_bind(stars).push("::int[], ").push_bind(ranks).push("::int[]))");
    }
    if !filters.ascensions.is_empty() {
        sql.push(" AND cu.ascension = ANY(").push_bind(filters.ascensions.clone()).push(")");
    }
    if filters.preferred_attacker {
        sql.push(" AND cu.attack_preference = 'PREFERRED'");
    }
    if filters.no_group {
        sql.push(" AND g.alliance_group IS NULL");
    } else if let Some(group) = filters.alliance_group {
        sql.push(" AND g.alliance_group = ").push_bind(group);
    }
    if let Some(min) = filters.min_signature {
        sql.push(" AND cu.signature >= ").push_bind(min);
    }
    if let Some(max) = filters.max_signature {
        sql.push(" AND cu.signature <= ").push_bind(max);
    }
    if filters.saga_attacker {
        let ids: Vec<Uuid> = saga.iter().filter(|(_, (a, _))| *a).map(|(id, _)| *id).collect();
        sql.push(" AND cu.champion_id = ANY(").push_bind(ids).push(")");
    }
    if filters.saga_defender {
        let ids: Vec<Uuid> = saga.iter().filter(|(_, (_, d))| *d).map(|(id, _)| *id).collect();
        sql.push(" AND cu.champion_id = ANY(").push_bind(ids).push(")");
    }
}

/// Every matching champion instance of the alliance, by champion name.
pub async fn roster<S: BuildHasher + Sync>(
    executor: impl PgExecutor<'_>,
    alliance_id: Uuid,
    filters: &RosterFilters,
    saga: &HashMap<Uuid, (bool, bool), S>,
) -> sqlx::Result<Vec<AllianceRosterEntryResponse>> {
    let mut sql = QueryBuilder::<Postgres>::new(
        "SELECT cu.game_account_id, g.game_pseudo, c.name AS champion_name, c.champion_class, c.image_url, \
         cu.champion_id, cu.id, g.alliance_group, c.alias, cu.stars::text || 'r' || cu.rank::text AS rarity, \
         cu.signature, cu.ascension, cu.attack_preference, c.is_ascendable",
    );
    push_roster_filters(&mut sql, alliance_id, filters, saga);
    if let Some(limit) = filters.distinct_champion_limit {
        // The first N champions by name, with every matching instance of each.
        sql.push(" AND cu.champion_id IN (SELECT champion_id FROM (SELECT cu.champion_id, c.name");
        push_roster_filters(&mut sql, alliance_id, filters, saga);
        sql.push(" GROUP BY cu.champion_id, c.name ORDER BY c.name LIMIT ").push_bind(limit).push(") capped)");
    }
    // ponytail: Python orders by name only; ties fall in heap order.
    sql.push(" ORDER BY c.name, cu.ctid");
    sql.build_query_as().fetch_all(executor).await
}
