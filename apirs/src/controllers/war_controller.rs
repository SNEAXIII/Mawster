//! `/alliances/{alliance_id}/wars/*`.

use axum::extract::{FromRequestParts, RawPathParams, State};
use axum::http::request::Parts;
use axum::routing::{delete, get, patch, post, put};
use axum::{Json, Router};
use http::StatusCode;
use serde_json::{Value, json};
use uuid::Uuid;

use crate::extractors::current_user_extractor::CurrentUser;
use crate::services::access_service::{self, Rank};
use crate::services::war_attack_service::{
    self as attack, AvailableAttackersQuery, AvailablePrefightQuery, WarAttackerAssignRequest, WarBoostUpdateRequest,
    WarKoUpdateRequest, WarPrefightCreateRequest, WarSynergyCreateRequest,
};
use crate::services::war_service::{
    self as service, War, WarBgReadyRequest, WarCreateRequest, WarEndRequest, WarOpponentDeathsRequest,
    WarPlacementCreateRequest,
};
use crate::shared::error::{ApiError, ApiResult};
use crate::shared::extract::{Json as Body, Path, Query, battlegroup};
use crate::state::AppState;

/// `WarDep`: resolved with the other dependencies, so its 404 wins over a 422 on the path or body.
pub struct WarDep(pub War);

impl FromRequestParts<AppState> for WarDep {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, Self::Rejection> {
        let params = RawPathParams::from_request_parts(parts, state)
            .await
            .map_err(|e| crate::shared::error::unprocessable(e.body_text()))?;
        let get = |name: &str| params.iter().find(|(k, _)| *k == name).and_then(|(_, v)| v.parse::<Uuid>().ok());
        let (Some(alliance_id), Some(war_id)) = (get("alliance_id"), get("war_id")) else {
            let mut errors = serde_json::Map::new();
            errors.insert("war_id".into(), json!({ "type": "uuid_parsing", "message": "Input should be a valid UUID" }));
            return Err(ApiError::Invalid(errors));
        };
        Ok(Self(service::get(&state.pool, war_id, alliance_id).await?))
    }
}

pub fn router() -> Router<AppState> {
    let w = "/alliances/{alliance_id}/wars";
    let bg = "/alliances/{alliance_id}/wars/{war_id}/bg/{battlegroup}";
    let node = "/alliances/{alliance_id}/wars/{war_id}/bg/{battlegroup}/node/{node_number}";
    Router::new()
        .route(w, post(create).get(list))
        .route(&format!("{w}/current"), get(current))
        .route(&format!("{w}/{{war_id}}"), patch(update))
        .route(&format!("{w}/{{war_id}}/opponent-deaths"), patch(opponent_deaths))
        .route(&format!("{w}/{{war_id}}/end"), post(end))
        .route(bg, get(defense))
        .route(&format!("{bg}/place"), post(place))
        .route(node, delete(remove_defender))
        .route(&format!("{bg}/clear"), delete(clear_bg))
        .route(&format!("{bg}/attackers"), delete(clear_attackers))
        .route(&format!("{bg}/ready"), put(ready))
        .route(&format!("{bg}/available-attackers"), get(available_attackers))
        .route(&format!("{bg}/available-prefight-attackers"), get(available_prefight))
        .route(&format!("{node}/attacker"), post(assign_attacker).delete(remove_attacker))
        .route(&format!("{node}/ko"), patch(update_ko))
        .route(&format!("{node}/assist/ko"), patch(update_assist_ko))
        .route(&format!("{node}/boosts"), put(update_boosts))
        .route(&format!("{node}/complete"), patch(toggle_completed))
        .route(&format!("{node}/fight-not-done"), patch(toggle_not_done))
        .route(&format!("{node}/planning-error"), patch(toggle_planning_error))
        .route(&format!("{node}/assist"), post(assign_assist).delete(remove_assist))
        .route(&format!("{bg}/synergy"), get(synergies).post(add_synergy))
        .route(&format!("{bg}/synergy/{{synergy_id}}"), delete(remove_synergy))
        .route(&format!("{bg}/prefight"), get(prefights).post(add_prefight))
        .route(&format!("{bg}/prefight/{{prefight_id}}"), delete(remove_prefight))
}

type JsonResult = ApiResult<Json<Value>>;
type BgPath = Path<(Uuid, Uuid, i32)>;
type NodePath = Path<(Uuid, Uuid, i32, i32)>;

async fn create(CurrentUser(u): CurrentUser, State(s): State<AppState>, Path(alliance_id): Path<Uuid>, Body(b): Body<WarCreateRequest>) -> ApiResult<(StatusCode, Json<Value>)> {
    let account = access_service::require_rank_account(&s.pool, alliance_id, u.id, Rank::Officer).await?;
    Ok((StatusCode::CREATED, Json(service::create(&s.pool, alliance_id, &b.opponent_name, account.id, &b.banned_champion_ids).await?)))
}

