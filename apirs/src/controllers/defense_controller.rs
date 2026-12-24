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
    self as service, ActivePlanResponse, AvailableChampionResponse, DefenseMemberResponse, DefenseNameRequest,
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

async fn load_plan(s: &AppState, alliance_id: Uuid, plan_id: Uuid, user_id: Uuid) -> ApiResult<Plan> {
    access_service::require_rank(&s.pool, alliance_id, user_id, Rank::Strategist).await?;
    service::get_plan(&s.pool, alliance_id, plan_id).await
}

async fn load_template(s: &AppState, alliance_id: Uuid, template_id: Uuid, user_id: Uuid) -> ApiResult<Template> {
    access_service::require_rank(&s.pool, alliance_id, user_id, Rank::Strategist).await?;
    service::get_template(&s.pool, alliance_id, template_id).await
}

/// The battlegroup's active plan for the current format, members and visitors.
#[utoipa::path(
    get,
    path = "/alliances/{alliance_id}/defense/bg/{battlegroup}/active",
    params(("alliance_id" = Uuid, Path), ("battlegroup" = i32, Path, description = "1 to 3")),
    responses(
        (status = 200, description = "Active plan, `plan` null when none", body = ActivePlanResponse),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Caller not a member or visitor", body = ErrorResponse),
        (status = 404, description = "Unknown alliance", body = ErrorResponse),
        (status = 422, description = "Battlegroup out of range", body = ValidationErrorResponse),
    ),
)]
async fn active(CurrentUser(u): CurrentUser, State(s): State<AppState>, Path((alliance_id, bg)): Path<(Uuid, i32)>) -> ApiResult<Json<ActivePlanResponse>> {
    let bg = battlegroup(bg)?;
    access_service::require_visitor(&s.pool, alliance_id, u.id).await?;
    let format = season_service::current_format(&s.pool).await?;
    let plan = match service::active_plan(&s.pool, alliance_id, bg, format).await? {
        Some(plan) => Some(service::plan_response(&s.pool, &plan).await?),
        None => None,
    };
    Ok(Json(ActivePlanResponse { battlegroup: bg, format, plan }))
}

#[utoipa::path(
    get,
    path = "/alliances/{alliance_id}/defense/bg/{battlegroup}/plans",
    params(("alliance_id" = Uuid, Path), ("battlegroup" = i32, Path, description = "1 to 3"), FormatQuery),
    responses(
        (status = 200, description = "Plans with quota", body = DefensePlanListResponse),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Member below strategist rank", body = ErrorResponse),
        (status = 404, description = "Unknown alliance, or caller not in it", body = ErrorResponse),
        (status = 422, description = "Battlegroup out of range or invalid query", body = ValidationErrorResponse),
    ),
)]
async fn list_plans(CurrentUser(u): CurrentUser, State(s): State<AppState>, Path((alliance_id, bg)): Path<(Uuid, i32)>, Query(q): Query<FormatQuery>) -> ApiResult<Json<DefensePlanListResponse>> {
    let bg = battlegroup(bg)?;
    access_service::require_rank(&s.pool, alliance_id, u.id, Rank::Strategist).await?;
    Ok(Json(service::plan_list_response(&s.pool, alliance_id, bg, q.format).await?))
}

/// A new plan, empty or copied from a template or another plan.
#[utoipa::path(
    post,
    path = "/alliances/{alliance_id}/defense/bg/{battlegroup}/plans",
    params(("alliance_id" = Uuid, Path), ("battlegroup" = i32, Path, description = "1 to 3")),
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
async fn create_plan(CurrentUser(u): CurrentUser, State(s): State<AppState>, Path((alliance_id, bg)): Path<(Uuid, i32)>, Body(body): Body<DefensePlanCreateRequest>) -> ApiResult<(StatusCode, Json<DefensePlanResponse>)> {
    let bg = battlegroup(bg)?;
    access_service::require_rank(&s.pool, alliance_id, u.id, Rank::Strategist).await?;
    let plan = service::create_plan(&s.pool, alliance_id, bg, &body).await?;
    Ok((StatusCode::CREATED, Json(service::plan_response(&s.pool, &plan).await?)))
}

