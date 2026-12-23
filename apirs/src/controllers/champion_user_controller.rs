//! `/champion-users/*`: rosters and upgrade requests.

use axum::extract::State;
use axum::routing::{delete, get, patch, post};
use axum::{Json, Router};
use http::StatusCode;
use uuid::Uuid;

use crate::dto::champion_user_dto::{
    AttackPreferenceUpdateRequest, ChampionUserBulkRequest, ChampionUserCreateRequest,
    ChampionUserDetailResponse, ChampionUserResponse, UpgradeRequestCreate, UpgradeRequestResponse,
};
use crate::extractors::current_user_extractor::CurrentUser;
use crate::models::champion_user_model::ChampionUser;
use crate::services::access_service::{self, Rank};
use crate::services::game_account_service::{self, GAME_ACCOUNT_NOT_FOUND};
use crate::services::roster_service::{self as service, CHAMPION_USER_NOT_FOUND, NOT_YOUR_CHAMPION};
use crate::shared::error::{ApiResult, bad_request, forbidden, not_found};
use crate::shared::extract::{self, Path};
use crate::state::AppState;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/champion-users", post(create))
        .route("/champion-users/bulk", post(bulk))
        .route("/champion-users/by-account/{game_account_id}", get(by_account))
        .route("/champion-users/{champion_user_id}/attack-preference", patch(set_attack_preference))
        .route(
            "/champion-users/{champion_user_id}",
            get(get_one).put(update).delete(delete_one),
        )
        .route("/champion-users/{champion_user_id}/upgrade", patch(upgrade))
        .route("/champion-users/{champion_user_id}/ascend", patch(ascend))
        .route("/champion-users/upgrade-requests", post(create_upgrade))
        .route("/champion-users/upgrade-requests/by-account/{game_account_id}", get(upgrades_by_account))
        .route("/champion-users/upgrade-requests/{request_id}", delete(cancel_upgrade))
}

/// 404 when missing, 403 unless it sits on one of the caller's live accounts.
async fn own_entry(state: &AppState, id: Uuid, user_id: Uuid) -> ApiResult<ChampionUser> {
    let entry = service::find(&state.pool, id)
        .await?
        .ok_or_else(|| not_found(CHAMPION_USER_NOT_FOUND))?;
    let account = game_account_service::find(&state.pool, entry.game_account_id, false).await?;
    if account.is_none_or(|account| account.user_id != user_id) {
        return Err(forbidden(NOT_YOUR_CHAMPION));
    }
    Ok(entry)
}

async fn own_account_for_add(state: &AppState, id: Uuid, user_id: Uuid) -> ApiResult<()> {
    let account = game_account_service::find(&state.pool, id, false)
        .await?
        .ok_or_else(|| not_found(GAME_ACCOUNT_NOT_FOUND))?;
    if account.user_id != user_id {
        return Err(forbidden("You can only add champions to your own game accounts"));
    }
    Ok(())
}

async fn create(
    CurrentUser(user): CurrentUser,
    State(state): State<AppState>,
    extract::Json(body): extract::Json<ChampionUserCreateRequest>,
) -> ApiResult<(StatusCode, Json<ChampionUserResponse>)> {
    own_account_for_add(&state, body.game_account_id, user.id).await?;
    let entry = service::create(
        &state.pool,
        body.game_account_id,
        body.champion_id,
        &body.rarity,
        body.signature,
        body.attack_preference,
        body.ascension,
    )
    .await?;
    Ok((StatusCode::CREATED, Json((&entry).into())))
}

async fn bulk(
    CurrentUser(user): CurrentUser,
    State(state): State<AppState>,
    extract::Json(body): extract::Json<ChampionUserBulkRequest>,
) -> ApiResult<(StatusCode, Json<Vec<ChampionUserDetailResponse>>)> {
    own_account_for_add(&state, body.game_account_id, user.id).await?;
    let entries = service::bulk_add(&state.pool, body.game_account_id, &body.champions).await?;
    Ok((StatusCode::CREATED, Json(entries)))
}

async fn viewable_account(state: &AppState, id: Uuid, user_id: Uuid, refusal: &str) -> ApiResult<()> {
    let account = game_account_service::find(&state.pool, id, false)
        .await?
        .ok_or_else(|| not_found(GAME_ACCOUNT_NOT_FOUND))?;
    if account.user_id != user_id && !access_service::can_view_roster(&state.pool, user_id, &account).await? {
        return Err(forbidden(refusal.to_owned()));
    }
    Ok(())
}

async fn by_account(
    CurrentUser(user): CurrentUser,
    State(state): State<AppState>,
    Path(game_account_id): Path<Uuid>,
) -> ApiResult<Json<Vec<ChampionUserDetailResponse>>> {
    viewable_account(&state, game_account_id, user.id, "You can only view your own roster or rosters of alliance members").await?;
    Ok(Json(service::roster_of(&state.pool, game_account_id).await?))
}

