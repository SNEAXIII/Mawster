//! Defense templates and plans: their nodes, the plan state and the active plan per battlegroup.

use std::collections::{HashMap, HashSet};

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::PgPool;
use uuid::Uuid;

use validator::Validate;

use crate::dto::alliance_dto::trimmed;
use crate::enums::game::{AttackPreference, SeasonFormat, rarity};
use crate::models::game_account_model::AccountPseudo;
use crate::repositories::{alliance_repository, defense_repository, roster_repository};
use crate::services::season_service::{self, for_format};
use crate::services::{game_account_service, roster_service};
use crate::shared::error::{ApiError, ApiResult, bad_request, conflict, not_found};

pub use crate::models::defense_model::{ChampionFields, Plan, PlanNode, Template, TemplateNode};

pub const MAX_TEMPLATES_PER_FORMAT: i64 = 15;
pub const MAX_PLANS_PER_BATTLEGROUP_FORMAT: i64 = 10;

// ─── Requests ──────────────────────────────────────────────────

#[derive(Debug, Deserialize, Validate, utoipa::ToSchema)]
pub struct DefenseNameRequest {
    #[serde(deserialize_with = "trimmed")]
    #[validate(length(min = 1, max = 50))]
    pub name: String,
}

#[derive(Debug, Deserialize, Validate, utoipa::ToSchema)]
#[validate(schema(function = "one_source_at_most"))]
pub struct DefensePlanCreateRequest {
    #[serde(deserialize_with = "trimmed")]
    #[validate(length(min = 1, max = 50))]
    pub name: String,
    pub format: SeasonFormat,
    #[serde(default)]
    pub template_id: Option<Uuid>,
    #[serde(default)]
    pub source_plan_id: Option<Uuid>,
}

fn one_source_at_most(body: &DefensePlanCreateRequest) -> Result<(), validator::ValidationError> {
    if body.template_id.is_some() && body.source_plan_id.is_some() {
        return Err(validator::ValidationError::new("value_error")
            .with_message("Pick a template or a plan to copy, not both".into()));
    }
    Ok(())
}

#[derive(Debug, Deserialize, Validate, utoipa::ToSchema)]
#[validate(schema(function = "names_a_champion"))]
pub struct DefensePlanNodeRequest {
    #[serde(default)]
    pub champion_id: Option<Uuid>,
    #[serde(default)]
    pub champion_user_id: Option<Uuid>,
}

fn names_a_champion(body: &DefensePlanNodeRequest) -> Result<(), validator::ValidationError> {
    if body.champion_id.is_none() && body.champion_user_id.is_none() {
        return Err(validator::ValidationError::new("value_error")
            .with_message("Give a champion or a roster entry".into()));
    }
    Ok(())
}

#[derive(Debug, Deserialize, Validate, utoipa::ToSchema)]
pub struct DefenseTemplateCreateRequest {
    #[serde(deserialize_with = "trimmed")]
    #[validate(length(min = 1, max = 50))]
    pub name: String,
    pub format: SeasonFormat,
    #[serde(default)]
    pub source_template_id: Option<Uuid>,
}

#[derive(Debug, Deserialize, Validate, utoipa::ToSchema)]
pub struct DefenseTemplateNodeRequest {
    pub champion_id: Uuid,
}

#[derive(Debug, Deserialize, Validate, utoipa::IntoParams)]
pub struct FormatQuery {
    pub format: SeasonFormat,
}

#[derive(Debug, Deserialize, Validate, utoipa::IntoParams)]
pub struct NodeQuery {
    #[validate(range(min = 1, max = 50))]
    pub node_number: Option<i32>,
}

// ─── Loaded shapes ─────────────────────────────────────────────

pub async fn get_plan(pool: &PgPool, alliance_id: Uuid, plan_id: Uuid) -> ApiResult<Plan> {
    let mut plan = defense_repository::find_plan(pool, alliance_id, plan_id)
        .await?
        .ok_or_else(|| not_found("Defense plan not found"))?;
    plan.nodes = defense_repository::plan_nodes(pool, &[plan.id])
        .await?
        .remove(&plan.id)
        .unwrap_or_default();
    Ok(plan)
}

