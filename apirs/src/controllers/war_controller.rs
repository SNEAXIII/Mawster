//! `/alliances/{alliance_id}/wars/*`.

use crate::shared::openapi::{ErrorResponse, Tagged, ValidationErrorResponse};
use utoipa_axum::routes;
use utoipa_axum::router::OpenApiRouter;
use axum::Json;
use axum::extract::{FromRequestParts, RawPathParams, State};
use axum::http::request::Parts;
use http::StatusCode;
use serde_json::json;
use uuid::Uuid;

use crate::extractors::current_user_extractor::CurrentUser;
use crate::services::access_service::{self, Rank};
use crate::services::war_attack_service::{
    self as attack, AvailableAttackerResponse, AvailableAttackersQuery, AvailablePrefightAttackerResponse,
    AvailablePrefightQuery, WarAttackerAssignRequest, WarBoostUpdateRequest, WarKoUpdateRequest,
    WarPrefightCreateRequest, WarPrefightResponse, WarSynergyCreateRequest, WarSynergyResponse,
};
use crate::services::war_service::{
    self as service, War, WarBgReadyRequest, WarBgReadyResponse, WarClearAttackersResponse, WarClearBgResponse,
    WarCreateRequest, WarDefenseSummaryResponse, WarEndRequest, WarOpponentDeathsRequest, WarPlacementCreateRequest,
    WarPlacementResponse, WarResponse,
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

const TAG: &str = "War";

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(create, list))
        .routes(routes!(current))
        .routes(routes!(update))
        .routes(routes!(opponent_deaths))
        .routes(routes!(end))
        .routes(routes!(defense))
        .routes(routes!(place))
        .routes(routes!(remove_defender))
        .routes(routes!(clear_bg))
        .routes(routes!(clear_attackers))
        .routes(routes!(ready))
        .routes(routes!(available_attackers))
        .routes(routes!(available_prefight))
        .routes(routes!(assign_attacker, remove_attacker))
        .routes(routes!(update_ko))
        .routes(routes!(update_assist_ko))
        .routes(routes!(update_boosts))
        .routes(routes!(toggle_completed))
        .routes(routes!(toggle_not_done))
        .routes(routes!(toggle_planning_error))
        .routes(routes!(assign_assist, remove_assist))
        .routes(routes!(synergies, add_synergy))
        .routes(routes!(remove_synergy))
        .routes(routes!(prefights, add_prefight))
        .routes(routes!(remove_prefight))
        .tagged(TAG)
}

type BgPath = Path<(Uuid, Uuid, i32)>;
type NodePath = Path<(Uuid, Uuid, i32, i32)>;

/// Start a war against an opponent, with optional bans.
#[utoipa::path(
    post,
    path = "/alliances/{alliance_id}/wars",
    params(("alliance_id" = Uuid, Path)),
    request_body = WarCreateRequest,
    responses(
        (status = 201, description = "War", body = WarResponse),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Member below officer rank", body = ErrorResponse),
        (status = 404, description = "Unknown alliance or banned champion, or caller not in it", body = ErrorResponse),
        (status = 409, description = "An active war already exists", body = ErrorResponse),
        (status = 422, description = "Invalid body, too many or duplicate bans", body = ValidationErrorResponse),
    ),
)]
async fn create(CurrentUser(u): CurrentUser, State(s): State<AppState>, Path(alliance_id): Path<Uuid>, Body(b): Body<WarCreateRequest>) -> ApiResult<(StatusCode, Json<WarResponse>)> {
    let account = access_service::require_rank_account(&s.pool, alliance_id, u.id, Rank::Officer).await?;
    Ok((StatusCode::CREATED, Json(service::create(&s.pool, alliance_id, &b.opponent_name, account.id, &b.banned_champion_ids).await?)))
}

/// Every war of the alliance, newest first.
#[utoipa::path(
    get,
    path = "/alliances/{alliance_id}/wars",
    params(("alliance_id" = Uuid, Path)),
    responses(
        (status = 200, description = "Wars", body = Vec<WarResponse>),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Caller not a member or visitor", body = ErrorResponse),
        (status = 404, description = "Unknown alliance or war", body = ErrorResponse),
    ),
)]
async fn list(CurrentUser(u): CurrentUser, State(s): State<AppState>, Path(alliance_id): Path<Uuid>) -> ApiResult<Json<Vec<WarResponse>>> {
    access_service::require_visitor(&s.pool, alliance_id, u.id).await?;
    Ok(Json(service::list(&s.pool, alliance_id).await?))
}

