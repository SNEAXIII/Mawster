//! `/champion-users/*`: rosters and upgrade requests.

use crate::shared::openapi::{ErrorResponse, ValidationErrorResponse, Tagged};
use utoipa_axum::routes;
use utoipa_axum::router::OpenApiRouter;
use axum::Json;
use axum::extract::State;
use http::StatusCode;
use uuid::Uuid;

use crate::dto::champion_user_dto::{
    AttackPreferenceUpdateRequest, ChampionUserBulkRequest, ChampionUserCreateRequest,
    ChampionUserDetailResponse, ChampionUserResponse, UpgradeRequestCreate, UpgradeRequestResponse,
};
use crate::extractors::current_user_extractor::CurrentUser;
use crate::models::champion_user_model::ChampionUser;
use crate::services::access_service;
use crate::services::game_account_service::{self, GAME_ACCOUNT_NOT_FOUND};
use crate::services::roster_service::{self as service, CHAMPION_USER_NOT_FOUND, NOT_YOUR_CHAMPION};
use crate::shared::error::{ApiResult, forbidden, not_found};
use crate::shared::extract::{self, Path};
use crate::state::AppState;

const TAG: &str = "Roster";

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(create))
        .routes(routes!(bulk))
        .routes(routes!(by_account))
        .routes(routes!(set_attack_preference))
        .routes(routes!(get_one, update, delete_one))
        .routes(routes!(upgrade))
        .routes(routes!(ascend))
        .routes(routes!(create_upgrade))
        .routes(routes!(upgrades_by_account))
        .routes(routes!(cancel_upgrade))
        .tagged(TAG)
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

/// Add a champion to one of the caller's rosters; an entry at the same star level is updated instead.
#[utoipa::path(
    post,
    path = "/champion-users",
    request_body = ChampionUserCreateRequest,
    responses(
        (status = 201, description = "Roster entry", body = ChampionUserResponse),
        (status = 400, description = "Invalid rarity, signature or ascension", body = ErrorResponse),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Not the caller's account", body = ErrorResponse),
        (status = 404, description = "Unknown account or champion", body = ErrorResponse),
        (status = 422, description = "Invalid body", body = ValidationErrorResponse),
    ),
)]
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

/// Add or update several champions, by name.
#[utoipa::path(
    post,
    path = "/champion-users/bulk",
    request_body = ChampionUserBulkRequest,
    responses(
        (status = 201, description = "The entries written", body = Vec<ChampionUserDetailResponse>),
        (status = 400, description = "Invalid rarity, signature or ascension", body = ErrorResponse),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Not the caller's account", body = ErrorResponse),
        (status = 404, description = "Unknown account or champion", body = ErrorResponse),
        (status = 422, description = "Invalid body", body = ValidationErrorResponse),
    ),
)]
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

/// A roster, for its owner or allies allowed to see it.
#[utoipa::path(
    get,
    path = "/champion-users/by-account/{game_account_id}",
    params(("game_account_id" = Uuid, Path)),
    responses(
        (status = 200, description = "Roster entries", body = Vec<ChampionUserDetailResponse>),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Roster not visible to the caller", body = ErrorResponse),
        (status = 404, description = "Unknown account", body = ErrorResponse),
    ),
)]
async fn by_account(
    CurrentUser(user): CurrentUser,
    State(state): State<AppState>,
    Path(game_account_id): Path<Uuid>,
) -> ApiResult<Json<Vec<ChampionUserDetailResponse>>> {
    viewable_account(&state, game_account_id, user.id, "You can only view your own roster or rosters of alliance members").await?;
    Ok(Json(service::roster_of(&state.pool, game_account_id).await?))
}

#[utoipa::path(
    patch,
    path = "/champion-users/{champion_user_id}/attack-preference",
    params(("champion_user_id" = Uuid, Path, description = "Roster entry id")),
    request_body = AttackPreferenceUpdateRequest,
    responses(
        (status = 200, description = "Updated entry", body = ChampionUserResponse),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Entry not on one of the caller's accounts", body = ErrorResponse),
        (status = 404, description = "Unknown roster entry", body = ErrorResponse),
        (status = 422, description = "Invalid body", body = ValidationErrorResponse),
    ),
)]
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

#[utoipa::path(
    get,
    path = "/champion-users/{champion_user_id}",
    params(("champion_user_id" = Uuid, Path, description = "Roster entry id")),
    responses(
        (status = 200, description = "Roster entry", body = ChampionUserResponse),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Entry not on one of the caller's accounts", body = ErrorResponse),
        (status = 404, description = "Unknown roster entry", body = ErrorResponse),
    ),
)]
async fn get_one(
    CurrentUser(user): CurrentUser,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<ChampionUserResponse>> {
    Ok(Json((&own_entry(&state, id, user.id).await?).into()))
}

/// Set rarity and signature; the other fields of the body are ignored.
#[utoipa::path(
    put,
    path = "/champion-users/{champion_user_id}",
    params(("champion_user_id" = Uuid, Path, description = "Roster entry id")),
    request_body = ChampionUserCreateRequest,
    responses(
        (status = 200, description = "Updated entry", body = ChampionUserResponse),
        (status = 400, description = "Invalid rarity or signature", body = ErrorResponse),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Entry not on one of the caller's accounts", body = ErrorResponse),
        (status = 404, description = "Unknown roster entry", body = ErrorResponse),
        (status = 422, description = "Invalid body", body = ValidationErrorResponse),
    ),
)]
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

