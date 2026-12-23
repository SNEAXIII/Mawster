//! `/game-accounts/*`.

use axum::extract::State;
use axum::routing::{get, post};
use axum::{Json, Router};
use http::StatusCode;
use uuid::Uuid;

use crate::dto::game_account_dto::{
    DeletedGameAccountResponse, GameAccountCreateRequest, GameAccountMasteryResponse,
    GameAccountResponse, MasteryUpsertBody,
};
use crate::extractors::current_user_extractor::CurrentUser;
use crate::services::{access_service, game_account_service as service};
use crate::shared::error::{ApiResult, forbidden};
use crate::shared::extract::{self, Path};
use crate::state::AppState;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/game-accounts", post(create).get(list_mine))
        .route("/game-accounts/deleted", get(list_deleted))
        .route(
            "/game-accounts/{id}",
            get(get_one).put(update).delete(delete),
        )
        .route("/game-accounts/{id}/restore", post(restore))
        .route(
            "/game-accounts/{id}/masteries",
            get(get_masteries).put(put_masteries),
        )
}

async fn create(
    CurrentUser(user): CurrentUser,
    State(state): State<AppState>,
    extract::Json(body): extract::Json<GameAccountCreateRequest>,
) -> ApiResult<(StatusCode, Json<GameAccountResponse>)> {
    let account =
        service::create(&state.pool, user.id, &body.game_pseudo, body.is_primary).await?;
    Ok((StatusCode::CREATED, Json(account)))
}

async fn list_mine(
    CurrentUser(user): CurrentUser,
    State(state): State<AppState>,
) -> ApiResult<Json<Vec<GameAccountResponse>>> {
    Ok(Json(service::list_mine(&state.pool, user.id).await?))
}

async fn list_deleted(
    CurrentUser(user): CurrentUser,
    State(state): State<AppState>,
) -> ApiResult<Json<Vec<DeletedGameAccountResponse>>> {
    Ok(Json(service::list_restorable(&state.pool, user.id).await?))
}

async fn get_one(
    CurrentUser(user): CurrentUser,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<GameAccountResponse>> {
    let account = service::find_owned(&state.pool, id, user.id, false).await?;
    // ponytail: Python never loads the alliance here, so alliance_tag/alliance_name are always null.
    Ok(Json(GameAccountResponse::new(account, None)))
}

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

async fn delete(
    CurrentUser(user): CurrentUser,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> ApiResult<StatusCode> {
    let account = service::find_owned(&state.pool, id, user.id, false).await?;
    service::delete(&state.pool, &account).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn restore(
    CurrentUser(user): CurrentUser,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<GameAccountResponse>> {
    let account = service::find_owned(&state.pool, id, user.id, true).await?;
    Ok(Json(service::restore(&state.pool, &account).await?))
}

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

async fn put_masteries(
    CurrentUser(user): CurrentUser,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    extract::Json(body): extract::Json<MasteryUpsertBody>,
) -> ApiResult<Json<Vec<GameAccountMasteryResponse>>> {
    service::find_owned(&state.pool, id, user.id, false).await?;
    Ok(Json(service::upsert_masteries(&state.pool, id, &body.0).await?))
}
