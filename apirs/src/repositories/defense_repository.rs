//! SQL of defense plans, templates, their nodes and the active plan per battlegroup.

use std::collections::{HashMap, HashSet};

use sqlx::{PgConnection, PgExecutor};
use uuid::Uuid;

use crate::enums::game::SeasonFormat;
use crate::models::champion_user_model::ChampionUser;
use crate::models::defense_model::{Plan, PlanNode, Template, TemplateNode};

const CHAMPION_FIELDS: &str = "c.id AS champion_id, c.name AS champion_name, c.alias AS champion_alias, \
    c.champion_class, c.image_url AS champion_image_url, c.is_ascendable AS champion_is_ascendable";

const PLAN_COLUMNS: &str = "id, alliance_id, battlegroup, format, name, source_template_id, created_at";

/// Each plan's nodes, heap order.
pub async fn plan_nodes(executor: impl PgExecutor<'_>, plan_ids: &[Uuid]) -> sqlx::Result<HashMap<Uuid, Vec<PlanNode>>> {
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
    .fetch_all(executor)
    .await?;
    let mut map: HashMap<Uuid, Vec<PlanNode>> = HashMap::new();
    for row in rows {
        map.entry(row.plan_id).or_default().push(row.node);
    }
    Ok(map)
}

/// Each template's nodes, heap order.
pub async fn template_nodes(executor: impl PgExecutor<'_>, ids: &[Uuid]) -> sqlx::Result<HashMap<Uuid, Vec<TemplateNode>>> {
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
    .fetch_all(executor)
    .await?;
    let mut map: HashMap<Uuid, Vec<TemplateNode>> = HashMap::new();
    for row in rows {
        map.entry(row.template_id).or_default().push(row.node);
    }
    Ok(map)
}

/// Without its nodes.
pub async fn find_plan(executor: impl PgExecutor<'_>, alliance_id: Uuid, plan_id: Uuid) -> sqlx::Result<Option<Plan>> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {PLAN_COLUMNS} FROM defense_plan WHERE id = $1 AND alliance_id = $2"
    )))
    .bind(plan_id)
    .bind(alliance_id)
    .fetch_optional(executor)
    .await
}

/// Oldest first, without their nodes.
pub async fn plans(executor: impl PgExecutor<'_>, alliance_id: Uuid, battlegroup: i32, format: SeasonFormat) -> sqlx::Result<Vec<Plan>> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {PLAN_COLUMNS} FROM defense_plan WHERE alliance_id = $1 AND battlegroup = $2 AND format = $3 ORDER BY created_at"
    )))
    .bind(alliance_id)
    .bind(battlegroup)
    .bind(format)
    .fetch_all(executor)
    .await
}

pub async fn active_plan_id(executor: impl PgExecutor<'_>, alliance_id: Uuid, battlegroup: i32, format: SeasonFormat) -> sqlx::Result<Option<Uuid>> {
    sqlx::query_scalar(
        "SELECT plan_id FROM defense_active_plan WHERE alliance_id = $1 AND battlegroup = $2 AND format = $3",
    )
    .bind(alliance_id)
    .bind(battlegroup)
    .bind(format)
    .fetch_optional(executor)
    .await
}

pub async fn active_plan_ids(executor: impl PgExecutor<'_>, alliance_id: Uuid, battlegroup: i32, format: SeasonFormat) -> sqlx::Result<HashSet<Uuid>> {
    Ok(sqlx::query_scalar::<_, Uuid>(
        "SELECT plan_id FROM defense_active_plan WHERE alliance_id = $1 AND battlegroup = $2 AND format = $3",
    )
    .bind(alliance_id)
    .bind(battlegroup)
    .bind(format)
    .fetch_all(executor)
    .await?
    .into_iter()
    .collect())
}

/// `(id, pseudo)` of the alliance members in a battlegroup, heap order.
pub async fn bg_members(executor: impl PgExecutor<'_>, alliance_id: Uuid, battlegroup: i32) -> sqlx::Result<Vec<(Uuid, String)>> {
    sqlx::query_as("SELECT id, game_pseudo FROM game_account WHERE alliance_id = $1 AND alliance_group = $2 ORDER BY ctid")
        .bind(alliance_id)
        .bind(battlegroup)
        .fetch_all(executor)
        .await
}

/// Without its nodes.
pub async fn find_template(executor: impl PgExecutor<'_>, alliance_id: Uuid, id: Uuid) -> sqlx::Result<Option<Template>> {
    sqlx::query_as(
        "SELECT id, alliance_id, format, name, created_at FROM defense_template WHERE id = $1 AND alliance_id = $2",
    )
    .bind(id)
    .bind(alliance_id)
    .fetch_optional(executor)
    .await
}

