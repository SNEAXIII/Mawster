//! SQL of vision imports, their jobs, predictions and corrections.

use chrono::{DateTime, Utc};
use sqlx::{PgConnection, PgExecutor};
use uuid::Uuid;

use crate::enums::game::{VisionImportStatus, VisionJobStatus};
use crate::models::vision_model::{Import, Job, PredictionRow};

pub async fn find_import(executor: impl PgExecutor<'_>, id: Uuid) -> sqlx::Result<Option<Import>> {
    sqlx::query_as!(
        Import,
        r"
        SELECT
            id,
            game_account_id,
            created_at,
            status,
            screens_total,
            screens_done,
            share_dataset
        FROM vision_import
        WHERE id = $1
        ",
        id
    )
    .fetch_optional(executor)
    .await
}

pub async fn find_job(executor: impl PgExecutor<'_>, id: Uuid) -> sqlx::Result<Option<Job>> {
    sqlx::query_as!(
        Job,
        r"
        SELECT
            id,
            import_id,
            status,
            object_key,
            filename,
            error
        FROM vision_job
        WHERE id = $1
        ",
        id
    )
    .fetch_optional(executor)
    .await
}

pub async fn jobs(executor: impl PgExecutor<'_>, ids: &[Uuid]) -> sqlx::Result<Vec<Job>> {
    sqlx::query_as!(
        Job,
        r"
        SELECT
            id,
            import_id,
            status,
            object_key,
            filename,
            error
        FROM vision_job
        WHERE id = ANY($1)
        ",
        ids
    )
    .fetch_all(executor)
    .await
}

/// `VisionProgressService.sync`: `screens_done` and the status recounted from the jobs.
pub async fn sync_progress(conn: &mut PgConnection, import_id: Uuid) -> sqlx::Result<Import> {
    sqlx::query_as!(
        Import,
        r"
        WITH c AS (
            SELECT count(*)::int AS n FROM vision_job
            WHERE import_id = $1 AND status IN ('DONE', 'FAILED')
        )

        UPDATE vision_import SET
            screens_done = c.n,
            status
            = (
                CASE
                    WHEN c.n >= screens_total THEN 'DONE' WHEN
                        c.n > 0
                        THEN 'RUNNING'
                    ELSE 'PENDING'
                END
            )::visionimportstatus
        FROM c
        WHERE id = $1 RETURNING
            id,
            game_account_id,
            created_at,
            status,
            screens_total,
            screens_done,
            share_dataset
        ",
        import_id
    )
    .fetch_one(conn)
    .await
}

pub async fn set_job(
    conn: &mut PgConnection,
    id: Uuid,
    status: VisionJobStatus,
    error: Option<&str>,
) -> sqlx::Result<()> {
    sqlx::query!(
        r"
        UPDATE vision_job SET status = $2, error = $3
        WHERE id = $1
        ",
        id,
        status,
        error
    )
    .execute(conn)
    .await
    .map(|_| ())
}

/// `object_key`: where the job's screenshot lives, derived from `id`.
pub async fn insert_job(
    conn: &mut PgConnection,
    (id, object_key): (Uuid, String),
    import_id: Uuid,
    status: VisionJobStatus,
    filename: Option<&str>,
) -> sqlx::Result<Job> {
    sqlx::query!(
        r"
        INSERT INTO
            vision_job (
                id,
                created_at,
                import_id,
                status,
                object_key,
                filename,
                attempts,
                missing_cells
            )
        VALUES ($1, $2, $3, $4, $5, $6, 0, 0)
        ",
        id,
        Utc::now(),
        import_id,
        status,
        &object_key,
        filename
    )
    .execute(conn)
    .await?;
    Ok(Job {
        id,
        import_id,
        status,
        object_key,
        filename: filename.map(str::to_owned),
        error: None,
    })
}

