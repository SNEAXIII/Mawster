//! `/alliances/{alliance_id}/defense/*`: plans, their nodes, templates.

use axum::extract::State;
use axum::routing::{delete, get, post, put};
use axum::{Json, Router};
use http::StatusCode;
use serde_json::{Value, json};
use uuid::Uuid;

use crate::extractors::current_user_extractor::CurrentUser;
use crate::services::access_service::{self, Rank};
use crate::services::defense_service::{
    self as service, DefenseNameRequest, DefensePlanCreateRequest, DefensePlanNodeRequest,
    DefenseTemplateCreateRequest, DefenseTemplateNodeRequest, FormatQuery, NodeQuery, Plan, Template,
};
use crate::services::season_service;
use crate::shared::error::ApiResult;
use crate::shared::extract::{Json as Body, Path, Query, battlegroup, node_number};
use crate::state::AppState;

pub fn router() -> Router<AppState> {
    let base = "/alliances/{alliance_id}/defense";
    Router::new()
        .route(&format!("{base}/plans/{{plan_id}}/nodes/{{node_number}}"), put(set_plan_node).delete(remove_plan_node))
        .route(&format!("{base}/plans/{{plan_id}}/nodes"), delete(clear_plan))
        .route(&format!("{base}/plans/{{plan_id}}/available-champions"), get(available))
        .route(&format!("{base}/plans/{{plan_id}}/members"), get(plan_members))
        .route(&format!("{base}/bg/{{battlegroup}}/members"), get(bg_members))
        .route(&format!("{base}/templates"), get(list_templates).post(create_template))
        .route(&format!("{base}/templates/{{template_id}}"), get(get_template).patch(rename_template).delete(delete_template))
        .route(&format!("{base}/templates/{{template_id}}/nodes/{{node_number}}"), put(set_template_node).delete(remove_template_node))
        .route(&format!("{base}/bg/{{battlegroup}}/active"), get(active))
        .route(&format!("{base}/bg/{{battlegroup}}/plans"), get(list_plans).post(create_plan))
        .route(&format!("{base}/plans/{{plan_id}}"), get(get_plan).patch(rename_plan).delete(delete_plan))
        .route(&format!("{base}/plans/{{plan_id}}/activate"), post(activate))
        .route(&format!("{base}/plans/{{plan_id}}/template"), post(save_as_template))
}

type JsonResult = ApiResult<Json<Value>>;

async fn load_plan(s: &AppState, alliance_id: Uuid, plan_id: Uuid, user_id: Uuid) -> ApiResult<Plan> {
    access_service::require_rank(&s.pool, alliance_id, user_id, Rank::Strategist).await?;
    service::get_plan(&s.pool, alliance_id, plan_id).await
}

async fn load_template(s: &AppState, alliance_id: Uuid, template_id: Uuid, user_id: Uuid) -> ApiResult<Template> {
    access_service::require_rank(&s.pool, alliance_id, user_id, Rank::Strategist).await?;
    service::get_template(&s.pool, alliance_id, template_id).await
}

async fn active(CurrentUser(u): CurrentUser, State(s): State<AppState>, Path((alliance_id, bg)): Path<(Uuid, i32)>) -> JsonResult {
    let bg = battlegroup(bg)?;
    access_service::require_visitor(&s.pool, alliance_id, u.id).await?;
    let format = season_service::current_format(&s.pool).await?;
    let plan = match service::active_plan(&s.pool, alliance_id, bg, format).await? {
        Some(plan) => Some(service::plan_response(&s.pool, &plan).await?),
        None => None,
    };
    Ok(Json(json!({ "battlegroup": bg, "format": format, "plan": plan })))
}

async fn list_plans(CurrentUser(u): CurrentUser, State(s): State<AppState>, Path((alliance_id, bg)): Path<(Uuid, i32)>, Query(q): Query<FormatQuery>) -> JsonResult {
    let bg = battlegroup(bg)?;
    access_service::require_rank(&s.pool, alliance_id, u.id, Rank::Strategist).await?;
    Ok(Json(service::plan_list_response(&s.pool, alliance_id, bg, q.format).await?))
}