#[utoipa::path(
    delete,
    path = "/champion-users/{champion_user_id}",
    params(("champion_user_id" = Uuid, Path, description = "Roster entry id")),
    responses(
        (status = 204, description = "Entry removed"),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Entry not on one of the caller's accounts", body = ErrorResponse),
        (status = 404, description = "Unknown roster entry", body = ErrorResponse),
    ),
)]
async fn delete_one(
    CurrentUser(user): CurrentUser,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> ApiResult<StatusCode> {
    own_entry(&state, id, user.id).await?;
    service::delete(&state.pool, id).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// One rank up.
#[utoipa::path(
    patch,
    path = "/champion-users/{champion_user_id}/upgrade",
    params(("champion_user_id" = Uuid, Path, description = "Roster entry id")),
    responses(
        (status = 200, description = "Upgraded entry", body = ChampionUserResponse),
        (status = 400, description = "Already at maximum rank", body = ErrorResponse),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Entry not on one of the caller's accounts", body = ErrorResponse),
        (status = 404, description = "Unknown roster entry", body = ErrorResponse),
    ),
)]
async fn upgrade(
    CurrentUser(user): CurrentUser,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<ChampionUserResponse>> {
    let entry = own_entry(&state, id, user.id).await?;
    Ok(Json((&service::upgrade(&state.pool, &entry).await?).into()))
}

/// One ascension level up.
#[utoipa::path(
    patch,
    path = "/champion-users/{champion_user_id}/ascend",
    params(("champion_user_id" = Uuid, Path, description = "Roster entry id")),
    responses(
        (status = 200, description = "Ascended entry", body = ChampionUserResponse),
        (status = 400, description = "Not ascendable, or already at maximum", body = ErrorResponse),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Entry not on one of the caller's accounts", body = ErrorResponse),
        (status = 404, description = "Unknown roster entry", body = ErrorResponse),
    ),
)]
async fn ascend(
    CurrentUser(user): CurrentUser,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<ChampionUserResponse>> {
    let entry = own_entry(&state, id, user.id).await?;
    Ok(Json((&service::ascend(&state.pool, &entry).await?).into()))
}

/// Ask for a rank up: on one's own entry, or as an officer of the owner's alliance.
#[utoipa::path(
    post,
    path = "/champion-users/upgrade-requests",
    request_body = UpgradeRequestCreate,
    responses(
        (status = 201, description = "Upgrade request", body = UpgradeRequestResponse),
        (status = 400, description = "Invalid or lower rarity, or no game account", body = ErrorResponse),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Not an officer of the owner's alliance", body = ErrorResponse),
        (status = 404, description = "Unknown roster entry or account", body = ErrorResponse),
        (status = 409, description = "Same request already pending", body = ErrorResponse),
        (status = 422, description = "Invalid body", body = ValidationErrorResponse),
    ),
)]
async fn create_upgrade(
    CurrentUser(user): CurrentUser,
    State(state): State<AppState>,
    extract::Json(body): extract::Json<UpgradeRequestCreate>,
) -> ApiResult<(StatusCode, Json<UpgradeRequestResponse>)> {
    let id = service::request_upgrade(&state.pool, user.id, body.champion_user_id, &body.requested_rarity).await?;
    Ok((StatusCode::CREATED, Json(service::upgrade_request_by_id(&state.pool, id).await?)))
}

#[utoipa::path(
    get,
    path = "/champion-users/upgrade-requests/by-account/{game_account_id}",
    params(("game_account_id" = Uuid, Path)),
    responses(
        (status = 200, description = "Pending upgrade requests", body = Vec<UpgradeRequestResponse>),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Roster not visible to the caller", body = ErrorResponse),
        (status = 404, description = "Unknown account", body = ErrorResponse),
    ),
)]
async fn upgrades_by_account(
    CurrentUser(user): CurrentUser,
    State(state): State<AppState>,
    Path(game_account_id): Path<Uuid>,
) -> ApiResult<Json<Vec<UpgradeRequestResponse>>> {
    viewable_account(&state, game_account_id, user.id, "Not authorized to view these upgrade requests").await?;
    Ok(Json(service::pending_upgrades(&state.pool, game_account_id).await?))
}

/// Officers of the owner's alliance only.
#[utoipa::path(
    delete,
    path = "/champion-users/upgrade-requests/{request_id}",
    params(("request_id" = Uuid, Path)),
    responses(
        (status = 204, description = "Request cancelled"),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Not an officer of the owner's alliance", body = ErrorResponse),
        (status = 404, description = "Unknown request", body = ErrorResponse),
    ),
)]
async fn cancel_upgrade(
    CurrentUser(user): CurrentUser,
    State(state): State<AppState>,
    Path(request_id): Path<Uuid>,
) -> ApiResult<StatusCode> {
    service::cancel_upgrade_request(&state.pool, user.id, request_id).await?;
    Ok(StatusCode::NO_CONTENT)
}
