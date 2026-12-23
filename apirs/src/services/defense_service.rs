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
use crate::services::roster_service;
use crate::services::season_service::for_format;
use crate::shared::error::{ApiError, ApiResult, bad_request, conflict, not_found};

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

#[derive(Debug, Clone, sqlx::FromRow)]
struct ChampionFields {
    champion_id: Uuid,
    champion_name: String,
    champion_alias: Option<String>,
    champion_class: String,
    champion_image_url: Option<String>,
    champion_is_ascendable: bool,
}

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct PlanNode {
    id: Uuid,
    node_number: i32,
    champion_user_id: Option<Uuid>,
    placed_by_id: Option<Uuid>,
    placed_by_pseudo: Option<String>,
    #[sqlx(flatten)]
    champion: ChampionFields,
    cu_game_account_id: Option<Uuid>,
    cu_pseudo: Option<String>,
    cu_stars: Option<i32>,
    cu_rank: Option<i32>,
    cu_signature: Option<i32>,
    cu_ascension: Option<i32>,
    cu_attack_preference: Option<AttackPreference>,
}

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct Plan {
    pub id: Uuid,
    pub alliance_id: Uuid,
    pub battlegroup: i32,
    pub format: SeasonFormat,
    pub name: String,
    pub source_template_id: Option<Uuid>,
    pub created_at: DateTime<Utc>,
    #[sqlx(skip)]
    pub nodes: Vec<PlanNode>,
}

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct TemplateNode {
    node_number: i32,
    #[sqlx(flatten)]
    champion: ChampionFields,
}

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct Template {
    pub id: Uuid,
    pub alliance_id: Uuid,
    pub format: SeasonFormat,
    pub name: String,
    pub created_at: DateTime<Utc>,
    #[sqlx(skip)]
    pub nodes: Vec<TemplateNode>,
}

const CHAMPION_FIELDS: &str = "c.id AS champion_id, c.name AS champion_name, c.alias AS champion_alias, \
    c.champion_class, c.image_url AS champion_image_url, c.is_ascendable AS champion_is_ascendable";

async fn plan_nodes(pool: &PgPool, plan_ids: &[Uuid]) -> sqlx::Result<HashMap<Uuid, Vec<PlanNode>>> {
    #[derive(sqlx::FromRow)]
    struct Row {
        plan_id: Uuid,
        #[sqlx(flatten)]
        node: PlanNode,
    }
    let rows: Vec<Row> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT n.plan_id, n.id, n.node_number, n.champion_user_id, n.placed_by_id, pb.game_pseudo AS placed_by_pseudo, \
         {CHAMPION_FIELDS}, cu.game_account_id AS cu_game_account_id, g.game_pseudo AS cu_pseudo, cu.stars AS cu_stars, \
         cu.rank AS cu_rank, cu.signature AS cu_signature, cu.ascension AS cu_ascension, cu.attack_preference AS cu_attack_preference \
         FROM defense_plan_node n JOIN champion c ON c.id = n.champion_id \
         LEFT JOIN champion_user cu ON cu.id = n.champion_user_id LEFT JOIN game_account g ON g.id = cu.game_account_id \
         LEFT JOIN game_account pb ON pb.id = n.placed_by_id WHERE n.plan_id = ANY($1) ORDER BY n.ctid"
    )))
    .bind(plan_ids)
    .fetch_all(pool)
    .await?;
    let mut map: HashMap<Uuid, Vec<PlanNode>> = HashMap::new();
    for row in rows {
        map.entry(row.plan_id).or_default().push(row.node);
    }
    Ok(map)
}

const PLAN_COLUMNS: &str = "id, alliance_id, battlegroup, format, name, source_template_id, created_at";

pub async fn get_plan(pool: &PgPool, alliance_id: Uuid, plan_id: Uuid) -> ApiResult<Plan> {
    let mut plan: Plan = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {PLAN_COLUMNS} FROM defense_plan WHERE id = $1 AND alliance_id = $2"
    )))
    .bind(plan_id)
    .bind(alliance_id)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| not_found("Defense plan not found"))?;
    plan.nodes = plan_nodes(pool, &[plan.id]).await?.remove(&plan.id).unwrap_or_default();
    Ok(plan)
}