async fn create_plan(CurrentUser(u): CurrentUser, State(s): State<AppState>, Path((alliance_id, bg)): Path<(Uuid, i32)>, Body(body): Body<DefensePlanCreateRequest>) -> ApiResult<(StatusCode, Json<Value>)> {
    let bg = battlegroup(bg)?;
    access_service::require_rank(&s.pool, alliance_id, u.id, Rank::Strategist).await?;
    let plan = service::create_plan(&s.pool, alliance_id, bg, &body).await?;
    Ok((StatusCode::CREATED, Json(service::plan_response(&s.pool, &plan).await?)))
}

async fn get_plan(CurrentUser(u): CurrentUser, State(s): State<AppState>, Path((alliance_id, plan_id)): Path<(Uuid, Uuid)>) -> JsonResult {
    let plan = load_plan(&s, alliance_id, plan_id, u.id).await?;
    Ok(Json(service::plan_response(&s.pool, &plan).await?))
}

async fn rename_plan(CurrentUser(u): CurrentUser, State(s): State<AppState>, Path((alliance_id, plan_id)): Path<(Uuid, Uuid)>, Body(body): Body<DefenseNameRequest>) -> JsonResult {
    let plan = load_plan(&s, alliance_id, plan_id, u.id).await?;
    let plan = service::rename_plan(&s.pool, &plan, &body.name).await?;
    Ok(Json(service::plan_response(&s.pool, &plan).await?))
}

