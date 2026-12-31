//! SQL of defense plans, templates, their nodes and the active plan per battlegroup.

use std::collections::{HashMap, HashSet};

use sqlx::{PgConnection, PgExecutor};
use uuid::Uuid;

use crate::models::game_account_model::AccountPseudo;

use crate::enums::game::SeasonFormat;
use crate::models::champion_user_model::ChampionUser;
use crate::models::defense_model::{ChampionFields, Plan, PlanNode, Template, TemplateNode};

/// Each plan's nodes, heap order.
pub async fn plan_nodes(
    executor: impl PgExecutor<'_>,
    plan_ids: &[Uuid],
) -> sqlx::Result<HashMap<Uuid, Vec<PlanNode>>> {
    let rows = sqlx::query!(
        r#"
        SELECT
            n.plan_id,
            n.id,
            n.node_number,
            n.champion_user_id,
            n.placed_by_id,
            pb.game_pseudo AS "placed_by_pseudo?",
            c.id AS champion_id,
            c.name AS champion_name,
            c.alias AS champion_alias,
            c.champion_class,
            c.image_url AS champion_image_url,
            c.is_ascendable AS champion_is_ascendable,
            cu.game_account_id AS "cu_game_account_id?",
            g.game_pseudo AS "cu_pseudo?",
            cu.stars AS "cu_stars?",
            cu.rank AS "cu_rank?",
            cu.signature AS "cu_signature?",
            cu.ascension AS "cu_ascension?",
            cu.attack_preference AS "cu_attack_preference?"
        FROM defense_plan_node n JOIN champion c ON c.id = n.champion_id
        LEFT JOIN champion_user cu ON cu.id = n.champion_user_id
        LEFT JOIN game_account g ON g.id = cu.game_account_id
        LEFT JOIN game_account pb ON pb.id = n.placed_by_id
        WHERE n.plan_id = ANY($1)
        ORDER BY n.ctid
        "#,
        plan_ids
    )
    .fetch_all(executor)
    .await?;
    let mut map: HashMap<Uuid, Vec<PlanNode>> = HashMap::new();
    for row in rows {
        map.entry(row.plan_id).or_default().push(PlanNode {
            id: row.id,
            node_number: row.node_number,
            champion_user_id: row.champion_user_id,
            placed_by_id: row.placed_by_id,
            placed_by_pseudo: row.placed_by_pseudo,
            champion: ChampionFields {
                champion_id: row.champion_id,
                champion_name: row.champion_name,
                champion_alias: row.champion_alias,
                champion_class: row.champion_class,
                champion_image_url: row.champion_image_url,
                champion_is_ascendable: row.champion_is_ascendable,
            },
            cu_game_account_id: row.cu_game_account_id,
            cu_pseudo: row.cu_pseudo,
            cu_stars: row.cu_stars,
            cu_rank: row.cu_rank,
            cu_signature: row.cu_signature,
            cu_ascension: row.cu_ascension,
            cu_attack_preference: row.cu_attack_preference,
        });
    }
    Ok(map)
}

/// Each template's nodes, heap order.
pub async fn template_nodes(
    executor: impl PgExecutor<'_>,
    ids: &[Uuid],
) -> sqlx::Result<HashMap<Uuid, Vec<TemplateNode>>> {
    let rows = sqlx::query!(
        r"
        SELECT
            n.template_id,
            n.node_number,
            c.id AS champion_id,
            c.name AS champion_name,
            c.alias AS champion_alias,
            c.champion_class,
            c.image_url AS champion_image_url,
            c.is_ascendable AS champion_is_ascendable
        FROM defense_template_node n
        JOIN champion c ON c.id = n.champion_id
        WHERE n.template_id = ANY($1)
        ORDER BY n.ctid
        ",
        ids
    )
    .fetch_all(executor)
    .await?;
    let mut map: HashMap<Uuid, Vec<TemplateNode>> = HashMap::new();
    for row in rows {
        map.entry(row.template_id).or_default().push(TemplateNode {
            node_number: row.node_number,
            champion: ChampionFields {
                champion_id: row.champion_id,
                champion_name: row.champion_name,
                champion_alias: row.champion_alias,
                champion_class: row.champion_class,
                champion_image_url: row.champion_image_url,
                champion_is_ascendable: row.champion_is_ascendable,
            },
        });
    }
    Ok(map)
}

