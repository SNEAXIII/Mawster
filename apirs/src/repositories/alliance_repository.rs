//! SQL of alliances, their members and ranks.

use sqlx::{PgConnection, PgExecutor};
use uuid::Uuid;

use crate::dto::alliance_dto::{AllianceOfficerResponse, InvitableAccountResponse};
use crate::models::alliance_model::Alliance;
use crate::models::game_account_model::{AccountPseudo, GameAccount};

/// Deleted alliances included.
pub async fn exists(executor: impl PgExecutor<'_>, id: Uuid) -> sqlx::Result<bool> {
    sqlx::query_scalar!(
        r#"
        SELECT EXISTS(
            SELECT 1 FROM alliance
            WHERE id = $1
        ) AS "value!"
        "#,
        id
    )
    .fetch_one(executor)
    .await
}

pub async fn exists_live(executor: impl PgExecutor<'_>, id: Uuid) -> sqlx::Result<bool> {
    sqlx::query_scalar!(
        r#"
        SELECT
            EXISTS(
                SELECT 1 FROM alliance
                WHERE id = $1 AND deleted_at IS NULL
            ) AS "value!"
        "#,
        id
    )
    .fetch_one(executor)
    .await
}

pub async fn elo(executor: impl PgExecutor<'_>, id: Uuid) -> sqlx::Result<Option<i32>> {
    sqlx::query_scalar!(
        r"
        SELECT elo FROM alliance
        WHERE id = $1
        ",
        id
    )
    .fetch_optional(executor)
    .await
}

pub async fn owner(executor: impl PgExecutor<'_>, id: Uuid) -> sqlx::Result<Option<Uuid>> {
    sqlx::query_scalar!(
        r"
        SELECT owner_id FROM alliance
        WHERE id = $1
        ",
        id
    )
    .fetch_optional(executor)
    .await
}

pub async fn officers(executor: impl PgExecutor<'_>, id: Uuid) -> sqlx::Result<Vec<Uuid>> {
    sqlx::query_scalar!(
        r"
        SELECT game_account_id FROM alliance_officer
        WHERE alliance_id = $1
        ",
        id
    )
    .fetch_all(executor)
    .await
}

pub async fn strategists(executor: impl PgExecutor<'_>, id: Uuid) -> sqlx::Result<Vec<Uuid>> {
    sqlx::query_scalar!(
        r"
        SELECT game_account_id FROM alliance_strategist
        WHERE alliance_id = $1
        ",
        id
    )
    .fetch_all(executor)
    .await
}

/// Deleted alliances included.
pub async fn find(executor: impl PgExecutor<'_>, id: Uuid) -> sqlx::Result<Option<Alliance>> {
    sqlx::query_as!(
        Alliance,
        r"
        SELECT
            id,
            name,
            tag,
            owner_id,
            elo,
            tier,
            created_at,
            deleted_at
        FROM alliance
        WHERE id = $1
        ",
        id
    )
    .fetch_optional(executor)
    .await
}

/// Heap order.
pub async fn live_many(executor: impl PgExecutor<'_>, ids: &[Uuid]) -> sqlx::Result<Vec<Alliance>> {
    sqlx::query_as!(
        Alliance,
        r"
        SELECT
            id,
            name,
            tag,
            owner_id,
            elo,
            tier,
            created_at,
            deleted_at
        FROM alliance
        WHERE id = ANY($1) AND deleted_at IS NULL
        ORDER BY ctid
        ",
        ids
    )
    .fetch_all(executor)
    .await
}

pub struct AllianceMember {
    pub alliance_id: Uuid,
    pub id: Uuid,
    pub game_pseudo: String,
    pub alliance_group: Option<i32>,
}

pub async fn members_of(
    executor: impl PgExecutor<'_>,
    ids: &[Uuid],
) -> sqlx::Result<Vec<AllianceMember>> {
    sqlx::query_as!(
        AllianceMember,
        r#"
        SELECT
            alliance_id AS "alliance_id!",
            id,
            game_pseudo,
            alliance_group
        FROM game_account
        WHERE alliance_id = ANY($1)
        ORDER BY ctid
        "#,
        ids
    )
    .fetch_all(executor)
    .await
}

/// An officer row, tagged with its alliance.
pub struct AllianceOfficer {
    pub alliance_id: Uuid,
    pub officer: AllianceOfficerResponse,
}

