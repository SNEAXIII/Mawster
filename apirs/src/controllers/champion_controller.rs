//! `/champions` (any user) and `/admin/champions` (admins, audited).

use axum::Json;
use axum::extract::State;
use axum::middleware::from_fn_with_state;
use axum::routing::MethodRouter;
use serde_json::json;
use utoipa_axum::router::{OpenApiRouter, UtoipaMethodRouterExt};
use utoipa_axum::routes;
use uuid::Uuid;

use crate::dto::champion_dto::{
    ChampionAscendableResponse, ChampionListQuery, ChampionLoadRequest, ChampionLoadResponse,
    ChampionPaginatedResponse, ChampionPrefightResponse, ChampionResponse, ChampionSevenStarsResponse,
    ChampionUpdateAliasRequest,
};
use crate::extractors::admin_extractor::AdminUser;
use crate::extractors::current_user_extractor::CurrentUser;
use crate::services::champion_service as service;
use crate::shared::audit::{Audit, BodyModel, Dto, NoBody, audited};
use crate::shared::error::{ApiError, ApiResult};
use crate::shared::extract::{self, Path, Query, ValidList};
use crate::shared::openapi::{ErrorResponse, MessageResponse, ValidationErrorResponse, Tagged};
use crate::state::AppState;

/// Wrap one admin route in the audit layer, `M` being its body model.
pub fn audit<M: BodyModel>(audit: &Audit, route: MethodRouter<AppState>) -> MethodRouter<AppState> {
    route.layer(from_fn_with_state(audit.clone(), audited::<M>))
}

const TAG: &str = "Champions";

pub fn router(a: &Audit) -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(list))
        .routes(routes!(get_one))
        .routes(routes!(update_alias).map(|r| audit::<Dto<ChampionUpdateAliasRequest>>(a, r)))
        .routes(routes!(toggle_ascendable).map(|r| audit::<NoBody>(a, r)))
        .routes(routes!(toggle_seven_stars).map(|r| audit::<NoBody>(a, r)))
        .routes(routes!(toggle_prefight).map(|r| audit::<NoBody>(a, r)))
        .routes(routes!(load).map(|r| audit::<Dto<ValidList<ChampionLoadRequest>>>(a, r)))
        .routes(routes!(delete_one).map(|r| audit::<NoBody>(a, r)))
        .tagged(TAG)
}

/// Paginated, filterable champion list; saga filters need a `season_id`.
#[utoipa::path(
    get,
    path = "/champions",
    params(ChampionListQuery),
    responses(
        (status = 200, description = "One page of champions", body = ChampionPaginatedResponse),
        (status = 422, description = "Invalid query, or a saga filter without a season", body = ValidationErrorResponse),
    ),
)]
async fn list(
    _user: CurrentUser,
    State(state): State<AppState>,
    Query(query): Query<ChampionListQuery>,
) -> ApiResult<Json<ChampionPaginatedResponse>> {
    if query.season_id.is_none() && (query.is_saga_attacker.is_some() || query.is_saga_defender.is_some()) {
        return Err(ApiError::Detail(
            http::StatusCode::UNPROCESSABLE_ENTITY,
            json!("Un filtre saga nécessite une saison"),
        ));
    }
    Ok(Json(service::list(&state.pool, &query).await?))
}

#[utoipa::path(
    get,
    path = "/champions/{champion_id}",
    params(("champion_id" = Uuid, Path)),
    responses(
        (status = 200, description = "The champion, saga flags always false", body = ChampionResponse),
        (status = 404, description = "Unknown champion", body = ErrorResponse),
    ),
)]
async fn get_one(
    _user: CurrentUser,
    State(state): State<AppState>,
    Path(champion_id): Path<Uuid>,
) -> ApiResult<Json<ChampionResponse>> {
    let champion = service::get(&state.pool, champion_id).await?;
    Ok(Json(ChampionResponse::new(champion, (false, false))))
}

#[utoipa::path(
    patch,
    path = "/admin/champions/{champion_id}/alias",
    params(("champion_id" = Uuid, Path)),
    request_body = ChampionUpdateAliasRequest,
    responses(
        (status = 200, description = "Alias updated", body = MessageResponse),
        (status = 403, description = "Not an admin", body = ErrorResponse),
        (status = 404, description = "Unknown champion", body = ErrorResponse),
        (status = 422, description = "Invalid body", body = ValidationErrorResponse),
    ),
)]
async fn update_alias(
    _admin: AdminUser,
    State(state): State<AppState>,
    Path(champion_id): Path<Uuid>,
    extract::Json(body): extract::Json<ChampionUpdateAliasRequest>,
) -> ApiResult<Json<MessageResponse>> {
    service::update_alias(&state.pool, champion_id, body.alias.as_deref()).await?;
    Ok(Json(MessageResponse::new("Alias du champion mis à jour avec succès")))
}