pub async fn insert_import(
    conn: &mut PgConnection,
    game_account_id: Uuid,
    status: VisionImportStatus,
    total: usize,
    share_dataset: bool,
) -> sqlx::Result<Import> {
    sqlx::query_as!(
        Import,
        r"
        INSERT INTO
            vision_import (
                id,
                created_at,
                game_account_id,
                status,
                screens_total,
                screens_done,
                share_dataset
            )
        VALUES ($1, $2, $3, $4, $5, 0, $6) RETURNING
            id,
            game_account_id,
            created_at,
            status,
            screens_total,
            screens_done,
            share_dataset
        ",
        Uuid::now_v7(),
        Utc::now(),
        game_account_id,
        status,
        i32::try_from(total).unwrap_or(i32::MAX),
        share_dataset
    )
    .fetch_one(conn)
    .await
}

/// Screenshots queued by the user since `since`, over every account, whatever their status.
pub async fn screens_since(
    executor: impl PgExecutor<'_>,
    user_id: Uuid,
    since: DateTime<Utc>,
) -> sqlx::Result<i64> {
    sqlx::query_scalar!(
        r#"
        SELECT count(j.id) AS "value!"
        FROM vision_job j
        JOIN vision_import i ON i.id = j.import_id
        JOIN game_account g ON g.id = i.game_account_id
        WHERE g.user_id = $1 AND i.created_at > $2
        "#,
        user_id,
        since
    )
    .fetch_one(executor)
    .await
}

/// The import still awaiting attention: created after `retained_since`, not closed, and no upload
/// stuck from before `uploading_since`.
pub async fn open_import(
    executor: impl PgExecutor<'_>,
    game_account_id: Uuid,
    retained_since: DateTime<Utc>,
    uploading_since: DateTime<Utc>,
) -> sqlx::Result<Option<Import>> {
    sqlx::query_as!(
        Import,
        r"
        SELECT
            id,
            game_account_id,
            created_at,
            status,
            screens_total,
            screens_done,
            share_dataset
        FROM vision_import i
        WHERE
            i.game_account_id = $1
            AND i.status NOT IN ('CONFIRMED', 'CANCELLED')
            AND i.created_at > $2
            AND (
                NOT EXISTS (
                    SELECT 1 FROM vision_job j
                    WHERE j.import_id = i.id AND j.status = 'AWAITING_UPLOAD'
                )
                OR i.created_at > $3
            )
        ORDER BY i.created_at DESC, i.id DESC
        LIMIT 1
        ",
        game_account_id,
        retained_since,
        uploading_since
    )
    .fetch_optional(executor)
    .await
}

pub async fn set_import_status(
    executor: impl PgExecutor<'_>,
    id: Uuid,
    status: VisionImportStatus,
) -> sqlx::Result<()> {
    sqlx::query!(
        r"
        UPDATE vision_import SET status = $2
        WHERE id = $1
        ",
        id,
        status
    )
    .execute(executor)
    .await?;
    Ok(())
}

pub async fn jobs_by_creation(
    executor: impl PgExecutor<'_>,
    import_id: Uuid,
) -> sqlx::Result<Vec<Job>> {
    sqlx::query_as!(
        Job,
        r"
        SELECT
            id,
            import_id,
            status,
            object_key,
            filename,
            error
        FROM vision_job
        WHERE import_id = $1
        ORDER BY created_at, ctid
        ",
        import_id
    )
    .fetch_all(executor)
    .await
}

/// Heap order, as Python's relationship loads them.
pub async fn jobs_by_storage(
    executor: impl PgExecutor<'_>,
    import_id: Uuid,
) -> sqlx::Result<Vec<Job>> {
    sqlx::query_as!(
        Job,
        r"
        SELECT
            id,
            import_id,
            status,
            object_key,
            filename,
            error
        FROM vision_job
        WHERE import_id = $1
        ORDER BY ctid
        ",
        import_id
    )
    .fetch_all(executor)
    .await
}