/// Without its nodes.
pub async fn find_plan(
    executor: impl PgExecutor<'_>,
    alliance_id: Uuid,
    plan_id: Uuid,
) -> sqlx::Result<Option<Plan>> {
    let row = sqlx::query!(
        r"
        SELECT
            id,
            alliance_id,
            battlegroup,
            format,
            name,
            source_template_id,
            created_at
        FROM defense_plan
        WHERE id = $1 AND alliance_id = $2
        ",
        plan_id,
        alliance_id
    )
    .fetch_optional(executor)
    .await?;
    Ok(row.map(|r| Plan {
        id: r.id,
        alliance_id: r.alliance_id,
        battlegroup: r.battlegroup,
        format: r.format,
        name: r.name,
        source_template_id: r.source_template_id,
        created_at: r.created_at,
        nodes: Vec::new(),
    }))
}

/// Oldest first, without their nodes.
pub async fn plans(
    executor: impl PgExecutor<'_>,
    alliance_id: Uuid,
    battlegroup: i32,
    format: SeasonFormat,
) -> sqlx::Result<Vec<Plan>> {
    let rows = sqlx::query!(
        r"
        SELECT
            id,
            alliance_id,
            battlegroup,
            format,
            name,
            source_template_id,
            created_at
        FROM defense_plan
        WHERE alliance_id = $1 AND battlegroup = $2 AND format = $3
        ORDER BY created_at
        ",
        alliance_id,
        battlegroup,
        format
    )
    .fetch_all(executor)
    .await?;
    Ok(rows
        .into_iter()
        .map(|r| Plan {
            id: r.id,
            alliance_id: r.alliance_id,
            battlegroup: r.battlegroup,
            format: r.format,
            name: r.name,
            source_template_id: r.source_template_id,
            created_at: r.created_at,
            nodes: Vec::new(),
        })
        .collect())
}

pub async fn active_plan_id(
    executor: impl PgExecutor<'_>,
    alliance_id: Uuid,
    battlegroup: i32,
    format: SeasonFormat,
) -> sqlx::Result<Option<Uuid>> {
    sqlx::query_scalar!(
        r"
        SELECT plan_id
        FROM defense_active_plan
        WHERE alliance_id = $1 AND battlegroup = $2 AND format = $3
        ",
        alliance_id,
        battlegroup,
        format
    )
    .fetch_optional(executor)
    .await
}

pub async fn active_plan_ids(
    executor: impl PgExecutor<'_>,
    alliance_id: Uuid,
    battlegroup: i32,
    format: SeasonFormat,
) -> sqlx::Result<HashSet<Uuid>> {
    Ok(sqlx::query_scalar!(
        r"
        SELECT plan_id
        FROM defense_active_plan
        WHERE alliance_id = $1 AND battlegroup = $2 AND format = $3
        ",
        alliance_id,
        battlegroup,
        format
    )
    .fetch_all(executor)
    .await?
    .into_iter()
    .collect())
}

pub async fn bg_members(
    executor: impl PgExecutor<'_>,
    alliance_id: Uuid,
    battlegroup: i32,
) -> sqlx::Result<Vec<AccountPseudo>> {
    sqlx::query_as!(
        AccountPseudo,
        r"
        SELECT
            id,
            game_pseudo
        FROM game_account
        WHERE alliance_id = $1 AND alliance_group = $2
        ORDER BY ctid
        ",
        alliance_id,
        battlegroup
    )
    .fetch_all(executor)
    .await
}

/// Without its nodes.
pub async fn find_template(
    executor: impl PgExecutor<'_>,
    alliance_id: Uuid,
    id: Uuid,
) -> sqlx::Result<Option<Template>> {
    let row = sqlx::query!(
        r"
        SELECT
            id,
            alliance_id,
            format,
            name,
            created_at
        FROM defense_template
        WHERE id = $1 AND alliance_id = $2
        ",
        id,
        alliance_id
    )
    .fetch_optional(executor)
    .await?;
    Ok(row.map(|r| Template {
        id: r.id,
        alliance_id: r.alliance_id,
        format: r.format,
        name: r.name,
        created_at: r.created_at,
        nodes: Vec::new(),
    }))
}