pub async fn list_plans(pool: &PgPool, alliance_id: Uuid, battlegroup: i32, format: SeasonFormat) -> sqlx::Result<Vec<Plan>> {
    let mut plans: Vec<Plan> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {PLAN_COLUMNS} FROM defense_plan WHERE alliance_id = $1 AND battlegroup = $2 AND format = $3 ORDER BY created_at"
    )))
    .bind(alliance_id)
    .bind(battlegroup)
    .bind(format)
    .fetch_all(pool)
    .await?;
    let mut nodes = plan_nodes(pool, &plans.iter().map(|p| p.id).collect::<Vec<_>>()).await?;
    for plan in &mut plans {
        plan.nodes = nodes.remove(&plan.id).unwrap_or_default();
    }
    Ok(plans)
}

pub async fn active_plan(pool: &PgPool, alliance_id: Uuid, battlegroup: i32, format: SeasonFormat) -> ApiResult<Option<Plan>> {
    let id: Option<Uuid> = sqlx::query_scalar(
        "SELECT plan_id FROM defense_active_plan WHERE alliance_id = $1 AND battlegroup = $2 AND format = $3",
    )
    .bind(alliance_id)
    .bind(battlegroup)
    .bind(format)
    .fetch_optional(pool)
    .await?;
    match id {
        Some(id) => Ok(Some(get_plan(pool, alliance_id, id).await?)),
        None => Ok(None),
    }
}

async fn active_plan_ids(pool: &PgPool, alliance_id: Uuid, battlegroup: i32, format: SeasonFormat) -> sqlx::Result<HashSet<Uuid>> {
    Ok(sqlx::query_scalar::<_, Uuid>(
        "SELECT plan_id FROM defense_active_plan WHERE alliance_id = $1 AND battlegroup = $2 AND format = $3",
    )
    .bind(alliance_id)
    .bind(battlegroup)
    .bind(format)
    .fetch_all(pool)
    .await?
    .into_iter()
    .collect())
}

/// `(id, pseudo)` of the alliance members in a battlegroup, heap order.
pub async fn bg_members(pool: &PgPool, alliance_id: Uuid, battlegroup: i32) -> sqlx::Result<Vec<(Uuid, String)>> {
    sqlx::query_as("SELECT id, game_pseudo FROM game_account WHERE alliance_id = $1 AND alliance_group = $2 ORDER BY ctid")
        .bind(alliance_id)
        .bind(battlegroup)
        .fetch_all(pool)
        .await
}

