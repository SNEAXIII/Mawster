//! `/alliances/{alliance_id}/defense/*`: plans, their nodes, templates.

use crate::shared::openapi::{ErrorResponse, ValidationErrorResponse, Tagged};
use utoipa_axum::routes;
use utoipa_axum::router::OpenApiRouter;
use axum::Json;
use axum::extract::State;
use http::StatusCode;
use uuid::Uuid;

use crate::extractors::current_user_extractor::CurrentUser;
use crate::services::access_service::{self, Rank};
use crate::services::defense_service::{
    self, ActivePlanResponse, AvailableChampionResponse, DefenseMemberResponse, DefenseNameRequest,
    DefensePlanCreateRequest, DefensePlanListResponse, DefensePlanNodeRequest, DefensePlanResponse,
    DefenseTemplateCreateRequest, DefenseTemplateListResponse, DefenseTemplateNodeRequest, DefenseTemplateResponse,
    FormatQuery, NodeQuery, Plan, Template,
};
use crate::services::season_service;
use crate::shared::error::ApiResult;
use crate::shared::extract::{Json as Body, Path, Query, battlegroup, node_number};
use crate::state::AppState;

const TAG: &str = "Defense";

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(set_plan_node, remove_plan_node))
        .routes(routes!(clear_plan))
        .routes(routes!(available))
        .routes(routes!(plan_members))
        .routes(routes!(bg_members))
        .routes(routes!(list_templates, create_template))
        .routes(routes!(get_template, rename_template, delete_template))
        .routes(routes!(set_template_node, remove_template_node))
        .routes(routes!(active))
        .routes(routes!(list_plans, create_plan))
        .routes(routes!(get_plan, rename_plan, delete_plan))
        .routes(routes!(activate))
        .routes(routes!(save_as_template))
        .tagged(TAG)
}

async fn load_plan(state: &AppState, alliance_id: Uuid, plan_id: Uuid, user_id: Uuid) -> ApiResult<Plan> {
    access_service::guard_rank(&state.pool, alliance_id, user_id, Rank::Strategist).await?;
    defense_service::get_plan(&state.pool, alliance_id, plan_id).await
}

async fn load_template(state: &AppState, alliance_id: Uuid, template_id: Uuid, user_id: Uuid) -> ApiResult<Template> {
    access_service::guard_rank(&state.pool, alliance_id, user_id, Rank::Strategist).await?;
    defense_service::get_template(&state.pool, alliance_id, template_id).await
}

/// The battlegroup's active plan for the current format, members and visitors.
#[utoipa::path(
    get,
    path = "/alliances/{alliance_id}/defense/bg/{battlegroup}/active",
    params(("battlegroup", description = "1 to 3")),
    responses(
        (status = 200, description = "Active plan, `plan` null when none", body = ActivePlanResponse),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Caller not a member or visitor", body = ErrorResponse),
        (status = 404, description = "Unknown alliance", body = ErrorResponse),
        (status = 422, description = "Battlegroup out of range", body = ValidationErrorResponse),
    ),
)]
async fn active(CurrentUser(user): CurrentUser, State(state): State<AppState>, Path((alliance_id, bg)): Path<(Uuid, i32)>) -> ApiResult<Json<ActivePlanResponse>> {
    let bg = battlegroup(bg)?;
    access_service::guard_visitor(&state.pool, alliance_id, user.id).await?;
    let format = season_service::current_format(&state.pool).await?;
    let plan = match defense_service::active_plan(&state.pool, alliance_id, bg, format).await? {
        Some(plan) => Some(defense_service::plan_response(&state.pool, &plan).await?),
        None => None,
    };
    Ok(Json(ActivePlanResponse { battlegroup: bg, format, plan }))
}

