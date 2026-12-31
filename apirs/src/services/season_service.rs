//! Seasons, their war format and the saga roles of each season.

use serde::{Deserialize, Serialize};
use sqlx::{PgExecutor, PgPool};
use uuid::Uuid;
use validator::Validate;

use crate::enums::game::{SeasonFormat, SeasonStatus};
use crate::repositories::season_repository;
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

pub use crate::models::season_model::Season;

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

pub use crate::dto::season_dto::SagaRoleResponse;

const SEASON_NOT_FOUND: &str = "Season not found";
const SEASON_CURRENT_EXISTS: &str =
    "A current season already exists; close it before opening or creating another";

/// The single non-ended season (upcoming or active): source of the war format.
pub async fn current<'e>(executor: impl PgExecutor<'e>) -> sqlx::Result<Option<Season>> {
    season_repository::current(executor).await
}

pub async fn current_format<'e>(executor: impl PgExecutor<'e>) -> sqlx::Result<SeasonFormat> {
    Ok(current(executor)
        .await?
        .map_or(SeasonFormat::Regular, |s| s.format))
}

/// The live season (status active): scope of stats and ranking.
pub async fn active<'e>(executor: impl PgExecutor<'e>) -> sqlx::Result<Option<Season>> {
    season_repository::active(executor).await
}

pub async fn all(pool: &PgPool) -> sqlx::Result<Vec<Season>> {
    season_repository::all(pool).await
}

pub async fn by_number(pool: &PgPool, number: i32) -> ApiResult<Season> {
    season_repository::by_number(pool, number)
        .await?
        .ok_or_else(|| not_found(SEASON_NOT_FOUND))
}

async fn get(pool: &PgPool, id: Uuid) -> ApiResult<Season> {
    season_repository::find(pool, id)
        .await?
        .ok_or_else(|| not_found(SEASON_NOT_FOUND))
}

pub async fn create(pool: &PgPool, number: i32, format: SeasonFormat) -> ApiResult<Season> {
    if season_repository::number_taken(pool, number).await? {
        return Err(conflict("A season with this number already exists"));
    }
    if current(pool).await?.is_some() {
        return Err(conflict(SEASON_CURRENT_EXISTS));
    }
    Ok(season_repository::insert(pool, number, format).await?)
}

pub async fn open(pool: &PgPool, id: Uuid) -> ApiResult<Season> {
    let season = get(pool, id).await?;
    if current(pool).await?.is_some_and(|c| c.id != season.id) {
        return Err(conflict(SEASON_CURRENT_EXISTS));
    }
    Ok(season_repository::set_status(pool, id, SeasonStatus::Active).await?)
}

pub async fn revert(pool: &PgPool, id: Uuid) -> ApiResult<Season> {
    let season = get(pool, id).await?;
    if season.status != SeasonStatus::Ended {
        return Err(conflict(
            "Only a closed season can be reverted to pre-season",
        ));
    }
    if current(pool).await?.is_some() {
        return Err(conflict(SEASON_CURRENT_EXISTS));
    }
    Ok(season_repository::set_status(pool, id, SeasonStatus::Upcoming).await?)
}

pub async fn close(pool: &PgPool, id: Uuid) -> ApiResult<Season> {
    get(pool, id).await?;
    Ok(season_repository::set_status(pool, id, SeasonStatus::Ended).await?)
}

pub async fn saga_roles(pool: &PgPool, season_id: Uuid) -> sqlx::Result<Vec<SagaRoleResponse>> {
    season_repository::saga_roles(pool, season_id).await
}

/// No existence check on the season or the champion: a dangling id is a 500, as in Python.
pub async fn upsert_saga_role(
    pool: &PgPool,
    season_id: Uuid,
    champion_id: Uuid,
    body: &SagaRoleUpsertRequest,
) -> ApiResult<SagaRoleResponse> {
    Ok(season_repository::upsert_saga_role(
        pool,
        season_id,
        champion_id,
        body.is_saga_attacker,
        body.is_saga_defender,
    )
    .await?)
}

/// `FightRecordService.assert_user_in_alliance`: a member (any account) or a visitor.
pub async fn guard_user_in_alliance(pool: &PgPool, user_id: Uuid) -> ApiResult<()> {
    if season_repository::user_in_some_alliance(pool, user_id).await? {
        Ok(())
    } else {
        Err(forbidden("User must belong to or visit an alliance"))
    }
}