pub async fn list_plans(
    pool: &PgPool,
    alliance_id: Uuid,
    battlegroup: i32,
    format: SeasonFormat,
) -> sqlx::Result<Vec<Plan>> {
    let mut plans = defense_repository::plans(pool, alliance_id, battlegroup, format).await?;
    let mut nodes =
        defense_repository::plan_nodes(pool, &plans.iter().map(|p| p.id).collect::<Vec<_>>())
            .await?;
    for plan in &mut plans {
        plan.nodes = nodes.remove(&plan.id).unwrap_or_default();
    }
    Ok(plans)
}

pub async fn active_plan(
    pool: &PgPool,
    alliance_id: Uuid,
    battlegroup: i32,
    format: SeasonFormat,
) -> ApiResult<Option<Plan>> {
    let id = defense_repository::active_plan_id(pool, alliance_id, battlegroup, format).await?;
    match id {
        Some(id) => Ok(Some(get_plan(pool, alliance_id, id).await?)),
        None => Ok(None),
    }
}

/// The alliance members in a battlegroup, heap order.
pub async fn bg_members(
    pool: &PgPool,
    alliance_id: Uuid,
    battlegroup: i32,
) -> sqlx::Result<Vec<AccountPseudo>> {
    defense_repository::bg_members(pool, alliance_id, battlegroup).await
}

fn held(plan: Option<&Plan>, skip_node: Option<i32>) -> HashMap<Uuid, i64> {
    let mut counts = HashMap::new();
    for node in plan.map_or(&[][..], |p| p.nodes.as_slice()) {
        if let Some(account) = node.cu_game_account_id
            && Some(node.node_number) != skip_node
        {
            *counts.entry(account).or_insert(0) += 1;
        }
    }
    counts
}

/// `compute_plan_state`; see ADR 0018 for why it is never stored.
fn state_of(plan: &Plan, members: &HashSet<Uuid>) -> DefensePlanState {
    let params = for_format(plan.format);
    let assignees: Vec<Option<Uuid>> = plan.nodes.iter().map(|n| n.cu_game_account_id).collect();
    if assignees
        .iter()
        .any(|a| a.is_none_or(|a| !members.contains(&a)))
    {
        return DefensePlanState::Incomplete;
    }
    let mut counts: HashMap<Uuid, i64> = HashMap::new();
    for account in assignees.iter().flatten() {
        *counts.entry(*account).or_insert(0) += 1;
    }
    let cap = params.max_defenders_per_player;
    if counts.values().any(|&c| c > cap) {
        return DefensePlanState::Incomplete;
    }
    if i32::try_from(assignees.len()).is_ok_and(|n| n == params.node_count) {
        return DefensePlanState::Validated;
    }
    if !members.is_empty()
        && members
            .iter()
            .all(|m| counts.get(m).copied().unwrap_or(0) == cap)
    {
        return DefensePlanState::Validated;
    }
    DefensePlanState::Incomplete
}

// ─── Presenters ────────────────────────────────────────────────

/// The champion half of a plan or template node (Python's `ChampionFields`).
#[derive(Debug, Serialize, utoipa::ToSchema)]
#[schema(as = ChampionFields)]
pub struct DefenseChampion {
    pub champion_id: Uuid,
    pub champion_name: String,
    pub champion_alias: Option<String>,
    pub champion_class: String,
    pub champion_image_url: Option<String>,
}

impl From<&ChampionFields> for DefenseChampion {
    fn from(champion: &ChampionFields) -> Self {
        Self {
            champion_id: champion.champion_id,
            champion_name: champion.champion_name.clone(),
            champion_alias: champion.champion_alias.clone(),
            champion_class: champion.champion_class.clone(),
            champion_image_url: champion.champion_image_url.clone(),
        }
    }
}

/// Computed on read, never stored (ADR 0018).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum DefensePlanState {
    Incomplete,
    Validated,
}