#[utoipa::path(
    get,
    path = "/alliances/{alliance_id}/wars/current",
    params(("alliance_id" = Uuid, Path)),
    responses(
        (status = 200, description = "The active war", body = WarResponse),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Caller not a member or visitor", body = ErrorResponse),
        (status = 404, description = "Unknown alliance, or no active war", body = ErrorResponse),
    ),
)]
async fn current(CurrentUser(u): CurrentUser, State(s): State<AppState>, Path(alliance_id): Path<Uuid>) -> ApiResult<Json<WarResponse>> {
    access_service::require_visitor(&s.pool, alliance_id, u.id).await?;
    Ok(Json(service::current(&s.pool, alliance_id).await?))
}

/// Change opponent and bans while the war is open.
#[utoipa::path(
    patch,
    path = "/alliances/{alliance_id}/wars/{war_id}",
    params(("alliance_id" = Uuid, Path), ("war_id" = Uuid, Path)),
    request_body = WarCreateRequest,
    responses(
        (status = 200, description = "War", body = WarResponse),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Member below officer rank", body = ErrorResponse),
        (status = 404, description = "Unknown alliance or war, or caller not in it", body = ErrorResponse),
        (status = 409, description = "War closed", body = ErrorResponse),
        (status = 422, description = "Invalid body, too many or duplicate bans", body = ValidationErrorResponse),
    ),
)]
async fn update(CurrentUser(u): CurrentUser, State(s): State<AppState>, Path((alliance_id, war_id)): Path<(Uuid, Uuid)>, Body(b): Body<WarCreateRequest>) -> ApiResult<Json<WarResponse>> {
    access_service::require_rank_account(&s.pool, alliance_id, u.id, Rank::Officer).await?;
    Ok(Json(service::update(&s.pool, war_id, alliance_id, &b.opponent_name, &b.banned_champion_ids).await?))
}

#[utoipa::path(
    patch,
    path = "/alliances/{alliance_id}/wars/{war_id}/opponent-deaths",
    params(("alliance_id" = Uuid, Path), ("war_id" = Uuid, Path)),
    request_body = WarOpponentDeathsRequest,
    responses(
        (status = 200, description = "War", body = WarResponse),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Member below strategist rank", body = ErrorResponse),
        (status = 404, description = "Unknown alliance or war, or caller not in it", body = ErrorResponse),
        (status = 409, description = "War closed", body = ErrorResponse),
        (status = 422, description = "Invalid body", body = ValidationErrorResponse),
    ),
)]
async fn opponent_deaths(CurrentUser(u): CurrentUser, State(s): State<AppState>, Path((alliance_id, war_id)): Path<(Uuid, Uuid)>, Body(b): Body<WarOpponentDeathsRequest>) -> ApiResult<Json<WarResponse>> {
    access_service::require_rank(&s.pool, alliance_id, u.id, Rank::Strategist).await?;
    Ok(Json(service::set_opponent_deaths(&s.pool, war_id, alliance_id, b.opponent_deaths).await?))
}

/// Close the war with its result; the fights become knowledge-base records.
#[utoipa::path(
    post,
    path = "/alliances/{alliance_id}/wars/{war_id}/end",
    params(("alliance_id" = Uuid, Path), ("war_id" = Uuid, Path)),
    request_body = WarEndRequest,
    responses(
        (status = 200, description = "War", body = WarResponse),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Member below officer rank", body = ErrorResponse),
        (status = 404, description = "Unknown alliance or war, or caller not in it", body = ErrorResponse),
        (status = 409, description = "War already closed", body = ErrorResponse),
        (status = 422, description = "Invalid body, or elo change missing or of the wrong sign", body = ValidationErrorResponse),
    ),
)]
async fn end(CurrentUser(u): CurrentUser, State(s): State<AppState>, Path((alliance_id, war_id)): Path<(Uuid, Uuid)>, Body(b): Body<WarEndRequest>) -> ApiResult<Json<WarResponse>> {
    access_service::require_rank(&s.pool, alliance_id, u.id, Rank::Officer).await?;
    Ok(Json(service::end(&s.pool, war_id, alliance_id, &b).await?))
}

/// The battlegroup's map: placements, progress and readiness.
#[utoipa::path(
    get,
    path = "/alliances/{alliance_id}/wars/{war_id}/bg/{battlegroup}",
    params(("alliance_id" = Uuid, Path), ("war_id" = Uuid, Path), ("battlegroup" = i32, Path, description = "1 to 3")),
    responses(
        (status = 200, description = "War defense", body = WarDefenseSummaryResponse),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Caller not a member or visitor", body = ErrorResponse),
        (status = 404, description = "Unknown alliance or war", body = ErrorResponse),
        (status = 422, description = "Battlegroup out of range", body = ValidationErrorResponse),
    ),
)]
async fn defense(CurrentUser(u): CurrentUser, WarDep(war): WarDep, State(s): State<AppState>, Path((alliance_id, _war_id, bg)): BgPath) -> ApiResult<Json<WarDefenseSummaryResponse>> {
    let bg = battlegroup(bg)?;
    access_service::require_visitor(&s.pool, alliance_id, u.id).await?;
    Ok(Json(service::war_defense(&s.pool, war.id, bg).await?))
}

