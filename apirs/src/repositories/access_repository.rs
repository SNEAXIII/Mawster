//! SQL of the cross-alliance access checks.

use sqlx::PgExecutor;
use uuid::Uuid;

/// Alliances the user takes part in: as a member through any live account, or as a visitor.
pub async fn viewer_alliance_ids(
    executor: impl PgExecutor<'_>,
    user_id: Uuid,
) -> sqlx::Result<Vec<Uuid>> {
    sqlx::query_scalar!(
        r#"
        SELECT alliance_id AS "alliance_id!"
        FROM game_account
        WHERE user_id = $1 AND deleted_at IS NULL AND alliance_id IS NOT NULL
        UNION
        SELECT v.alliance_id
        FROM alliance_visitor v
        JOIN game_account g ON g.id = v.game_account_id
        WHERE g.user_id = $1 AND g.deleted_at IS NULL
        "#,
        user_id
    )
    .fetch_all(executor)
    .await
}

/// True if the account visits one of these alliances.
pub async fn visits_any(
    executor: impl PgExecutor<'_>,
    game_account_id: Uuid,
    alliance_ids: &[Uuid],
) -> sqlx::Result<bool> {
    sqlx::query_scalar!(
        r#"
        SELECT
            EXISTS(
                SELECT 1 FROM alliance_visitor
                WHERE game_account_id = $1 AND alliance_id = ANY($2)
            ) AS "value!"
        "#,
        game_account_id,
        alliance_ids
    )
    .fetch_one(executor)
    .await
}

/// The live account owning the live alliance or holding an officer / strategist row, the owner first.
pub async fn rank_account(
    executor: impl PgExecutor<'_>,
    user_id: Uuid,
    alliance_id: Uuid,
    officer: bool,
    strategist: bool,
) -> sqlx::Result<Option<Uuid>> {
    sqlx::query_scalar!(
        r"
        SELECT g.id
        FROM game_account g
        JOIN alliance a ON a.id = $2
        WHERE
            g.user_id = $1
            AND g.deleted_at IS NULL
            AND a.deleted_at IS NULL
            AND (a.owner_id = g.id OR ($3 AND EXISTS (
                SELECT 1 FROM alliance_officer o
                WHERE o.alliance_id = $2 AND o.game_account_id = g.id
            ))
            OR ($4 AND EXISTS (
                SELECT 1 FROM alliance_strategist s
                WHERE s.alliance_id = $2 AND s.game_account_id = g.id
            )))
        ORDER BY (a.owner_id = g.id) DESC, g.created_at, g.id
        LIMIT 1
        ",
        user_id,
        alliance_id,
        officer,
        strategist
    )
    .fetch_optional(executor)
    .await
}

/// Any game account of the user in the alliance, deleted ones included.
pub async fn is_member(
    executor: impl PgExecutor<'_>,
    user_id: Uuid,
    alliance_id: Uuid,
) -> sqlx::Result<bool> {
    sqlx::query_scalar!(
        r#"
        SELECT
            EXISTS(
                SELECT 1 FROM game_account
                WHERE user_id = $1 AND alliance_id = $2
            ) AS "value!"
        "#,
        user_id,
        alliance_id
    )
    .fetch_one(executor)
    .await
}

/// The user's live account visiting the alliance.
pub async fn visitor_account(
    executor: impl PgExecutor<'_>,
    alliance_id: Uuid,
    user_id: Uuid,
) -> sqlx::Result<Option<Uuid>> {
    sqlx::query_scalar!(
        r"
        SELECT g.id
        FROM game_account g
        JOIN alliance_visitor v ON v.game_account_id = g.id
        WHERE v.alliance_id = $1 AND g.user_id = $2 AND g.deleted_at IS NULL
        ORDER BY g.created_at, g.id
        LIMIT 1
        ",
        alliance_id,
        user_id
    )
    .fetch_optional(executor)
    .await
}
