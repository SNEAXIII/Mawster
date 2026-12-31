//! SQL of seasons and their saga roles.

use sqlx::PgExecutor;
use uuid::Uuid;

use crate::dto::season_dto::SagaRoleResponse;
use crate::enums::game::{SeasonFormat, SeasonStatus};
use crate::models::season_model::Season;

/// The single non-ended season (upcoming or active).
pub async fn current(executor: impl PgExecutor<'_>) -> sqlx::Result<Option<Season>> {
    sqlx::query_as!(
        Season,
        r"
        SELECT
            id,
            number,
            status,
            format
        FROM season
        WHERE status <> 'ENDED' LIMIT 1
        "
    )
    .fetch_optional(executor)
    .await
}

pub async fn active(executor: impl PgExecutor<'_>) -> sqlx::Result<Option<Season>> {
    sqlx::query_as!(
        Season,
        r"
        SELECT
            id,
            number,
            status,
            format
        FROM season
        WHERE status = 'ACTIVE' LIMIT 1
        "
    )
    .fetch_optional(executor)
    .await
}

pub async fn all(executor: impl PgExecutor<'_>) -> sqlx::Result<Vec<Season>> {
    sqlx::query_as!(
        Season,
        r"
        SELECT
            id,
            number,
            status,
            format
        FROM season
        ORDER BY number DESC
        "
    )
    .fetch_all(executor)
    .await
}

pub async fn regular(executor: impl PgExecutor<'_>) -> sqlx::Result<Vec<Season>> {
    sqlx::query_as!(
        Season,
        r"
        SELECT
            id,
            number,
            status,
            format
        FROM season
        WHERE format = 'REGULAR'
        ORDER BY number DESC
        "
    )
    .fetch_all(executor)
    .await
}

pub async fn by_number(executor: impl PgExecutor<'_>, number: i32) -> sqlx::Result<Option<Season>> {
    sqlx::query_as!(
        Season,
        r"
        SELECT
            id,
            number,
            status,
            format
        FROM season
        WHERE number = $1
        ",
        number
    )
    .fetch_optional(executor)
    .await
}

pub async fn find(executor: impl PgExecutor<'_>, id: Uuid) -> sqlx::Result<Option<Season>> {
    sqlx::query_as!(
        Season,
        r"
        SELECT
            id,
            number,
            status,
            format
        FROM season
        WHERE id = $1
        ",
        id
    )
    .fetch_optional(executor)
    .await
}

pub async fn number_taken(executor: impl PgExecutor<'_>, number: i32) -> sqlx::Result<bool> {
    sqlx::query_scalar!(
        r#"
        SELECT EXISTS(
            SELECT 1 FROM season
            WHERE number = $1
        ) AS "value!"
        "#,
        number
    )
    .fetch_one(executor)
    .await
}

pub async fn insert(
    executor: impl PgExecutor<'_>,
    number: i32,
    format: SeasonFormat,
) -> sqlx::Result<Season> {
    sqlx::query_as!(
        Season,
        r"
        INSERT INTO season (id, number, status, format) VALUES
            ($1, $2, 'UPCOMING', $3)
        RETURNING id, number, status, format
        ",
        Uuid::now_v7(),
        number,
        format
    )
    .fetch_one(executor)
    .await
}

pub async fn set_status(
    executor: impl PgExecutor<'_>,
    id: Uuid,
    status: SeasonStatus,
) -> sqlx::Result<Season> {
    sqlx::query_as!(
        Season,
        r"
        UPDATE season SET status = $2
        WHERE id = $1 RETURNING id, number, status, format
        ",
        id,
        status
    )
    .fetch_one(executor)
    .await
}

pub async fn saga_roles(
    executor: impl PgExecutor<'_>,
    season_id: Uuid,
) -> sqlx::Result<Vec<SagaRoleResponse>> {
    sqlx::query_as!(
        SagaRoleResponse,
        r"
        SELECT
            season_id,
            champion_id,
            is_saga_attacker,
            is_saga_defender
        FROM champion_saga_role
        WHERE season_id = $1
        ORDER BY ctid
        ",
        season_id
    )
    .fetch_all(executor)
    .await
}

pub async fn saga_roles_of(
    executor: impl PgExecutor<'_>,
    season_ids: &[Uuid],
) -> sqlx::Result<Vec<SagaRoleResponse>> {
    sqlx::query_as!(
        SagaRoleResponse,
        r"
        SELECT
            season_id,
            champion_id,
            is_saga_attacker,
            is_saga_defender
        FROM champion_saga_role
        WHERE season_id = ANY($1)
        ",
        season_ids
    )
    .fetch_all(executor)
    .await
}

pub async fn upsert_saga_role(
    executor: impl PgExecutor<'_>,
    season_id: Uuid,
    champion_id: Uuid,
    attacker: bool,
    defender: bool,
) -> sqlx::Result<SagaRoleResponse> {
    sqlx::query_as!(
        SagaRoleResponse,
        r"
        INSERT INTO
            champion_saga_role (
                id, season_id, champion_id, is_saga_attacker, is_saga_defender
            )
        VALUES ($1, $2, $3, $4, $5) ON CONFLICT (season_id, champion_id) DO UPDATE
            SET
                is_saga_attacker = excluded.is_saga_attacker,
                is_saga_defender = excluded.is_saga_defender
        RETURNING season_id, champion_id, is_saga_attacker, is_saga_defender
        ",
        Uuid::now_v7(),
        season_id,
        champion_id,
        attacker,
        defender
    )
    .fetch_one(executor)
    .await
}

/// A member (any account) or a visitor of some alliance.
pub async fn user_in_some_alliance(
    executor: impl PgExecutor<'_>,
    user_id: Uuid,
) -> sqlx::Result<bool> {
    sqlx::query_scalar!(
        r#"
        SELECT
            EXISTS (
                SELECT 1 FROM game_account
                WHERE user_id = $1 AND alliance_id IS NOT NULL
            )
            OR EXISTS (
                SELECT 1
                FROM alliance_visitor v
                JOIN game_account g ON g.id = v.game_account_id
                WHERE g.user_id = $1
            ) AS "value!"
        "#,
        user_id
    )
    .fetch_one(executor)
    .await
}