/// Put a defender on a node.
#[utoipa::path(
    post,
    path = "/alliances/{alliance_id}/wars/{war_id}/bg/{battlegroup}/place",
    params(("alliance_id" = Uuid, Path), ("war_id" = Uuid, Path), ("battlegroup" = i32, Path, description = "1 to 3")),
    request_body = WarPlacementCreateRequest,
    responses(
        (status = 201, description = "Placement", body = WarPlacementResponse),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Member below strategist rank", body = ErrorResponse),
        (status = 404, description = "Unknown alliance, war or champion", body = ErrorResponse),
        (status = 409, description = "War closed or its season over", body = ErrorResponse),
        (status = 422, description = "Invalid body, battlegroup or node", body = ValidationErrorResponse),
    ),
)]
async fn place(CurrentUser(u): CurrentUser, WarDep(war): WarDep, State(s): State<AppState>, Path((alliance_id, _war_id, bg)): BgPath, Body(b): Body<WarPlacementCreateRequest>) -> ApiResult<(StatusCode, Json<WarPlacementResponse>)> {
    let bg = battlegroup(bg)?;
    let account = access_service::require_rank_account(&s.pool, alliance_id, u.id, Rank::Strategist).await?;
    service::require_map_edit(&s.pool, &war, u.id).await?;
    Ok((StatusCode::CREATED, Json(service::place_defender(&s.pool, war.id, bg, &b, account.id).await?)))
}

#[utoipa::path(
    delete,
    path = "/alliances/{alliance_id}/wars/{war_id}/bg/{battlegroup}/node/{node_number}",
    params(("alliance_id" = Uuid, Path), ("war_id" = Uuid, Path), ("battlegroup" = i32, Path, description = "1 to 3"), ("node_number" = i32, Path)),
    responses(
        (status = 204, description = "Defender removed"),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Member below strategist rank", body = ErrorResponse),
        (status = 404, description = "Unknown war, or no defender on this node", body = ErrorResponse),
        (status = 409, description = "War closed or its season over", body = ErrorResponse),
        (status = 422, description = "Battlegroup out of range", body = ValidationErrorResponse),
    ),
)]
async fn remove_defender(CurrentUser(u): CurrentUser, WarDep(war): WarDep, State(s): State<AppState>, Path((alliance_id, _war_id, bg, node)): NodePath) -> ApiResult<StatusCode> {
    let bg = battlegroup(bg)?;
    access_service::require_rank(&s.pool, alliance_id, u.id, Rank::Strategist).await?;
    service::require_map_edit(&s.pool, &war, u.id).await?;
    service::remove_defender(&s.pool, war.id, bg, node).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Remove every defender of the battlegroup.
#[utoipa::path(
    delete,
    path = "/alliances/{alliance_id}/wars/{war_id}/bg/{battlegroup}/clear",
    params(("alliance_id" = Uuid, Path), ("war_id" = Uuid, Path), ("battlegroup" = i32, Path, description = "1 to 3")),
    responses(
        (status = 200, description = "Count removed", body = WarClearBgResponse),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Member below strategist rank", body = ErrorResponse),
        (status = 404, description = "Unknown alliance or war, or caller not in it", body = ErrorResponse),
        (status = 409, description = "War closed or its season over", body = ErrorResponse),
        (status = 422, description = "Battlegroup out of range", body = ValidationErrorResponse),
    ),
)]
async fn clear_bg(CurrentUser(u): CurrentUser, WarDep(war): WarDep, State(s): State<AppState>, Path((alliance_id, _war_id, bg)): BgPath) -> ApiResult<Json<WarClearBgResponse>> {
    let bg = battlegroup(bg)?;
    access_service::require_rank(&s.pool, alliance_id, u.id, Rank::Strategist).await?;
    Ok(Json(WarClearBgResponse { deleted: service::clear_bg(&s.pool, &war, bg).await? }))
}

/// Unassign every attacker whose fight is not completed.
#[utoipa::path(
    delete,
    path = "/alliances/{alliance_id}/wars/{war_id}/bg/{battlegroup}/attackers",
    params(("alliance_id" = Uuid, Path), ("war_id" = Uuid, Path), ("battlegroup" = i32, Path, description = "1 to 3")),
    responses(
        (status = 200, description = "Count cleared", body = WarClearAttackersResponse),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Member below strategist rank", body = ErrorResponse),
        (status = 404, description = "Unknown alliance or war, or caller not in it", body = ErrorResponse),
        (status = 409, description = "War closed or its season over", body = ErrorResponse),
        (status = 422, description = "Battlegroup out of range", body = ValidationErrorResponse),
    ),
)]
async fn clear_attackers(CurrentUser(u): CurrentUser, WarDep(war): WarDep, State(s): State<AppState>, Path((alliance_id, _war_id, bg)): BgPath) -> ApiResult<Json<WarClearAttackersResponse>> {
    let bg = battlegroup(bg)?;
    access_service::require_rank(&s.pool, alliance_id, u.id, Rank::Strategist).await?;
    Ok(Json(WarClearAttackersResponse { cleared: service::clear_unfinished_attackers(&s.pool, &war, bg).await? }))
}

