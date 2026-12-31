//! SQL of the alliance visitors.

use sqlx::PgExecutor;
use uuid::Uuid;

use crate::dto::alliance_dto::AllianceVisitorResponse;

pub async fn is_visitor(
    executor: impl PgExecutor<'_>,
    alliance_id: Uuid,
    game_account_id: Uuid,
) -> sqlx::Result<bool> {
    sqlx::query_scalar!(
        r#"
        SELECT
            EXISTS(
                SELECT 1 FROM alliance_visitor
                WHERE alliance_id = $1 AND game_account_id = $2
            ) AS "value!"
        "#,
        alliance_id,
        game_account_id
    )
    .fetch_one(executor)
    .await
}

pub async fn count(executor: impl PgExecutor<'_>, alliance_id: Uuid) -> sqlx::Result<i64> {
    sqlx::query_scalar!(
        r#"
        SELECT count(id) AS "value!" FROM alliance_visitor
        WHERE alliance_id = $1
        "#,
        alliance_id
    )
    .fetch_one(executor)
    .await
}

pub async fn insert(
    executor: impl PgExecutor<'_>,
    alliance_id: Uuid,
    game_account_id: Uuid,
) -> sqlx::Result<()> {
    sqlx::query!(
        r"
        INSERT INTO
            alliance_visitor (id, alliance_id, game_account_id, visited_at)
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

pub async fn delete_all(
    executor: impl PgExecutor<'_>,
    alliance_id: Uuid,
    game_account_id: Uuid,
) -> sqlx::Result<()> {
    sqlx::query!(
        r"
        DELETE FROM alliance_visitor
        WHERE alliance_id = $1 AND game_account_id = $2
        ",
        alliance_id,
        game_account_id
    )
    .execute(executor)
    .await?;
    Ok(())
}

pub async fn of_alliance(
    executor: impl PgExecutor<'_>,
    alliance_id: Uuid,
) -> sqlx::Result<Vec<AllianceVisitorResponse>> {
    sqlx::query_as!(
        AllianceVisitorResponse,
        r"
        SELECT
            v.game_account_id,
            g.game_pseudo,
            v.id,
            v.alliance_id,
            v.visited_at
        FROM alliance_visitor v
        JOIN game_account g ON g.id = v.game_account_id
        WHERE v.alliance_id = $1
        ORDER BY v.ctid
        ",
        alliance_id
    )
    .fetch_all(executor)
    .await
}

/// True if a visit was removed.
pub async fn delete_one(
    executor: impl PgExecutor<'_>,
    alliance_id: Uuid,
    game_account_id: Uuid,
) -> sqlx::Result<bool> {
    sqlx::query!(
        r"
        DELETE FROM alliance_visitor
        WHERE id = (
            SELECT id FROM alliance_visitor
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