#[utoipa::path(
    get,
    path = "/alliances/{alliance_id}/defense/plans/{plan_id}",
    params(("alliance_id" = Uuid, Path), ("plan_id" = Uuid, Path)),
    responses(
        (status = 200, description = "Plan", body = DefensePlanResponse),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Member below strategist rank", body = ErrorResponse),
        (status = 404, description = "Unknown alliance or plan, or caller not in it", body = ErrorResponse),
    ),
)]
async fn get_plan(CurrentUser(u): CurrentUser, State(s): State<AppState>, Path((alliance_id, plan_id)): Path<(Uuid, Uuid)>) -> ApiResult<Json<DefensePlanResponse>> {
    let plan = load_plan(&s, alliance_id, plan_id, u.id).await?;
    Ok(Json(service::plan_response(&s.pool, &plan).await?))
}

#[utoipa::path(
    patch,
    path = "/alliances/{alliance_id}/defense/plans/{plan_id}",
    params(("alliance_id" = Uuid, Path), ("plan_id" = Uuid, Path)),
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
async fn rename_plan(CurrentUser(u): CurrentUser, State(s): State<AppState>, Path((alliance_id, plan_id)): Path<(Uuid, Uuid)>, Body(body): Body<DefenseNameRequest>) -> ApiResult<Json<DefensePlanResponse>> {
    let plan = load_plan(&s, alliance_id, plan_id, u.id).await?;
    let plan = service::rename_plan(&s.pool, &plan, &body.name).await?;
    Ok(Json(service::plan_response(&s.pool, &plan).await?))
}

#[utoipa::path(
    delete,
    path = "/alliances/{alliance_id}/defense/plans/{plan_id}",
    params(("alliance_id" = Uuid, Path), ("plan_id" = Uuid, Path)),
    responses(
        (status = 204, description = "Plan deleted"),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Member below strategist rank", body = ErrorResponse),
        (status = 404, description = "Unknown alliance or plan, or caller not in it", body = ErrorResponse),
    ),
)]
async fn delete_plan(CurrentUser(u): CurrentUser, State(s): State<AppState>, Path((alliance_id, plan_id)): Path<(Uuid, Uuid)>) -> ApiResult<StatusCode> {
    let plan = load_plan(&s, alliance_id, plan_id, u.id).await?;
    service::delete_plan(&s.pool, plan.id).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Make a validated plan the battlegroup's active one.
#[utoipa::path(
    post,
    path = "/alliances/{alliance_id}/defense/plans/{plan_id}/activate",
    params(("alliance_id" = Uuid, Path), ("plan_id" = Uuid, Path)),
    responses(
        (status = 200, description = "Plan", body = DefensePlanResponse),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Member below strategist rank", body = ErrorResponse),
        (status = 404, description = "Unknown alliance or plan, or caller not in it", body = ErrorResponse),
        (status = 409, description = "Plan not validated", body = ErrorResponse),
    ),
)]
async fn activate(CurrentUser(u): CurrentUser, State(s): State<AppState>, Path((alliance_id, plan_id)): Path<(Uuid, Uuid)>) -> ApiResult<Json<DefensePlanResponse>> {
    let plan = load_plan(&s, alliance_id, plan_id, u.id).await?;
    let plan = service::activate(&s.pool, &plan).await?;
    Ok(Json(service::plan_response(&s.pool, &plan).await?))
}

/// Copy the plan's champions into a new template.
#[utoipa::path(
    post,
    path = "/alliances/{alliance_id}/defense/plans/{plan_id}/template",
    params(("alliance_id" = Uuid, Path), ("plan_id" = Uuid, Path)),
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
async fn save_as_template(CurrentUser(u): CurrentUser, State(s): State<AppState>, Path((alliance_id, plan_id)): Path<(Uuid, Uuid)>, Body(body): Body<DefenseNameRequest>) -> ApiResult<(StatusCode, Json<DefenseTemplateResponse>)> {
    let plan = load_plan(&s, alliance_id, plan_id, u.id).await?;
    let template = service::save_as_template(&s.pool, &plan, &body.name).await?;
    Ok((StatusCode::CREATED, Json(service::template_response(&template))))
}