/// Oldest first, without their nodes.
pub async fn templates(executor: impl PgExecutor<'_>, alliance_id: Uuid, format: SeasonFormat) -> sqlx::Result<Vec<Template>> {
    sqlx::query_as(
        "SELECT id, alliance_id, format, name, created_at FROM defense_template WHERE alliance_id = $1 AND format = $2 ORDER BY created_at",
    )
    .bind(alliance_id)
    .bind(format)
    .fetch_all(executor)
    .await
}

pub async fn template_count(executor: impl PgExecutor<'_>, alliance_id: Uuid, format: SeasonFormat) -> sqlx::Result<i64> {
    sqlx::query_scalar("SELECT count(id) FROM defense_template WHERE alliance_id = $1 AND format = $2")
        .bind(alliance_id).bind(format).fetch_one(executor).await
}

pub async fn insert_template(executor: impl PgExecutor<'_>, id: Uuid, alliance_id: Uuid, format: SeasonFormat, name: &str) -> sqlx::Result<()> {
    sqlx::query("INSERT INTO defense_template (id, created_at, alliance_id, format, name) VALUES ($1, now(), $2, $3, $4)")
        .bind(id).bind(alliance_id).bind(format).bind(name).execute(executor).await?;
    Ok(())
}

pub async fn insert_template_node(executor: impl PgExecutor<'_>, id: Uuid, node_number: i32, champion_id: Uuid) -> sqlx::Result<()> {
        sqlx::query("INSERT INTO defense_template_node (id, template_id, node_number, champion_id) VALUES ($1, $2, $3, $4)")
            .bind(Uuid::now_v7()).bind(id).bind(node_number).bind(champion_id).execute(executor).await?;
    Ok(())
}

pub async fn template_name_count(executor: impl PgExecutor<'_>, alliance_id: Uuid, format: SeasonFormat, name: &str) -> sqlx::Result<i64> {
    sqlx::query_scalar("SELECT count(id) FROM defense_template WHERE name = $1 AND alliance_id = $2 AND format = $3")
        .bind(name).bind(alliance_id).bind(format).fetch_one(executor).await
}

pub async fn rename_template(executor: impl PgExecutor<'_>, id: Uuid, name: &str) -> sqlx::Result<()> {
    sqlx::query("UPDATE defense_template SET name = $2 WHERE id = $1").bind(id).bind(name).execute(executor).await?;
    Ok(())
}

pub async fn delete_template(executor: impl PgExecutor<'_>, id: Uuid) -> sqlx::Result<()> {
    sqlx::query("DELETE FROM defense_template WHERE id = $1").bind(id).execute(executor).await?;
    Ok(())
}

pub async fn champion_exists(executor: impl PgExecutor<'_>, id: Uuid) -> sqlx::Result<bool> {
    sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM champion WHERE id = $1)").bind(id).fetch_one(executor).await
}

pub async fn upsert_template_node(executor: impl PgExecutor<'_>, template_id: Uuid, node_number: i32, champion_id: Uuid) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO defense_template_node (id, template_id, node_number, champion_id) VALUES ($1, $2, $3, $4) \
         ON CONFLICT (template_id, node_number) DO UPDATE SET champion_id = EXCLUDED.champion_id",
    )
    .bind(Uuid::now_v7()).bind(template_id).bind(node_number).bind(champion_id).execute(executor).await?;
    Ok(())
}

/// True if the node held a champion.
pub async fn delete_template_node(executor: impl PgExecutor<'_>, template_id: Uuid, node_number: i32) -> sqlx::Result<bool> {
    sqlx::query("DELETE FROM defense_template_node WHERE template_id = $1 AND node_number = $2")
        .bind(template_id).bind(node_number).execute(executor).await
        .map(|r| r.rows_affected() > 0)
}

pub async fn plan_name_count(executor: impl PgExecutor<'_>, alliance_id: Uuid, battlegroup: i32, format: SeasonFormat, name: &str) -> sqlx::Result<i64> {
    sqlx::query_scalar(
        "SELECT count(id) FROM defense_plan WHERE name = $1 AND alliance_id = $2 AND battlegroup = $3 AND format = $4",
    )
    .bind(name).bind(alliance_id).bind(battlegroup).bind(format).fetch_one(executor).await
}

pub async fn plan_count(executor: impl PgExecutor<'_>, alliance_id: Uuid, battlegroup: i32, format: SeasonFormat) -> sqlx::Result<i64> {
    sqlx::query_scalar("SELECT count(id) FROM defense_plan WHERE alliance_id = $1 AND battlegroup = $2 AND format = $3")
        .bind(alliance_id).bind(battlegroup).bind(format).fetch_one(executor).await
}

pub async fn insert_plan(
    executor: impl PgExecutor<'_>,
    id: Uuid,
    alliance_id: Uuid,
    (battlegroup, format): (i32, SeasonFormat),
    name: &str,
    source_template: Option<Uuid>,
) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO defense_plan (id, created_at, alliance_id, battlegroup, format, name, source_template_id) \
         VALUES ($1, now(), $2, $3, $4, $5, $6)",
    )
    .bind(id).bind(alliance_id).bind(battlegroup).bind(format).bind(name).bind(source_template)
    .execute(executor).await?;
    Ok(())
}

