//! `/statistics/*` for an alliance: season ratios, champion usage, war deaths.

use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use uuid::Uuid;
use validator::Validate;

use crate::repositories::{alliance_repository, statistic_repository as repo};
use crate::services::access_service::{ALLIANCE_NOT_FOUND, is_visitor};
use crate::shared::error::{ApiResult, forbidden, not_found};

/// `SeasonService.get_display_season`'s id unless one is given.
pub async fn resolve_season(pool: &PgPool, season_id: Option<Uuid>) -> sqlx::Result<Option<Uuid>> {
    if season_id.is_some() {
        return Ok(season_id);
    }
    Ok(crate::services::war_service::display_season(pool).await?.map(|s| s.id))
}

#[derive(Debug, Deserialize, Validate, utoipa::IntoParams)]
pub struct SeasonStatsQuery {
    pub season_id: Option<Uuid>,
    pub war_id: Option<Uuid>,
}

pub use crate::dto::statistic_dto::PlayerSeasonStatsResponse;

pub async fn season_statistics(pool: &PgPool, user_id: Uuid, alliance_id: Uuid, q: &SeasonStatsQuery) -> ApiResult<Vec<PlayerSeasonStatsResponse>> {
    // ponytail: an outsider gets a 404 here but a 403 "Forbidden" on the two other alliance stats.
    if !alliance_repository::exists(pool, alliance_id).await? || !is_visitor(pool, user_id, alliance_id).await? {
        return Err(not_found(ALLIANCE_NOT_FOUND));
    }
    let Some(season) = resolve_season(pool, q.season_id).await? else {
        return Ok(vec![]);
    };
    Ok(repo::season_player_stats(pool, season, alliance_id, q.war_id).await?)
}

async fn assert_visible(pool: &PgPool, user_id: Uuid, alliance_id: Uuid) -> ApiResult<()> {
    if !alliance_repository::exists(pool, alliance_id).await? {
        return Err(not_found(ALLIANCE_NOT_FOUND));
    }
    if !is_visitor(pool, user_id, alliance_id).await? {
        return Err(forbidden("Forbidden"));
    }
    Ok(())
}

#[derive(Debug, Deserialize, Validate, utoipa::IntoParams)]
pub struct ChampionUsageQuery {
    pub game_account_id: Option<Uuid>,
    pub war_id: Option<Uuid>,
    pub alliance_group: Option<i32>,
    #[serde(default, deserialize_with = "crate::shared::extract::py_bool::option")]
    pub deathless: Option<bool>,
    #[serde(default = "attacker")]
    #[validate(regex(path = *PERSPECTIVE_RE))]
    pub perspective: String,
    pub season_id: Option<Uuid>,
}

pub fn attacker() -> String {
    "attacker".into()
}

pub use crate::repositories::statistic_repository::NOT_FOUGHT_KOS;

pub static PERSPECTIVE_RE: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
    #[allow(clippy::unwrap_used)]
    regex::Regex::new("^(attacker|defender)$").unwrap()
});

pub use crate::dto::statistic_dto::ChampionUsage;

pub async fn champion_usage(pool: &PgPool, user_id: Uuid, alliance_id: Uuid, q: &ChampionUsageQuery) -> ApiResult<Vec<ChampionUsage>> {
    assert_visible(pool, user_id, alliance_id).await?;
    let Some(season) = resolve_season(pool, q.season_id).await? else {
        return Ok(vec![]);
    };
    Ok(repo::alliance_champion_usage(pool, alliance_id, season, q).await?)
}

#[derive(Debug, Deserialize, Validate, utoipa::IntoParams)]
pub struct SeasonQuery {
    pub season_id: Option<Uuid>,
}

#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct WarBattlegroupDeaths {
    pub battlegroup: i32,
    pub deaths: i32,
}

/// Totals and averages stay out: the table derives them from these rows.
#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct SeasonWarStatsResponse {
    pub war_id: Uuid,
    pub war_number: usize,
    pub opponent_name: String,
    pub win: Option<bool>,
    pub opponent_deaths: Option<i32>,
    pub total_deaths: i64,
    pub battlegroups: Vec<WarBattlegroupDeaths>,
}

/// Deaths per war and battlegroup; planning errors stay in: it is the real death count.
pub async fn season_wars(pool: &PgPool, user_id: Uuid, alliance_id: Uuid, season_id: Option<Uuid>) -> ApiResult<Vec<SeasonWarStatsResponse>> {
    assert_visible(pool, user_id, alliance_id).await?;
    let Some(season) = resolve_season(pool, season_id).await? else {
        return Ok(vec![]);
    };
    let rows = repo::season_war_deaths(pool, alliance_id, season).await?;
    let mut wars: Vec<SeasonWarStatsResponse> = Vec::new();
    for (id, opponent_name, win, opponent_deaths, bg, deaths) in rows {
        if !wars.iter().any(|w| w.war_id == id) {
            let war_number = wars.len() + 1;
            wars.push(SeasonWarStatsResponse {
                war_id: id, war_number, opponent_name, win, opponent_deaths, total_deaths: 0, battlegroups: vec![],
            });
        }
        let Some(battlegroup) = bg else { continue };
        if let Some(war) = wars.iter_mut().find(|w| w.war_id == id) {
            war.battlegroups.push(WarBattlegroupDeaths { battlegroup, deaths });
            war.total_deaths += i64::from(deaths);
        }
    }
    Ok(wars)
}