#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct DefensePlanSummary {
    pub id: Uuid,
    pub name: String,
    pub battlegroup: i32,
    pub format: SeasonFormat,
    pub state: DefensePlanState,
    pub is_active: bool,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct DefensePlanNodeResponse {
    #[serde(flatten)]
    pub champion: DefenseChampion,
    pub is_saga_attacker: bool,
    pub is_saga_defender: bool,
    pub id: Uuid,
    pub battlegroup: i32,
    pub node_number: i32,
    /// `null` while no player holds the champion.
    pub champion_user_id: Option<Uuid>,
    pub game_account_id: Option<Uuid>,
    pub game_pseudo: Option<String>,
    pub rarity: Option<String>,
    pub signature: i32,
    pub attack_preference: AttackPreference,
    pub ascension: i32,
    pub is_ascendable: bool,
    pub placed_by_id: Option<Uuid>,
    pub placed_by_pseudo: Option<String>,
}

#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct DefensePlanResponse {
    #[serde(flatten)]
    pub summary: DefensePlanSummary,
    pub node_count: i32,
    pub nodes: Vec<DefensePlanNodeResponse>,
}

#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct Quota {
    pub used: usize,
    pub limit: i64,
}

#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct DefensePlanListResponse {
    pub plans: Vec<DefensePlanSummary>,
    pub quota: Quota,
}

fn plan_summary(plan: &Plan, members: &HashSet<Uuid>, is_active: bool) -> DefensePlanSummary {
    DefensePlanSummary {
        id: plan.id,
        name: plan.name.clone(),
        battlegroup: plan.battlegroup,
        format: plan.format,
        state: state_of(plan, members),
        is_active,
        created_at: plan.created_at,
    }
}

pub async fn plan_response(pool: &PgPool, plan: &Plan) -> ApiResult<DefensePlanResponse> {
    let members: HashSet<Uuid> = bg_members(pool, plan.alliance_id, plan.battlegroup)
        .await?
        .into_iter()
        .map(|m| m.id)
        .collect();
    let active =
        defense_repository::active_plan_ids(pool, plan.alliance_id, plan.battlegroup, plan.format)
            .await?;
    let saga = roster_service::current_saga(pool).await?;
    let mut nodes: Vec<&PlanNode> = plan.nodes.iter().collect();
    nodes.sort_by_key(|n| n.node_number);
    let nodes = nodes
        .into_iter()
        .map(|n| {
            let (is_saga_attacker, is_saga_defender) = saga
                .get(&n.champion.champion_id)
                .copied()
                .unwrap_or_default();
            let has_player = n.cu_game_account_id.is_some();
            DefensePlanNodeResponse {
                champion: (&n.champion).into(),
                is_saga_attacker,
                is_saga_defender,
                id: n.id,
                battlegroup: plan.battlegroup,
                node_number: n.node_number,
                champion_user_id: if has_player { n.champion_user_id } else { None },
                game_account_id: n.cu_game_account_id,
                game_pseudo: n.cu_pseudo.clone(),
                rarity: n.cu_stars.zip(n.cu_rank).map(|(s, r)| rarity(s, r)),
                signature: n.cu_signature.unwrap_or(0),
                attack_preference: n.cu_attack_preference.unwrap_or_default(),
                ascension: n.cu_ascension.unwrap_or(0),
                is_ascendable: n.champion.champion_is_ascendable,
                placed_by_id: n.placed_by_id,
                placed_by_pseudo: n.placed_by_pseudo.clone(),
            }
        })
        .collect();
    Ok(DefensePlanResponse {
        summary: plan_summary(plan, &members, active.contains(&plan.id)),
        node_count: for_format(plan.format).node_count,
        nodes,
    })
}

#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct ActivePlanResponse {
    pub battlegroup: i32,
    pub format: SeasonFormat,
    pub plan: Option<DefensePlanResponse>,
}