/// Oldest first, without their nodes.
pub async fn templates(
    executor: impl PgExecutor<'_>,
    alliance_id: Uuid,
    format: SeasonFormat,
) -> sqlx::Result<Vec<Template>> {
    let rows = sqlx::query!(
        r"
        SELECT
            id,
            alliance_id,
            format,
            name,
            created_at
        FROM defense_template
        WHERE alliance_id = $1 AND format = $2
        ORDER BY created_at
        ",
        alliance_id,
        format
    )
    .fetch_all(executor)
    .await?;
    Ok(rows
        .into_iter()
        .map(|r| Template {
            id: r.id,
            alliance_id: r.alliance_id,
            format: r.format,
            name: r.name,
            created_at: r.created_at,
            nodes: Vec::new(),
        })
        .collect())
}

pub async fn template_count(
    executor: impl PgExecutor<'_>,
    alliance_id: Uuid,
    format: SeasonFormat,
) -> sqlx::Result<i64> {
    sqlx::query_scalar!(
        r#"
        SELECT count(id) AS "value!"
        FROM defense_template
        WHERE alliance_id = $1 AND format = $2
        "#,
        alliance_id,
        format
    )
    .fetch_one(executor)
    .await
}

pub async fn insert_template(
    executor: impl PgExecutor<'_>,
    id: Uuid,
    alliance_id: Uuid,
    format: SeasonFormat,
    name: &str,
) -> sqlx::Result<()> {
    sqlx::query!(
        r"
        INSERT INTO
            defense_template (id, created_at, alliance_id, format, name)
        VALUES ($1, now(), $2, $3, $4)
        ",
        id,
        alliance_id,
        format,
        name
    )
    .execute(executor)
    .await?;
    Ok(())
}

pub async fn insert_template_node(
    executor: impl PgExecutor<'_>,
    id: Uuid,
    node_number: i32,
    champion_id: Uuid,
) -> sqlx::Result<()> {
    sqlx::query!(
        r"
        INSERT INTO
            defense_template_node (id, template_id, node_number, champion_id)
        VALUES ($1, $2, $3, $4)
        ",
        Uuid::now_v7(),
        id,
        node_number,
        champion_id
    )
    .execute(executor)
    .await?;
    Ok(())
}

pub async fn template_name_count(
    executor: impl PgExecutor<'_>,
    alliance_id: Uuid,
    format: SeasonFormat,
    name: &str,
) -> sqlx::Result<i64> {
    sqlx::query_scalar!(
        r#"
        SELECT count(id) AS "value!"
        FROM defense_template
        WHERE name = $1 AND alliance_id = $2 AND format = $3
        "#,
        name,
        alliance_id,
        format
    )
    .fetch_one(executor)
    .await
}

pub async fn rename_template(
    executor: impl PgExecutor<'_>,
    id: Uuid,
    name: &str,
) -> sqlx::Result<()> {
    sqlx::query!(
        r"
        UPDATE defense_template SET name = $2
        WHERE id = $1
        ",
        id,
        name
    )
    .execute(executor)
    .await?;
    Ok(())
}

pub async fn delete_template(executor: impl PgExecutor<'_>, id: Uuid) -> sqlx::Result<()> {
    sqlx::query!(
        r"
        DELETE FROM defense_template
        WHERE id = $1
        ",
        id
    )
    .execute(executor)
    .await?;
    Ok(())
}

pub async fn champion_exists(executor: impl PgExecutor<'_>, id: Uuid) -> sqlx::Result<bool> {
    sqlx::query_scalar!(
        r#"
        SELECT EXISTS(
            SELECT 1 FROM champion
            WHERE id = $1
        ) AS "value!"
        "#,
        id
    )
    .fetch_one(executor)
    .await
}