#[utoipa::path(
    patch,
    path = "/admin/champions/{champion_id}/ascendable",
    params(("champion_id" = Uuid, Path)),
    responses(
        (status = 200, description = "Flag flipped", body = ChampionAscendableResponse),
        (status = 403, description = "Not an admin", body = ErrorResponse),
        (status = 404, description = "Unknown champion", body = ErrorResponse),
    ),
)]
async fn toggle_ascendable(
    _admin: AdminUser,
    State(state): State<AppState>,
    Path(champion_id): Path<Uuid>,
) -> ApiResult<Json<ChampionAscendableResponse>> {
    let value = service::toggle_ascendable(&state.pool, champion_id).await?;
    Ok(Json(ChampionAscendableResponse {
        message: "Statut d'ascension du champion mis à jour avec succès".into(),
        is_ascendable: value,
    }))
}

#[utoipa::path(
    patch,
    path = "/admin/champions/{champion_id}/seven-stars",
    params(("champion_id" = Uuid, Path)),
    responses(
        (status = 200, description = "Flag flipped", body = ChampionSevenStarsResponse),
        (status = 403, description = "Not an admin", body = ErrorResponse),
        (status = 404, description = "Unknown champion", body = ErrorResponse),
    ),
)]
async fn toggle_seven_stars(
    _admin: AdminUser,
    State(state): State<AppState>,
    Path(champion_id): Path<Uuid>,
) -> ApiResult<Json<ChampionSevenStarsResponse>> {
    let value = service::toggle_seven_stars(&state.pool, champion_id).await?;
    Ok(Json(ChampionSevenStarsResponse {
        message: "Disponibilité 7 étoiles du champion mise à jour avec succès".into(),
        is_7_stars_available: value,
    }))
}

#[utoipa::path(
    patch,
    path = "/admin/champions/{champion_id}/prefight",
    params(("champion_id" = Uuid, Path)),
    responses(
        (status = 200, description = "Flag flipped", body = ChampionPrefightResponse),
        (status = 403, description = "Not an admin", body = ErrorResponse),
        (status = 404, description = "Unknown champion", body = ErrorResponse),
    ),
)]
async fn toggle_prefight(
    _admin: AdminUser,
    State(state): State<AppState>,
    Path(champion_id): Path<Uuid>,
) -> ApiResult<Json<ChampionPrefightResponse>> {
    let value = service::toggle_prefight(&state.pool, champion_id).await?;
    Ok(Json(ChampionPrefightResponse {
        message: "Statut pré-combat du champion mis à jour avec succès".into(),
        has_prefight: value,
    }))
}

/// Upsert champions by name.
#[utoipa::path(
    post,
    path = "/admin/champions/load",
    request_body = Vec<ChampionLoadRequest>,
    responses(
        (status = 200, description = "Load summary", body = ChampionLoadResponse),
        (status = 403, description = "Not an admin", body = ErrorResponse),
        (status = 422, description = "Invalid body", body = ValidationErrorResponse),
    ),
)]
async fn load(
    _admin: AdminUser,
    State(state): State<AppState>,
    extract::Json(body): extract::Json<ValidList<ChampionLoadRequest>>,
) -> ApiResult<Json<ChampionLoadResponse>> {
    let result = service::load(&state.pool, &body.0).await?;
    Ok(Json(ChampionLoadResponse {
        message: "Champions chargés avec succès".into(),
        created: result.created,
        updated: result.updated,
        skipped: result.skipped,
    }))
}

#[utoipa::path(
    delete,
    path = "/admin/champions/{champion_id}",
    params(("champion_id" = Uuid, Path)),
    responses(
        (status = 200, description = "Champion deleted", body = MessageResponse),
        (status = 403, description = "Not an admin", body = ErrorResponse),
        (status = 404, description = "Unknown champion", body = ErrorResponse),
    ),
)]
async fn delete_one(
    _admin: AdminUser,
    State(state): State<AppState>,
    Path(champion_id): Path<Uuid>,
) -> ApiResult<Json<MessageResponse>> {
    service::delete(&state.pool, champion_id).await?;
    Ok(Json(MessageResponse::new("Champion supprimé avec succès")))
}