pub async fn plan_list_response(
    pool: &PgPool,
    alliance_id: Uuid,
    battlegroup: i32,
    format: SeasonFormat,
) -> ApiResult<DefensePlanListResponse> {
    let plans = list_plans(pool, alliance_id, battlegroup, format).await?;
    let members: HashSet<Uuid> = bg_members(pool, alliance_id, battlegroup)
        .await?
        .into_iter()
        .map(|m| m.id)
        .collect();
    let active =
        defense_repository::active_plan_ids(pool, alliance_id, battlegroup, format).await?;
    Ok(DefensePlanListResponse {
        plans: plans
            .iter()
            .map(|p| plan_summary(p, &members, active.contains(&p.id)))
            .collect(),
        quota: Quota {
            used: plans.len(),
            limit: MAX_PLANS_PER_BATTLEGROUP_FORMAT,
        },
    })
}

// ─── Templates ─────────────────────────────────────────────────

pub async fn get_template(pool: &PgPool, alliance_id: Uuid, id: Uuid) -> ApiResult<Template> {
    let mut template = defense_repository::find_template(pool, alliance_id, id)
        .await?
        .ok_or_else(|| not_found("Defense template not found"))?;
    template.nodes = defense_repository::template_nodes(pool, &[id])
        .await?
        .remove(&id)
        .unwrap_or_default();
    Ok(template)
}

#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct DefenseTemplateSummary {
    pub id: Uuid,
    pub name: String,
    pub format: SeasonFormat,
    pub filled_nodes: usize,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct DefenseTemplateNodeResponse {
    #[serde(flatten)]
    pub champion: DefenseChampion,
    pub node_number: i32,
}

#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct DefenseTemplateResponse {
    #[serde(flatten)]
    pub summary: DefenseTemplateSummary,
    pub node_count: i32,
    pub nodes: Vec<DefenseTemplateNodeResponse>,
}

#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct DefenseTemplateListResponse {
    pub templates: Vec<DefenseTemplateSummary>,
    pub quota: Quota,
}

fn template_summary(template: &Template) -> DefenseTemplateSummary {
    DefenseTemplateSummary {
        id: template.id,
        name: template.name.clone(),
        format: template.format,
        filled_nodes: template.nodes.len(),
        created_at: template.created_at,
    }
}

pub fn template_response(template: &Template) -> DefenseTemplateResponse {
    let mut nodes: Vec<&TemplateNode> = template.nodes.iter().collect();
    nodes.sort_by_key(|n| n.node_number);
    DefenseTemplateResponse {
        summary: template_summary(template),
        node_count: for_format(template.format).node_count,
        nodes: nodes
            .into_iter()
            .map(|n| DefenseTemplateNodeResponse {
                champion: (&n.champion).into(),
                node_number: n.node_number,
            })
            .collect(),
    }
}

pub async fn template_list_response(
    pool: &PgPool,
    alliance_id: Uuid,
    format: SeasonFormat,
) -> ApiResult<DefenseTemplateListResponse> {
    let mut templates = defense_repository::templates(pool, alliance_id, format).await?;
    let mut nodes = defense_repository::template_nodes(
        pool,
        &templates.iter().map(|t| t.id).collect::<Vec<_>>(),
    )
    .await?;
    for template in &mut templates {
        template.nodes = nodes.remove(&template.id).unwrap_or_default();
    }
    Ok(DefenseTemplateListResponse {
        templates: templates.iter().map(template_summary).collect(),
        quota: Quota {
            used: templates.len(),
            limit: MAX_TEMPLATES_PER_FORMAT,
        },
    })
}

fn same_format(source: SeasonFormat, format: SeasonFormat) -> ApiResult<()> {
    if source != format {
        return Err(bad_request("The source belongs to another format"));
    }
    Ok(())
}

pub async fn create_template(
    pool: &PgPool,
    alliance_id: Uuid,
    name: &str,
    format: SeasonFormat,
    source: Option<Uuid>,
) -> ApiResult<Template> {
    let nodes = match source {
        Some(source) => {
            let source = get_template(pool, alliance_id, source).await?;
            same_format(source.format, format)?;
            source
                .nodes
                .iter()
                .map(|n| (n.node_number, n.champion.champion_id))
                .collect()
        }
        None => Vec::new(),
    };
    create_template_with_nodes(pool, alliance_id, name, format, &nodes).await
}

