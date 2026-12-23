//! Seasons, their war format and the saga roles of each season.

use serde::{Deserialize, Serialize};
use sqlx::{PgExecutor, PgPool};
use uuid::Uuid;
use validator::Validate;

use crate::enums::game::{SeasonFormat, SeasonStatus};
use crate::shared::error::{ApiResult, conflict, forbidden, not_found};

/// `WarFormatConfig`: the structural numbers of a season format.
#[derive(Debug, Clone, Copy)]
pub struct FormatParams {
    pub max_defenders_per_player: i64,
    pub max_attackers_per_member: i64,
    pub max_fights_per_member: i64,
    pub node_count: i32,
    pub max_ko_count: i32,
}

pub const fn for_format(format: SeasonFormat) -> FormatParams {
    match format {
        SeasonFormat::Regular => FormatParams {
            max_defenders_per_player: 5,
            max_attackers_per_member: 3,
            max_fights_per_member: 10,
            node_count: 50,
            max_ko_count: 3,
        },
        SeasonFormat::BigThing => FormatParams {
            max_defenders_per_player: 1,
            max_attackers_per_member: 2,
            max_fights_per_member: 2,
            node_count: 10,
            max_ko_count: 10,
        },
    }
}

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct Season {
    pub id: Uuid,
    pub number: i32,
    pub status: SeasonStatus,
    pub format: SeasonFormat,
}

#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct SeasonResponse {
    pub id: Uuid,
    pub number: i32,
    pub status: SeasonStatus,
    pub format: SeasonFormat,
    pub max_defenders_per_player: i64,
    pub max_attackers_per_member: i64,
    pub node_count: i32,
}

impl From<Season> for SeasonResponse {
    fn from(season: Season) -> Self {
        let params = for_format(season.format);
        Self {
            id: season.id,
            number: season.number,
            status: season.status,
            format: season.format,
            max_defenders_per_player: params.max_defenders_per_player,
            max_attackers_per_member: params.max_attackers_per_member,
            node_count: params.node_count,
        }
    }
}

#[derive(Debug, Deserialize, Serialize, Validate, utoipa::ToSchema)]
pub struct SeasonCreateRequest {
    #[validate(range(min = 1, max = 9999))]
    pub number: i32,
    #[serde(default = "regular")]
    pub format: SeasonFormat,
}

const fn regular() -> SeasonFormat {
    SeasonFormat::Regular
}

#[derive(Debug, Deserialize, Serialize, Validate, utoipa::ToSchema)]
pub struct SagaRoleUpsertRequest {
    #[serde(default)]
    pub is_saga_attacker: bool,
    #[serde(default)]
    pub is_saga_defender: bool,
}

#[derive(Debug, Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct SagaRoleResponse {
    pub season_id: Uuid,
    pub champion_id: Uuid,
    pub is_saga_attacker: bool,
    pub is_saga_defender: bool,
}

const SEASON_NOT_FOUND: &str = "Season not found";
const SEASON_CURRENT_EXISTS: &str =
    "A current season already exists; close it before opening or creating another";

/// The single non-ended season (upcoming or active): source of the war format.
pub async fn current<'e>(executor: impl PgExecutor<'e>) -> sqlx::Result<Option<Season>> {
    sqlx::query_as("SELECT id, number, status, format FROM season WHERE status <> 'ENDED' LIMIT 1")
        .fetch_optional(executor)
        .await
}

pub async fn current_format<'e>(executor: impl PgExecutor<'e>) -> sqlx::Result<SeasonFormat> {
    Ok(current(executor).await?.map_or(SeasonFormat::Regular, |s| s.format))
}

/// The live season (status active): scope of stats and ranking.
pub async fn active<'e>(executor: impl PgExecutor<'e>) -> sqlx::Result<Option<Season>> {
    sqlx::query_as("SELECT id, number, status, format FROM season WHERE status = 'ACTIVE' LIMIT 1")
        .fetch_optional(executor)
        .await
}

pub async fn all(pool: &PgPool) -> sqlx::Result<Vec<Season>> {
    sqlx::query_as("SELECT id, number, status, format FROM season ORDER BY number DESC")
        .fetch_all(pool)
        .await
}

pub async fn regular_seasons(pool: &PgPool) -> sqlx::Result<Vec<Season>> {
    sqlx::query_as("SELECT id, number, status, format FROM season WHERE format = 'REGULAR' ORDER BY number DESC")
        .fetch_all(pool)
        .await
}