pub async fn insert_plan_node(
    executor: impl PgExecutor<'_>,
    id: Uuid,
    node_number: i32,
    champion_id: Uuid,
    champion_user_id: Option<Uuid>,
    placed_by_id: Option<Uuid>,
) -> sqlx::Result<()> {
        sqlx::query(
            "INSERT INTO defense_plan_node (id, plan_id, node_number, champion_id, champion_user_id, placed_by_id) \
             VALUES ($1, $2, $3, $4, $5, $6)",
        )
        .bind(Uuid::now_v7()).bind(id).bind(node_number).bind(champion_id).bind(champion_user_id).bind(placed_by_id)
        .execute(executor).await?;
    Ok(())
}

pub async fn rename_plan(executor: impl PgExecutor<'_>, id: Uuid, name: &str) -> sqlx::Result<()> {
    sqlx::query("UPDATE defense_plan SET name = $2 WHERE id = $1").bind(id).bind(name).execute(executor).await?;
    Ok(())
}

/// The plan, and its active slot if it held one.
pub async fn delete_plan(tx: &mut PgConnection, id: Uuid) -> sqlx::Result<()> {
    sqlx::query("DELETE FROM defense_active_plan WHERE plan_id = $1").bind(id).execute(&mut *tx).await?;
    sqlx::query("DELETE FROM defense_plan WHERE id = $1").bind(id).execute(&mut *tx).await?;
    Ok(())
}

/// Make the plan its battlegroup's active one for its format.
pub async fn activate(executor: impl PgExecutor<'_>, plan: &Plan) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO defense_active_plan (id, alliance_id, battlegroup, format, plan_id) VALUES ($1, $2, $3, $4, $5) \
         ON CONFLICT (alliance_id, battlegroup, format) DO UPDATE SET plan_id = EXCLUDED.plan_id",
    )
    .bind(Uuid::now_v7()).bind(plan.alliance_id).bind(plan.battlegroup).bind(plan.format).bind(plan.id)
    .execute(executor).await?;
    Ok(())
}

pub async fn upsert_plan_node(
    executor: impl PgExecutor<'_>,
    plan_id: Uuid,
    node_number: i32,
    (champion_id, champion_user_id): (Uuid, Option<Uuid>),
    placed_by: Uuid,
) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO defense_plan_node (id, plan_id, node_number, champion_id, champion_user_id, placed_by_id) \
         VALUES ($1, $2, $3, $4, $5, $6) ON CONFLICT (plan_id, node_number) DO UPDATE \
         SET champion_id = EXCLUDED.champion_id, champion_user_id = EXCLUDED.champion_user_id, placed_by_id = EXCLUDED.placed_by_id",
    )
    .bind(Uuid::now_v7()).bind(plan_id).bind(node_number).bind(champion_id).bind(champion_user_id).bind(placed_by)
    .execute(executor).await?;
    Ok(())
}

/// True if the node held a champion.
pub async fn delete_plan_node(executor: impl PgExecutor<'_>, plan_id: Uuid, node_number: i32) -> sqlx::Result<bool> {
    sqlx::query("DELETE FROM defense_plan_node WHERE plan_id = $1 AND node_number = $2")
        .bind(plan_id).bind(node_number).execute(executor).await
        .map(|r| r.rows_affected() > 0)
}

pub async fn clear_plan(executor: impl PgExecutor<'_>, plan_id: Uuid) -> sqlx::Result<()> {
    sqlx::query("DELETE FROM defense_plan_node WHERE plan_id = $1").bind(plan_id).execute(executor).await?;
    Ok(())
}

/// A roster copy of a battlegroup member, with what its champion card shows.
#[derive(sqlx::FromRow)]
pub struct MemberCopy {
    #[sqlx(flatten)]
    pub entry: ChampionUser,
    pub c_name: String,
    pub c_alias: Option<String>,
    pub c_class: String,
    pub c_ascendable: bool,
    pub c_image_url: Option<String>,
}

pub async fn member_copies(executor: impl PgExecutor<'_>, ids: &[Uuid]) -> sqlx::Result<Vec<MemberCopy>> {
    sqlx::query_as(concat!(
        "SELECT ", crate::champion_user_columns!("cu"), ", c.name AS c_name, c.alias AS c_alias, c.champion_class AS c_class, ",
        "c.is_ascendable AS c_ascendable, c.image_url AS c_image_url FROM champion_user cu JOIN champion c ON c.id = cu.champion_id ",
        "WHERE cu.game_account_id = ANY($1) ORDER BY cu.ctid"
    ))
    .bind(ids)
    .fetch_all(executor)
    .await
}