async fn create_template_with_nodes(
    pool: &PgPool,
    alliance_id: Uuid,
    name: &str,
    format: SeasonFormat,
    nodes: &[(i32, Uuid)],
) -> ApiResult<Template> {
    let used = defense_repository::template_count(pool, alliance_id, format).await?;
    if used >= MAX_TEMPLATES_PER_FORMAT {
        return Err(conflict(format!(
            "This format already holds {MAX_TEMPLATES_PER_FORMAT} templates"
        )));
    }
    template_name_free(pool, alliance_id, format, name).await?;
    let id = Uuid::now_v7();
    let mut transaction = pool.begin().await?;
    defense_repository::insert_template(&mut *transaction, id, alliance_id, format, name).await?;
    for (node_number, champion_id) in nodes {
        defense_repository::insert_template_node(&mut *transaction, id, *node_number, *champion_id)
            .await?;
    }
    transaction.commit().await?;
    get_template(pool, alliance_id, id).await
}

async fn template_name_free(
    pool: &PgPool,
    alliance_id: Uuid,
    format: SeasonFormat,
    name: &str,
) -> ApiResult<()> {
    let taken = defense_repository::template_name_count(pool, alliance_id, format, name).await?;
    if taken > 0 {
        return Err(conflict(
            "A template with this name already exists for this format",
        ));
    }
    Ok(())
}

pub async fn rename_template(
    pool: &PgPool,
    template: &Template,
    name: &str,
) -> ApiResult<Template> {
    if name != template.name {
        template_name_free(pool, template.alliance_id, template.format, name).await?;
    }
    defense_repository::rename_template(pool, template.id, name).await?;
    get_template(pool, template.alliance_id, template.id).await
}

pub async fn delete_template(pool: &PgPool, id: Uuid) -> ApiResult<()> {
    defense_repository::delete_template(pool, id).await?;
    Ok(())
}

fn node_on_map(format: SeasonFormat, node_number: i32) -> ApiResult<()> {
    let count = for_format(format).node_count;
    if (1..=count).contains(&node_number) {
        Ok(())
    } else {
        Err(ApiError::Detail(
            http::StatusCode::UNPROCESSABLE_ENTITY,
            json!(format!(
                "Node number must be between 1 and {count} for the current format"
            )),
        ))
    }
}

async fn champion_exists(pool: &PgPool, champion_id: Option<Uuid>) -> ApiResult<Uuid> {
    if let Some(id) = champion_id {
        let exists = defense_repository::champion_exists(pool, id).await?;
        if exists {
            return Ok(id);
        }
    }
    Err(not_found("Champion not found"))
}

fn champion_free<'a>(
    mut nodes: impl Iterator<Item = (i32, &'a Uuid)>,
    champion_id: Uuid,
    node_number: i32,
) -> ApiResult<()> {
    if nodes.any(|(n, c)| *c == champion_id && n != node_number) {
        return Err(conflict("This champion is already placed on another node"));
    }
    Ok(())
}

pub async fn set_template_node(
    pool: &PgPool,
    template: &Template,
    node_number: i32,
    champion_id: Uuid,
) -> ApiResult<Template> {
    node_on_map(template.format, node_number)?;
    champion_exists(pool, Some(champion_id)).await?;
    champion_free(
        template
            .nodes
            .iter()
            .map(|n| (n.node_number, &n.champion.champion_id)),
        champion_id,
        node_number,
    )?;
    defense_repository::upsert_template_node(pool, template.id, node_number, champion_id).await?;
    get_template(pool, template.alliance_id, template.id).await
}

pub async fn remove_template_node(
    pool: &PgPool,
    template: &Template,
    node_number: i32,
) -> ApiResult<()> {
    let deleted = defense_repository::delete_template_node(pool, template.id, node_number).await?;
    if !deleted {
        return Err(not_found("No champion on this node"));
    }
    Ok(())
}