fn held(plan: Option<&Plan>, skip_node: Option<i32>) -> HashMap<Uuid, i64> {
    let mut counts = HashMap::new();
    for node in plan.map(|p| p.nodes.as_slice()).unwrap_or_default() {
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
    if assignees.iter().any(|a| a.is_none_or(|a| !members.contains(&a))) {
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
    if !members.is_empty() && members.iter().all(|m| counts.get(m).copied().unwrap_or(0) == cap) {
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
    fn from(c: &ChampionFields) -> Self {
        Self {
            champion_id: c.champion_id,
            champion_name: c.champion_name.clone(),
            champion_alias: c.champion_alias.clone(),
            champion_class: c.champion_class.clone(),
            champion_image_url: c.champion_image_url.clone(),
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
    let members: HashSet<Uuid> = bg_members(pool, plan.alliance_id, plan.battlegroup).await?.into_iter().map(|m| m.0).collect();
    let active = active_plan_ids(pool, plan.alliance_id, plan.battlegroup, plan.format).await?;
    let saga = roster_service::current_saga(pool).await?;
    let mut nodes: Vec<&PlanNode> = plan.nodes.iter().collect();
    nodes.sort_by_key(|n| n.node_number);
    let nodes = nodes
        .into_iter()
        .map(|n| {
            let (a, d) = saga.get(&n.champion.champion_id).copied().unwrap_or_default();
            let has_player = n.cu_game_account_id.is_some();
            DefensePlanNodeResponse {
                champion: (&n.champion).into(),
                is_saga_attacker: a,
                is_saga_defender: d,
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

pub async fn plan_list_response(pool: &PgPool, alliance_id: Uuid, battlegroup: i32, format: SeasonFormat) -> ApiResult<DefensePlanListResponse> {
    let plans = list_plans(pool, alliance_id, battlegroup, format).await?;
    let members: HashSet<Uuid> = bg_members(pool, alliance_id, battlegroup).await?.into_iter().map(|m| m.0).collect();
    let active = active_plan_ids(pool, alliance_id, battlegroup, format).await?;
    Ok(DefensePlanListResponse {
        plans: plans.iter().map(|p| plan_summary(p, &members, active.contains(&p.id))).collect(),
        quota: Quota { used: plans.len(), limit: MAX_PLANS_PER_BATTLEGROUP_FORMAT },
    })
}

// ─── Templates ─────────────────────────────────────────────────

async fn template_nodes(pool: &PgPool, ids: &[Uuid]) -> sqlx::Result<HashMap<Uuid, Vec<TemplateNode>>> {
    #[derive(sqlx::FromRow)]
    struct Row {
        template_id: Uuid,
        #[sqlx(flatten)]
        node: TemplateNode,
    }
    let rows: Vec<Row> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT n.template_id, n.node_number, {CHAMPION_FIELDS} FROM defense_template_node n \
         JOIN champion c ON c.id = n.champion_id WHERE n.template_id = ANY($1) ORDER BY n.ctid"
    )))
    .bind(ids)
    .fetch_all(pool)
    .await?;
    let mut map: HashMap<Uuid, Vec<TemplateNode>> = HashMap::new();
    for row in rows {
        map.entry(row.template_id).or_default().push(row.node);
    }
    Ok(map)
}

pub async fn get_template(pool: &PgPool, alliance_id: Uuid, id: Uuid) -> ApiResult<Template> {
    let mut template: Template = sqlx::query_as(
        "SELECT id, alliance_id, format, name, created_at FROM defense_template WHERE id = $1 AND alliance_id = $2",
    )
    .bind(id)
    .bind(alliance_id)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| not_found("Defense template not found"))?;
    template.nodes = template_nodes(pool, &[id]).await?.remove(&id).unwrap_or_default();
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

fn template_summary(t: &Template) -> DefenseTemplateSummary {
    DefenseTemplateSummary { id: t.id, name: t.name.clone(), format: t.format, filled_nodes: t.nodes.len(), created_at: t.created_at }
}

pub fn template_response(t: &Template) -> DefenseTemplateResponse {
    let mut nodes: Vec<&TemplateNode> = t.nodes.iter().collect();
    nodes.sort_by_key(|n| n.node_number);
    DefenseTemplateResponse {
        summary: template_summary(t),
        node_count: for_format(t.format).node_count,
        nodes: nodes
            .into_iter()
            .map(|n| DefenseTemplateNodeResponse { champion: (&n.champion).into(), node_number: n.node_number })
            .collect(),
    }
}

pub async fn template_list_response(pool: &PgPool, alliance_id: Uuid, format: SeasonFormat) -> ApiResult<DefenseTemplateListResponse> {
    let mut templates: Vec<Template> = sqlx::query_as(
        "SELECT id, alliance_id, format, name, created_at FROM defense_template WHERE alliance_id = $1 AND format = $2 ORDER BY created_at",
    )
    .bind(alliance_id)
    .bind(format)
    .fetch_all(pool)
    .await?;
    let mut nodes = template_nodes(pool, &templates.iter().map(|t| t.id).collect::<Vec<_>>()).await?;
    for t in &mut templates {
        t.nodes = nodes.remove(&t.id).unwrap_or_default();
    }
    Ok(DefenseTemplateListResponse {
        templates: templates.iter().map(template_summary).collect(),
        quota: Quota { used: templates.len(), limit: MAX_TEMPLATES_PER_FORMAT },
    })
}

fn same_format(source: SeasonFormat, format: SeasonFormat) -> ApiResult<()> {
    if source == format { Ok(()) } else { Err(bad_request("The source belongs to another format")) }
}

pub async fn create_template(pool: &PgPool, alliance_id: Uuid, name: &str, format: SeasonFormat, source: Option<Uuid>) -> ApiResult<Template> {
    let mut nodes = Vec::new();
    if let Some(source) = source {
        let source = get_template(pool, alliance_id, source).await?;
        same_format(source.format, format)?;
        nodes = source.nodes.iter().map(|n| (n.node_number, n.champion.champion_id)).collect();
    }
    create_template_with_nodes(pool, alliance_id, name, format, &nodes).await
}

async fn create_template_with_nodes(pool: &PgPool, alliance_id: Uuid, name: &str, format: SeasonFormat, nodes: &[(i32, Uuid)]) -> ApiResult<Template> {
    let used: i64 = sqlx::query_scalar("SELECT count(id) FROM defense_template WHERE alliance_id = $1 AND format = $2")
        .bind(alliance_id).bind(format).fetch_one(pool).await?;
    if used >= MAX_TEMPLATES_PER_FORMAT {
        return Err(conflict(format!("This format already holds {MAX_TEMPLATES_PER_FORMAT} templates")));
    }
    template_name_free(pool, alliance_id, format, name).await?;
    let id = Uuid::now_v7();
    let mut tx = pool.begin().await?;
    sqlx::query("INSERT INTO defense_template (id, created_at, alliance_id, format, name) VALUES ($1, now(), $2, $3, $4)")
        .bind(id).bind(alliance_id).bind(format).bind(name).execute(&mut *tx).await?;
    for (node_number, champion_id) in nodes {
        sqlx::query("INSERT INTO defense_template_node (id, template_id, node_number, champion_id) VALUES ($1, $2, $3, $4)")
            .bind(Uuid::now_v7()).bind(id).bind(node_number).bind(champion_id).execute(&mut *tx).await?;
    }
    tx.commit().await?;
    get_template(pool, alliance_id, id).await
}

async fn template_name_free(pool: &PgPool, alliance_id: Uuid, format: SeasonFormat, name: &str) -> ApiResult<()> {
    let taken: i64 = sqlx::query_scalar("SELECT count(id) FROM defense_template WHERE name = $1 AND alliance_id = $2 AND format = $3")
        .bind(name).bind(alliance_id).bind(format).fetch_one(pool).await?;
    if taken > 0 {
        return Err(conflict("A template with this name already exists for this format"));
    }
    Ok(())
}

pub async fn rename_template(pool: &PgPool, t: &Template, name: &str) -> ApiResult<Template> {
    if name != t.name {
        template_name_free(pool, t.alliance_id, t.format, name).await?;
    }
    sqlx::query("UPDATE defense_template SET name = $2 WHERE id = $1").bind(t.id).bind(name).execute(pool).await?;
    get_template(pool, t.alliance_id, t.id).await
}

pub async fn delete_template(pool: &PgPool, id: Uuid) -> ApiResult<()> {
    sqlx::query("DELETE FROM defense_template WHERE id = $1").bind(id).execute(pool).await?;
    Ok(())
}

fn node_on_map(format: SeasonFormat, node_number: i32) -> ApiResult<()> {
    let count = for_format(format).node_count;
    if (1..=count).contains(&node_number) {
        Ok(())
    } else {
        Err(ApiError::Detail(
            http::StatusCode::UNPROCESSABLE_ENTITY,
            json!(format!("Node number must be between 1 and {count} for the current format")),
        ))
    }
}

async fn champion_exists(pool: &PgPool, champion_id: Option<Uuid>) -> ApiResult<Uuid> {
    if let Some(id) = champion_id {
        let exists: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM champion WHERE id = $1)").bind(id).fetch_one(pool).await?;
        if exists {
            return Ok(id);
        }
    }
    Err(not_found("Champion not found"))
}

fn champion_free<'a>(mut nodes: impl Iterator<Item = (i32, &'a Uuid)>, champion_id: Uuid, node_number: i32) -> ApiResult<()> {
    if nodes.any(|(n, c)| *c == champion_id && n != node_number) {
        return Err(conflict("This champion is already placed on another node"));
    }
    Ok(())
}

pub async fn set_template_node(pool: &PgPool, t: &Template, node_number: i32, champion_id: Uuid) -> ApiResult<Template> {
    node_on_map(t.format, node_number)?;
    champion_exists(pool, Some(champion_id)).await?;
    champion_free(t.nodes.iter().map(|n| (n.node_number, &n.champion.champion_id)), champion_id, node_number)?;
    sqlx::query(
        "INSERT INTO defense_template_node (id, template_id, node_number, champion_id) VALUES ($1, $2, $3, $4) \
         ON CONFLICT (template_id, node_number) DO UPDATE SET champion_id = EXCLUDED.champion_id",
    )
    .bind(Uuid::now_v7()).bind(t.id).bind(node_number).bind(champion_id).execute(pool).await?;
    get_template(pool, t.alliance_id, t.id).await
}

pub async fn remove_template_node(pool: &PgPool, t: &Template, node_number: i32) -> ApiResult<()> {
    let deleted = sqlx::query("DELETE FROM defense_template_node WHERE template_id = $1 AND node_number = $2")
        .bind(t.id).bind(node_number).execute(pool).await?;
    if deleted.rows_affected() == 0 {
        return Err(not_found("No champion on this node"));
    }
    Ok(())
}

// ─── Plans ─────────────────────────────────────────────────────

async fn plan_name_free(pool: &PgPool, alliance_id: Uuid, battlegroup: i32, format: SeasonFormat, name: &str) -> ApiResult<()> {
    let taken: i64 = sqlx::query_scalar(
        "SELECT count(id) FROM defense_plan WHERE name = $1 AND alliance_id = $2 AND battlegroup = $3 AND format = $4",
    )
    .bind(name).bind(alliance_id).bind(battlegroup).bind(format).fetch_one(pool).await?;
    if taken > 0 {
        return Err(conflict("A plan with this name already exists for this battlegroup and format"));
    }
    Ok(())
}

pub async fn create_plan(
    pool: &PgPool,
    alliance_id: Uuid,
    battlegroup: i32,
    body: &DefensePlanCreateRequest,
) -> ApiResult<Plan> {
    let used: i64 = sqlx::query_scalar("SELECT count(id) FROM defense_plan WHERE alliance_id = $1 AND battlegroup = $2 AND format = $3")
        .bind(alliance_id).bind(battlegroup).bind(body.format).fetch_one(pool).await?;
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
        nodes = template.nodes.iter().map(|n| (n.node_number, n.champion.champion_id, None, None)).collect();
    } else if let Some(source_id) = body.source_plan_id {
        let source = get_plan(pool, alliance_id, source_id).await?;
        same_format(source.format, body.format)?;
        if source.battlegroup != battlegroup {
            return Err(bad_request("The source plan belongs to another battlegroup"));
        }
        source_template = source.source_template_id;
        nodes = source
            .nodes
            .iter()
            .map(|n| (n.node_number, n.champion.champion_id, n.champion_user_id, n.placed_by_id))
            .collect();
    }
    let id = Uuid::now_v7();
    let mut tx = pool.begin().await?;
    sqlx::query(
        "INSERT INTO defense_plan (id, created_at, alliance_id, battlegroup, format, name, source_template_id) \
         VALUES ($1, now(), $2, $3, $4, $5, $6)",
    )
    .bind(id).bind(alliance_id).bind(battlegroup).bind(body.format).bind(&body.name).bind(source_template)
    .execute(&mut *tx).await?;
    for (node_number, champion_id, champion_user_id, placed_by_id) in nodes {
        sqlx::query(
            "INSERT INTO defense_plan_node (id, plan_id, node_number, champion_id, champion_user_id, placed_by_id) \
             VALUES ($1, $2, $3, $4, $5, $6)",
        )
        .bind(Uuid::now_v7()).bind(id).bind(node_number).bind(champion_id).bind(champion_user_id).bind(placed_by_id)
        .execute(&mut *tx).await?;
    }
    tx.commit().await?;
    get_plan(pool, alliance_id, id).await
}

pub async fn rename_plan(pool: &PgPool, plan: &Plan, name: &str) -> ApiResult<Plan> {
    if name != plan.name {
        plan_name_free(pool, plan.alliance_id, plan.battlegroup, plan.format, name).await?;
    }
    sqlx::query("UPDATE defense_plan SET name = $2 WHERE id = $1").bind(plan.id).bind(name).execute(pool).await?;
    get_plan(pool, plan.alliance_id, plan.id).await
}

pub async fn delete_plan(pool: &PgPool, id: Uuid) -> ApiResult<()> {
    let mut tx = pool.begin().await?;
    sqlx::query("DELETE FROM defense_active_plan WHERE plan_id = $1").bind(id).execute(&mut *tx).await?;
    sqlx::query("DELETE FROM defense_plan WHERE id = $1").bind(id).execute(&mut *tx).await?;
    tx.commit().await?;
    Ok(())
}

pub async fn activate(pool: &PgPool, plan: &Plan) -> ApiResult<Plan> {
    let members: HashSet<Uuid> = bg_members(pool, plan.alliance_id, plan.battlegroup).await?.into_iter().map(|m| m.0).collect();
    if state_of(plan, &members) != DefensePlanState::Validated {
        return Err(conflict("Only a validated plan can be activated"));
    }
    sqlx::query(
        "INSERT INTO defense_active_plan (id, alliance_id, battlegroup, format, plan_id) VALUES ($1, $2, $3, $4, $5) \
         ON CONFLICT (alliance_id, battlegroup, format) DO UPDATE SET plan_id = EXCLUDED.plan_id",
    )
    .bind(Uuid::now_v7()).bind(plan.alliance_id).bind(plan.battlegroup).bind(plan.format).bind(plan.id)
    .execute(pool).await?;
    get_plan(pool, plan.alliance_id, plan.id).await
}

pub async fn save_as_template(pool: &PgPool, plan: &Plan, name: &str) -> ApiResult<Template> {
    let nodes: Vec<(i32, Uuid)> = plan.nodes.iter().map(|n| (n.node_number, n.champion.champion_id)).collect();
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
        let entry = roster_service::find(pool, cu_id).await?.ok_or_else(|| not_found("Champion not found in roster"))?;
        if champion_id.is_some_and(|c| c != entry.champion_id) {
            return Err(bad_request("This roster entry is not the champion placed on the node"));
        }
        let account = crate::services::game_account_service::find(pool, entry.game_account_id, true).await?;
        let Some(account) = account.filter(|a| a.alliance_id == Some(plan.alliance_id)) else {
            return Err(bad_request("Player is not in this alliance"));
        };
        if account.alliance_group != Some(plan.battlegroup) {
            return Err(bad_request("Player is not in this battlegroup"));
        }
        let cap = for_format(plan.format).max_defenders_per_player;
        if held(Some(plan), Some(node_number)).get(&account.id).copied().unwrap_or(0) >= cap {
            return Err(bad_request(format!("Player already has {cap} defenders placed")));
        }
        entry.champion_id
    } else {
        champion_exists(pool, champion_id).await?
    };
    champion_free(plan.nodes.iter().map(|n| (n.node_number, &n.champion.champion_id)), champion_id, node_number)?;
    sqlx::query(
        "INSERT INTO defense_plan_node (id, plan_id, node_number, champion_id, champion_user_id, placed_by_id) \
         VALUES ($1, $2, $3, $4, $5, $6) ON CONFLICT (plan_id, node_number) DO UPDATE \
         SET champion_id = EXCLUDED.champion_id, champion_user_id = EXCLUDED.champion_user_id, placed_by_id = EXCLUDED.placed_by_id",
    )
    .bind(Uuid::now_v7()).bind(plan.id).bind(node_number).bind(champion_id).bind(champion_user_id).bind(placed_by)
    .execute(pool).await?;
    get_plan(pool, plan.alliance_id, plan.id).await
}

pub async fn remove_plan_node(pool: &PgPool, plan: &Plan, node_number: i32) -> ApiResult<()> {
    let deleted = sqlx::query("DELETE FROM defense_plan_node WHERE plan_id = $1 AND node_number = $2")
        .bind(plan.id).bind(node_number).execute(pool).await?;
    if deleted.rows_affected() == 0 {
        return Err(not_found("No champion on this node"));
    }
    Ok(())
}

pub async fn clear_plan(pool: &PgPool, plan: &Plan) -> ApiResult<()> {
    sqlx::query("DELETE FROM defense_plan_node WHERE plan_id = $1").bind(plan.id).execute(pool).await?;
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
pub async fn available_champions(pool: &PgPool, plan: &Plan, node_number: Option<i32>) -> ApiResult<Vec<AvailableChampionResponse>> {
    let members = bg_members(pool, plan.alliance_id, plan.battlegroup).await?;
    if members.is_empty() {
        return Ok(vec![]);
    }
    let pseudos: HashMap<Uuid, String> = members.into_iter().collect();
    let ids: Vec<Uuid> = pseudos.keys().copied().collect();
    #[derive(sqlx::FromRow)]
    struct Row {
        #[sqlx(flatten)]
        entry: crate::models::champion_user_model::ChampionUser,
        c_name: String,
        c_alias: Option<String>,
        c_class: String,
        c_ascendable: bool,
        c_image_url: Option<String>,
    }
    let rows: Vec<Row> = sqlx::query_as(concat!(
        "SELECT ", crate::champion_user_columns!("cu"), ", c.name AS c_name, c.alias AS c_alias, c.champion_class AS c_class, ",
        "c.is_ascendable AS c_ascendable, c.image_url AS c_image_url FROM champion_user cu JOIN champion c ON c.id = cu.champion_id ",
        "WHERE cu.game_account_id = ANY($1) ORDER BY cu.ctid"
    ))
    .bind(&ids)
    .fetch_all(pool)
    .await?;
    let taken: HashSet<Uuid> = plan.nodes.iter().filter(|n| Some(n.node_number) != node_number).map(|n| n.champion.champion_id).collect();
    let held = held(Some(plan), node_number);
    let cap = for_format(plan.format).max_defenders_per_player;
    let saga = roster_service::current_saga(pool).await?;
    let mut order: Vec<Uuid> = Vec::new();
    let mut groups: HashMap<Uuid, AvailableChampionResponse> = HashMap::new();
    for row in rows {
        let e = &row.entry;
        let count = held.get(&e.game_account_id).copied().unwrap_or(0);
        if taken.contains(&e.champion_id) || count >= cap {
            continue;
        }
        let group = groups.entry(e.champion_id).or_insert_with(|| {
            order.push(e.champion_id);
            let (a, d) = saga.get(&e.champion_id).copied().unwrap_or_default();
            AvailableChampionResponse {
                champion_id: e.champion_id,
                champion_name: row.c_name.clone(),
                champion_alias: row.c_alias.clone(),
                champion_class: row.c_class.clone(),
                is_ascendable: row.c_ascendable,
                is_saga_attacker: a,
                is_saga_defender: d,
                image_url: row.c_image_url.clone(),
                owners: Vec::new(),
            }
        });
        group.owners.push(Owner {
            champion_user_id: e.id,
            game_account_id: e.game_account_id,
            game_pseudo: pseudos.get(&e.game_account_id).cloned().unwrap_or_default(),
            rarity: e.rarity(),
            stars: e.stars,
            rank: e.rank,
            signature: e.signature,
            attack_preference: e.attack_preference,
            ascension: e.ascension,
            defender_count: count,
        });
    }
    let mut out: Vec<AvailableChampionResponse> = order
        .into_iter()
        .filter_map(|id| groups.remove(&id))
        .map(|mut group| {
            group.owners.sort_by_key(|o| (-o.stars, -o.rank, o.defender_count));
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
pub async fn members_with_counts(pool: &PgPool, alliance_id: Uuid, battlegroup: i32, plan: Option<&Plan>) -> ApiResult<Vec<DefenseMemberResponse>> {
    let members = bg_members(pool, alliance_id, battlegroup).await?;
    let held = held(plan, None);
    let format = match plan {
        Some(p) => p.format,
        None => crate::services::season_service::current_format(pool).await?,
    };
    let owner: Option<Uuid> = sqlx::query_scalar("SELECT owner_id FROM alliance WHERE id = $1").bind(alliance_id).fetch_optional(pool).await?;
    let officers: HashSet<Uuid> = sqlx::query_scalar::<_, Uuid>("SELECT game_account_id FROM alliance_officer WHERE alliance_id = $1")
        .bind(alliance_id).fetch_all(pool).await?.into_iter().collect();
    let strategists: HashSet<Uuid> = sqlx::query_scalar::<_, Uuid>("SELECT game_account_id FROM alliance_strategist WHERE alliance_id = $1")
        .bind(alliance_id).fetch_all(pool).await?.into_iter().collect();
    let max = for_format(format).max_defenders_per_player;
    Ok(members
        .into_iter()
        .map(|(id, game_pseudo)| DefenseMemberResponse {
            game_account_id: id,
            game_pseudo,
            defender_count: held.get(&id).copied().unwrap_or(0),
            max_defenders: max,
            is_owner: Some(id) == owner,
            is_officer: officers.contains(&id),
            is_strategist: strategists.contains(&id),
        })
        .collect())
}