#[utoipa::path(
    get,
    path = "/alliances/{alliance_id}/defense/bg/{battlegroup}/plans",
    params(("battlegroup", description = "1 to 3"), FormatQuery),
    responses(
        (status = 200, description = "Plans with quota", body = DefensePlanListResponse),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Member below strategist rank", body = ErrorResponse),
        (status = 404, description = "Unknown alliance, or caller not in it", body = ErrorResponse),
        (status = 422, description = "Battlegroup out of range or invalid query", body = ValidationErrorResponse),
    ),
)]
async fn list_plans(CurrentUser(user): CurrentUser, State(state): State<AppState>, Path((alliance_id, bg)): Path<(Uuid, i32)>, Query(query): Query<FormatQuery>) -> ApiResult<Json<DefensePlanListResponse>> {
    let bg = battlegroup(bg)?;
    access_service::guard_rank(&state.pool, alliance_id, user.id, Rank::Strategist).await?;
    Ok(Json(defense_service::plan_list_response(&state.pool, alliance_id, bg, query.format).await?))
}

/// A new plan, empty or copied from a template or another plan.
#[utoipa::path(
    post,
    path = "/alliances/{alliance_id}/defense/bg/{battlegroup}/plans",
    params(("battlegroup", description = "1 to 3")),
    request_body = DefensePlanCreateRequest,
    responses(
        (status = 201, description = "Plan", body = DefensePlanResponse),
        (status = 400, description = "Source of another format or battlegroup", body = ErrorResponse),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Member below strategist rank", body = ErrorResponse),
        (status = 404, description = "Unknown alliance or source, or caller not in it", body = ErrorResponse),
        (status = 409, description = "Name taken or quota reached", body = ErrorResponse),
        (status = 422, description = "Invalid body or battlegroup", body = ValidationErrorResponse),
    ),
)]
async fn create_plan(CurrentUser(user): CurrentUser, State(state): State<AppState>, Path((alliance_id, bg)): Path<(Uuid, i32)>, Body(body): Body<DefensePlanCreateRequest>) -> ApiResult<(StatusCode, Json<DefensePlanResponse>)> {
    let bg = battlegroup(bg)?;
    access_service::guard_rank(&state.pool, alliance_id, user.id, Rank::Strategist).await?;
    let plan = defense_service::create_plan(&state.pool, alliance_id, bg, &body).await?;
    Ok((StatusCode::CREATED, Json(defense_service::plan_response(&state.pool, &plan).await?)))
}

#[utoipa::path(
    get,
    path = "/alliances/{alliance_id}/defense/plans/{plan_id}",
    responses(
        (status = 200, description = "Plan", body = DefensePlanResponse),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Member below strategist rank", body = ErrorResponse),
        (status = 404, description = "Unknown alliance or plan, or caller not in it", body = ErrorResponse),
    ),
)]
async fn get_plan(CurrentUser(user): CurrentUser, State(state): State<AppState>, Path((alliance_id, plan_id)): Path<(Uuid, Uuid)>) -> ApiResult<Json<DefensePlanResponse>> {
    let plan = load_plan(&state, alliance_id, plan_id, user.id).await?;
    Ok(Json(defense_service::plan_response(&state.pool, &plan).await?))
}

#[utoipa::path(
    patch,
    path = "/alliances/{alliance_id}/defense/plans/{plan_id}",
    request_body = DefenseNameRequest,
    responses(
        (status = 200, description = "Plan", body = DefensePlanResponse),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Member below strategist rank", body = ErrorResponse),
        (status = 404, description = "Unknown alliance or plan, or caller not in it", body = ErrorResponse),
        (status = 409, description = "Name taken", body = ErrorResponse),
        (status = 422, description = "Invalid body", body = ValidationErrorResponse),
    ),
)]
async fn rename_plan(CurrentUser(user): CurrentUser, State(state): State<AppState>, Path((alliance_id, plan_id)): Path<(Uuid, Uuid)>, Body(body): Body<DefenseNameRequest>) -> ApiResult<Json<DefensePlanResponse>> {
    let plan = load_plan(&state, alliance_id, plan_id, user.id).await?;
    let plan = defense_service::rename_plan(&state.pool, &plan, &body.name).await?;
    Ok(Json(defense_service::plan_response(&state.pool, &plan).await?))
}