#[utoipa::path(
    put,
    path = "/alliances/{alliance_id}/wars/{war_id}/bg/{battlegroup}/ready",
    params(("alliance_id" = Uuid, Path), ("war_id" = Uuid, Path), ("battlegroup" = i32, Path, description = "1 to 3")),
    request_body = WarBgReadyRequest,
    responses(
        (status = 200, description = "Readiness", body = WarBgReadyResponse),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Member below strategist rank", body = ErrorResponse),
        (status = 404, description = "Unknown alliance or war, or caller not in it", body = ErrorResponse),
        (status = 409, description = "War closed", body = ErrorResponse),
        (status = 422, description = "Invalid body or battlegroup", body = ValidationErrorResponse),
    ),
)]
async fn ready(CurrentUser(u): CurrentUser, WarDep(war): WarDep, State(s): State<AppState>, Path((alliance_id, _war_id, bg)): BgPath, Body(b): Body<WarBgReadyRequest>) -> ApiResult<Json<WarBgReadyResponse>> {
    let bg = battlegroup(bg)?;
    access_service::require_rank(&s.pool, alliance_id, u.id, Rank::Strategist).await?;
    Ok(Json(WarBgReadyResponse { ready: service::set_ready(&s.pool, &war, bg, b.ready).await? }))
}

/// Roster copies the battlegroup can still send.
#[utoipa::path(
    get,
    path = "/alliances/{alliance_id}/wars/{war_id}/bg/{battlegroup}/available-attackers",
    params(("alliance_id" = Uuid, Path), ("war_id" = Uuid, Path), ("battlegroup" = i32, Path, description = "1 to 3"), AvailableAttackersQuery),
    responses(
        (status = 200, description = "Attackers", body = Vec<AvailableAttackerResponse>),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Caller not a member or visitor", body = ErrorResponse),
        (status = 404, description = "Unknown alliance or war", body = ErrorResponse),
        (status = 422, description = "Invalid query or battlegroup", body = ValidationErrorResponse),
    ),
)]
async fn available_attackers(CurrentUser(u): CurrentUser, WarDep(war): WarDep, State(s): State<AppState>, Path((alliance_id, _war_id, bg)): BgPath, Query(q): Query<AvailableAttackersQuery>) -> ApiResult<Json<Vec<AvailableAttackerResponse>>> {
    let bg = battlegroup(bg)?;
    access_service::require_visitor(&s.pool, alliance_id, u.id).await?;
    Ok(Json(attack::available_attackers(&s.pool, alliance_id, bg, &war, &q).await?))
}

/// Copies with a pre-fight ability, one per player and champion.
#[utoipa::path(
    get,
    path = "/alliances/{alliance_id}/wars/{war_id}/bg/{battlegroup}/available-prefight-attackers",
    params(("alliance_id" = Uuid, Path), ("war_id" = Uuid, Path), ("battlegroup" = i32, Path, description = "1 to 3"), AvailablePrefightQuery),
    responses(
        (status = 200, description = "Pre-fight attackers", body = Vec<AvailablePrefightAttackerResponse>),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Caller not a member or visitor", body = ErrorResponse),
        (status = 404, description = "Unknown alliance or war", body = ErrorResponse),
        (status = 422, description = "Invalid query or battlegroup", body = ValidationErrorResponse),
    ),
)]
async fn available_prefight(CurrentUser(u): CurrentUser, WarDep(war): WarDep, State(s): State<AppState>, Path((alliance_id, _war_id, bg)): BgPath, Query(q): Query<AvailablePrefightQuery>) -> ApiResult<Json<Vec<AvailablePrefightAttackerResponse>>> {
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

#[utoipa::path(
    post,
    path = "/alliances/{alliance_id}/wars/{war_id}/bg/{battlegroup}/node/{node_number}/attacker",
    params(("alliance_id" = Uuid, Path), ("war_id" = Uuid, Path), ("battlegroup" = i32, Path, description = "1 to 3"), ("node_number" = i32, Path)),
    request_body = WarAttackerAssignRequest,
    responses(
        (status = 200, description = "Placement", body = WarPlacementResponse),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Caller not a member, or map locked for them", body = ErrorResponse),
        (status = 404, description = "Unknown alliance, war or node", body = ErrorResponse),
        (status = 409, description = "Fight locked, banned, on defense, lanes or quota exceeded", body = ErrorResponse),
        (status = 422, description = "No defender, node off the map, or invalid body", body = ValidationErrorResponse),
    ),
)]
async fn assign_attacker(CurrentUser(u): CurrentUser, WarDep(war): WarDep, State(s): State<AppState>, Path((alliance_id, _war_id, bg, node)): NodePath, Body(b): Body<WarAttackerAssignRequest>) -> ApiResult<Json<WarPlacementResponse>> {
    let bg = battlegroup(bg)?;
    member_edit(&s, &war, alliance_id, u.id).await?;
    Ok(Json(attack::assign_attacker(&s.pool, war.id, alliance_id, bg, node, b.champion_user_id).await?))
}