pub async fn officers_of(
    executor: impl PgExecutor<'_>,
    ids: &[Uuid],
) -> sqlx::Result<Vec<AllianceOfficer>> {
    let rows = sqlx::query!(
        r"
        SELECT
            o.alliance_id,
            o.game_account_id,
            g.game_pseudo,
            o.id,
            o.assigned_at
        FROM alliance_officer o
        JOIN game_account g ON g.id = o.game_account_id
        WHERE o.alliance_id = ANY($1)
        ORDER BY o.ctid
        ",
        ids
    )
    .fetch_all(executor)
    .await?;
    Ok(rows
        .into_iter()
        .map(|r| AllianceOfficer {
            alliance_id: r.alliance_id,
            officer: AllianceOfficerResponse {
                game_account_id: r.game_account_id,
                game_pseudo: r.game_pseudo,
                id: r.id,
                assigned_at: r.assigned_at,
            },
        })
        .collect())
}

pub struct AllianceStrategist {
    pub alliance_id: Uuid,
    pub game_account_id: Uuid,
}

pub async fn strategists_of(
    executor: impl PgExecutor<'_>,
    ids: &[Uuid],
) -> sqlx::Result<Vec<AllianceStrategist>> {
    sqlx::query_as!(
        AllianceStrategist,
        r"
        SELECT
            alliance_id,
            game_account_id
        FROM alliance_strategist
        WHERE alliance_id = ANY($1)
        ",
        ids
    )
    .fetch_all(executor)
    .await
}

pub async fn pseudos(
    executor: impl PgExecutor<'_>,
    ids: &[Uuid],
) -> sqlx::Result<Vec<AccountPseudo>> {
    sqlx::query_as!(
        AccountPseudo,
        r"
        SELECT
            id,
            game_pseudo
        FROM game_account
        WHERE id = ANY($1)
        ",
        ids
    )
    .fetch_all(executor)
    .await
}

/// A new alliance at elo 0, tier 20.
pub async fn insert(
    executor: impl PgExecutor<'_>,
    id: Uuid,
    name: &str,
    tag: &str,
    owner_id: Uuid,
) -> sqlx::Result<()> {
    sqlx::query!(
        r"
        INSERT INTO alliance (id, created_at, name, tag, owner_id, elo, tier) VALUES
            ($1, now(), $2, $3, $4, 0, 20)
        ",
        id,
        name,
        tag,
        owner_id
    )
    .execute(executor)
    .await?;
    Ok(())
}

pub async fn set_member_alliance(
    executor: impl PgExecutor<'_>,
    game_account_id: Uuid,
    alliance_id: Uuid,
) -> sqlx::Result<()> {
    sqlx::query!(
        r"
        UPDATE game_account SET alliance_id = $2
        WHERE id = $1
        ",
        game_account_id,
        alliance_id
    )
    .execute(executor)
    .await?;
    Ok(())
}

pub async fn live_ids(executor: impl PgExecutor<'_>) -> sqlx::Result<Vec<Uuid>> {
    sqlx::query_scalar!(
        r"
        SELECT id FROM alliance
        WHERE deleted_at IS NULL
        ORDER BY ctid
        "
    )
    .fetch_all(executor)
    .await
}

/// Alliances of any account of the user, deleted accounts included (as Python).
pub async fn member_alliance_ids(
    executor: impl PgExecutor<'_>,
    user_id: Uuid,
) -> sqlx::Result<Vec<Uuid>> {
    sqlx::query_scalar!(
        r#"
        SELECT DISTINCT alliance_id AS "alliance_id!"
        FROM game_account
        WHERE user_id = $1 AND alliance_id IS NOT NULL
        "#,
        user_id
    )
    .fetch_all(executor)
    .await
}

/// Alliances a live account of the user visits.
pub async fn visited_alliance_ids(
    executor: impl PgExecutor<'_>,
    user_id: Uuid,
) -> sqlx::Result<Vec<Uuid>> {
    sqlx::query_scalar!(
        r"
        SELECT DISTINCT v.alliance_id
        FROM alliance_visitor v
        JOIN game_account g ON g.id = v.game_account_id
        WHERE g.user_id = $1 AND g.deleted_at IS NULL
        ",
        user_id
    )
    .fetch_all(executor)
    .await
}

pub struct AllianceOwner {
    pub id: Uuid,
    pub owner_id: Uuid,
}

pub async fn live_owners(
    executor: impl PgExecutor<'_>,
    ids: &[Uuid],
) -> sqlx::Result<Vec<AllianceOwner>> {
    sqlx::query_as!(
        AllianceOwner,
        r"
        SELECT
            id,
            owner_id
        FROM alliance
        WHERE id = ANY($1) AND deleted_at IS NULL
        ",
        ids
    )
    .fetch_all(executor)
    .await
}