// ─── Plans ─────────────────────────────────────────────────────

async fn plan_name_free(
    pool: &PgPool,
    alliance_id: Uuid,
    battlegroup: i32,
    format: SeasonFormat,
    name: &str,
) -> ApiResult<()> {
    let taken =
        defense_repository::plan_name_count(pool, alliance_id, battlegroup, format, name).await?;
    if taken > 0 {
        return Err(conflict(
            "A plan with this name already exists for this battlegroup and format",
        ));
    }
    Ok(())
}

pub async fn create_plan(
    pool: &PgPool,
    alliance_id: Uuid,
    battlegroup: i32,
    body: &DefensePlanCreateRequest,
) -> ApiResult<Plan> {
    let used = defense_repository::plan_count(pool, alliance_id, battlegroup, body.format).await?;
    if used >= MAX_PLANS_PER_BATTLEGROUP_FORMAT {
        return Err(conflict(format!(
            "This battlegroup already holds {MAX_PLANS_PER_BATTLEGROUP_FORMAT} plans for this format"
        )));
    }
    plan_name_free(pool, alliance_id, battlegroup, body.format, &body.name).await?;
    let mut source_template = None;
    let mut nodes: Vec<(i32, Uuid, Option<Uuid>, Option<Uuid>)> = Vec::new();
    if let Some(template_id) = body.template_id {
        let template = get_template(pool, alliance_id, template_id).await?;
        same_format(template.format, body.format)?;
        source_template = Some(template.id);
        nodes = template
            .nodes
            .iter()
            .map(|n| (n.node_number, n.champion.champion_id, None, None))
            .collect();
    } else if let Some(source_id) = body.source_plan_id {
        let source = get_plan(pool, alliance_id, source_id).await?;
        same_format(source.format, body.format)?;
        if source.battlegroup != battlegroup {
            return Err(bad_request(
                "The source plan belongs to another battlegroup",
            ));
        }
        source_template = source.source_template_id;
        nodes = source
            .nodes
            .iter()
            .map(|n| {
                (
                    n.node_number,
                    n.champion.champion_id,
                    n.champion_user_id,
                    n.placed_by_id,
                )
            })
            .collect();
    }
    let id = Uuid::now_v7();
    let mut transaction = pool.begin().await?;
    defense_repository::insert_plan(
        &mut *transaction,
        id,
        alliance_id,
        (battlegroup, body.format),
        &body.name,
        source_template,
    )
    .await?;
    for (node_number, champion_id, champion_user_id, placed_by_id) in nodes {
        defense_repository::insert_plan_node(
            &mut *transaction,
            id,
            node_number,
            champion_id,
            champion_user_id,
            placed_by_id,
        )
        .await?;
    }
    transaction.commit().await?;
    get_plan(pool, alliance_id, id).await
}

pub async fn rename_plan(pool: &PgPool, plan: &Plan, name: &str) -> ApiResult<Plan> {
    if name != plan.name {
        plan_name_free(pool, plan.alliance_id, plan.battlegroup, plan.format, name).await?;
    }
    defense_repository::rename_plan(pool, plan.id, name).await?;
    get_plan(pool, plan.alliance_id, plan.id).await
}

pub async fn delete_plan(pool: &PgPool, id: Uuid) -> ApiResult<()> {
    let mut transaction = pool.begin().await?;
    defense_repository::delete_plan(&mut transaction, id).await?;
    transaction.commit().await?;
    Ok(())
}

pub async fn activate(pool: &PgPool, plan: &Plan) -> ApiResult<Plan> {
    let members: HashSet<Uuid> = bg_members(pool, plan.alliance_id, plan.battlegroup)
        .await?
        .into_iter()
        .map(|m| m.id)
        .collect();
    if state_of(plan, &members) != DefensePlanState::Validated {
        return Err(conflict("Only a validated plan can be activated"));
    }
    defense_repository::activate(pool, plan).await?;
    get_plan(pool, plan.alliance_id, plan.id).await
}

