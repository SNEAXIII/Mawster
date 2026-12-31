//! SQL of the alliance-wide roster.

use std::collections::HashMap;
use std::hash::BuildHasher;

use sqlx::{PgExecutor, Postgres, QueryBuilder};
use uuid::Uuid;

use crate::dto::alliance_dto::{AllianceRosterEntryResponse, RosterFilters};
use crate::repositories::champion_repository;

fn push_roster_filters<S: BuildHasher + Sync>(
    sql: &mut QueryBuilder<Postgres>,
    alliance_id: Uuid,
    filters: &RosterFilters,
    saga: &HashMap<Uuid, (bool, bool), S>,
) {
    sql.push(" FROM champion_user cu JOIN game_account g ON g.id = cu.game_account_id JOIN champion c ON c.id = cu.champion_id WHERE g.alliance_id = ")
        .push_bind(alliance_id);
    if let Some(name) = &filters.name {
        champion_repository::push_name_search(sql, name);
    }
    if let Some(class) = filters.champion_class.as_ref().filter(|c| !c.is_empty()) {
        sql.push(" AND c.champion_class = ")
            .push_bind(class.clone());
    }
    let pairs: Vec<(i32, i32)> = filters
        .ranks
        .iter()
        .filter_map(|code| {
            let (stars, rank) = code.split_once('r')?;
            let digits = |x: &str| !x.is_empty() && x.chars().all(|ch| ch.is_ascii_digit());
            (digits(stars) && digits(rank))
                .then(|| Some((stars.parse().ok()?, rank.parse().ok()?)))?
        })
        .collect();
    if !pairs.is_empty() {
        let stars: Vec<i32> = pairs.iter().map(|p| p.0).collect();
        let ranks: Vec<i32> = pairs.iter().map(|p| p.1).collect();
        sql.push(" AND (cu.stars, cu.rank) IN (SELECT * FROM unnest(")
            .push_bind(stars)
            .push("::int[], ")
            .push_bind(ranks)
            .push("::int[]))");
    }
    if !filters.ascensions.is_empty() {
        sql.push(" AND cu.ascension = ANY(")
            .push_bind(filters.ascensions.clone())
            .push(")");
    }
    if filters.preferred_attacker {
        sql.push(" AND cu.attack_preference = 'PREFERRED'");
    }
    if filters.no_group {
        sql.push(" AND g.alliance_group IS NULL");
    } else if let Some(group) = filters.alliance_group {
        sql.push(" AND g.alliance_group = ").push_bind(group);
    }
    if let Some(min) = filters.min_signature {
        sql.push(" AND cu.signature >= ").push_bind(min);
    }
    if let Some(max) = filters.max_signature {
        sql.push(" AND cu.signature <= ").push_bind(max);
    }
    if filters.saga_attacker {
        let ids: Vec<Uuid> = saga
            .iter()
            .filter(|(_, (a, _))| *a)
            .map(|(id, _)| *id)
            .collect();
        sql.push(" AND cu.champion_id = ANY(")
            .push_bind(ids)
            .push(")");
    }
    if filters.saga_defender {
        let ids: Vec<Uuid> = saga
            .iter()
            .filter(|(_, (_, d))| *d)
            .map(|(id, _)| *id)
            .collect();
        sql.push(" AND cu.champion_id = ANY(")
            .push_bind(ids)
            .push(")");
    }
}

/// Every matching champion instance of the alliance, by champion name.
pub async fn entries<S: BuildHasher + Sync>(
    executor: impl PgExecutor<'_>,
    alliance_id: Uuid,
    filters: &RosterFilters,
    saga: &HashMap<Uuid, (bool, bool), S>,
) -> sqlx::Result<Vec<AllianceRosterEntryResponse>> {
    let mut sql = QueryBuilder::<Postgres>::new(
        "SELECT cu.game_account_id, g.game_pseudo, c.name AS champion_name, c.champion_class, c.image_url, \
         cu.champion_id, cu.id, g.alliance_group, c.alias, cu.stars::text || 'r' || cu.rank::text AS rarity, \
         cu.signature, cu.ascension, cu.attack_preference, c.is_ascendable",
    );
    push_roster_filters(&mut sql, alliance_id, filters, saga);
    if let Some(limit) = filters.distinct_champion_limit {
        // The first N champions by name, with every matching instance of each.
        sql.push(" AND cu.champion_id IN (SELECT champion_id FROM (SELECT cu.champion_id, c.name");
        push_roster_filters(&mut sql, alliance_id, filters, saga);
        sql.push(" GROUP BY cu.champion_id, c.name ORDER BY c.name LIMIT ")
            .push_bind(limit)
            .push(") capped)");
    }
    // ponytail: Python orders by name only; ties fall in heap order.
    sql.push(" ORDER BY c.name, cu.ctid");
    sql.build_query_as().fetch_all(executor).await
}