pub async fn prediction_count(executor: impl PgExecutor<'_>, import_id: Uuid) -> sqlx::Result<i64> {
    sqlx::query_scalar!(
        r#"
        SELECT count(p.id) AS "value!"
        FROM vision_prediction p
        JOIN vision_job j ON j.id = p.job_id
        WHERE j.import_id = $1
        "#,
        import_id
    )
    .fetch_one(executor)
    .await
}

pub struct JobKey {
    pub id: Uuid,
    pub status: VisionJobStatus,
    pub object_key: String,
}

pub async fn job_keys(executor: impl PgExecutor<'_>, import_id: Uuid) -> sqlx::Result<Vec<JobKey>> {
    sqlx::query_as!(
        JobKey,
        r"
        SELECT
            id,
            status,
            object_key
        FROM vision_job
        WHERE import_id = $1
        ORDER BY created_at, ctid
        ",
        import_id
    )
    .fetch_all(executor)
    .await
}

pub async fn predictions_of_jobs(
    executor: impl PgExecutor<'_>,
    ids: &[Uuid],
) -> sqlx::Result<Vec<PredictionRow>> {
    sqlx::query_as!(
        PredictionRow,
        r"
        SELECT
            p.id,
            p.job_id,
            p.champion_name,
            p.champion_class,
            p.stars,
            p.rank,
            p.signature,
            p.ascension,
            p.confidence,
            p.preview_left,
            p.preview_right,
            p.preview_top,
            p.preview_bottom
        FROM vision_prediction p
        WHERE p.job_id = ANY($1)
        ",
        ids
    )
    .fetch_all(executor)
    .await
}

pub async fn predictions_of_import(
    executor: impl PgExecutor<'_>,
    import_id: Uuid,
) -> sqlx::Result<Vec<PredictionRow>> {
    sqlx::query_as!(
        PredictionRow,
        r"
        SELECT
            p.id,
            p.job_id,
            p.champion_name,
            p.champion_class,
            p.stars,
            p.rank,
            p.signature,
            p.ascension,
            p.confidence,
            p.preview_left,
            p.preview_right,
            p.preview_top,
            p.preview_bottom
        FROM vision_prediction p
        JOIN vision_job j ON j.id = p.job_id
        WHERE j.import_id = $1
        ",
        import_id
    )
    .fetch_all(executor)
    .await
}

pub async fn insert_correction(
    executor: impl PgExecutor<'_>,
    import_id: Uuid,
    prediction_id: Uuid,
    field: &str,
    predicted: Option<String>,
    confirmed: String,
) -> sqlx::Result<()> {
    sqlx::query!(
        r"
        INSERT INTO
            vision_correction (
                id, created_at, import_id, prediction_id, field, predicted, corrected
            )
        VALUES ($1, $2, $3, $4, $5, $6, $7)
        ",
        Uuid::now_v7(),
        Utc::now(),
        import_id,
        prediction_id,
        field,
        predicted,
        confirmed
    )
    .execute(executor)
    .await?;
    Ok(())
}

pub async fn predictions(
    executor: impl PgExecutor<'_>,
    ids: &[Uuid],
) -> sqlx::Result<Vec<PredictionRow>> {
    sqlx::query_as!(
        PredictionRow,
        r"
        SELECT
            p.id,
            p.job_id,
            p.champion_name,
            p.champion_class,
            p.stars,
            p.rank,
            p.signature,
            p.ascension,
            p.confidence,
            p.preview_left,
            p.preview_right,
            p.preview_top,
            p.preview_bottom
        FROM vision_prediction p
        WHERE p.id = ANY($1)
        ",
        ids
    )
    .fetch_all(executor)
    .await
}

pub async fn confirm(
    executor: impl PgExecutor<'_>,
    import_id: Uuid,
    share_dataset: bool,
) -> sqlx::Result<()> {
    sqlx::query!(
        r"
        UPDATE vision_import SET status = 'CONFIRMED', share_dataset = $2
        WHERE id = $1
        ",
        import_id,
        share_dataset
    )
    .execute(executor)
    .await?;
    Ok(())
}
