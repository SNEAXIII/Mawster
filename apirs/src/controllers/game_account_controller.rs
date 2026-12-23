//! `/game-accounts/*`.

use axum::Json;
use axum::extract::State;
use http::StatusCode;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;
use uuid::Uuid;

use crate::dto::game_account_dto::{
    DeletedGameAccountResponse, GameAccountCreateRequest, GameAccountMasteryResponse,
    GameAccountResponse, MasteryUpsertBody, MasteryUpsertItem,
};
use crate::extractors::current_user_extractor::CurrentUser;
use crate::services::{access_service, game_account_service as service};
use crate::shared::error::{ApiResult, forbidden};
use crate::shared::extract::{self, Path};
use crate::shared::openapi::{ErrorResponse, ValidationErrorResponse, Tagged};
use crate::state::AppState;

const TAG: &str = "Game accounts";

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(create, list_mine))
        .routes(routes!(list_deleted))
        .routes(routes!(get_one, update, delete))
        .routes(routes!(restore))
        .routes(routes!(get_masteries, put_masteries))
        .tagged(TAG)
}

#[utoipa::path(
    post,
    path = "/game-accounts",
    request_body = GameAccountCreateRequest,
    responses(
        (status = 201, description = "Account created", body = GameAccountResponse),
        (status = 400, description = "Account limit reached", body = ErrorResponse),
        (status = 422, description = "Invalid body", body = ValidationErrorResponse),
    ),
)]
async fn create(
    CurrentUser(user): CurrentUser,
    State(state): State<AppState>,
    extract::Json(body): extract::Json<GameAccountCreateRequest>,
) -> ApiResult<(StatusCode, Json<GameAccountResponse>)> {
    let account =
        service::create(&state.pool, user.id, &body.game_pseudo, body.is_primary).await?;
    Ok((StatusCode::CREATED, Json(account)))
}

/// The caller's live accounts.
#[utoipa::path(
    get,
    path = "/game-accounts",
    responses((status = 200, description = "Accounts of the caller", body = Vec<GameAccountResponse>)),
)]
async fn list_mine(
    CurrentUser(user): CurrentUser,
    State(state): State<AppState>,
) -> ApiResult<Json<Vec<GameAccountResponse>>> {
    Ok(Json(service::list_mine(&state.pool, user.id).await?))
}

/// Deleted accounts still inside their restore window.
#[utoipa::path(
    get,
    path = "/game-accounts/deleted",
    responses((status = 200, description = "Restorable accounts", body = Vec<DeletedGameAccountResponse>)),
)]
async fn list_deleted(
    CurrentUser(user): CurrentUser,
    State(state): State<AppState>,
) -> ApiResult<Json<Vec<DeletedGameAccountResponse>>> {
    Ok(Json(service::list_restorable(&state.pool, user.id).await?))
}

#[utoipa::path(
    get,
    path = "/game-accounts/{game_account_id}",
    params(("game_account_id" = Uuid, Path)),
    responses(
        (status = 200, description = "The account", body = GameAccountResponse),
        (status = 403, description = "Not the caller's account", body = ErrorResponse),
        (status = 404, description = "Unknown account", body = ErrorResponse),
    ),
)]
async fn get_one(
    CurrentUser(user): CurrentUser,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<GameAccountResponse>> {
    let account = service::find_owned(&state.pool, id, user.id, false).await?;
    // ponytail: Python never loads the alliance here, so alliance_tag/alliance_name are always null.
    Ok(Json(GameAccountResponse::new(account, None)))
}

#[utoipa::path(
    put,
    path = "/game-accounts/{game_account_id}",
    params(("game_account_id" = Uuid, Path)),
    request_body = GameAccountCreateRequest,
    responses(
        (status = 200, description = "Updated account", body = GameAccountResponse),
        (status = 403, description = "Not the caller's account", body = ErrorResponse),
        (status = 404, description = "Unknown account", body = ErrorResponse),
        (status = 422, description = "Invalid body", body = ValidationErrorResponse),
    ),
)]
async fn update(
    CurrentUser(user): CurrentUser,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    extract::Json(body): extract::Json<GameAccountCreateRequest>,
) -> ApiResult<Json<GameAccountResponse>> {
    let account = service::find_owned(&state.pool, id, user.id, false).await?;
    let updated =
        service::update(&state.pool, &account, &body.game_pseudo, body.is_primary).await?;
    // ponytail: same unloaded alliance as GET: alliance_tag/alliance_name are null.
    Ok(Json(GameAccountResponse::new(updated, None)))
}