/// Place a champion, optionally held by a member's roster entry.
#[utoipa::path(
    put,
    path = "/alliances/{alliance_id}/defense/plans/{plan_id}/nodes/{node_number}",
    params(("alliance_id" = Uuid, Path), ("plan_id" = Uuid, Path), ("node_number" = i32, Path, description = "Within the format's map")),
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
    CurrentUser(u): CurrentUser,
    State(s): State<AppState>,
    Path((alliance_id, plan_id, node)): Path<(Uuid, Uuid, i32)>,
    Body(body): Body<DefensePlanNodeRequest>,
) -> ApiResult<Json<DefensePlanResponse>> {
    let node = node_number(node)?;
    let author = access_service::require_rank_account(&s.pool, alliance_id, u.id, Rank::Strategist).await?;
    let plan = service::get_plan(&s.pool, alliance_id, plan_id).await?;
    let plan = service::set_plan_node(&s.pool, &plan, node, body.champion_id, body.champion_user_id, author.id).await?;
    Ok(Json(service::plan_response(&s.pool, &plan).await?))
}

#[utoipa::path(
    delete,
    path = "/alliances/{alliance_id}/defense/plans/{plan_id}/nodes/{node_number}",
    params(("alliance_id" = Uuid, Path), ("plan_id" = Uuid, Path), ("node_number" = i32, Path, description = "Within the format's map")),
    responses(
        (status = 204, description = "Node cleared"),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Member below strategist rank", body = ErrorResponse),
        (status = 404, description = "Unknown plan, or no champion on this node", body = ErrorResponse),
        (status = 422, description = "Node number out of range", body = ValidationErrorResponse),
    ),
)]
async fn remove_plan_node(CurrentUser(u): CurrentUser, State(s): State<AppState>, Path((alliance_id, plan_id, node)): Path<(Uuid, Uuid, i32)>) -> ApiResult<StatusCode> {
    let node = node_number(node)?;
    let plan = load_plan(&s, alliance_id, plan_id, u.id).await?;
    service::remove_plan_node(&s.pool, &plan, node).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Empty every node.
#[utoipa::path(
    delete,
    path = "/alliances/{alliance_id}/defense/plans/{plan_id}/nodes",
    params(("alliance_id" = Uuid, Path), ("plan_id" = Uuid, Path)),
    responses(
        (status = 204, description = "Plan cleared"),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Member below strategist rank", body = ErrorResponse),
        (status = 404, description = "Unknown alliance or plan, or caller not in it", body = ErrorResponse),
    ),
)]
async fn clear_plan(CurrentUser(u): CurrentUser, State(s): State<AppState>, Path((alliance_id, plan_id)): Path<(Uuid, Uuid)>) -> ApiResult<StatusCode> {
    let plan = load_plan(&s, alliance_id, plan_id, u.id).await?;
    service::clear_plan(&s.pool, &plan).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Champions the battlegroup can still place; `node_number` frees that node's champion.
#[utoipa::path(
    get,
    path = "/alliances/{alliance_id}/defense/plans/{plan_id}/available-champions",
    params(("alliance_id" = Uuid, Path), ("plan_id" = Uuid, Path), NodeQuery),
    responses(
        (status = 200, description = "Available champions by name", body = Vec<AvailableChampionResponse>),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Member below strategist rank", body = ErrorResponse),
        (status = 404, description = "Unknown alliance or plan, or caller not in it", body = ErrorResponse),
        (status = 422, description = "Invalid query", body = ValidationErrorResponse),
    ),
)]
async fn available(CurrentUser(u): CurrentUser, State(s): State<AppState>, Path((alliance_id, plan_id)): Path<(Uuid, Uuid)>, Query(q): Query<NodeQuery>) -> ApiResult<Json<Vec<AvailableChampionResponse>>> {
    let plan = load_plan(&s, alliance_id, plan_id, u.id).await?;
    Ok(Json(service::available_champions(&s.pool, &plan, q.node_number).await?))
}