async fn set_attack_preference(
    CurrentUser(user): CurrentUser,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    extract::Json(body): extract::Json<AttackPreferenceUpdateRequest>,
) -> ApiResult<Json<ChampionUserResponse>> {
    own_entry(&state, id, user.id).await?;
    let entry = service::set_attack_preference(&state.pool, id, body.attack_preference).await?;
    Ok(Json((&entry).into()))
}

async fn get_one(
    CurrentUser(user): CurrentUser,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<ChampionUserResponse>> {
    Ok(Json((&own_entry(&state, id, user.id).await?).into()))
}

async fn update(
    CurrentUser(user): CurrentUser,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    extract::Json(body): extract::Json<ChampionUserCreateRequest>,
) -> ApiResult<Json<ChampionUserResponse>> {
    own_entry(&state, id, user.id).await?;
    let entry = service::update(&state.pool, id, &body.rarity, body.signature).await?;
    Ok(Json((&entry).into()))
}

async fn delete_one(
    CurrentUser(user): CurrentUser,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> ApiResult<StatusCode> {
    own_entry(&state, id, user.id).await?;
    service::delete(&state.pool, id).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn upgrade(
    CurrentUser(user): CurrentUser,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<ChampionUserResponse>> {
    let entry = own_entry(&state, id, user.id).await?;
    Ok(Json((&service::upgrade(&state.pool, &entry).await?).into()))
}

async fn ascend(
    CurrentUser(user): CurrentUser,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<ChampionUserResponse>> {
    let entry = own_entry(&state, id, user.id).await?;
    Ok(Json((&service::ascend(&state.pool, &entry).await?).into()))
}

async fn create_upgrade(
    CurrentUser(user): CurrentUser,
    State(state): State<AppState>,
    extract::Json(body): extract::Json<UpgradeRequestCreate>,
) -> ApiResult<(StatusCode, Json<UpgradeRequestResponse>)> {
    let entry = service::find(&state.pool, body.champion_user_id)
        .await?
        .ok_or_else(|| not_found(CHAMPION_USER_NOT_FOUND))?;
    let target = game_account_service::find(&state.pool, entry.game_account_id, false)
        .await?
        .ok_or_else(|| not_found(GAME_ACCOUNT_NOT_FOUND))?;
    // ponytail: every account of the caller counts here, deleted ones included.
    let mine: Vec<(Uuid, Option<Uuid>)> = sqlx::query_as(
        "SELECT id, alliance_id FROM game_account WHERE user_id = $1 ORDER BY created_at, id",
    )
    .bind(user.id)
    .fetch_all(&state.pool)
    .await?;
    if target.user_id != user.id {
        let Some(alliance_id) = target.alliance_id else {
            return Err(forbidden("Target is not in an alliance"));
        };
        access_service::require_rank(&state.pool, alliance_id, user.id, Rank::Officer).await?;
    }
    let requester = target
        .alliance_id
        .and_then(|alliance_id| mine.iter().find(|(_, a)| *a == Some(alliance_id)))
        .or_else(|| mine.first())
        .map(|(id, _)| *id)
        .ok_or_else(|| bad_request("No game account found"))?;
    let id = service::create_upgrade_request(&state.pool, body.champion_user_id, requester, &body.requested_rarity).await?;
    Ok((StatusCode::CREATED, Json(service::upgrade_request_by_id(&state.pool, id).await?)))
}

async fn upgrades_by_account(
    CurrentUser(user): CurrentUser,
    State(state): State<AppState>,
    Path(game_account_id): Path<Uuid>,
) -> ApiResult<Json<Vec<UpgradeRequestResponse>>> {
    viewable_account(&state, game_account_id, user.id, "Not authorized to view these upgrade requests").await?;
    Ok(Json(service::pending_upgrades(&state.pool, game_account_id).await?))
}

async fn cancel_upgrade(
    CurrentUser(user): CurrentUser,
    State(state): State<AppState>,
    Path(request_id): Path<Uuid>,
) -> ApiResult<StatusCode> {
    let champion_user_id: Uuid = sqlx::query_scalar("SELECT champion_user_id FROM requested_upgrade WHERE id = $1")
        .bind(request_id)
        .fetch_optional(&state.pool)
        .await?
        .ok_or_else(|| not_found("Upgrade request not found"))?;
    let entry = service::find(&state.pool, champion_user_id)
        .await?
        .ok_or_else(|| not_found(CHAMPION_USER_NOT_FOUND))?;
    let target = game_account_service::find(&state.pool, entry.game_account_id, false).await?;
    let Some(alliance_id) = target.and_then(|target| target.alliance_id) else {
        return Err(forbidden("Not authorized to cancel this upgrade request"));
    };
    access_service::require_rank(&state.pool, alliance_id, user.id, Rank::Officer).await?;
    sqlx::query("DELETE FROM requested_upgrade WHERE id = $1").bind(request_id).execute(&state.pool).await?;
    Ok(StatusCode::NO_CONTENT)
}