#[utoipa::path(
    delete,
    path = "/alliances/{alliance_id}/defense/plans/{plan_id}",
    responses(
        (status = 204, description = "Plan deleted"),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Member below strategist rank", body = ErrorResponse),
        (status = 404, description = "Unknown alliance or plan, or caller not in it", body = ErrorResponse),
    ),
)]
async fn delete_plan(CurrentUser(user): CurrentUser, State(state): State<AppState>, Path((alliance_id, plan_id)): Path<(Uuid, Uuid)>) -> ApiResult<StatusCode> {
    let plan = load_plan(&state, alliance_id, plan_id, user.id).await?;
    defense_service::delete_plan(&state.pool, plan.id).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Make a validated plan the battlegroup's active one.
#[utoipa::path(
    post,
    path = "/alliances/{alliance_id}/defense/plans/{plan_id}/activate",
    responses(
        (status = 200, description = "Plan", body = DefensePlanResponse),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Member below strategist rank", body = ErrorResponse),
        (status = 404, description = "Unknown alliance or plan, or caller not in it", body = ErrorResponse),
        (status = 409, description = "Plan not validated", body = ErrorResponse),
    ),
)]
async fn activate(CurrentUser(user): CurrentUser, State(state): State<AppState>, Path((alliance_id, plan_id)): Path<(Uuid, Uuid)>) -> ApiResult<Json<DefensePlanResponse>> {
    let plan = load_plan(&state, alliance_id, plan_id, user.id).await?;
    let plan = defense_service::activate(&state.pool, &plan).await?;
    Ok(Json(defense_service::plan_response(&state.pool, &plan).await?))
}

/// Copy the plan's champions into a new template.
#[utoipa::path(
    post,
    path = "/alliances/{alliance_id}/defense/plans/{plan_id}/template",
    request_body = DefenseNameRequest,
    responses(
        (status = 201, description = "Template", body = DefenseTemplateResponse),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Member below strategist rank", body = ErrorResponse),
        (status = 404, description = "Unknown alliance or plan, or caller not in it", body = ErrorResponse),
        (status = 409, description = "Name taken or quota reached", body = ErrorResponse),
        (status = 422, description = "Invalid body", body = ValidationErrorResponse),
    ),
)]
async fn save_as_template(CurrentUser(user): CurrentUser, State(state): State<AppState>, Path((alliance_id, plan_id)): Path<(Uuid, Uuid)>, Body(body): Body<DefenseNameRequest>) -> ApiResult<(StatusCode, Json<DefenseTemplateResponse>)> {
    let plan = load_plan(&state, alliance_id, plan_id, user.id).await?;
    let template = defense_service::save_as_template(&state.pool, &plan, &body.name).await?;
    Ok((StatusCode::CREATED, Json(defense_service::template_response(&template))))
}

/// Place a champion, optionally held by a member's roster entry.
#[utoipa::path(
    put,
    path = "/alliances/{alliance_id}/defense/plans/{plan_id}/nodes/{node_number}",
    params(("node_number", description = "Within the format's map")),
    request_body = DefensePlanNodeRequest,
    responses(
        (status = 200, description = "Plan", body = DefensePlanResponse),
        (status = 400, description = "Roster entry not matching, player not in the battlegroup, or defender cap reached", body = ErrorResponse),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Member below strategist rank", body = ErrorResponse),
        (status = 404, description = "Unknown alliance, plan, champion or roster entry", body = ErrorResponse),
        (status = 409, description = "Champion already placed on another node", body = ErrorResponse),
        (status = 422, description = "Invalid body or node number", body = ValidationErrorResponse),
    ),
)]
async fn set_plan_node(
    CurrentUser(user): CurrentUser,
    State(state): State<AppState>,
    Path((alliance_id, plan_id, node)): Path<(Uuid, Uuid, i32)>,
    Body(body): Body<DefensePlanNodeRequest>,
) -> ApiResult<Json<DefensePlanResponse>> {
    let node = node_number(node)?;
    let author = access_service::guard_rank_account(&state.pool, alliance_id, user.id, Rank::Strategist).await?;
    let plan = defense_service::get_plan(&state.pool, alliance_id, plan_id).await?;
    let plan = defense_service::set_plan_node(&state.pool, &plan, node, body.champion_id, body.champion_user_id, author.id).await?;
    Ok(Json(defense_service::plan_response(&state.pool, &plan).await?))
}

