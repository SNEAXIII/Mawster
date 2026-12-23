//! Rosters (`ChampionUserService`), upgrade requests and the current saga roles.

use std::collections::{HashMap, HashSet};

use sqlx::{PgConnection, PgExecutor, PgPool};
use uuid::Uuid;

use crate::dto::champion_user_dto::{ChampionUserBulkEntry, ChampionUserDetailResponse, UpgradeRequestResponse};
use crate::enums::game::{AttackPreference, MAX_ASCENSION, RARITIES, parse_rarity, rarity};
use crate::models::champion_model::Champion;
use crate::models::champion_user_model::ChampionUser;
use crate::services::access_service::{self, Rank};
use crate::services::champion_service;
use crate::services::game_account_service::{self, GAME_ACCOUNT_NOT_FOUND};
use crate::shared::error::{ApiResult, bad_request, conflict, forbidden, not_found};
use crate::{champion_columns, champion_user_columns};

pub const CHAMPION_USER_NOT_FOUND: &str = "Champion user not found";
pub const NOT_YOUR_CHAMPION: &str = "Not your champion";
const CHAMPION_NOT_FOUND: &str = "Champion not found";

fn valid_rarities() -> String {
    RARITIES.join(", ")
}

/// `_parse_rarity`: 400 on a code outside the list.
pub fn parse(code: &str) -> ApiResult<(i32, i32)> {
    parse_rarity(code).ok_or_else(|| {
        bad_request(format!("Invalid rarity '{code}'. Must be one of: {}", valid_rarities()))
    })
}

fn checked_ascension(ascension: i32, champion: &Champion) -> ApiResult<i32> {
    if !(0..=MAX_ASCENSION).contains(&ascension) {
        return Err(bad_request(format!(
            "Invalid ascension level '{ascension}'. Must be between 0 and {MAX_ASCENSION}."
        )));
    }
    Ok(if champion.is_ascendable { ascension } else { 0 })
}

pub async fn find<'e>(executor: impl PgExecutor<'e>, id: Uuid) -> sqlx::Result<Option<ChampionUser>> {
    sqlx::query_as(concat!("SELECT ", champion_user_columns!("cu"), " FROM champion_user cu WHERE cu.id = $1"))
        .bind(id)
        .fetch_optional(executor)
        .await
}

/// `{champion_id: (attacker, defender)}` for the current (non-ended) season.
pub async fn current_saga(pool: &PgPool) -> sqlx::Result<HashMap<Uuid, (bool, bool)>> {
    let rows: Vec<(Uuid, bool, bool)> = sqlx::query_as(
        "SELECT r.champion_id, r.is_saga_attacker, r.is_saga_defender FROM champion_saga_role r \
         WHERE r.season_id = (SELECT id FROM season WHERE status <> 'ENDED' LIMIT 1)",
    )
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(|(id, a, d)| (id, (a, d))).collect())
}

struct Fields {
    rank: i32,
    signature: i32,
    attack_preference: AttackPreference,
    ascension: i32,
}

/// One entry per champion and star level: update the given one, else insert.
async fn merge(
    tx: &mut PgConnection,
    existing: Option<Uuid>,
    game_account_id: Uuid,
    champion_id: Uuid,
    stars: i32,
    fields: &Fields,
) -> sqlx::Result<ChampionUser> {
    if let Some(id) = existing {
        return sqlx::query_as(concat!(
            "UPDATE champion_user cu SET rank = $2, signature = $3, attack_preference = $4, ascension = $5 \
             WHERE cu.id = $1 RETURNING ", champion_user_columns!("cu")
        ))
        .bind(id)
        .bind(fields.rank)
        .bind(fields.signature)
        .bind(fields.attack_preference)
        .bind(fields.ascension)
        .fetch_one(&mut *tx)
        .await;
    }
    sqlx::query_as(concat!(
        "INSERT INTO champion_user AS cu (id, game_account_id, champion_id, stars, rank, signature, attack_preference, ascension) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8) RETURNING ", champion_user_columns!("cu")
    ))
    .bind(Uuid::now_v7())
    .bind(game_account_id)
    .bind(champion_id)
    .bind(stars)
    .bind(fields.rank)
    .bind(fields.signature)
    .bind(fields.attack_preference)
    .bind(fields.ascension)
    .fetch_one(&mut *tx)
    .await
}