pub async fn save_as_template(pool: &PgPool, plan: &Plan, name: &str) -> ApiResult<Template> {
    let nodes: Vec<(i32, Uuid)> = plan
        .nodes
        .iter()
        .map(|n| (n.node_number, n.champion.champion_id))
        .collect();
    create_template_with_nodes(pool, plan.alliance_id, name, plan.format, &nodes).await
}

pub async fn set_plan_node(
    pool: &PgPool,
    plan: &Plan,
    node_number: i32,
    champion_id: Option<Uuid>,
    champion_user_id: Option<Uuid>,
    placed_by: Uuid,
) -> ApiResult<Plan> {
    node_on_map(plan.format, node_number)?;
    let champion_id = if let Some(cu_id) = champion_user_id {
        let entry = roster_repository::find(pool, cu_id)
            .await?
            .ok_or_else(|| not_found("Champion not found in roster"))?;
        if champion_id.is_some_and(|c| c != entry.champion_id) {
            return Err(bad_request(
                "This roster entry is not the champion placed on the node",
            ));
        }
        let account = game_account_service::find(pool, entry.game_account_id, true).await?;
        let Some(account) = account.filter(|a| a.alliance_id == Some(plan.alliance_id)) else {
            return Err(bad_request("Player is not in this alliance"));
        };
        if account.alliance_group != Some(plan.battlegroup) {
            return Err(bad_request("Player is not in this battlegroup"));
        }
        let cap = for_format(plan.format).max_defenders_per_player;
        if held(Some(plan), Some(node_number))
            .get(&account.id)
            .copied()
            .unwrap_or(0)
            >= cap
        {
            return Err(bad_request(format!(
                "Player already has {cap} defenders placed"
            )));
        }
        entry.champion_id
    } else {
        champion_exists(pool, champion_id).await?
    };
    champion_free(
        plan.nodes
            .iter()
            .map(|n| (n.node_number, &n.champion.champion_id)),
        champion_id,
        node_number,
    )?;
    defense_repository::upsert_plan_node(
        pool,
        plan.id,
        node_number,
        (champion_id, champion_user_id),
        placed_by,
    )
    .await?;
    get_plan(pool, plan.alliance_id, plan.id).await
}

pub async fn remove_plan_node(pool: &PgPool, plan: &Plan, node_number: i32) -> ApiResult<()> {
    let deleted = defense_repository::delete_plan_node(pool, plan.id, node_number).await?;
    if !deleted {
        return Err(not_found("No champion on this node"));
    }
    Ok(())
}

pub async fn clear_plan(pool: &PgPool, plan: &Plan) -> ApiResult<()> {
    defense_repository::clear_plan(pool, plan.id).await?;
    Ok(())
}

/// A member holding a copy of an available champion.
#[derive(Debug, Serialize, utoipa::ToSchema)]
#[schema(as = AvailableChampionOwner)]
pub struct Owner {
    champion_user_id: Uuid,
    game_account_id: Uuid,
    game_pseudo: String,
    rarity: String,
    stars: i32,
    rank: i32,
    signature: i32,
    attack_preference: AttackPreference,
    ascension: i32,
    defender_count: i64,
}

#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct AvailableChampionResponse {
    pub champion_id: Uuid,
    pub champion_name: String,
    pub champion_alias: Option<String>,
    pub champion_class: String,
    pub is_ascendable: bool,
    pub is_saga_attacker: bool,
    pub is_saga_defender: bool,
    pub image_url: Option<String>,
    /// Best copies first: stars, rank, then fewest defenders already placed.
    pub owners: Vec<Owner>,
}