#[utoipa::path(
    delete,
    path = "/alliances/{alliance_id}/defense/plans/{plan_id}/nodes/{node_number}",
    params(("node_number", description = "Within the format's map")),
    responses(
        (status = 204, description = "Node cleared"),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Member below strategist rank", body = ErrorResponse),
        (status = 404, description = "Unknown plan, or no champion on this node", body = ErrorResponse),
        (status = 422, description = "Node number out of range", body = ValidationErrorResponse),
    ),
)]
async fn remove_plan_node(CurrentUser(user): CurrentUser, State(state): State<AppState>, Path((alliance_id, plan_id, node)): Path<(Uuid, Uuid, i32)>) -> ApiResult<StatusCode> {
    let node = node_number(node)?;
    let plan = load_plan(&state, alliance_id, plan_id, user.id).await?;
    defense_service::remove_plan_node(&state.pool, &plan, node).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Empty every node.
#[utoipa::path(
    delete,
    path = "/alliances/{alliance_id}/defense/plans/{plan_id}/nodes",
    responses(
        (status = 204, description = "Plan cleared"),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Member below strategist rank", body = ErrorResponse),
        (status = 404, description = "Unknown alliance or plan, or caller not in it", body = ErrorResponse),
    ),
)]
async fn clear_plan(CurrentUser(user): CurrentUser, State(state): State<AppState>, Path((alliance_id, plan_id)): Path<(Uuid, Uuid)>) -> ApiResult<StatusCode> {
    let plan = load_plan(&state, alliance_id, plan_id, user.id).await?;
    defense_service::clear_plan(&state.pool, &plan).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Champions the battlegroup can still place; `node_number` frees that node's champion.
#[utoipa::path(
    get,
    path = "/alliances/{alliance_id}/defense/plans/{plan_id}/available-champions",
    params(NodeQuery),
    responses(
        (status = 200, description = "Available champions by name", body = Vec<AvailableChampionResponse>),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Member below strategist rank", body = ErrorResponse),
        (status = 404, description = "Unknown alliance or plan, or caller not in it", body = ErrorResponse),
        (status = 422, description = "Invalid query", body = ValidationErrorResponse),
    ),
)]
async fn available(CurrentUser(user): CurrentUser, State(state): State<AppState>, Path((alliance_id, plan_id)): Path<(Uuid, Uuid)>, Query(query): Query<NodeQuery>) -> ApiResult<Json<Vec<AvailableChampionResponse>>> {
    let plan = load_plan(&state, alliance_id, plan_id, user.id).await?;
    Ok(Json(defense_service::available_champions(&state.pool, &plan, query.node_number).await?))
}

/// The plan's battlegroup members with their defender count on it.
#[utoipa::path(
    get,
    path = "/alliances/{alliance_id}/defense/plans/{plan_id}/members",
    responses(
        (status = 200, description = "Members", body = Vec<DefenseMemberResponse>),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Member below strategist rank", body = ErrorResponse),
        (status = 404, description = "Unknown alliance or plan, or caller not in it", body = ErrorResponse),
    ),
)]
async fn plan_members(CurrentUser(user): CurrentUser, State(state): State<AppState>, Path((alliance_id, plan_id)): Path<(Uuid, Uuid)>) -> ApiResult<Json<Vec<DefenseMemberResponse>>> {
    let plan = load_plan(&state, alliance_id, plan_id, user.id).await?;
    Ok(Json(defense_service::members_with_counts(&state.pool, alliance_id, plan.battlegroup, Some(&plan)).await?))
}