pub async fn set_name_tag(
    executor: impl PgExecutor<'_>,
    id: Uuid,
    name: &str,
    tag: &str,
) -> sqlx::Result<()> {
    sqlx::query!(
        r"
        UPDATE alliance SET name = $2, tag = $3
        WHERE id = $1
        ",
        id,
        name,
        tag
    )
    .execute(executor)
    .await?;
    Ok(())
}

pub async fn set_elo(executor: impl PgExecutor<'_>, id: Uuid, elo: i32) -> sqlx::Result<()> {
    sqlx::query!(
        r"
        UPDATE alliance SET elo = $2
        WHERE id = $1
        ",
        id,
        elo
    )
    .execute(executor)
    .await?;
    Ok(())
}

pub async fn set_tier(executor: impl PgExecutor<'_>, id: Uuid, tier: i32) -> sqlx::Result<()> {
    sqlx::query!(
        r"
        UPDATE alliance SET tier = $2
        WHERE id = $1
        ",
        id,
        tier
    )
    .execute(executor)
    .await?;
    Ok(())
}

pub async fn members_besides(
    executor: impl PgExecutor<'_>,
    alliance_id: Uuid,
    account: Uuid,
) -> sqlx::Result<i64> {
    sqlx::query_scalar!(
        r#"
        SELECT count(*) AS "value!"
        FROM game_account
        WHERE alliance_id = $1 AND id <> $2
        "#,
        alliance_id,
        account
    )
    .fetch_one(executor)
    .await
}

/// Soft delete: members leave, ranks, visitors and pending invitations go.
pub async fn soft_delete(transaction: &mut PgConnection, id: Uuid) -> sqlx::Result<()> {
    sqlx::query!(
        r"
        UPDATE game_account SET alliance_id = NULL, alliance_group = NULL
        WHERE alliance_id = $1
        ",
        id
    )
    .execute(&mut *transaction)
    .await?;
    sqlx::query!(
        r"
        DELETE FROM alliance_officer
        WHERE alliance_id = $1
        ",
        id
    )
    .execute(&mut *transaction)
    .await?;
    sqlx::query!(
        r"
        DELETE FROM alliance_strategist
        WHERE alliance_id = $1
        ",
        id
    )
    .execute(&mut *transaction)
    .await?;
    // Visitors are not members: an "owner only" alliance can still have some.
    sqlx::query!(
        r"
        DELETE FROM alliance_visitor
        WHERE alliance_id = $1
        ",
        id
    )
    .execute(&mut *transaction)
    .await?;
    sqlx::query!(
        r"
        UPDATE alliance_invitation SET status = 'DECLINED', responded_at = now()
        WHERE alliance_id = $1 AND status = 'PENDING'
        ",
        id
    )
    .execute(&mut *transaction)
    .await?;
    sqlx::query!(
        r"
        UPDATE alliance SET deleted_at = now()
        WHERE id = $1
        ",
        id
    )
    .execute(&mut *transaction)
    .await?;
    Ok(())
}

/// Lock the alliance row until the transaction ends: whoever counts under a cap goes one at a time.
pub async fn lock(transaction: &mut PgConnection, alliance_id: Uuid) -> sqlx::Result<()> {
    sqlx::query_scalar!(
        r"
        SELECT id FROM alliance
        WHERE id = $1 FOR UPDATE
        ",
        alliance_id
    )
    .fetch_optional(transaction)
    .await?;
    Ok(())
}

pub async fn lock_and_count_members(
    transaction: &mut PgConnection,
    alliance_id: Uuid,
) -> sqlx::Result<i64> {
    lock(&mut *transaction, alliance_id).await?;
    sqlx::query_scalar!(
        r#"
        SELECT count(id) AS "value!" FROM game_account
        WHERE alliance_id = $1
        "#,
        alliance_id
    )
    .fetch_one(&mut *transaction)
    .await
}

/// Champions stay on the defense plans; only the player leaves them.
pub async fn release_member(
    transaction: &mut PgConnection,
    alliance_id: Uuid,
    game_account_id: Uuid,
) -> sqlx::Result<()> {
    sqlx::query!(
        r"
        UPDATE defense_plan_node n SET champion_user_id = NULL
        FROM defense_plan p, champion_user cu
        WHERE
            p.id = n.plan_id
            AND cu.id = n.champion_user_id
            AND p.alliance_id = $1
            AND cu.game_account_id = $2
        ",
        alliance_id,
        game_account_id
    )
    .execute(&mut *transaction)
    .await?;
    Ok(())
}