#[utoipa::path(
    delete,
    path = "/alliances/{alliance_id}/wars/{war_id}/bg/{battlegroup}/node/{node_number}/attacker",
    params(("alliance_id" = Uuid, Path), ("war_id" = Uuid, Path), ("battlegroup" = i32, Path, description = "1 to 3"), ("node_number" = i32, Path)),
    responses(
        (status = 200, description = "Placement", body = WarPlacementResponse),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Caller not a member, or map locked for them", body = ErrorResponse),
        (status = 404, description = "Unknown war, node, or no attacker", body = ErrorResponse),
        (status = 409, description = "Fight locked or completed", body = ErrorResponse),
        (status = 422, description = "Battlegroup out of range", body = ValidationErrorResponse),
    ),
)]
async fn remove_attacker(CurrentUser(u): CurrentUser, WarDep(war): WarDep, State(s): State<AppState>, Path((alliance_id, _war_id, bg, node)): NodePath) -> ApiResult<Json<WarPlacementResponse>> {
    let bg = battlegroup(bg)?;
    member_edit(&s, &war, alliance_id, u.id).await?;
    Ok(Json(attack::remove_attacker(&s.pool, war.id, bg, node).await?))
}

#[utoipa::path(
    patch,
    path = "/alliances/{alliance_id}/wars/{war_id}/bg/{battlegroup}/node/{node_number}/ko",
    params(("alliance_id" = Uuid, Path), ("war_id" = Uuid, Path), ("battlegroup" = i32, Path, description = "1 to 3"), ("node_number" = i32, Path)),
    request_body = WarKoUpdateRequest,
    responses(
        (status = 200, description = "Placement", body = WarPlacementResponse),
        (status = 400, description = "No attacker on this node", body = ErrorResponse),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Caller not a member, or map locked for them", body = ErrorResponse),
        (status = 404, description = "Unknown alliance, war or node", body = ErrorResponse),
        (status = 409, description = "Fight locked", body = ErrorResponse),
        (status = 422, description = "Invalid body, or KO total over the maximum", body = ValidationErrorResponse),
    ),
)]
async fn update_ko(CurrentUser(u): CurrentUser, WarDep(war): WarDep, State(s): State<AppState>, Path((alliance_id, _war_id, bg, node)): NodePath, Body(b): Body<WarKoUpdateRequest>) -> ApiResult<Json<WarPlacementResponse>> {
    let bg = battlegroup(bg)?;
    member_edit(&s, &war, alliance_id, u.id).await?;
    Ok(Json(attack::update_ko(&s.pool, war.id, bg, node, b.ko_count).await?))
}

#[utoipa::path(
    patch,
    path = "/alliances/{alliance_id}/wars/{war_id}/bg/{battlegroup}/node/{node_number}/assist/ko",
    params(("alliance_id" = Uuid, Path), ("war_id" = Uuid, Path), ("battlegroup" = i32, Path, description = "1 to 3"), ("node_number" = i32, Path)),
    request_body = WarKoUpdateRequest,
    responses(
        (status = 200, description = "Placement", body = WarPlacementResponse),
        (status = 400, description = "No assistor on this node", body = ErrorResponse),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Caller not a member, or map locked for them", body = ErrorResponse),
        (status = 404, description = "Unknown alliance, war or node", body = ErrorResponse),
        (status = 409, description = "Fight locked", body = ErrorResponse),
        (status = 422, description = "Invalid body, or KO total over the maximum", body = ValidationErrorResponse),
    ),
)]
async fn update_assist_ko(CurrentUser(u): CurrentUser, WarDep(war): WarDep, State(s): State<AppState>, Path((alliance_id, _war_id, bg, node)): NodePath, Body(b): Body<WarKoUpdateRequest>) -> ApiResult<Json<WarPlacementResponse>> {
    let bg = battlegroup(bg)?;
    member_edit(&s, &war, alliance_id, u.id).await?;
    Ok(Json(attack::update_assist_ko(&s.pool, war.id, bg, node, b.ko_count).await?))
}