/// The plan's battlegroup members with their defender count on it.
#[utoipa::path(
    get,
    path = "/alliances/{alliance_id}/defense/plans/{plan_id}/members",
    params(("alliance_id" = Uuid, Path), ("plan_id" = Uuid, Path)),
    responses(
        (status = 200, description = "Members", body = Vec<DefenseMemberResponse>),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Member below strategist rank", body = ErrorResponse),
        (status = 404, description = "Unknown alliance or plan, or caller not in it", body = ErrorResponse),
    ),
)]
async fn plan_members(CurrentUser(u): CurrentUser, State(s): State<AppState>, Path((alliance_id, plan_id)): Path<(Uuid, Uuid)>) -> ApiResult<Json<Vec<DefenseMemberResponse>>> {
    let plan = load_plan(&s, alliance_id, plan_id, u.id).await?;
    Ok(Json(service::members_with_counts(&s.pool, alliance_id, plan.battlegroup, Some(&plan)).await?))
}

/// Battlegroup members with their defender count on the active plan.
#[utoipa::path(
    get,
    path = "/alliances/{alliance_id}/defense/bg/{battlegroup}/members",
    params(("alliance_id" = Uuid, Path), ("battlegroup" = i32, Path, description = "1 to 3")),
    responses(
        (status = 200, description = "Members", body = Vec<DefenseMemberResponse>),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Caller not a member or visitor", body = ErrorResponse),
        (status = 404, description = "Unknown alliance", body = ErrorResponse),
        (status = 422, description = "Battlegroup out of range", body = ValidationErrorResponse),
    ),
)]
async fn bg_members(CurrentUser(u): CurrentUser, State(s): State<AppState>, Path((alliance_id, bg)): Path<(Uuid, i32)>) -> ApiResult<Json<Vec<DefenseMemberResponse>>> {
    let bg = battlegroup(bg)?;
    access_service::require_visitor(&s.pool, alliance_id, u.id).await?;
    let format = season_service::current_format(&s.pool).await?;
    let plan = service::active_plan(&s.pool, alliance_id, bg, format).await?;
    Ok(Json(service::members_with_counts(&s.pool, alliance_id, bg, plan.as_ref()).await?))
}

#[utoipa::path(
    get,
    path = "/alliances/{alliance_id}/defense/templates",
    params(("alliance_id" = Uuid, Path), FormatQuery),
    responses(
        (status = 200, description = "Templates with quota", body = DefenseTemplateListResponse),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Member below strategist rank", body = ErrorResponse),
        (status = 404, description = "Unknown alliance, or caller not in it", body = ErrorResponse),
        (status = 422, description = "Invalid query", body = ValidationErrorResponse),
    ),
)]
async fn list_templates(CurrentUser(u): CurrentUser, State(s): State<AppState>, Path(alliance_id): Path<Uuid>, Query(q): Query<FormatQuery>) -> ApiResult<Json<DefenseTemplateListResponse>> {
    access_service::require_rank(&s.pool, alliance_id, u.id, Rank::Strategist).await?;
    Ok(Json(service::template_list_response(&s.pool, alliance_id, q.format).await?))
}

/// A new template, empty or copied from another.
#[utoipa::path(
    post,
    path = "/alliances/{alliance_id}/defense/templates",
    params(("alliance_id" = Uuid, Path)),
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
async fn create_template(CurrentUser(u): CurrentUser, State(s): State<AppState>, Path(alliance_id): Path<Uuid>, Body(body): Body<DefenseTemplateCreateRequest>) -> ApiResult<(StatusCode, Json<DefenseTemplateResponse>)> {
    access_service::require_rank(&s.pool, alliance_id, u.id, Rank::Strategist).await?;
    let template = service::create_template(&s.pool, alliance_id, &body.name, body.format, body.source_template_id).await?;
    Ok((StatusCode::CREATED, Json(service::template_response(&template))))
}