async fn list(CurrentUser(u): CurrentUser, State(s): State<AppState>, Path(alliance_id): Path<Uuid>) -> ApiResult<Json<Vec<Value>>> {
    access_service::require_visitor(&s.pool, alliance_id, u.id).await?;
    Ok(Json(service::list(&s.pool, alliance_id).await?))
}

async fn current(CurrentUser(u): CurrentUser, State(s): State<AppState>, Path(alliance_id): Path<Uuid>) -> JsonResult {
    access_service::require_visitor(&s.pool, alliance_id, u.id).await?;
    Ok(Json(service::current(&s.pool, alliance_id).await?))
}

async fn update(CurrentUser(u): CurrentUser, State(s): State<AppState>, Path((alliance_id, war_id)): Path<(Uuid, Uuid)>, Body(b): Body<WarCreateRequest>) -> JsonResult {
    access_service::require_rank_account(&s.pool, alliance_id, u.id, Rank::Officer).await?;
    Ok(Json(service::update(&s.pool, war_id, alliance_id, &b.opponent_name, &b.banned_champion_ids).await?))
}

async fn opponent_deaths(CurrentUser(u): CurrentUser, State(s): State<AppState>, Path((alliance_id, war_id)): Path<(Uuid, Uuid)>, Body(b): Body<WarOpponentDeathsRequest>) -> JsonResult {
    access_service::require_rank(&s.pool, alliance_id, u.id, Rank::Strategist).await?;
    Ok(Json(service::set_opponent_deaths(&s.pool, war_id, alliance_id, b.opponent_deaths).await?))
}

async fn end(CurrentUser(u): CurrentUser, State(s): State<AppState>, Path((alliance_id, war_id)): Path<(Uuid, Uuid)>, Body(b): Body<WarEndRequest>) -> JsonResult {
    access_service::require_rank(&s.pool, alliance_id, u.id, Rank::Officer).await?;
    Ok(Json(service::end(&s.pool, war_id, alliance_id, &b).await?))
}

async fn defense(CurrentUser(u): CurrentUser, WarDep(war): WarDep, State(s): State<AppState>, Path((alliance_id, _, bg)): BgPath) -> JsonResult {
    let bg = battlegroup(bg)?;
    access_service::require_visitor(&s.pool, alliance_id, u.id).await?;
    Ok(Json(service::war_defense(&s.pool, war.id, bg).await?))
}

async fn place(CurrentUser(u): CurrentUser, WarDep(war): WarDep, State(s): State<AppState>, Path((alliance_id, _, bg)): BgPath, Body(b): Body<WarPlacementCreateRequest>) -> ApiResult<(StatusCode, Json<Value>)> {
    let bg = battlegroup(bg)?;
    let account = access_service::require_rank_account(&s.pool, alliance_id, u.id, Rank::Strategist).await?;
    service::require_map_edit(&s.pool, &war, u.id).await?;
    Ok((StatusCode::CREATED, Json(service::place_defender(&s.pool, war.id, bg, &b, account.id).await?)))
}