async fn delete_plan(CurrentUser(u): CurrentUser, State(s): State<AppState>, Path((alliance_id, plan_id)): Path<(Uuid, Uuid)>) -> ApiResult<StatusCode> {
    let plan = load_plan(&s, alliance_id, plan_id, u.id).await?;
    service::delete_plan(&s.pool, plan.id).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn activate(CurrentUser(u): CurrentUser, State(s): State<AppState>, Path((alliance_id, plan_id)): Path<(Uuid, Uuid)>) -> JsonResult {
    let plan = load_plan(&s, alliance_id, plan_id, u.id).await?;
    let plan = service::activate(&s.pool, &plan).await?;
    Ok(Json(service::plan_response(&s.pool, &plan).await?))
}

async fn save_as_template(CurrentUser(u): CurrentUser, State(s): State<AppState>, Path((alliance_id, plan_id)): Path<(Uuid, Uuid)>, Body(body): Body<DefenseNameRequest>) -> ApiResult<(StatusCode, Json<Value>)> {
    let plan = load_plan(&s, alliance_id, plan_id, u.id).await?;
    let template = service::save_as_template(&s.pool, &plan, &body.name).await?;
    Ok((StatusCode::CREATED, Json(service::template_response(&template))))
}

async fn set_plan_node(
    CurrentUser(u): CurrentUser,
    State(s): State<AppState>,
    Path((alliance_id, plan_id, node)): Path<(Uuid, Uuid, i32)>,
    Body(body): Body<DefensePlanNodeRequest>,
) -> JsonResult {
    let node = node_number(node)?;
    let author = access_service::require_rank_account(&s.pool, alliance_id, u.id, Rank::Strategist).await?;
    let plan = service::get_plan(&s.pool, alliance_id, plan_id).await?;
    let plan = service::set_plan_node(&s.pool, &plan, node, body.champion_id, body.champion_user_id, author.id).await?;
    Ok(Json(service::plan_response(&s.pool, &plan).await?))
}

async fn remove_plan_node(CurrentUser(u): CurrentUser, State(s): State<AppState>, Path((alliance_id, plan_id, node)): Path<(Uuid, Uuid, i32)>) -> ApiResult<StatusCode> {
    let node = node_number(node)?;
    let plan = load_plan(&s, alliance_id, plan_id, u.id).await?;
    service::remove_plan_node(&s.pool, &plan, node).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn clear_plan(CurrentUser(u): CurrentUser, State(s): State<AppState>, Path((alliance_id, plan_id)): Path<(Uuid, Uuid)>) -> ApiResult<StatusCode> {
    let plan = load_plan(&s, alliance_id, plan_id, u.id).await?;
    service::clear_plan(&s.pool, &plan).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn available(CurrentUser(u): CurrentUser, State(s): State<AppState>, Path((alliance_id, plan_id)): Path<(Uuid, Uuid)>, Query(q): Query<NodeQuery>) -> JsonResult {
    let plan = load_plan(&s, alliance_id, plan_id, u.id).await?;
    Ok(Json(service::available_champions(&s.pool, &plan, q.node_number).await?))
}

async fn plan_members(CurrentUser(u): CurrentUser, State(s): State<AppState>, Path((alliance_id, plan_id)): Path<(Uuid, Uuid)>) -> JsonResult {
    let plan = load_plan(&s, alliance_id, plan_id, u.id).await?;
    Ok(Json(service::members_with_counts(&s.pool, alliance_id, plan.battlegroup, Some(&plan)).await?))
}

async fn bg_members(CurrentUser(u): CurrentUser, State(s): State<AppState>, Path((alliance_id, bg)): Path<(Uuid, i32)>) -> JsonResult {
    let bg = battlegroup(bg)?;
    access_service::require_visitor(&s.pool, alliance_id, u.id).await?;
    let format = season_service::current_format(&s.pool).await?;
    let plan = service::active_plan(&s.pool, alliance_id, bg, format).await?;
    Ok(Json(service::members_with_counts(&s.pool, alliance_id, bg, plan.as_ref()).await?))
}

async fn list_templates(CurrentUser(u): CurrentUser, State(s): State<AppState>, Path(alliance_id): Path<Uuid>, Query(q): Query<FormatQuery>) -> JsonResult {
    access_service::require_rank(&s.pool, alliance_id, u.id, Rank::Strategist).await?;
    Ok(Json(service::template_list_response(&s.pool, alliance_id, q.format).await?))
}

async fn create_template(CurrentUser(u): CurrentUser, State(s): State<AppState>, Path(alliance_id): Path<Uuid>, Body(body): Body<DefenseTemplateCreateRequest>) -> ApiResult<(StatusCode, Json<Value>)> {
    access_service::require_rank(&s.pool, alliance_id, u.id, Rank::Strategist).await?;
    let template = service::create_template(&s.pool, alliance_id, &body.name, body.format, body.source_template_id).await?;
    Ok((StatusCode::CREATED, Json(service::template_response(&template))))
}

async fn get_template(CurrentUser(u): CurrentUser, State(s): State<AppState>, Path((alliance_id, template_id)): Path<(Uuid, Uuid)>) -> JsonResult {
    Ok(Json(service::template_response(&load_template(&s, alliance_id, template_id, u.id).await?)))
}

async fn rename_template(CurrentUser(u): CurrentUser, State(s): State<AppState>, Path((alliance_id, template_id)): Path<(Uuid, Uuid)>, Body(body): Body<DefenseNameRequest>) -> JsonResult {
    let template = load_template(&s, alliance_id, template_id, u.id).await?;
    Ok(Json(service::template_response(&service::rename_template(&s.pool, &template, &body.name).await?)))
}

async fn delete_template(CurrentUser(u): CurrentUser, State(s): State<AppState>, Path((alliance_id, template_id)): Path<(Uuid, Uuid)>) -> ApiResult<StatusCode> {
    let template = load_template(&s, alliance_id, template_id, u.id).await?;
    service::delete_template(&s.pool, template.id).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn set_template_node(
    CurrentUser(u): CurrentUser,
    State(s): State<AppState>,
    Path((alliance_id, template_id, node)): Path<(Uuid, Uuid, i32)>,
    Body(body): Body<DefenseTemplateNodeRequest>,
) -> JsonResult {
    let node = node_number(node)?;
    let template = load_template(&s, alliance_id, template_id, u.id).await?;
    Ok(Json(service::template_response(&service::set_template_node(&s.pool, &template, node, body.champion_id).await?)))
}

async fn remove_template_node(CurrentUser(u): CurrentUser, State(s): State<AppState>, Path((alliance_id, template_id, node)): Path<(Uuid, Uuid, i32)>) -> ApiResult<StatusCode> {
    let node = node_number(node)?;
    let template = load_template(&s, alliance_id, template_id, u.id).await?;
    service::remove_template_node(&s.pool, &template, node).await?;
    Ok(StatusCode::NO_CONTENT)
}
