//! SQL of the champion catalogue.

use sqlx::{PgExecutor, Postgres, QueryBuilder};
use uuid::Uuid;

use crate::dto::champion_dto::{
    ChampionListQuery, ChampionLoadRequest, ChampionOrderBy, SortOrder,
};
use crate::models::champion_model::Champion;

pub async fn find(executor: impl PgExecutor<'_>, id: Uuid) -> sqlx::Result<Option<Champion>> {
    sqlx::query_as!(
        Champion,
        r"
        SELECT
            c.id,
            c.name,
            c.champion_class,
            c.image_url,
            c.is_7_stars_available,
            c.is_ascendable,
            c.has_prefight,
            c.alias
        FROM champion c
        WHERE c.id = $1
        ",
        id
    )
    .fetch_optional(executor)
    .await
}

/// Every champion, by name.
pub async fn all_by_name(executor: impl PgExecutor<'_>) -> sqlx::Result<Vec<Champion>> {
    sqlx::query_as!(
        Champion,
        r"
        SELECT
            c.id,
            c.name,
            c.champion_class,
            c.image_url,
            c.is_7_stars_available,
            c.is_ascendable,
            c.has_prefight,
            c.alias
        FROM champion c
        ORDER BY c.name
        "
    )
    .fetch_all(executor)
    .await
}

/// Match the name or alias of champion `c`, ignoring case, spaces and punctuation: "antman" finds "Ant-Man".
/// A search without any letter or digit filters nothing.
pub fn push_name_search(sql: &mut QueryBuilder<Postgres>, search: &str) {
    let mut key = search.to_lowercase();
    key.retain(|letter| letter.is_ascii_alphanumeric());
    if key.is_empty() {
        return;
    }
    let pattern = format!("%{key}%");
    sql.push(" AND (regexp_replace(lower(c.name), '[^a-z0-9]', '', 'g') LIKE ")
        .push_bind(pattern.clone());
    sql.push(" OR regexp_replace(lower(c.alias), '[^a-z0-9]', '', 'g') LIKE ")
        .push_bind(pattern)
        .push(")");
}

fn push_filters(sql: &mut QueryBuilder<Postgres>, query: &ChampionListQuery) {
    if let Some(season_id) = query.season_id {
        // Outer: a champion with no role row for the season counts as neither.
        sql.push(" LEFT JOIN champion_saga_role s ON s.champion_id = c.id AND s.season_id = ")
            .push_bind(season_id);
    }
    sql.push(" WHERE true");
    if let Some(class) = query
        .champion_class
        .as_ref()
        .filter(|class| !class.is_empty())
    {
        sql.push(" AND c.champion_class = ")
            .push_bind(class.clone());
    }
    if let Some(search) = &query.search {
        push_name_search(sql, search);
    }
    for (column, value) in [
        ("c.is_7_stars_available", query.is_7_stars_available),
        ("c.is_ascendable", query.is_ascendable),
        ("c.has_prefight", query.has_prefight),
        (
            "COALESCE(s.is_saga_attacker, false)",
            query.is_saga_attacker,
        ),
        (
            "COALESCE(s.is_saga_defender, false)",
            query.is_saga_defender,
        ),
    ] {
        if let Some(value) = value {
            sql.push(" AND ").push(column).push(" = ").push_bind(value);
        }
    }
}

pub async fn count(executor: impl PgExecutor<'_>, query: &ChampionListQuery) -> sqlx::Result<i64> {
    let mut count = QueryBuilder::<Postgres>::new("SELECT count(*) FROM champion c");
    push_filters(&mut count, query);
    count.build_query_scalar().fetch_one(executor).await
}

/// A champion with its saga roles for the queried season (false without one).
#[derive(sqlx::FromRow)]
pub struct ChampionWithSaga {
    #[sqlx(flatten)]
    pub champion: Champion,
    pub saga_attacker: bool,
    pub saga_defender: bool,
}

pub async fn page(
    executor: impl PgExecutor<'_>,
    query: &ChampionListQuery,
) -> sqlx::Result<Vec<ChampionWithSaga>> {
    let mut sql = QueryBuilder::<Postgres>::new(
        "SELECT c.id, c.name, c.champion_class, c.image_url, c.is_7_stars_available, c.is_ascendable, c.has_prefight, c.alias",
    );
    if query.season_id.is_some() {
        sql.push(", COALESCE(s.is_saga_attacker, false) AS saga_attacker, COALESCE(s.is_saga_defender, false) AS saga_defender");
    } else {
        sql.push(", false AS saga_attacker, false AS saga_defender");
    }
    sql.push(" FROM champion c");
    push_filters(&mut sql, query);
    let direction = if query.order_dir == Some(SortOrder::Desc) {
        " DESC"
    } else {
        " ASC"
    };
    match query.order_by.unwrap_or(ChampionOrderBy::Name) {
        ChampionOrderBy::Name => sql.push(" ORDER BY c.name").push(direction),
        // Class is not unique: the name keeps pagination stable.
        ChampionOrderBy::ChampionClass => sql
            .push(" ORDER BY c.champion_class")
            .push(direction)
            .push(", c.name ASC"),
    };
    sql.push(" OFFSET ")
        .push_bind((query.page - 1).saturating_mul(query.size));
    sql.push(" LIMIT ").push_bind(query.size);
    sql.build_query_as().fetch_all(executor).await
}