pub async fn upsert_template_node(
    executor: impl PgExecutor<'_>,
    template_id: Uuid,
    node_number: i32,
    champion_id: Uuid,
) -> sqlx::Result<()> {
    sqlx::query!(
        r"
        INSERT INTO
            defense_template_node (id, template_id, node_number, champion_id)
        VALUES ($1, $2, $3, $4) ON CONFLICT (template_id, node_number) DO UPDATE
            SET champion_id = excluded.champion_id
        ",
        Uuid::now_v7(),
        template_id,
        node_number,
        champion_id
    )
    .execute(executor)
    .await?;
    Ok(())
}

/// True if the node held a champion.
pub async fn delete_template_node(
    executor: impl PgExecutor<'_>,
    template_id: Uuid,
    node_number: i32,
) -> sqlx::Result<bool> {
    sqlx::query!(
        r"
        DELETE FROM defense_template_node
        WHERE template_id = $1 AND node_number = $2
        ",
        template_id,
        node_number
    )
    .execute(executor)
    .await
    .map(|r| r.rows_affected() > 0)
}

pub async fn plan_name_count(
    executor: impl PgExecutor<'_>,
    alliance_id: Uuid,
    battlegroup: i32,
    format: SeasonFormat,
    name: &str,
) -> sqlx::Result<i64> {
    sqlx::query_scalar!(
        r#"
        SELECT count(id) AS "value!"
        FROM defense_plan
        WHERE name = $1 AND alliance_id = $2 AND battlegroup = $3 AND format = $4
        "#,
        name,
        alliance_id,
        battlegroup,
        format
    )
    .fetch_one(executor)
    .await
}

pub async fn plan_count(
    executor: impl PgExecutor<'_>,
    alliance_id: Uuid,
    battlegroup: i32,
    format: SeasonFormat,
) -> sqlx::Result<i64> {
    sqlx::query_scalar!(
        r#"
        SELECT count(id) AS "value!"
        FROM defense_plan
        WHERE alliance_id = $1 AND battlegroup = $2 AND format = $3
        "#,
        alliance_id,
        battlegroup,
        format
    )
    .fetch_one(executor)
    .await
}

pub async fn insert_plan(
    executor: impl PgExecutor<'_>,
    id: Uuid,
    alliance_id: Uuid,
    (battlegroup, format): (i32, SeasonFormat),
    name: &str,
    source_template: Option<Uuid>,
) -> sqlx::Result<()> {
    sqlx::query!(
        r"
        INSERT INTO
            defense_plan (
                id,
                created_at,
                alliance_id,
                battlegroup,
                format,
                name,
                source_template_id
            )
        VALUES ($1, now(), $2, $3, $4, $5, $6)
        ",
        id,
        alliance_id,
        battlegroup,
        format,
        name,
        source_template
    )
    .execute(executor)
    .await?;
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
    sqlx::query!(
        r"
        INSERT INTO
            defense_plan_node (
                id, plan_id, node_number, champion_id, champion_user_id, placed_by_id
            )
        VALUES ($1, $2, $3, $4, $5, $6)
        ",
        Uuid::now_v7(),
        id,
        node_number,
        champion_id,
        champion_user_id,
        placed_by_id
    )
    .execute(executor)
    .await?;
    Ok(())
}

pub async fn rename_plan(executor: impl PgExecutor<'_>, id: Uuid, name: &str) -> sqlx::Result<()> {
    sqlx::query!(
        r"
        UPDATE defense_plan SET name = $2
        WHERE id = $1
        ",
        id,
        name
    )
    .execute(executor)
    .await?;
    Ok(())
}

/// The plan, and its active slot if it held one.
pub async fn delete_plan(transaction: &mut PgConnection, id: Uuid) -> sqlx::Result<()> {
    sqlx::query!(
        r"
        DELETE FROM defense_active_plan
        WHERE plan_id = $1
        ",
        id
    )
    .execute(&mut *transaction)
    .await?;
    sqlx::query!(
        r"
        DELETE FROM defense_plan
        WHERE id = $1
        ",
        id
    )
    .execute(&mut *transaction)
    .await?;
    Ok(())
}