#[utoipa::path(
    put,
    path = "/alliances/{alliance_id}/wars/{war_id}/bg/{battlegroup}/node/{node_number}/boosts",
    params(("alliance_id" = Uuid, Path), ("war_id" = Uuid, Path), ("battlegroup" = i32, Path, description = "1 to 3"), ("node_number" = i32, Path)),
    request_body = WarBoostUpdateRequest,
    responses(
        (status = 200, description = "Placement", body = WarPlacementResponse),
        (status = 400, description = "No attacker on this node", body = ErrorResponse),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Caller not a member, or map locked for them", body = ErrorResponse),
        (status = 404, description = "Unknown alliance, war or node", body = ErrorResponse),
        (status = 409, description = "Fight locked", body = ErrorResponse),
        (status = 422, description = "Invalid body", body = ValidationErrorResponse),
    ),
)]
async fn update_boosts(CurrentUser(u): CurrentUser, WarDep(war): WarDep, State(s): State<AppState>, Path((alliance_id, _war_id, bg, node)): NodePath, Body(b): Body<WarBoostUpdateRequest>) -> ApiResult<Json<WarPlacementResponse>> {
    let bg = battlegroup(bg)?;
    member_edit(&s, &war, alliance_id, u.id).await?;
    Ok(Json(attack::update_boosts(&s.pool, war.id, bg, node, &b).await?))
}

#[utoipa::path(
    patch,
    path = "/alliances/{alliance_id}/wars/{war_id}/bg/{battlegroup}/node/{node_number}/complete",
    params(("alliance_id" = Uuid, Path), ("war_id" = Uuid, Path), ("battlegroup" = i32, Path, description = "1 to 3"), ("node_number" = i32, Path)),
    responses(
        (status = 200, description = "Placement", body = WarPlacementResponse),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Caller not a member, or map locked for them", body = ErrorResponse),
        (status = 404, description = "Unknown alliance, war or node", body = ErrorResponse),
        (status = 409, description = "Fight marked as not done", body = ErrorResponse),
        (status = 422, description = "No attacker on this node", body = ValidationErrorResponse),
    ),
)]
async fn toggle_completed(CurrentUser(u): CurrentUser, WarDep(war): WarDep, State(s): State<AppState>, Path((alliance_id, _war_id, bg, node)): NodePath) -> ApiResult<Json<WarPlacementResponse>> {
    let bg = battlegroup(bg)?;
    member_edit(&s, &war, alliance_id, u.id).await?;
    Ok(Json(attack::toggle_completed(&s.pool, war.id, bg, node).await?))
}

#[utoipa::path(
    patch,
    path = "/alliances/{alliance_id}/wars/{war_id}/bg/{battlegroup}/node/{node_number}/fight-not-done",
    params(("alliance_id" = Uuid, Path), ("war_id" = Uuid, Path), ("battlegroup" = i32, Path, description = "1 to 3"), ("node_number" = i32, Path)),
    responses(
        (status = 200, description = "Placement", body = WarPlacementResponse),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Member below strategist rank, or map locked", body = ErrorResponse),
        (status = 404, description = "Unknown war or node", body = ErrorResponse),
        (status = 409, description = "Fight marked as planning error", body = ErrorResponse),
        (status = 422, description = "No attacker on this node", body = ValidationErrorResponse),
    ),
)]
async fn toggle_not_done(CurrentUser(u): CurrentUser, WarDep(war): WarDep, State(s): State<AppState>, Path((alliance_id, _war_id, bg, node)): NodePath) -> ApiResult<Json<WarPlacementResponse>> {
    let bg = battlegroup(bg)?;
    strategist_edit(&s, &war, alliance_id, u.id).await?;
    Ok(Json(attack::toggle_not_done(&s.pool, war.id, bg, node).await?))
}

#[utoipa::path(
    patch,
    path = "/alliances/{alliance_id}/wars/{war_id}/bg/{battlegroup}/node/{node_number}/planning-error",
    params(("alliance_id" = Uuid, Path), ("war_id" = Uuid, Path), ("battlegroup" = i32, Path, description = "1 to 3"), ("node_number" = i32, Path)),
    responses(
        (status = 200, description = "Placement", body = WarPlacementResponse),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Member below strategist rank, or map locked", body = ErrorResponse),
        (status = 404, description = "Unknown war or node", body = ErrorResponse),
        (status = 409, description = "Fight marked as not done", body = ErrorResponse),
        (status = 422, description = "No attacker on this node", body = ValidationErrorResponse),
    ),
)]
async fn toggle_planning_error(CurrentUser(u): CurrentUser, WarDep(war): WarDep, State(s): State<AppState>, Path((alliance_id, _war_id, bg, node)): NodePath) -> ApiResult<Json<WarPlacementResponse>> {
    let bg = battlegroup(bg)?;
    strategist_edit(&s, &war, alliance_id, u.id).await?;
    Ok(Json(attack::toggle_planning_error(&s.pool, war.id, bg, node).await?))
}