/// Soft delete: restorable for a while from `/game-accounts/deleted`.
#[utoipa::path(
    delete,
    path = "/game-accounts/{game_account_id}",
    params(("game_account_id" = Uuid, Path)),
    responses(
        (status = 204, description = "Account deleted"),
        (status = 403, description = "Not the caller's account", body = ErrorResponse),
        (status = 404, description = "Unknown account", body = ErrorResponse),
        (status = 409, description = "Already deleted, or still in or owning an alliance", body = ErrorResponse),
    ),
)]
async fn delete(
    CurrentUser(user): CurrentUser,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> ApiResult<StatusCode> {
    let account = service::find_owned(&state.pool, id, user.id, false).await?;
    service::delete(&state.pool, &account).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    post,
    path = "/game-accounts/{game_account_id}/restore",
    params(("game_account_id" = Uuid, Path)),
    responses(
        (status = 200, description = "Restored account", body = GameAccountResponse),
        (status = 403, description = "Not the caller's account", body = ErrorResponse),
        (status = 404, description = "Unknown account", body = ErrorResponse),
        (status = 409, description = "Account is not deleted", body = ErrorResponse),
        (status = 410, description = "Restore window over", body = ErrorResponse),
    ),
)]
async fn restore(
    CurrentUser(user): CurrentUser,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<GameAccountResponse>> {
    let account = service::find_owned(&state.pool, id, user.id, true).await?;
    Ok(Json(service::restore(&state.pool, &account).await?))
}

/// Every mastery with the account's levels; allies who may see the roster can read it too.
#[utoipa::path(
    get,
    path = "/game-accounts/{game_account_id}/masteries",
    params(("game_account_id" = Uuid, Path)),
    responses(
        (status = 200, description = "Masteries", body = Vec<GameAccountMasteryResponse>),
        (status = 403, description = "Roster not visible to the caller", body = ErrorResponse),
        (status = 404, description = "Unknown account", body = ErrorResponse),
    ),
)]
async fn get_masteries(
    CurrentUser(user): CurrentUser,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Vec<GameAccountMasteryResponse>>> {
    let account = service::find(&state.pool, id, false)
        .await?
        .ok_or_else(|| crate::shared::error::not_found(service::GAME_ACCOUNT_NOT_FOUND))?;
    if account.user_id != user.id
        && !access_service::can_view_roster(&state.pool, user.id, &account).await?
    {
        return Err(forbidden(service::NOT_YOUR_GAME_ACCOUNT));
    }
    Ok(Json(service::masteries(&state.pool, id).await?))
}

#[utoipa::path(
    put,
    path = "/game-accounts/{game_account_id}/masteries",
    params(("game_account_id" = Uuid, Path)),
    request_body = Vec<MasteryUpsertItem>,
    responses(
        (status = 200, description = "Masteries after the upsert", body = Vec<GameAccountMasteryResponse>),
        (status = 403, description = "Not the caller's account", body = ErrorResponse),
        (status = 404, description = "Unknown account or mastery", body = ErrorResponse),
        (status = 422, description = "Invalid body", body = ValidationErrorResponse),
    ),
)]
async fn put_masteries(
    CurrentUser(user): CurrentUser,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    extract::Json(body): extract::Json<MasteryUpsertBody>,
) -> ApiResult<Json<Vec<GameAccountMasteryResponse>>> {
    service::find_owned(&state.pool, id, user.id, false).await?;
    Ok(Json(service::upsert_masteries(&state.pool, id, &body.0).await?))
}