pub async fn by_number(pool: &PgPool, number: i32) -> ApiResult<Season> {
    sqlx::query_as("SELECT id, number, status, format FROM season WHERE number = $1")
        .bind(number)
        .fetch_optional(pool)
        .await?
        .ok_or_else(|| not_found(SEASON_NOT_FOUND))
}

async fn get(pool: &PgPool, id: Uuid) -> ApiResult<Season> {
    sqlx::query_as("SELECT id, number, status, format FROM season WHERE id = $1")
        .bind(id)
        .fetch_optional(pool)
        .await?
        .ok_or_else(|| not_found(SEASON_NOT_FOUND))
}

pub async fn create(pool: &PgPool, number: i32, format: SeasonFormat) -> ApiResult<Season> {
    let taken: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM season WHERE number = $1)")
        .bind(number)
        .fetch_one(pool)
        .await?;
    if taken {
        return Err(conflict("A season with this number already exists"));
    }
    if current(pool).await?.is_some() {
        return Err(conflict(SEASON_CURRENT_EXISTS));
    }
    Ok(sqlx::query_as(
        "INSERT INTO season (id, number, status, format) VALUES ($1, $2, 'UPCOMING', $3) RETURNING id, number, status, format",
    )
    .bind(Uuid::now_v7())
    .bind(number)
    .bind(format)
    .fetch_one(pool)
    .await?)
}

async fn set_status(pool: &PgPool, id: Uuid, status: SeasonStatus) -> sqlx::Result<Season> {
    sqlx::query_as("UPDATE season SET status = $2 WHERE id = $1 RETURNING id, number, status, format")
        .bind(id)
        .bind(status)
        .fetch_one(pool)
        .await
}

pub async fn open(pool: &PgPool, id: Uuid) -> ApiResult<Season> {
    let season = get(pool, id).await?;
    if current(pool).await?.is_some_and(|c| c.id != season.id) {
        return Err(conflict(SEASON_CURRENT_EXISTS));
    }
    Ok(set_status(pool, id, SeasonStatus::Active).await?)
}

pub async fn revert(pool: &PgPool, id: Uuid) -> ApiResult<Season> {
    let season = get(pool, id).await?;
    if season.status != SeasonStatus::Ended {
        return Err(conflict("Only a closed season can be reverted to pre-season"));
    }
    if current(pool).await?.is_some() {
        return Err(conflict(SEASON_CURRENT_EXISTS));
    }
    Ok(set_status(pool, id, SeasonStatus::Upcoming).await?)
}

pub async fn close(pool: &PgPool, id: Uuid) -> ApiResult<Season> {
    get(pool, id).await?;
    Ok(set_status(pool, id, SeasonStatus::Ended).await?)
}

pub async fn saga_roles(pool: &PgPool, season_id: Uuid) -> sqlx::Result<Vec<SagaRoleResponse>> {
    sqlx::query_as(
        "SELECT season_id, champion_id, is_saga_attacker, is_saga_defender FROM champion_saga_role WHERE season_id = $1 ORDER BY ctid",
    )
    .bind(season_id)
    .fetch_all(pool)
    .await
}

/// No existence check on the season or the champion: a dangling id is a 500, as in Python.
pub async fn upsert_saga_role(pool: &PgPool, season_id: Uuid, champion_id: Uuid, body: &SagaRoleUpsertRequest) -> ApiResult<SagaRoleResponse> {
    Ok(sqlx::query_as(
        "INSERT INTO champion_saga_role (id, season_id, champion_id, is_saga_attacker, is_saga_defender) \
         VALUES ($1, $2, $3, $4, $5) ON CONFLICT (season_id, champion_id) DO UPDATE \
         SET is_saga_attacker = EXCLUDED.is_saga_attacker, is_saga_defender = EXCLUDED.is_saga_defender \
         RETURNING season_id, champion_id, is_saga_attacker, is_saga_defender",
    )
    .bind(Uuid::now_v7())
    .bind(season_id)
    .bind(champion_id)
    .bind(body.is_saga_attacker)
    .bind(body.is_saga_defender)
    .fetch_one(pool)
    .await?)
}

/// `FightRecordService.assert_user_in_alliance`: a member (any account) or a visitor.
pub async fn assert_user_in_alliance(pool: &PgPool, user_id: Uuid) -> ApiResult<()> {
    let ok: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM game_account WHERE user_id = $1 AND alliance_id IS NOT NULL) \
         OR EXISTS(SELECT 1 FROM alliance_visitor v JOIN game_account g ON g.id = v.game_account_id WHERE g.user_id = $1)",
    )
    .bind(user_id)
    .fetch_one(pool)
    .await?;
    if ok { Ok(()) } else { Err(forbidden("User must belong to or visit an alliance")) }
}