#[utoipa::path(
    post,
    path = "/alliances/{alliance_id}/wars/{war_id}/bg/{battlegroup}/node/{node_number}/assist",
    params(("alliance_id" = Uuid, Path), ("war_id" = Uuid, Path), ("battlegroup" = i32, Path, description = "1 to 3"), ("node_number" = i32, Path)),
    request_body = WarAttackerAssignRequest,
    responses(
        (status = 200, description = "Placement", body = WarPlacementResponse),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Caller not a member, or map locked for them", body = ErrorResponse),
        (status = 404, description = "Unknown alliance, war or node", body = ErrorResponse),
        (status = 409, description = "Same player as the attacker, or fight locked", body = ErrorResponse),
        (status = 422, description = "No attacker on this node, or invalid body", body = ValidationErrorResponse),
    ),
)]
async fn assign_assist(CurrentUser(u): CurrentUser, WarDep(war): WarDep, State(s): State<AppState>, Path((alliance_id, _war_id, bg, node)): NodePath, Body(b): Body<WarAttackerAssignRequest>) -> ApiResult<Json<WarPlacementResponse>> {
    let bg = battlegroup(bg)?;
    member_edit(&s, &war, alliance_id, u.id).await?;
    Ok(Json(attack::assign_assist(&s.pool, war.id, alliance_id, bg, node, b.champion_user_id).await?))
}

#[utoipa::path(
    delete,
    path = "/alliances/{alliance_id}/wars/{war_id}/bg/{battlegroup}/node/{node_number}/assist",
    params(("alliance_id" = Uuid, Path), ("war_id" = Uuid, Path), ("battlegroup" = i32, Path, description = "1 to 3"), ("node_number" = i32, Path)),
    responses(
        (status = 200, description = "Placement", body = WarPlacementResponse),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Caller not a member, or map locked for them", body = ErrorResponse),
        (status = 404, description = "Unknown war or node, or no assist", body = ErrorResponse),
        (status = 409, description = "Fight locked", body = ErrorResponse),
    ),
)]
async fn remove_assist(CurrentUser(u): CurrentUser, WarDep(war): WarDep, State(s): State<AppState>, Path((alliance_id, _war_id, bg, node)): NodePath) -> ApiResult<Json<WarPlacementResponse>> {
    let bg = battlegroup(bg)?;
    member_edit(&s, &war, alliance_id, u.id).await?;
    Ok(Json(attack::remove_assist(&s.pool, war.id, bg, node).await?))
}

#[utoipa::path(
    get,
    path = "/alliances/{alliance_id}/wars/{war_id}/bg/{battlegroup}/synergy",
    params(("alliance_id" = Uuid, Path), ("war_id" = Uuid, Path), ("battlegroup" = i32, Path, description = "1 to 3")),
    responses(
        (status = 200, description = "Synergy providers", body = Vec<WarSynergyResponse>),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Caller not a member or visitor", body = ErrorResponse),
        (status = 404, description = "Unknown alliance or war", body = ErrorResponse),
        (status = 422, description = "Battlegroup out of range", body = ValidationErrorResponse),
    ),
)]
async fn synergies(CurrentUser(u): CurrentUser, WarDep(war): WarDep, State(s): State<AppState>, Path((alliance_id, _war_id, bg)): BgPath) -> ApiResult<Json<Vec<WarSynergyResponse>>> {
    let bg = battlegroup(bg)?;
    access_service::require_visitor(&s.pool, alliance_id, u.id).await?;
    Ok(Json(attack::synergies(&s.pool, war.id, alliance_id, bg).await?))
}

/// Bring a champion for its synergy with a node attacker.
#[utoipa::path(
    post,
    path = "/alliances/{alliance_id}/wars/{war_id}/bg/{battlegroup}/synergy",
    params(("alliance_id" = Uuid, Path), ("war_id" = Uuid, Path), ("battlegroup" = i32, Path, description = "1 to 3")),
    request_body = WarSynergyCreateRequest,
    responses(
        (status = 201, description = "Synergy provider", body = WarSynergyResponse),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Not the caller's champion, or map locked", body = ErrorResponse),
        (status = 404, description = "Unknown war or champion", body = ErrorResponse),
        (status = 409, description = "Same champion as the target, or already a provider", body = ErrorResponse),
        (status = 422, description = "Target not an attacker, or invalid body", body = ValidationErrorResponse),
    ),
)]
async fn add_synergy(CurrentUser(u): CurrentUser, WarDep(war): WarDep, State(s): State<AppState>, Path((alliance_id, _war_id, bg)): BgPath, Body(b): Body<WarSynergyCreateRequest>) -> ApiResult<(StatusCode, Json<WarSynergyResponse>)> {
    let bg = battlegroup(bg)?;
    member_edit(&s, &war, alliance_id, u.id).await?;
    Ok((StatusCode::CREATED, Json(attack::add_synergy(&s.pool, war.id, alliance_id, bg, &b).await?)))
}

