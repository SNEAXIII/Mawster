//! SQL of the ascension requests.

use sqlx::PgExecutor;
use uuid::Uuid;

use crate::dto::ascension_dto::AscensionRequestResponse;

pub async fn requested_champion_ids(executor: impl PgExecutor<'_>) -> sqlx::Result<Vec<Uuid>> {
    sqlx::query_scalar!("SELECT champion_id FROM ascension_request")
        .fetch_all(executor)
        .await
}

/// Already requested, concurrently or not: the first requester stays.
pub async fn insert(
    executor: impl PgExecutor<'_>,
    champion_id: Uuid,
    requester: Uuid,
) -> sqlx::Result<()> {
    sqlx::query!(
        r"
        INSERT INTO
            ascension_request (id, created_at, champion_id, requester_user_id)
        VALUES ($1, now(), $2, $3) ON CONFLICT DO NOTHING
        ",
        Uuid::now_v7(),
        champion_id,
        requester
    )
    .execute(executor)
    .await?;
    Ok(())
}

pub async fn pending(executor: impl PgExecutor<'_>) -> sqlx::Result<Vec<AscensionRequestResponse>> {
    sqlx::query_as!(
        AscensionRequestResponse,
        r#"
        SELECT
            r.id,
            c.name AS champion_name,
            c.image_url,
            u.login AS requester_login
        FROM ascension_request r
        JOIN champion c ON c.id = r.champion_id
        JOIN "user" u ON u.id = r.requester_user_id
        ORDER BY r.created_at, r.id
        "#
    )
    .fetch_all(executor)
    .await
}

pub async fn find_requested_champion_id(
    executor: impl PgExecutor<'_>,
    request_id: Uuid,
) -> sqlx::Result<Option<Uuid>> {
    sqlx::query_scalar!(
        r"
        SELECT champion_id FROM ascension_request
        WHERE id = $1
        ",
        request_id
    )
    .fetch_optional(executor)
    .await
}

pub async fn delete(executor: impl PgExecutor<'_>, request_id: Uuid) -> sqlx::Result<bool> {
    let result = sqlx::query!(
        r"
        DELETE FROM ascension_request
        WHERE id = $1
        ",
        request_id
    )
    .execute(executor)
    .await?;
    Ok(result.rows_affected() > 0)
}
