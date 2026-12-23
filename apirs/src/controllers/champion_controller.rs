//! `/champions` (any user) and `/admin/champions` (admins, audited).

use axum::extract::State;
use axum::middleware::from_fn_with_state;
use axum::routing::{MethodRouter, delete, get, patch, post};
use axum::{Json, Router};
use serde_json::{Value, json};
use uuid::Uuid;

use crate::dto::champion_dto::{
    ChampionListQuery, ChampionLoadRequest, ChampionPaginatedResponse, ChampionResponse,
    ChampionUpdateAliasRequest,
};
use crate::extractors::admin_extractor::AdminUser;
use crate::extractors::current_user_extractor::CurrentUser;
use crate::services::champion_service as service;
use crate::shared::audit::{Audit, BodyModel, Dto, NoBody, audited};
use crate::shared::error::{ApiError, ApiResult};
use crate::shared::extract::{self, Path, Query, ValidList};
use crate::state::AppState;

/// Wrap one admin route in the audit layer, `M` being its body model.
pub fn audit<M: BodyModel>(audit: &Audit, route: MethodRouter<AppState>) -> MethodRouter<AppState> {
    route.layer(from_fn_with_state(audit.clone(), audited::<M>))
}

pub fn router(a: &Audit) -> Router<AppState> {
    Router::new()
        .route("/champions", get(list))
        .route("/champions/{champion_id}", get(get_one))
        .route(
            "/admin/champions/{champion_id}/alias",
            audit::<Dto<ChampionUpdateAliasRequest>>(a, patch(update_alias)),
        )
        .route("/admin/champions/{champion_id}/ascendable", audit::<NoBody>(a, patch(toggle_ascendable)))
        .route("/admin/champions/{champion_id}/seven-stars", audit::<NoBody>(a, patch(toggle_seven_stars)))
        .route("/admin/champions/{champion_id}/prefight", audit::<NoBody>(a, patch(toggle_prefight)))
        .route("/admin/champions/load", audit::<Dto<ValidList<ChampionLoadRequest>>>(a, post(load)))
        .route("/admin/champions/{champion_id}", audit::<NoBody>(a, delete(delete_one)))
}

async fn list(
    CurrentUser(_): CurrentUser,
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

async fn get_one(
    CurrentUser(_): CurrentUser,
    State(state): State<AppState>,
    Path(champion_id): Path<Uuid>,
) -> ApiResult<Json<ChampionResponse>> {
    let champion = service::get(&state.pool, champion_id).await?;
    Ok(Json(ChampionResponse::new(champion, (false, false))))
}

async fn update_alias(
    AdminUser(_): AdminUser,
    State(state): State<AppState>,
    Path(champion_id): Path<Uuid>,
    extract::Json(body): extract::Json<ChampionUpdateAliasRequest>,
) -> ApiResult<Json<Value>> {
    service::update_alias(&state.pool, champion_id, body.alias.as_deref()).await?;
    Ok(Json(json!({ "message": "Alias du champion mis à jour avec succès" })))
}

async fn toggle_ascendable(
    AdminUser(_): AdminUser,
    State(state): State<AppState>,
    Path(champion_id): Path<Uuid>,
) -> ApiResult<Json<Value>> {
    let value = service::toggle_ascendable(&state.pool, champion_id).await?;
    Ok(Json(json!({
        "message": "Statut d'ascension du champion mis à jour avec succès",
        "is_ascendable": value,
    })))
}

async fn toggle_seven_stars(
    AdminUser(_): AdminUser,
    State(state): State<AppState>,
    Path(champion_id): Path<Uuid>,
) -> ApiResult<Json<Value>> {
    let value = service::toggle_seven_stars(&state.pool, champion_id).await?;
    Ok(Json(json!({
        "message": "Disponibilité 7 étoiles du champion mise à jour avec succès",
        "is_7_stars_available": value,
    })))
}

async fn toggle_prefight(
    AdminUser(_): AdminUser,
    State(state): State<AppState>,
    Path(champion_id): Path<Uuid>,
) -> ApiResult<Json<Value>> {
    let value = service::toggle_prefight(&state.pool, champion_id).await?;
    Ok(Json(json!({
        "message": "Statut pré-combat du champion mis à jour avec succès",
        "has_prefight": value,
    })))
}

async fn load(
    AdminUser(_): AdminUser,
    State(state): State<AppState>,
    extract::Json(body): extract::Json<ValidList<ChampionLoadRequest>>,
) -> ApiResult<Json<Value>> {
    let result = service::load(&state.pool, &body.0).await?;
    Ok(Json(json!({
        "message": "Champions chargés avec succès",
        "created": result.created,
        "updated": result.updated,
        "skipped": result.skipped,
    })))
}

async fn delete_one(
    AdminUser(_): AdminUser,
    State(state): State<AppState>,
    Path(champion_id): Path<Uuid>,
) -> ApiResult<Json<Value>> {
    service::delete(&state.pool, champion_id).await?;
    Ok(Json(json!({ "message": "Champion supprimé avec succès" })))
}