pub async fn create(
    pool: &PgPool,
    game_account_id: Uuid,
    champion_id: Uuid,
    code: &str,
    signature: i32,
    attack_preference: AttackPreference,
    ascension: i32,
) -> ApiResult<ChampionUser> {
    let (stars, rank) = parse(code)?;
    let account_exists: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM game_account WHERE id = $1)")
        .bind(game_account_id)
        .fetch_one(pool)
        .await?;
    if !account_exists {
        return Err(not_found("Game account not found"));
    }
    let champion = champion_service::find(pool, champion_id)
        .await?
        .ok_or_else(|| not_found(CHAMPION_NOT_FOUND))?;
    let ascension = checked_ascension(ascension, &champion)?;
    let mut tx = pool.begin().await?;
    let existing: Option<Uuid> = sqlx::query_scalar(
        "SELECT id FROM champion_user WHERE game_account_id = $1 AND champion_id = $2 AND stars = $3 ORDER BY ctid LIMIT 1",
    )
    .bind(game_account_id)
    .bind(champion_id)
    .bind(stars)
    .fetch_optional(&mut *tx)
    .await?;
    let fields = Fields { rank, signature, attack_preference, ascension };
    let entry = merge(&mut tx, existing, game_account_id, champion_id, stars, &fields).await?;
    tx.commit().await?;
    auto_complete(pool, &[entry.id]).await?;
    Ok(entry)
}

pub async fn bulk_add(
    pool: &PgPool,
    game_account_id: Uuid,
    entries: &[ChampionUserBulkEntry],
) -> ApiResult<Vec<ChampionUserDetailResponse>> {
    let account_exists: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM game_account WHERE id = $1)")
        .bind(game_account_id)
        .fetch_one(pool)
        .await?;
    if !account_exists {
        return Err(not_found("Game account not found"));
    }
    let names: Vec<String> = entries.iter().map(|e| e.champion_name.to_lowercase()).collect();
    let champions: Vec<Champion> = sqlx::query_as(concat!(
        "SELECT ", champion_columns!("c"), " FROM champion c WHERE lower(c.name) = ANY($1)"
    ))
    .bind(&names)
    .fetch_all(pool)
    .await?;
    let by_name: HashMap<String, Champion> =
        champions.into_iter().map(|c| (c.name.to_lowercase(), c)).collect();

    let mut tx = pool.begin().await?;
    let existing: Vec<(Uuid, Uuid, i32)> = sqlx::query_as(
        "SELECT id, champion_id, stars FROM champion_user WHERE game_account_id = $1 ORDER BY ctid",
    )
    .bind(game_account_id)
    .fetch_all(&mut *tx)
    .await?;
    let mut roster: HashMap<(Uuid, i32), Uuid> = HashMap::new();
    for (id, champion_id, stars) in existing {
        roster.entry((champion_id, stars)).or_insert(id);
    }

    let mut ids = Vec::new();
    let mut seen = HashSet::new();
    for entry in entries {
        let (stars, rank) = parse(&entry.rarity)?;
        if !seen.insert((entry.champion_name.to_lowercase(), stars)) {
            continue;
        }
        let champion = by_name
            .get(&entry.champion_name.to_lowercase())
            .ok_or_else(|| not_found(format!("Champion '{}' not found", entry.champion_name)))?;
        let fields = Fields {
            rank,
            signature: entry.signature,
            attack_preference: entry.attack_preference,
            ascension: checked_ascension(entry.ascension, champion)?,
        };
        let key = (champion.id, stars);
        let merged = merge(&mut tx, roster.get(&key).copied(), game_account_id, champion.id, stars, &fields).await?;
        roster.insert(key, merged.id);
        ids.push(merged.id);
    }
    tx.commit().await?;
    auto_complete(pool, &ids).await?;

    let saga = current_saga(pool).await?;
    let loaded = with_champions(pool, false, &ids).await?;
    let mut by_id: HashMap<Uuid, ChampionUserDetailResponse> = loaded
        .into_iter()
        .map(|(entry, champion)| {
            let roles = saga.get(&champion.id).copied().unwrap_or_default();
            (entry.id, ChampionUserDetailResponse::new(&entry, champion, roles))
        })
        .collect();
    Ok(ids.iter().filter_map(|id| by_id.remove(id)).collect())
}