/// The account's officer and strategist rows in the alliance.
pub async fn drop_ranks(
    transaction: &mut PgConnection,
    alliance_id: Uuid,
    game_account_id: Uuid,
) -> sqlx::Result<()> {
    sqlx::query!(
        r"
        DELETE FROM alliance_officer
        WHERE alliance_id = $1 AND game_account_id = $2
        ",
        alliance_id,
        game_account_id
    )
    .execute(&mut *transaction)
    .await?;
    delete_strategist(transaction, alliance_id, game_account_id).await
}

/// The account's pending rank-up requests.
pub async fn drop_pending_upgrades(
    executor: impl PgExecutor<'_>,
    game_account_id: Uuid,
) -> sqlx::Result<()> {
    sqlx::query!(
        r"
        DELETE FROM requested_upgrade r USING champion_user cu
        WHERE
            cu.id = r.champion_user_id AND cu.game_account_id = $1 AND r.done_at IS NULL
        ",
        game_account_id
    )
    .execute(executor)
    .await?;
    Ok(())
}

pub async fn leave(executor: impl PgExecutor<'_>, game_account_id: Uuid) -> sqlx::Result<()> {
    sqlx::query!(
        r"
        UPDATE game_account SET alliance_id = NULL, alliance_group = NULL
        WHERE id = $1
        ",
        game_account_id
    )
    .execute(executor)
    .await?;
    Ok(())
}

pub async fn is_officer(
    executor: impl PgExecutor<'_>,
    alliance_id: Uuid,
    game_account_id: Uuid,
) -> sqlx::Result<bool> {
    sqlx::query_scalar!(
        r#"
        SELECT
            EXISTS(
                SELECT 1 FROM alliance_officer
                WHERE alliance_id = $1 AND game_account_id = $2
            ) AS "value!"
        "#,
        alliance_id,
        game_account_id
    )
    .fetch_one(executor)
    .await
}

pub async fn is_strategist(
    executor: impl PgExecutor<'_>,
    alliance_id: Uuid,
    game_account_id: Uuid,
) -> sqlx::Result<bool> {
    sqlx::query_scalar!(
        r#"
        SELECT
            EXISTS(
                SELECT 1 FROM alliance_strategist
                WHERE alliance_id = $1 AND game_account_id = $2
            ) AS "value!"
        "#,
        alliance_id,
        game_account_id
    )
    .fetch_one(executor)
    .await
}

pub async fn delete_strategist(
    executor: impl PgExecutor<'_>,
    alliance_id: Uuid,
    game_account_id: Uuid,
) -> sqlx::Result<()> {
    sqlx::query!(
        r"
        DELETE FROM alliance_strategist
        WHERE alliance_id = $1 AND game_account_id = $2
        ",
        alliance_id,
        game_account_id
    )
    .execute(executor)
    .await?;
    Ok(())
}

pub async fn insert_officer(
    executor: impl PgExecutor<'_>,
    alliance_id: Uuid,
    game_account_id: Uuid,
) -> sqlx::Result<()> {
    sqlx::query!(
        r"
        INSERT INTO
            alliance_officer (id, alliance_id, game_account_id, assigned_at)
        VALUES ($1, $2, $3, now())
        ",
        Uuid::now_v7(),
        alliance_id,
        game_account_id
    )
    .execute(executor)
    .await?;
    Ok(())
}

pub async fn insert_strategist(
    executor: impl PgExecutor<'_>,
    alliance_id: Uuid,
    game_account_id: Uuid,
) -> sqlx::Result<()> {
    sqlx::query!(
        r"
        INSERT INTO
            alliance_strategist (id, alliance_id, game_account_id, assigned_at)
        VALUES ($1, $2, $3, now())
        ",
        Uuid::now_v7(),
        alliance_id,
        game_account_id
    )
    .execute(executor)
    .await?;
    Ok(())
}

/// One officer row of the account; true if there was one.
pub async fn delete_one_officer(
    executor: impl PgExecutor<'_>,
    alliance_id: Uuid,
    game_account_id: Uuid,
) -> sqlx::Result<bool> {
    sqlx::query!(
        r"
        DELETE FROM alliance_officer
        WHERE id = (
            SELECT id FROM alliance_officer
            WHERE alliance_id = $1 AND game_account_id = $2 LIMIT 1
        )
        ",
        alliance_id,
        game_account_id
    )
    .execute(executor)
    .await
    .map(|r| r.rows_affected() > 0)
}

/// One strategist row of the account; true if there was one.
pub async fn delete_one_strategist(
    executor: impl PgExecutor<'_>,
    alliance_id: Uuid,
    game_account_id: Uuid,
) -> sqlx::Result<bool> {
    sqlx::query!(
        r"
        DELETE FROM alliance_strategist
        WHERE id = (
            SELECT id FROM alliance_strategist
            WHERE alliance_id = $1 AND game_account_id = $2 LIMIT 1
        )
        ",
        alliance_id,
        game_account_id
    )
    .execute(executor)
    .await
    .map(|r| r.rows_affected() > 0)
}