#[utoipa::path(
    delete,
    path = "/alliances/{alliance_id}/wars/{war_id}/bg/{battlegroup}/synergy/{synergy_id}",
    params(("alliance_id" = Uuid, Path), ("war_id" = Uuid, Path), ("battlegroup" = i32, Path, description = "1 to 3"), ("synergy_id" = Uuid, Path)),
    responses(
        (status = 204, description = "Removed"),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Caller not a member, or map locked for them", body = ErrorResponse),
        (status = 404, description = "Unknown synergy", body = ErrorResponse),
    ),
)]
async fn remove_synergy(CurrentUser(u): CurrentUser, WarDep(war): WarDep, State(s): State<AppState>, Path((alliance_id, _war_id, bg, id)): Path<(Uuid, Uuid, i32, Uuid)>) -> ApiResult<StatusCode> {
    let bg = battlegroup(bg)?;
    member_edit(&s, &war, alliance_id, u.id).await?;
    attack::remove_synergy(&s.pool, war.id, bg, id).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    get,
    path = "/alliances/{alliance_id}/wars/{war_id}/bg/{battlegroup}/prefight",
    params(("alliance_id" = Uuid, Path), ("war_id" = Uuid, Path), ("battlegroup" = i32, Path, description = "1 to 3")),
    responses(
        (status = 200, description = "Pre-fight entries", body = Vec<WarPrefightResponse>),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Caller not a member or visitor", body = ErrorResponse),
        (status = 404, description = "Unknown alliance or war", body = ErrorResponse),
        (status = 422, description = "Battlegroup out of range", body = ValidationErrorResponse),
    ),
)]
async fn prefights(CurrentUser(u): CurrentUser, WarDep(war): WarDep, State(s): State<AppState>, Path((alliance_id, _war_id, bg)): BgPath) -> ApiResult<Json<Vec<WarPrefightResponse>>> {
    let bg = battlegroup(bg)?;
    access_service::require_visitor(&s.pool, alliance_id, u.id).await?;
    Ok(Json(attack::prefights(&s.pool, war.id, alliance_id, bg).await?))
}

/// Bring a pre-fight champion on a node.
#[utoipa::path(
    post,
    path = "/alliances/{alliance_id}/wars/{war_id}/bg/{battlegroup}/prefight",
    params(("alliance_id" = Uuid, Path), ("war_id" = Uuid, Path), ("battlegroup" = i32, Path, description = "1 to 3")),
    request_body = WarPrefightCreateRequest,
    responses(
        (status = 201, description = "Pre-fight entry", body = WarPrefightResponse),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Caller not a member, or map locked for them", body = ErrorResponse),
        (status = 404, description = "Unknown war, champion or account", body = ErrorResponse),
        (status = 409, description = "Already assigned on this node, or a recorded copy is free", body = ErrorResponse),
        (status = 422, description = "No pre-fight ability, no defender or attacker on the node, or invalid body", body = ValidationErrorResponse),
    ),
)]
async fn add_prefight(CurrentUser(u): CurrentUser, WarDep(war): WarDep, State(s): State<AppState>, Path((alliance_id, _war_id, bg)): BgPath, Body(b): Body<WarPrefightCreateRequest>) -> ApiResult<(StatusCode, Json<WarPrefightResponse>)> {
    let bg = battlegroup(bg)?;
    member_edit(&s, &war, alliance_id, u.id).await?;
    Ok((StatusCode::CREATED, Json(attack::add_prefight(&s.pool, war.id, alliance_id, bg, &b).await?)))
}

#[utoipa::path(
    delete,
    path = "/alliances/{alliance_id}/wars/{war_id}/bg/{battlegroup}/prefight/{prefight_id}",
    params(("alliance_id" = Uuid, Path), ("war_id" = Uuid, Path), ("battlegroup" = i32, Path, description = "1 to 3"), ("prefight_id" = Uuid, Path)),
    responses(
        (status = 204, description = "Removed"),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Caller not a member, or map locked for them", body = ErrorResponse),
        (status = 404, description = "Unknown pre-fight entry", body = ErrorResponse),
    ),
)]
async fn remove_prefight(CurrentUser(u): CurrentUser, WarDep(war): WarDep, State(s): State<AppState>, Path((alliance_id, _war_id, bg, id)): Path<(Uuid, Uuid, i32, Uuid)>) -> ApiResult<StatusCode> {
    let bg = battlegroup(bg)?;
    member_edit(&s, &war, alliance_id, u.id).await?;
    attack::remove_prefight(&s.pool, war.id, bg, id).await?;
    Ok(StatusCode::NO_CONTENT)
}