/// Battlegroup members with their defender count on the active plan.
#[utoipa::path(
    get,
    path = "/alliances/{alliance_id}/defense/bg/{battlegroup}/members",
    params(("battlegroup", description = "1 to 3")),
    responses(
        (status = 200, description = "Members", body = Vec<DefenseMemberResponse>),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Caller not a member or visitor", body = ErrorResponse),
        (status = 404, description = "Unknown alliance", body = ErrorResponse),
        (status = 422, description = "Battlegroup out of range", body = ValidationErrorResponse),
    ),
)]
async fn bg_members(CurrentUser(user): CurrentUser, State(state): State<AppState>, Path((alliance_id, bg)): Path<(Uuid, i32)>) -> ApiResult<Json<Vec<DefenseMemberResponse>>> {
    let bg = battlegroup(bg)?;
    access_service::guard_visitor(&state.pool, alliance_id, user.id).await?;
    let format = season_service::current_format(&state.pool).await?;
    let plan = defense_service::active_plan(&state.pool, alliance_id, bg, format).await?;
    Ok(Json(defense_service::members_with_counts(&state.pool, alliance_id, bg, plan.as_ref()).await?))
}

#[utoipa::path(
    get,
    path = "/alliances/{alliance_id}/defense/templates",
    params(FormatQuery),
    responses(
        (status = 200, description = "Templates with quota", body = DefenseTemplateListResponse),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Member below strategist rank", body = ErrorResponse),
        (status = 404, description = "Unknown alliance, or caller not in it", body = ErrorResponse),
        (status = 422, description = "Invalid query", body = ValidationErrorResponse),
    ),
)]
async fn list_templates(CurrentUser(user): CurrentUser, State(state): State<AppState>, Path(alliance_id): Path<Uuid>, Query(query): Query<FormatQuery>) -> ApiResult<Json<DefenseTemplateListResponse>> {
    access_service::guard_rank(&state.pool, alliance_id, user.id, Rank::Strategist).await?;
    Ok(Json(defense_service::template_list_response(&state.pool, alliance_id, query.format).await?))
}

/// A new template, empty or copied from another.
#[utoipa::path(
    post,
    path = "/alliances/{alliance_id}/defense/templates",
    request_body = DefenseTemplateCreateRequest,
    responses(
        (status = 201, description = "Template", body = DefenseTemplateResponse),
        (status = 400, description = "Source of another format", body = ErrorResponse),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Member below strategist rank", body = ErrorResponse),
        (status = 404, description = "Unknown alliance or template, or caller not in it", body = ErrorResponse),
        (status = 409, description = "Name taken or quota reached", body = ErrorResponse),
        (status = 422, description = "Invalid body", body = ValidationErrorResponse),
    ),
)]
async fn create_template(CurrentUser(user): CurrentUser, State(state): State<AppState>, Path(alliance_id): Path<Uuid>, Body(body): Body<DefenseTemplateCreateRequest>) -> ApiResult<(StatusCode, Json<DefenseTemplateResponse>)> {
    access_service::guard_rank(&state.pool, alliance_id, user.id, Rank::Strategist).await?;
    let template = defense_service::create_template(&state.pool, alliance_id, &body.name, body.format, body.source_template_id).await?;
    Ok((StatusCode::CREATED, Json(defense_service::template_response(&template))))
}

#[utoipa::path(
    get,
    path = "/alliances/{alliance_id}/defense/templates/{template_id}",
    responses(
        (status = 200, description = "Template", body = DefenseTemplateResponse),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Member below strategist rank", body = ErrorResponse),
        (status = 404, description = "Unknown alliance or template, or caller not in it", body = ErrorResponse),
    ),
)]
async fn get_template(CurrentUser(user): CurrentUser, State(state): State<AppState>, Path((alliance_id, template_id)): Path<(Uuid, Uuid)>) -> ApiResult<Json<DefenseTemplateResponse>> {
    Ok(Json(defense_service::template_response(&load_template(&state, alliance_id, template_id, user.id).await?)))
}