/// Entries with their champion, by entry ids or by game account ids.
/// `#[sqlx(flatten)]` cannot tell two `id` columns apart: the champion is read under aliases.
async fn with_champions(pool: &PgPool, by_account: bool, ids: &[Uuid]) -> sqlx::Result<Vec<(ChampionUser, Champion)>> {
    #[derive(sqlx::FromRow)]
    struct Row {
        #[sqlx(flatten)]
        entry: ChampionUser,
        c_name: String,
        c_class: String,
        c_image_url: Option<String>,
        c_seven: bool,
        c_ascendable: bool,
        c_prefight: bool,
        c_alias: Option<String>,
    }
    let rows: Vec<Row> = sqlx::query_as(concat!(
        "SELECT ", champion_user_columns!("cu"), ", c.name AS c_name, c.champion_class AS c_class, ",
        "c.image_url AS c_image_url, c.is_7_stars_available AS c_seven, c.is_ascendable AS c_ascendable, ",
        "c.has_prefight AS c_prefight, c.alias AS c_alias ",
        "FROM champion_user cu JOIN champion c ON c.id = cu.champion_id ",
        "WHERE (NOT $2 AND cu.id = ANY($1)) OR ($2 AND cu.game_account_id = ANY($1)) ORDER BY cu.ctid"
    ))
    .bind(ids)
    .bind(by_account)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|row| {
            let champion = Champion {
                id: row.entry.champion_id,
                name: row.c_name,
                champion_class: row.c_class,
                image_url: row.c_image_url,
                is_7_stars_available: row.c_seven,
                is_ascendable: row.c_ascendable,
                has_prefight: row.c_prefight,
                alias: row.c_alias,
            };
            (row.entry, champion)
        })
        .collect())
}

/// A game account's roster, champion details and current saga roles included.
// ponytail: Python has no ORDER BY here; apirs reads in heap order (ctid), which is what it gets.
pub async fn roster_of(pool: &PgPool, game_account_id: Uuid) -> ApiResult<Vec<ChampionUserDetailResponse>> {
    let saga = current_saga(pool).await?;
    let rows = with_champions(pool, true, &[game_account_id]).await?;
    Ok(rows
        .into_iter()
        .map(|(entry, champion)| {
            let roles = saga.get(&champion.id).copied().unwrap_or_default();
            ChampionUserDetailResponse::new(&entry, champion, roles)
        })
        .collect())
}

pub async fn set_attack_preference(pool: &PgPool, id: Uuid, value: AttackPreference) -> ApiResult<ChampionUser> {
    Ok(sqlx::query_as(concat!(
        "UPDATE champion_user cu SET attack_preference = $2 WHERE cu.id = $1 RETURNING ", champion_user_columns!("cu")
    ))
    .bind(id)
    .bind(value)
    .fetch_one(pool)
    .await?)
}

/// `PUT /champion-users/{id}`: only rarity and signature change.
// ponytail: the body also carries attack_preference/ascension/game_account_id/champion_id, all ignored.
pub async fn update(pool: &PgPool, id: Uuid, code: &str, signature: i32) -> ApiResult<ChampionUser> {
    let (stars, rank) = parse(code)?;
    let entry: ChampionUser = sqlx::query_as(concat!(
        "UPDATE champion_user cu SET stars = $2, rank = $3, signature = $4 WHERE cu.id = $1 RETURNING ", champion_user_columns!("cu")
    ))
    .bind(id)
    .bind(stars)
    .bind(rank)
    .bind(signature)
    .fetch_one(pool)
    .await?;
    auto_complete(pool, &[id]).await?;
    Ok(entry)
}

/// Defense plan nodes keep the champion; only its player leaves. Then the entry goes.
// ponytail: an entry with an upgrade request or a war assignment fails with a 500, as in Python.
pub async fn delete(pool: &PgPool, id: Uuid) -> ApiResult<()> {
    let mut tx = pool.begin().await?;
    sqlx::query("UPDATE defense_plan_node SET champion_user_id = NULL WHERE champion_user_id = $1")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    sqlx::query("DELETE FROM champion_user WHERE id = $1").bind(id).execute(&mut *tx).await?;
    tx.commit().await?;
    Ok(())
}