/// Champions the battlegroup can still place, grouped by champion, best copies first.
pub async fn available_champions(
    pool: &PgPool,
    plan: &Plan,
    node_number: Option<i32>,
) -> ApiResult<Vec<AvailableChampionResponse>> {
    let members = bg_members(pool, plan.alliance_id, plan.battlegroup).await?;
    if members.is_empty() {
        return Ok(vec![]);
    }
    let pseudos: HashMap<Uuid, String> =
        members.into_iter().map(|m| (m.id, m.game_pseudo)).collect();
    let ids: Vec<Uuid> = pseudos.keys().copied().collect();
    let rows = defense_repository::member_copies(pool, &ids).await?;
    let taken: HashSet<Uuid> = plan
        .nodes
        .iter()
        .filter(|n| Some(n.node_number) != node_number)
        .map(|n| n.champion.champion_id)
        .collect();
    let held = held(Some(plan), node_number);
    let cap = for_format(plan.format).max_defenders_per_player;
    let saga = roster_service::current_saga(pool).await?;
    let mut order: Vec<Uuid> = Vec::new();
    let mut groups: HashMap<Uuid, AvailableChampionResponse> = HashMap::new();
    for row in rows {
        let entry = &row.entry;
        let count = held.get(&entry.game_account_id).copied().unwrap_or(0);
        if taken.contains(&entry.champion_id) || count >= cap {
            continue;
        }
        let group = groups.entry(entry.champion_id).or_insert_with(|| {
            order.push(entry.champion_id);
            let (is_saga_attacker, is_saga_defender) =
                saga.get(&entry.champion_id).copied().unwrap_or_default();
            AvailableChampionResponse {
                champion_id: entry.champion_id,
                champion_name: row.c_name.clone(),
                champion_alias: row.c_alias.clone(),
                champion_class: row.c_class.clone(),
                is_ascendable: row.c_ascendable,
                is_saga_attacker,
                is_saga_defender,
                image_url: row.c_image_url.clone(),
                owners: Vec::new(),
            }
        });
        group.owners.push(Owner {
            champion_user_id: entry.id,
            game_account_id: entry.game_account_id,
            game_pseudo: pseudos
                .get(&entry.game_account_id)
                .cloned()
                .unwrap_or_default(),
            rarity: entry.rarity(),
            stars: entry.stars,
            rank: entry.rank,
            signature: entry.signature,
            attack_preference: entry.attack_preference,
            ascension: entry.ascension,
            defender_count: count,
        });
    }
    let mut out: Vec<AvailableChampionResponse> = order
        .into_iter()
        .filter_map(|id| groups.remove(&id))
        .map(|mut group| {
            group
                .owners
                .sort_by_key(|o| (-o.stars, -o.rank, o.defender_count));
            group
        })
        .collect();
    out.sort_by(|a, b| a.champion_name.cmp(&b.champion_name));
    Ok(out)
}

#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct DefenseMemberResponse {
    pub game_account_id: Uuid,
    pub game_pseudo: String,
    pub defender_count: i64,
    pub max_defenders: i64,
    pub is_owner: bool,
    pub is_officer: bool,
    pub is_strategist: bool,
}

/// The battlegroup's members with their defender count on the plan.
pub async fn members_with_counts(
    pool: &PgPool,
    alliance_id: Uuid,
    battlegroup: i32,
    plan: Option<&Plan>,
) -> ApiResult<Vec<DefenseMemberResponse>> {
    let members = bg_members(pool, alliance_id, battlegroup).await?;
    let held = held(plan, None);
    let format = match plan {
        Some(plan) => plan.format,
        None => season_service::current_format(pool).await?,
    };
    let owner = alliance_repository::owner(pool, alliance_id).await?;
    let officers: HashSet<Uuid> = alliance_repository::officers(pool, alliance_id)
        .await?
        .into_iter()
        .collect();
    let strategists: HashSet<Uuid> = alliance_repository::strategists(pool, alliance_id)
        .await?
        .into_iter()
        .collect();
    let max = for_format(format).max_defenders_per_player;
    Ok(members
        .into_iter()
        .map(|m| DefenseMemberResponse {
            game_account_id: m.id,
            defender_count: held.get(&m.id).copied().unwrap_or(0),
            max_defenders: max,
            is_owner: Some(m.id) == owner,
            is_officer: officers.contains(&m.id),
            is_strategist: strategists.contains(&m.id),
            game_pseudo: m.game_pseudo,
        })
        .collect())
}