/// Make the plan its battlegroup's active one for its format.
pub async fn activate(executor: impl PgExecutor<'_>, plan: &Plan) -> sqlx::Result<()> {
    sqlx::query!(
        r"
        INSERT INTO
            defense_active_plan (id, alliance_id, battlegroup, format, plan_id)
        VALUES ($1, $2, $3, $4, $5) ON CONFLICT (
            alliance_id, battlegroup, format
        ) DO UPDATE SET plan_id = excluded.plan_id
        ",
        Uuid::now_v7(),
        plan.alliance_id,
        plan.battlegroup,
        plan.format,
        plan.id
    )
    .execute(executor)
    .await?;
    Ok(())
}

pub async fn upsert_plan_node(
    executor: impl PgExecutor<'_>,
    plan_id: Uuid,
    node_number: i32,
    (champion_id, champion_user_id): (Uuid, Option<Uuid>),
    placed_by: Uuid,
) -> sqlx::Result<()> {
    sqlx::query!(
        r"
        INSERT INTO
            defense_plan_node (
                id, plan_id, node_number, champion_id, champion_user_id, placed_by_id
            )
        VALUES ($1, $2, $3, $4, $5, $6) ON CONFLICT (plan_id, node_number) DO UPDATE
            SET
                champion_id = excluded.champion_id,
                champion_user_id = excluded.champion_user_id,
                placed_by_id = excluded.placed_by_id
        ",
        Uuid::now_v7(),
        plan_id,
        node_number,
        champion_id,
        champion_user_id,
        placed_by
    )
    .execute(executor)
    .await?;
    Ok(())
}

/// True if the node held a champion.
pub async fn delete_plan_node(
    executor: impl PgExecutor<'_>,
    plan_id: Uuid,
    node_number: i32,
) -> sqlx::Result<bool> {
    sqlx::query!(
        r"
        DELETE FROM defense_plan_node
        WHERE plan_id = $1 AND node_number = $2
        ",
        plan_id,
        node_number
    )
    .execute(executor)
    .await
    .map(|r| r.rows_affected() > 0)
}

pub async fn clear_plan(executor: impl PgExecutor<'_>, plan_id: Uuid) -> sqlx::Result<()> {
    sqlx::query!(
        r"
        DELETE FROM defense_plan_node
        WHERE plan_id = $1
        ",
        plan_id
    )
    .execute(executor)
    .await?;
    Ok(())
}

/// A roster copy of a battlegroup member, with what its champion card shows.
pub struct MemberCopy {
    pub entry: ChampionUser,
    pub c_name: String,
    pub c_alias: Option<String>,
    pub c_class: String,
    pub c_ascendable: bool,
    pub c_image_url: Option<String>,
}

pub async fn member_copies(
    executor: impl PgExecutor<'_>,
    ids: &[Uuid],
) -> sqlx::Result<Vec<MemberCopy>> {
    let rows = sqlx::query!(
        r"
        SELECT
            cu.id,
            cu.game_account_id,
            cu.champion_id,
            cu.stars,
            cu.rank,
            cu.signature,
            cu.ascension,
            cu.attack_preference,
            c.name AS c_name,
            c.alias AS c_alias,
            c.champion_class AS c_class,
            c.is_ascendable AS c_ascendable,
            c.image_url AS c_image_url
        FROM champion_user cu
        JOIN champion c ON c.id = cu.champion_id
        WHERE cu.game_account_id = ANY($1)
        ORDER BY cu.ctid
        ",
        ids
    )
    .fetch_all(executor)
    .await?;
    Ok(rows
        .into_iter()
        .map(|r| MemberCopy {
            entry: ChampionUser {
                id: r.id,
                game_account_id: r.game_account_id,
                champion_id: r.champion_id,
                stars: r.stars,
                rank: r.rank,
                signature: r.signature,
                ascension: r.ascension,
                attack_preference: r.attack_preference,
            },
            c_name: r.c_name,
            c_alias: r.c_alias,
            c_class: r.c_class,
            c_ascendable: r.c_ascendable,
            c_image_url: r.c_image_url,
        })
        .collect())
}