pub async fn upgrade(pool: &PgPool, entry: &ChampionUser) -> ApiResult<ChampionUser> {
    let current = entry.rarity();
    let (stars, rank) = parse(&current)?;
    if !RARITIES.contains(&rarity(stars, rank + 1).as_str()) {
        return Err(bad_request(format!("Champion is already at maximum rank ({current})")));
    }
    let upgraded: ChampionUser = sqlx::query_as(concat!(
        "UPDATE champion_user cu SET rank = $2 WHERE cu.id = $1 RETURNING ", champion_user_columns!("cu")
    ))
    .bind(entry.id)
    .bind(rank + 1)
    .fetch_one(pool)
    .await?;
    auto_complete(pool, &[entry.id]).await?;
    Ok(upgraded)
}

pub async fn ascend(pool: &PgPool, entry: &ChampionUser) -> ApiResult<ChampionUser> {
    let champion = champion_service::find(pool, entry.champion_id)
        .await?
        .ok_or_else(|| not_found(CHAMPION_NOT_FOUND))?;
    if !champion.is_ascendable {
        return Err(bad_request("This champion cannot be ascended"));
    }
    if entry.ascension >= MAX_ASCENSION {
        return Err(bad_request(format!(
            "Champion is already at maximum ascension (A{})",
            entry.ascension
        )));
    }
    Ok(sqlx::query_as(concat!(
        "UPDATE champion_user cu SET ascension = ascension + 1 WHERE cu.id = $1 RETURNING ", champion_user_columns!("cu")
    ))
    .bind(entry.id)
    .fetch_one(pool)
    .await?)
}

/// Mark pending upgrade requests done once their entry reached the target.
pub async fn auto_complete<'e>(executor: impl PgExecutor<'e>, ids: &[Uuid]) -> sqlx::Result<()> {
    sqlx::query(
        "UPDATE requested_upgrade r SET done_at = now() FROM champion_user cu \
         WHERE cu.id = r.champion_user_id AND cu.id = ANY($1) AND r.done_at IS NULL \
         AND (r.requested_stars < cu.stars OR (r.requested_stars = cu.stars AND r.requested_rank <= cu.rank))",
    )
    .bind(ids)
    .execute(executor)
    .await?;
    Ok(())
}

// ─── Upgrade requests ─────────────────────────────────────────

const UPGRADE_SELECT: &str = "SELECT c.name AS champion_name, c.champion_class, c.image_url, r.id, r.champion_user_id, \
    r.requester_game_account_id, g.game_pseudo AS requester_pseudo, \
    r.requested_stars::text || 'r' || r.requested_rank::text AS requested_rarity, \
    cu.stars::text || 'r' || cu.rank::text AS current_rarity, r.created_at, r.done_at \
    FROM requested_upgrade r JOIN champion_user cu ON cu.id = r.champion_user_id \
    JOIN champion c ON c.id = cu.champion_id JOIN game_account g ON g.id = r.requester_game_account_id";

pub async fn upgrade_request_by_id(pool: &PgPool, id: Uuid) -> sqlx::Result<UpgradeRequestResponse> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!("{UPGRADE_SELECT} WHERE r.id = $1")))
        .bind(id)
        .fetch_one(pool)
        .await
}

pub async fn pending_upgrades(pool: &PgPool, game_account_id: Uuid) -> sqlx::Result<Vec<UpgradeRequestResponse>> {
    // ponytail: no ORDER BY in Python either.
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{UPGRADE_SELECT} WHERE cu.game_account_id = $1 AND r.done_at IS NULL ORDER BY r.ctid"
    )))
    .bind(game_account_id)
    .fetch_all(pool)
    .await
}