pub async fn officer_row(
    executor: impl PgExecutor<'_>,
    alliance_id: Uuid,
    game_account_id: Uuid,
) -> sqlx::Result<Option<Uuid>> {
    sqlx::query_scalar!(
        r"
        SELECT id
        FROM alliance_officer
        WHERE alliance_id = $1 AND game_account_id = $2
        LIMIT 1
        ",
        alliance_id,
        game_account_id
    )
    .fetch_optional(executor)
    .await
}

/// The officer becomes the owner; the former owner takes an officer row.
pub async fn swap_owner(
    transaction: &mut PgConnection,
    alliance_id: Uuid,
    officer_row: Uuid,
    former: Uuid,
    new_owner: Uuid,
) -> sqlx::Result<()> {
    sqlx::query!(
        r"
        DELETE FROM alliance_officer
        WHERE id = $1
        ",
        officer_row
    )
    .execute(&mut *transaction)
    .await?;
    insert_officer(&mut *transaction, alliance_id, former).await?;
    sqlx::query!(
        r"
        UPDATE alliance SET owner_id = $2
        WHERE id = $1
        ",
        alliance_id,
        new_owner
    )
    .execute(&mut *transaction)
    .await?;
    Ok(())
}

pub async fn group_size_besides(
    executor: impl PgExecutor<'_>,
    alliance_id: Uuid,
    group: i32,
    game_account_id: Uuid,
) -> sqlx::Result<i64> {
    sqlx::query_scalar!(
        r#"
        SELECT count(id) AS "value!"
        FROM game_account
        WHERE alliance_id = $1 AND alliance_group = $2 AND id <> $3
        "#,
        alliance_id,
        group,
        game_account_id
    )
    .fetch_one(executor)
    .await
}

pub async fn set_group(
    executor: impl PgExecutor<'_>,
    game_account_id: Uuid,
    group: Option<i32>,
) -> sqlx::Result<()> {
    sqlx::query!(
        r"
        UPDATE game_account SET alliance_group = $2
        WHERE id = $1
        ",
        game_account_id,
        group
    )
    .execute(executor)
    .await?;
    Ok(())
}

/// The user's live accounts outside any alliance.
pub async fn accounts_without_alliance(
    executor: impl PgExecutor<'_>,
    user_id: Uuid,
) -> sqlx::Result<Vec<GameAccount>> {
    sqlx::query_as!(
        GameAccount,
        r"
        SELECT
            id,
            user_id,
            alliance_id,
            alliance_group,
            game_pseudo,
            is_primary,
            created_at,
            deleted_at
        FROM game_account
        WHERE user_id = $1 AND alliance_id IS NULL AND deleted_at IS NULL
        ORDER BY ctid
        ",
        user_id
    )
    .fetch_all(executor)
    .await
}

/// Every live account outside an alliance and without a pending invitation (of any alliance).
pub async fn invitable_members(
    executor: impl PgExecutor<'_>,
) -> sqlx::Result<Vec<InvitableAccountResponse>> {
    sqlx::query_as!(
        InvitableAccountResponse,
        r"
        SELECT
            id,
            game_pseudo
        FROM game_account
        WHERE
            alliance_id IS NULL
            AND deleted_at IS NULL
            AND id NOT IN (
                SELECT game_account_id FROM alliance_invitation
                WHERE status = 'PENDING'
            )
        ORDER BY ctid
        "
    )
    .fetch_all(executor)
    .await
}

/// Live accounts neither in, visiting nor invited to visit the alliance.
pub async fn invitable_visitors(
    executor: impl PgExecutor<'_>,
    alliance_id: Uuid,
) -> sqlx::Result<Vec<InvitableAccountResponse>> {
    sqlx::query_as!(
        InvitableAccountResponse,
        r"
        SELECT
            id,
            game_pseudo
        FROM game_account
        WHERE
            deleted_at IS NULL AND id NOT IN (
                SELECT id FROM game_account
                WHERE alliance_id = $1
            )
            AND id NOT IN (
                SELECT game_account_id FROM alliance_visitor
                WHERE alliance_id = $1
            )
            AND id NOT IN (
                SELECT game_account_id FROM alliance_invitation
                WHERE alliance_id = $1 AND status = 'PENDING' AND type = 'VISITOR'
            )
        ORDER BY ctid
        ",
        alliance_id
    )
    .fetch_all(executor)
    .await
}