pub async fn set_alias(
    executor: impl PgExecutor<'_>,
    id: Uuid,
    alias: Option<&str>,
) -> sqlx::Result<()> {
    sqlx::query!(
        r"
        UPDATE champion SET alias = $2
        WHERE id = $1
        ",
        id,
        alias
    )
    .execute(executor)
    .await?;
    Ok(())
}

#[derive(Debug, Clone, Copy)]
pub enum ChampionFlag {
    Ascendable,
    SevenStars,
    Prefight,
}

/// Flip one boolean column and return its new value.
pub async fn toggle(
    executor: impl PgExecutor<'_>,
    id: Uuid,
    flag: ChampionFlag,
) -> sqlx::Result<bool> {
    match flag {
        ChampionFlag::Ascendable => {
            sqlx::query_scalar!(
                r"
                UPDATE champion SET is_ascendable = NOT is_ascendable
                WHERE id = $1 RETURNING is_ascendable
                ",
                id
            )
            .fetch_one(executor)
            .await
        }
        ChampionFlag::SevenStars => {
            sqlx::query_scalar!(
                r"
                UPDATE champion SET is_7_stars_available = NOT is_7_stars_available
                WHERE id = $1 RETURNING is_7_stars_available
                ",
                id
            )
            .fetch_one(executor)
            .await
        }
        ChampionFlag::Prefight => {
            sqlx::query_scalar!(
                r"
                UPDATE champion SET has_prefight = NOT has_prefight
                WHERE id = $1 RETURNING has_prefight
                ",
                id
            )
            .fetch_one(executor)
            .await
        }
    }
}

pub async fn set_ascendable(executor: impl PgExecutor<'_>, champion_id: Uuid) -> sqlx::Result<()> {
    sqlx::query!(
        r"
        UPDATE champion SET is_ascendable = true
        WHERE id = $1
        ",
        champion_id
    )
    .execute(executor)
    .await?;
    Ok(())
}

/// Drop every ascension request whose champion is now ascendable.
pub async fn remove_resolved_ascension_requests(executor: impl PgExecutor<'_>) -> sqlx::Result<()> {
    sqlx::query!(
        r"
        DELETE FROM ascension_request
        WHERE champion_id IN (
            SELECT id FROM champion
            WHERE is_ascendable
        )
        "
    )
    .execute(executor)
    .await?;
    Ok(())
}

pub async fn id_by_name(executor: impl PgExecutor<'_>, name: &str) -> sqlx::Result<Option<Uuid>> {
    sqlx::query_scalar!(
        r"
        SELECT id FROM champion
        WHERE name = $1
        ",
        name
    )
    .fetch_optional(executor)
    .await
}

/// Update from a load entry: an empty image keeps the old one, a missing flag keeps its value.
pub async fn update_from_load(
    executor: impl PgExecutor<'_>,
    id: Uuid,
    item: &ChampionLoadRequest,
) -> sqlx::Result<()> {
    sqlx::query!(
        r"
        UPDATE champion SET
            champion_class = $2,
            image_url = COALESCE(NULLIF($3, ''), image_url),
            alias = COALESCE($4, alias),
            is_7_stars_available = COALESCE($5, is_7_stars_available),
            is_ascendable = COALESCE($6, is_ascendable),
            has_prefight = COALESCE($7, has_prefight)
        WHERE id = $1
        ",
        id,
        &item.champion_class,
        item.image_url.as_deref(),
        item.alias.as_deref(),
        item.is_7_stars_available,
        item.is_ascendable,
        item.has_prefight
    )
    .execute(executor)
    .await?;
    Ok(())
}

pub async fn insert_from_load(
    executor: impl PgExecutor<'_>,
    item: &ChampionLoadRequest,
) -> sqlx::Result<()> {
    sqlx::query!(
        r"
        INSERT INTO
            champion (
                id,
                name,
                champion_class,
                image_url,
                alias,
                is_7_stars_available,
                is_ascendable,
                has_prefight
            )
        VALUES ($1, $2, $3, $4, $5, COALESCE($6, true), $7, $8)
        ",
        Uuid::now_v7(),
        &item.name,
        &item.champion_class,
        item.image_url.as_deref(),
        item.alias.as_deref(),
        item.is_7_stars_available,
        item.is_ascendable.unwrap_or(false),
        item.has_prefight.unwrap_or(false)
    )
    .execute(executor)
    .await?;
    Ok(())
}

pub async fn delete_saga_roles(executor: impl PgExecutor<'_>, id: Uuid) -> sqlx::Result<()> {
    sqlx::query!(
        r"
        DELETE FROM champion_saga_role
        WHERE champion_id = $1
        ",
        id
    )
    .execute(executor)
    .await?;
    Ok(())
}

pub async fn delete(executor: impl PgExecutor<'_>, id: Uuid) -> sqlx::Result<()> {
    sqlx::query!(
        r"
        DELETE FROM champion
        WHERE id = $1
        ",
        id
    )
    .execute(executor)
    .await?;
    Ok(())
}
