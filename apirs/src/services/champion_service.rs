//! The champion catalog: listing with filters, admin toggles, bulk load.

use sqlx::{PgPool, Postgres, QueryBuilder};
use uuid::Uuid;

use crate::champion_columns;
use crate::dto::champion_dto::{
    CHAMPION_CLASSES, ChampionListQuery, ChampionLoadRequest, ChampionOrderBy,
    ChampionPaginatedResponse, ChampionResponse, SortOrder,
};
use crate::models::champion_model::Champion;
use crate::shared::error::{ApiResult, not_found};

pub const CHAMPION_NOT_FOUND: &str = "Champion introuvable";

pub async fn find<'e>(
    executor: impl sqlx::PgExecutor<'e>,
    id: Uuid,
) -> sqlx::Result<Option<Champion>> {
    sqlx::query_as::<_, Champion>(concat!("SELECT ", champion_columns!("c"), " FROM champion c WHERE c.id = $1"))
        .bind(id)
        .fetch_optional(executor)
        .await
}

pub async fn get(pool: &PgPool, id: Uuid) -> ApiResult<Champion> {
    find(pool, id).await?.ok_or_else(|| not_found(CHAMPION_NOT_FOUND))
}

fn push_filters(sql: &mut QueryBuilder<Postgres>, query: &ChampionListQuery) {
    if let Some(season_id) = query.season_id {
        // Outer: a champion with no role row for the season counts as neither.
        sql.push(" LEFT JOIN champion_saga_role s ON s.champion_id = c.id AND s.season_id = ")
            .push_bind(season_id);
    }
    sql.push(" WHERE true");
    if let Some(class) = query.champion_class.as_ref().filter(|class| !class.is_empty()) {
        sql.push(" AND c.champion_class = ").push_bind(class.clone());
    }
    if let Some(search) = query.search.as_ref().filter(|search| !search.is_empty()) {
        // ponytail: `%` and `_` in the search are not escaped, as in Python.
        let pattern = format!("%{search}%");
        sql.push(" AND (c.name ILIKE ").push_bind(pattern.clone());
        sql.push(" OR c.alias ILIKE ").push_bind(pattern).push(")");
    }
    for (column, value) in [
        ("c.is_7_stars_available", query.is_7_stars_available),
        ("c.is_ascendable", query.is_ascendable),
        ("c.has_prefight", query.has_prefight),
        ("COALESCE(s.is_saga_attacker, false)", query.is_saga_attacker),
        ("COALESCE(s.is_saga_defender, false)", query.is_saga_defender),
    ] {
        if let Some(value) = value {
            sql.push(" AND ").push(column).push(" = ").push_bind(value);
        }
    }
}

pub async fn list(pool: &PgPool, query: &ChampionListQuery) -> ApiResult<ChampionPaginatedResponse> {
    let mut count = QueryBuilder::<Postgres>::new("SELECT count(*) FROM champion c");
    push_filters(&mut count, query);
    let total: i64 = count.build_query_scalar().fetch_one(pool).await?;

    let saga = query.season_id.is_some();
    let mut sql = QueryBuilder::<Postgres>::new(concat!("SELECT ", champion_columns!("c")));
    if saga {
        sql.push(", COALESCE(s.is_saga_attacker, false) AS saga_attacker, COALESCE(s.is_saga_defender, false) AS saga_defender");
    } else {
        sql.push(", false AS saga_attacker, false AS saga_defender");
    }
    sql.push(" FROM champion c");
    push_filters(&mut sql, query);
    let direction = if query.order_dir == Some(SortOrder::Desc) { " DESC" } else { " ASC" };
    match query.order_by.unwrap_or(ChampionOrderBy::Name) {
        ChampionOrderBy::Name => sql.push(" ORDER BY c.name").push(direction),
        // Class is not unique: the name keeps pagination stable.
        ChampionOrderBy::ChampionClass => {
            sql.push(" ORDER BY c.champion_class").push(direction).push(", c.name ASC")
        }
    };
    sql.push(" OFFSET ").push_bind((query.page - 1).saturating_mul(query.size));
    sql.push(" LIMIT ").push_bind(query.size);

    #[derive(sqlx::FromRow)]
    struct Row {
        #[sqlx(flatten)]
        champion: Champion,
        saga_attacker: bool,
        saga_defender: bool,
    }
    let rows: Vec<Row> = sql.build_query_as().fetch_all(pool).await?;
    Ok(ChampionPaginatedResponse {
        champions: rows
            .into_iter()
            .map(|row| ChampionResponse::new(row.champion, (row.saga_attacker, row.saga_defender)))
            .collect(),
        total_champions: total,
        total_pages: (total + query.size - 1) / query.size,
        current_page: query.page,
    })
}