#[utoipa::path(
    get,
    path = "/alliances/{alliance_id}/defense/templates/{template_id}",
    params(("alliance_id" = Uuid, Path), ("template_id" = Uuid, Path)),
    responses(
        (status = 200, description = "Template", body = DefenseTemplateResponse),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Member below strategist rank", body = ErrorResponse),
        (status = 404, description = "Unknown alliance or template, or caller not in it", body = ErrorResponse),
    ),
)]
async fn get_template(CurrentUser(u): CurrentUser, State(s): State<AppState>, Path((alliance_id, template_id)): Path<(Uuid, Uuid)>) -> ApiResult<Json<DefenseTemplateResponse>> {
    Ok(Json(service::template_response(&load_template(&s, alliance_id, template_id, u.id).await?)))
}

#[utoipa::path(
    patch,
    path = "/alliances/{alliance_id}/defense/templates/{template_id}",
    params(("alliance_id" = Uuid, Path), ("template_id" = Uuid, Path)),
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
async fn rename_template(CurrentUser(u): CurrentUser, State(s): State<AppState>, Path((alliance_id, template_id)): Path<(Uuid, Uuid)>, Body(body): Body<DefenseNameRequest>) -> ApiResult<Json<DefenseTemplateResponse>> {
    let template = load_template(&s, alliance_id, template_id, u.id).await?;
    Ok(Json(service::template_response(&service::rename_template(&s.pool, &template, &body.name).await?)))
}

#[utoipa::path(
    delete,
    path = "/alliances/{alliance_id}/defense/templates/{template_id}",
    params(("alliance_id" = Uuid, Path), ("template_id" = Uuid, Path)),
    responses(
        (status = 204, description = "Template deleted"),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Member below strategist rank", body = ErrorResponse),
        (status = 404, description = "Unknown alliance or template, or caller not in it", body = ErrorResponse),
    ),
)]
async fn delete_template(CurrentUser(u): CurrentUser, State(s): State<AppState>, Path((alliance_id, template_id)): Path<(Uuid, Uuid)>) -> ApiResult<StatusCode> {
    let template = load_template(&s, alliance_id, template_id, u.id).await?;
    service::delete_template(&s.pool, template.id).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    put,
    path = "/alliances/{alliance_id}/defense/templates/{template_id}/nodes/{node_number}",
    params(("alliance_id" = Uuid, Path), ("template_id" = Uuid, Path), ("node_number" = i32, Path, description = "Within the format's map")),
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
    CurrentUser(u): CurrentUser,
    State(s): State<AppState>,
    Path((alliance_id, template_id, node)): Path<(Uuid, Uuid, i32)>,
    Body(body): Body<DefenseTemplateNodeRequest>,
) -> ApiResult<Json<DefenseTemplateResponse>> {
    let node = node_number(node)?;
    let template = load_template(&s, alliance_id, template_id, u.id).await?;
    Ok(Json(service::template_response(&service::set_template_node(&s.pool, &template, node, body.champion_id).await?)))
}

#[utoipa::path(
    delete,
    path = "/alliances/{alliance_id}/defense/templates/{template_id}/nodes/{node_number}",
    params(("alliance_id" = Uuid, Path), ("template_id" = Uuid, Path), ("node_number" = i32, Path, description = "Within the format's map")),
    responses(
        (status = 204, description = "Node cleared"),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Member below strategist rank", body = ErrorResponse),
        (status = 404, description = "Unknown template, or no champion on this node", body = ErrorResponse),
        (status = 422, description = "Node number out of range", body = ValidationErrorResponse),
    ),
)]
async fn remove_template_node(CurrentUser(u): CurrentUser, State(s): State<AppState>, Path((alliance_id, template_id, node)): Path<(Uuid, Uuid, i32)>) -> ApiResult<StatusCode> {
    let node = node_number(node)?;
    let template = load_template(&s, alliance_id, template_id, u.id).await?;
    service::remove_template_node(&s.pool, &template, node).await?;
    Ok(StatusCode::NO_CONTENT)
}