/// One pending request per champion: a new target retargets it, the same target is a 409.
pub async fn create_upgrade_request(
    pool: &PgPool,
    champion_user_id: Uuid,
    requester: Uuid,
    requested: &str,
) -> ApiResult<Uuid> {
    let code = requested.trim().to_lowercase();
    let (stars, rank) = parse_rarity(&code).ok_or_else(|| {
        bad_request(format!("Invalid rarity '{requested}'. Must be one of: {}", valid_rarities()))
    })?;
    let entry = find(pool, champion_user_id)
        .await?
        .ok_or_else(|| not_found("Champion user entry not found"))?;
    if (stars, rank) <= (entry.stars, entry.rank) {
        return Err(bad_request(format!(
            "Requested rarity '{code}' must be higher than current rarity '{}'",
            entry.rarity()
        )));
    }
    let mut tx = pool.begin().await?;
    let pending: Vec<(Uuid, i32, i32)> = sqlx::query_as(
        "SELECT id, requested_stars, requested_rank FROM requested_upgrade \
         WHERE champion_user_id = $1 AND done_at IS NULL ORDER BY ctid",
    )
    .bind(champion_user_id)
    .fetch_all(&mut *tx)
    .await?;
    if let Some(((primary, _, _), duplicates)) = pending.split_first() {
        if pending.iter().any(|&(_, s, r)| (s, r) == (stars, rank)) {
            return Err(conflict("An upgrade request for this rarity already exists"));
        }
        sqlx::query(
            "UPDATE requested_upgrade SET requested_stars = $2, requested_rank = $3, requester_game_account_id = $4 WHERE id = $1",
        )
        .bind(primary)
        .bind(stars)
        .bind(rank)
        .bind(requester)
        .execute(&mut *tx)
        .await?;
        let stale: Vec<Uuid> = duplicates.iter().map(|&(id, _, _)| id).collect();
        sqlx::query("DELETE FROM requested_upgrade WHERE id = ANY($1)").bind(&stale).execute(&mut *tx).await?;
        tx.commit().await?;
        return Ok(*primary);
    }
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO requested_upgrade (id, created_at, champion_user_id, requester_game_account_id, requested_stars, requested_rank) \
         VALUES ($1, now(), $2, $3, $4, $5)",
    )
    .bind(id)
    .bind(champion_user_id)
    .bind(requester)
    .bind(stars)
    .bind(rank)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(id)
}

/// `POST /champion-users/upgrade-requests`: on one's own entry, or as an officer of the owner's alliance.
pub async fn request_upgrade(pool: &PgPool, user_id: Uuid, champion_user_id: Uuid, requested_rarity: &str) -> ApiResult<Uuid> {
    let entry = find(pool, champion_user_id)
        .await?
        .ok_or_else(|| not_found(CHAMPION_USER_NOT_FOUND))?;
    let target = game_account_service::find(pool, entry.game_account_id, false)
        .await?
        .ok_or_else(|| not_found(GAME_ACCOUNT_NOT_FOUND))?;
    // ponytail: every account of the caller counts here, deleted ones included.
    let mine: Vec<(Uuid, Option<Uuid>)> = sqlx::query_as(
        "SELECT id, alliance_id FROM game_account WHERE user_id = $1 ORDER BY created_at, id",
    )
    .bind(user_id)
    .fetch_all(pool)
    .await?;
    if target.user_id != user_id {
        let Some(alliance_id) = target.alliance_id else {
            return Err(forbidden("Target is not in an alliance"));
        };
        access_service::require_rank(pool, alliance_id, user_id, Rank::Officer).await?;
    }
    let requester = target
        .alliance_id
        .and_then(|alliance_id| mine.iter().find(|(_, a)| *a == Some(alliance_id)))
        .or_else(|| mine.first())
        .map(|(id, _)| *id)
        .ok_or_else(|| bad_request("No game account found"))?;
    create_upgrade_request(pool, champion_user_id, requester, requested_rarity).await
}

/// Officers of the entry owner's alliance only.
pub async fn cancel_upgrade_request(pool: &PgPool, user_id: Uuid, request_id: Uuid) -> ApiResult<()> {
    let champion_user_id: Uuid = sqlx::query_scalar("SELECT champion_user_id FROM requested_upgrade WHERE id = $1")
        .bind(request_id)
        .fetch_optional(pool)
        .await?
        .ok_or_else(|| not_found("Upgrade request not found"))?;
    let entry = find(pool, champion_user_id)
        .await?
        .ok_or_else(|| not_found(CHAMPION_USER_NOT_FOUND))?;
    let target = game_account_service::find(pool, entry.game_account_id, false).await?;
    let Some(alliance_id) = target.and_then(|target| target.alliance_id) else {
        return Err(forbidden("Not authorized to cancel this upgrade request"));
    };
    access_service::require_rank(pool, alliance_id, user_id, Rank::Officer).await?;
    sqlx::query("DELETE FROM requested_upgrade WHERE id = $1").bind(request_id).execute(pool).await?;
    Ok(())
}