#[utoipa::path(
    patch,
    path = "/alliances/{alliance_id}/defense/templates/{template_id}",
    request_body = DefenseNameRequest,
    responses(
        (status = 200, description = "Template", body = DefenseTemplateResponse),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Member below strategist rank", body = ErrorResponse),
        (status = 404, description = "Unknown alliance or template, or caller not in it", body = ErrorResponse),
        (status = 409, description = "Name taken", body = ErrorResponse),
        (status = 422, description = "Invalid body", body = ValidationErrorResponse),
    ),
)]
async fn rename_template(CurrentUser(user): CurrentUser, State(state): State<AppState>, Path((alliance_id, template_id)): Path<(Uuid, Uuid)>, Body(body): Body<DefenseNameRequest>) -> ApiResult<Json<DefenseTemplateResponse>> {
    let template = load_template(&state, alliance_id, template_id, user.id).await?;
    Ok(Json(defense_service::template_response(&defense_service::rename_template(&state.pool, &template, &body.name).await?)))
}

#[utoipa::path(
    delete,
    path = "/alliances/{alliance_id}/defense/templates/{template_id}",
    responses(
        (status = 204, description = "Template deleted"),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Member below strategist rank", body = ErrorResponse),
        (status = 404, description = "Unknown alliance or template, or caller not in it", body = ErrorResponse),
    ),
)]
async fn delete_template(CurrentUser(user): CurrentUser, State(state): State<AppState>, Path((alliance_id, template_id)): Path<(Uuid, Uuid)>) -> ApiResult<StatusCode> {
    let template = load_template(&state, alliance_id, template_id, user.id).await?;
    defense_service::delete_template(&state.pool, template.id).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    put,
    path = "/alliances/{alliance_id}/defense/templates/{template_id}/nodes/{node_number}",
    params(("node_number", description = "Within the format's map")),
    request_body = DefenseTemplateNodeRequest,
    responses(
        (status = 200, description = "Template", body = DefenseTemplateResponse),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Member below strategist rank", body = ErrorResponse),
        (status = 404, description = "Unknown template or champion", body = ErrorResponse),
        (status = 409, description = "Champion already placed on another node", body = ErrorResponse),
        (status = 422, description = "Invalid body or node number", body = ValidationErrorResponse),
    ),
)]
async fn set_template_node(
    CurrentUser(user): CurrentUser,
    State(state): State<AppState>,
    Path((alliance_id, template_id, node)): Path<(Uuid, Uuid, i32)>,
    Body(body): Body<DefenseTemplateNodeRequest>,
) -> ApiResult<Json<DefenseTemplateResponse>> {
    let node = node_number(node)?;
    let template = load_template(&state, alliance_id, template_id, user.id).await?;
    Ok(Json(defense_service::template_response(&defense_service::set_template_node(&state.pool, &template, node, body.champion_id).await?)))
}

#[utoipa::path(
    delete,
    path = "/alliances/{alliance_id}/defense/templates/{template_id}/nodes/{node_number}",
    params(("node_number", description = "Within the format's map")),
    responses(
        (status = 204, description = "Node cleared"),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Member below strategist rank", body = ErrorResponse),
        (status = 404, description = "Unknown template, or no champion on this node", body = ErrorResponse),
        (status = 422, description = "Node number out of range", body = ValidationErrorResponse),
    ),
)]
async fn remove_template_node(CurrentUser(user): CurrentUser, State(state): State<AppState>, Path((alliance_id, template_id, node)): Path<(Uuid, Uuid, i32)>) -> ApiResult<StatusCode> {
    let node = node_number(node)?;
    let template = load_template(&state, alliance_id, template_id, user.id).await?;
    defense_service::remove_template_node(&state.pool, &template, node).await?;
    Ok(StatusCode::NO_CONTENT)
}