pub async fn update_alias(pool: &PgPool, id: Uuid, alias: Option<&str>) -> ApiResult<()> {
    get(pool, id).await?;
    sqlx::query("UPDATE champion SET alias = $2 WHERE id = $1")
        .bind(id)
        .bind(alias)
        .execute(pool)
        .await?;
    Ok(())
}

/// Flip one boolean column and return its new value.
async fn toggle(pool: &PgPool, id: Uuid, column: Flag) -> ApiResult<bool> {
    get(pool, id).await?;
    let sql = match column {
        Flag::Ascendable => "UPDATE champion SET is_ascendable = NOT is_ascendable WHERE id = $1 RETURNING is_ascendable",
        Flag::SevenStars => "UPDATE champion SET is_7_stars_available = NOT is_7_stars_available WHERE id = $1 RETURNING is_7_stars_available",
        Flag::Prefight => "UPDATE champion SET has_prefight = NOT has_prefight WHERE id = $1 RETURNING has_prefight",
    };
    Ok(sqlx::query_scalar(sql).bind(id).fetch_one(pool).await?)
}

#[derive(Debug, Clone, Copy)]
enum Flag {
    Ascendable,
    SevenStars,
    Prefight,
}

pub async fn toggle_ascendable(pool: &PgPool, id: Uuid) -> ApiResult<bool> {
    let value = toggle(pool, id, Flag::Ascendable).await?;
    if value {
        remove_resolved_ascension_requests(pool).await?;
    }
    Ok(value)
}

pub async fn toggle_seven_stars(pool: &PgPool, id: Uuid) -> ApiResult<bool> {
    toggle(pool, id, Flag::SevenStars).await
}

pub async fn toggle_prefight(pool: &PgPool, id: Uuid) -> ApiResult<bool> {
    toggle(pool, id, Flag::Prefight).await
}

/// Drop every ascension request whose champion is now ascendable.
pub async fn remove_resolved_ascension_requests<'e>(
    executor: impl sqlx::PgExecutor<'e>,
) -> sqlx::Result<()> {
    sqlx::query(
        "DELETE FROM ascension_request WHERE champion_id IN (SELECT id FROM champion WHERE is_ascendable)",
    )
    .execute(executor)
    .await?;
    Ok(())
}

pub struct LoadResult {
    pub created: i64,
    pub updated: i64,
    pub skipped: i64,
}

/// Upsert by name; an unknown class is skipped.
pub async fn load(pool: &PgPool, items: &[ChampionLoadRequest]) -> ApiResult<LoadResult> {
    let mut result = LoadResult { created: 0, updated: 0, skipped: 0 };
    let mut tx = pool.begin().await?;
    for item in items {
        if !CHAMPION_CLASSES.contains(&item.champion_class.as_str()) {
            result.skipped += 1;
            continue;
        }
        let existing: Option<Uuid> = sqlx::query_scalar("SELECT id FROM champion WHERE name = $1")
            .bind(&item.name)
            .fetch_optional(&mut *tx)
            .await?;
        if let Some(id) = existing {
            sqlx::query(
                "UPDATE champion SET champion_class = $2, \
                 image_url = COALESCE(NULLIF($3, ''), image_url), \
                 alias = COALESCE($4, alias), \
                 is_7_stars_available = COALESCE($5, is_7_stars_available), \
                 is_ascendable = COALESCE($6, is_ascendable), \
                 has_prefight = COALESCE($7, has_prefight) WHERE id = $1",
            )
            .bind(id)
            .bind(&item.champion_class)
            .bind(&item.image_url)
            .bind(&item.alias)
            .bind(item.is_7_stars_available)
            .bind(item.is_ascendable)
            .bind(item.has_prefight)
            .execute(&mut *tx)
            .await?;
            result.updated += 1;
        } else {
            sqlx::query(
                "INSERT INTO champion (id, name, champion_class, image_url, alias, \
                 is_7_stars_available, is_ascendable, has_prefight) \
                 VALUES ($1, $2, $3, $4, $5, COALESCE($6, true), $7, $8)",
            )
            .bind(Uuid::now_v7())
            .bind(&item.name)
            .bind(&item.champion_class)
            .bind(&item.image_url)
            .bind(&item.alias)
            .bind(item.is_7_stars_available)
            .bind(item.is_ascendable.unwrap_or(false))
            .bind(item.has_prefight.unwrap_or(false))
            .execute(&mut *tx)
            .await?;
            result.created += 1;
        }
    }
    remove_resolved_ascension_requests(&mut *tx).await?;
    tx.commit().await?;
    Ok(result)
}

pub async fn delete(pool: &PgPool, id: Uuid) -> ApiResult<()> {
    get(pool, id).await?;
    let mut tx = pool.begin().await?;
    // The ORM cascade on `saga_roles`; any roster entry still pointing here fails the delete.
    sqlx::query("DELETE FROM champion_saga_role WHERE champion_id = $1")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    sqlx::query("DELETE FROM champion WHERE id = $1")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(())
}