async fn remove_defender(CurrentUser(u): CurrentUser, WarDep(war): WarDep, State(s): State<AppState>, Path((alliance_id, _, bg, node)): NodePath) -> ApiResult<StatusCode> {
    let bg = battlegroup(bg)?;
    access_service::require_rank(&s.pool, alliance_id, u.id, Rank::Strategist).await?;
    service::require_map_edit(&s.pool, &war, u.id).await?;
    service::remove_defender(&s.pool, war.id, bg, node).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn clear_bg(CurrentUser(u): CurrentUser, WarDep(war): WarDep, State(s): State<AppState>, Path((alliance_id, _, bg)): BgPath) -> JsonResult {
    let bg = battlegroup(bg)?;
    access_service::require_rank(&s.pool, alliance_id, u.id, Rank::Strategist).await?;
    Ok(Json(json!({ "deleted": service::clear_bg(&s.pool, &war, bg).await? })))
}

async fn clear_attackers(CurrentUser(u): CurrentUser, WarDep(war): WarDep, State(s): State<AppState>, Path((alliance_id, _, bg)): BgPath) -> JsonResult {
    let bg = battlegroup(bg)?;
    access_service::require_rank(&s.pool, alliance_id, u.id, Rank::Strategist).await?;
    Ok(Json(json!({ "cleared": service::clear_unfinished_attackers(&s.pool, &war, bg).await? })))
}

async fn ready(CurrentUser(u): CurrentUser, WarDep(war): WarDep, State(s): State<AppState>, Path((alliance_id, _, bg)): BgPath, Body(b): Body<WarBgReadyRequest>) -> JsonResult {
    let bg = battlegroup(bg)?;
    access_service::require_rank(&s.pool, alliance_id, u.id, Rank::Strategist).await?;
    Ok(Json(json!({ "ready": service::set_ready(&s.pool, &war, bg, b.ready).await? })))
}

async fn available_attackers(CurrentUser(u): CurrentUser, WarDep(war): WarDep, State(s): State<AppState>, Path((alliance_id, _, bg)): BgPath, Query(q): Query<AvailableAttackersQuery>) -> ApiResult<Json<Vec<Value>>> {
    let bg = battlegroup(bg)?;
    access_service::require_visitor(&s.pool, alliance_id, u.id).await?;
    Ok(Json(attack::available_attackers(&s.pool, alliance_id, bg, &war, &q).await?))
}

async fn available_prefight(CurrentUser(u): CurrentUser, WarDep(war): WarDep, State(s): State<AppState>, Path((alliance_id, _, bg)): BgPath, Query(q): Query<AvailablePrefightQuery>) -> ApiResult<Json<Vec<Value>>> {
    let bg = battlegroup(bg)?;
    access_service::require_visitor(&s.pool, alliance_id, u.id).await?;
    Ok(Json(attack::available_prefight(&s.pool, alliance_id, bg, &war, &q).await?))
}

/// `require_member` then `require_map_edit`: the guard of every attacker-side write.
async fn member_edit(s: &AppState, war: &War, alliance_id: Uuid, user_id: Uuid) -> ApiResult<()> {
    access_service::require_member(&s.pool, alliance_id, user_id).await?;
    service::require_map_edit(&s.pool, war, user_id).await
}

async fn strategist_edit(s: &AppState, war: &War, alliance_id: Uuid, user_id: Uuid) -> ApiResult<()> {
    access_service::require_rank(&s.pool, alliance_id, user_id, Rank::Strategist).await?;
    service::require_map_edit(&s.pool, war, user_id).await
}

async fn assign_attacker(CurrentUser(u): CurrentUser, WarDep(war): WarDep, State(s): State<AppState>, Path((alliance_id, _, bg, node)): NodePath, Body(b): Body<WarAttackerAssignRequest>) -> JsonResult {
    let bg = battlegroup(bg)?;
    member_edit(&s, &war, alliance_id, u.id).await?;
    Ok(Json(attack::assign_attacker(&s.pool, war.id, alliance_id, bg, node, b.champion_user_id).await?))
}

async fn remove_attacker(CurrentUser(u): CurrentUser, WarDep(war): WarDep, State(s): State<AppState>, Path((alliance_id, _, bg, node)): NodePath) -> JsonResult {
    let bg = battlegroup(bg)?;
    member_edit(&s, &war, alliance_id, u.id).await?;
    Ok(Json(attack::remove_attacker(&s.pool, war.id, bg, node).await?))
}

async fn update_ko(CurrentUser(u): CurrentUser, WarDep(war): WarDep, State(s): State<AppState>, Path((alliance_id, _, bg, node)): NodePath, Body(b): Body<WarKoUpdateRequest>) -> JsonResult {
    let bg = battlegroup(bg)?;
    member_edit(&s, &war, alliance_id, u.id).await?;
    Ok(Json(attack::update_ko(&s.pool, war.id, bg, node, b.ko_count).await?))
}

async fn update_assist_ko(CurrentUser(u): CurrentUser, WarDep(war): WarDep, State(s): State<AppState>, Path((alliance_id, _, bg, node)): NodePath, Body(b): Body<WarKoUpdateRequest>) -> JsonResult {
    let bg = battlegroup(bg)?;
    member_edit(&s, &war, alliance_id, u.id).await?;
    Ok(Json(attack::update_assist_ko(&s.pool, war.id, bg, node, b.ko_count).await?))
}

async fn update_boosts(CurrentUser(u): CurrentUser, WarDep(war): WarDep, State(s): State<AppState>, Path((alliance_id, _, bg, node)): NodePath, Body(b): Body<WarBoostUpdateRequest>) -> JsonResult {
    let bg = battlegroup(bg)?;
    member_edit(&s, &war, alliance_id, u.id).await?;
    Ok(Json(attack::update_boosts(&s.pool, war.id, bg, node, &b).await?))
}

async fn toggle_completed(CurrentUser(u): CurrentUser, WarDep(war): WarDep, State(s): State<AppState>, Path((alliance_id, _, bg, node)): NodePath) -> JsonResult {
    let bg = battlegroup(bg)?;
    member_edit(&s, &war, alliance_id, u.id).await?;
    Ok(Json(attack::toggle_completed(&s.pool, war.id, bg, node).await?))
}

async fn toggle_not_done(CurrentUser(u): CurrentUser, WarDep(war): WarDep, State(s): State<AppState>, Path((alliance_id, _, bg, node)): NodePath) -> JsonResult {
    let bg = battlegroup(bg)?;
    strategist_edit(&s, &war, alliance_id, u.id).await?;
    Ok(Json(attack::toggle_not_done(&s.pool, war.id, bg, node).await?))
}

async fn toggle_planning_error(CurrentUser(u): CurrentUser, WarDep(war): WarDep, State(s): State<AppState>, Path((alliance_id, _, bg, node)): NodePath) -> JsonResult {
    let bg = battlegroup(bg)?;
    strategist_edit(&s, &war, alliance_id, u.id).await?;
    Ok(Json(attack::toggle_planning_error(&s.pool, war.id, bg, node).await?))
}

async fn assign_assist(CurrentUser(u): CurrentUser, WarDep(war): WarDep, State(s): State<AppState>, Path((alliance_id, _, bg, node)): NodePath, Body(b): Body<WarAttackerAssignRequest>) -> JsonResult {
    let bg = battlegroup(bg)?;
    member_edit(&s, &war, alliance_id, u.id).await?;
    Ok(Json(attack::assign_assist(&s.pool, war.id, alliance_id, bg, node, b.champion_user_id).await?))
}

async fn remove_assist(CurrentUser(u): CurrentUser, WarDep(war): WarDep, State(s): State<AppState>, Path((alliance_id, _, bg, node)): NodePath) -> JsonResult {
    let bg = battlegroup(bg)?;
    member_edit(&s, &war, alliance_id, u.id).await?;
    Ok(Json(attack::remove_assist(&s.pool, war.id, bg, node).await?))
}

async fn synergies(CurrentUser(u): CurrentUser, WarDep(war): WarDep, State(s): State<AppState>, Path((alliance_id, _, bg)): BgPath) -> ApiResult<Json<Vec<Value>>> {
    let bg = battlegroup(bg)?;
    access_service::require_visitor(&s.pool, alliance_id, u.id).await?;
    Ok(Json(attack::synergies(&s.pool, war.id, alliance_id, bg).await?))
}

async fn add_synergy(CurrentUser(u): CurrentUser, WarDep(war): WarDep, State(s): State<AppState>, Path((alliance_id, _, bg)): BgPath, Body(b): Body<WarSynergyCreateRequest>) -> ApiResult<(StatusCode, Json<Value>)> {
    let bg = battlegroup(bg)?;
    member_edit(&s, &war, alliance_id, u.id).await?;
    Ok((StatusCode::CREATED, Json(attack::add_synergy(&s.pool, war.id, alliance_id, bg, &b).await?)))
}

async fn remove_synergy(CurrentUser(u): CurrentUser, WarDep(war): WarDep, State(s): State<AppState>, Path((alliance_id, _, bg, id)): Path<(Uuid, Uuid, i32, Uuid)>) -> ApiResult<StatusCode> {
    let bg = battlegroup(bg)?;
    member_edit(&s, &war, alliance_id, u.id).await?;
    attack::remove_synergy(&s.pool, war.id, bg, id).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn prefights(CurrentUser(u): CurrentUser, WarDep(war): WarDep, State(s): State<AppState>, Path((alliance_id, _, bg)): BgPath) -> ApiResult<Json<Vec<Value>>> {
    let bg = battlegroup(bg)?;
    access_service::require_visitor(&s.pool, alliance_id, u.id).await?;
    Ok(Json(attack::prefights(&s.pool, war.id, alliance_id, bg).await?))
}

async fn add_prefight(CurrentUser(u): CurrentUser, WarDep(war): WarDep, State(s): State<AppState>, Path((alliance_id, _, bg)): BgPath, Body(b): Body<WarPrefightCreateRequest>) -> ApiResult<(StatusCode, Json<Value>)> {
    let bg = battlegroup(bg)?;
    member_edit(&s, &war, alliance_id, u.id).await?;
    Ok((StatusCode::CREATED, Json(attack::add_prefight(&s.pool, war.id, alliance_id, bg, &b).await?)))
}

async fn remove_prefight(CurrentUser(u): CurrentUser, WarDep(war): WarDep, State(s): State<AppState>, Path((alliance_id, _, bg, id)): Path<(Uuid, Uuid, i32, Uuid)>) -> ApiResult<StatusCode> {
    let bg = battlegroup(bg)?;
    member_edit(&s, &war, alliance_id, u.id).await?;
    attack::remove_prefight(&s.pool, war.id, bg, id).await?;
    Ok(StatusCode::NO_CONTENT)
}
