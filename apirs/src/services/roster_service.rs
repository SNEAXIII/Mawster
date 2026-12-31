//! Rosters (`ChampionUserService`), upgrade requests and the current saga roles.

use std::collections::{HashMap, HashSet};

use sqlx::{PgExecutor, PgPool};
use uuid::Uuid;

use crate::dto::champion_user_dto::{
    ChampionUserBulkEntry, ChampionUserDetailResponse, UpgradeRequestResponse,
};
use crate::enums::game::{AttackPreference, MAX_ASCENSION, RARITIES, parse_rarity, rarity};
use crate::models::champion_model::Champion;
use crate::models::champion_user_model::ChampionUser;
use crate::repositories::champion_repository;
use crate::repositories::roster_repository::{self, RosterFields};
use crate::services::access_service::{self, Rank};
use crate::services::game_account_service::{self, GAME_ACCOUNT_NOT_FOUND};
use crate::shared::error::{ApiResult, bad_request, conflict, forbidden, not_found};

pub const CHAMPION_USER_NOT_FOUND: &str = "Champion user not found";
pub const NOT_YOUR_CHAMPION: &str = "Not your champion";
const CHAMPION_NOT_FOUND: &str = "Champion not found";

fn valid_rarities() -> String {
    RARITIES.join(", ")
}

/// `_parse_rarity`: 400 on a code outside the list.
pub fn parse(code: &str) -> ApiResult<(i32, i32)> {
    parse_rarity(code).ok_or_else(|| {
        bad_request(format!(
            "Invalid rarity '{code}'. Must be one of: {}",
            valid_rarities()
        ))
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

/// A roster entry, or a 404.
pub async fn get_entry(pool: &PgPool, id: Uuid) -> ApiResult<ChampionUser> {
    roster_repository::find(pool, id)
        .await?
        .ok_or_else(|| not_found(CHAMPION_USER_NOT_FOUND))
}

/// `{champion_id: (attacker, defender)}` for the current (non-ended) season.
pub async fn current_saga(pool: &PgPool) -> sqlx::Result<HashMap<Uuid, (bool, bool)>> {
    let rows = roster_repository::current_saga_roles(pool).await?;
    Ok(rows
        .into_iter()
        .map(|r| (r.champion_id, (r.is_saga_attacker, r.is_saga_defender)))
        .collect())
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
    let account_exists = roster_repository::account_exists(pool, game_account_id).await?;
    if !account_exists {
        return Err(not_found("Game account not found"));
    }
    let champion = champion_repository::find(pool, champion_id)
        .await?
        .ok_or_else(|| not_found(CHAMPION_NOT_FOUND))?;
    let ascension = checked_ascension(ascension, &champion)?;
    let mut transaction = pool.begin().await?;
    let existing =
        roster_repository::entry_at_stars(&mut *transaction, game_account_id, champion_id, stars)
            .await?;
    let fields = RosterFields {
        rank,
        signature,
        attack_preference,
        ascension,
    };
    let entry = roster_repository::merge(
        &mut transaction,
        existing,
        game_account_id,
        champion_id,
        stars,
        &fields,
    )
    .await?;
    transaction.commit().await?;
    auto_complete(pool, &[entry.id]).await?;
    Ok(entry)
}

pub async fn bulk_add(
    pool: &PgPool,
    game_account_id: Uuid,
    entries: &[ChampionUserBulkEntry],
) -> ApiResult<Vec<ChampionUserDetailResponse>> {
    let account_exists = roster_repository::account_exists(pool, game_account_id).await?;
    if !account_exists {
        return Err(not_found("Game account not found"));
    }
    let names: Vec<String> = entries
        .iter()
        .map(|e| e.champion_name.to_lowercase())
        .collect();
    let champions = roster_repository::champions_by_lower_name(pool, &names).await?;
    let by_name: HashMap<String, Champion> = champions
        .into_iter()
        .map(|c| (c.name.to_lowercase(), c))
        .collect();

    let mut transaction = pool.begin().await?;
    let existing =
        roster_repository::entries_of_account(&mut *transaction, game_account_id).await?;
    let mut roster: HashMap<(Uuid, i32), Uuid> = HashMap::new();
    for entry in existing {
        roster
            .entry((entry.champion_id, entry.stars))
            .or_insert(entry.id);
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
        let fields = RosterFields {
            rank,
            signature: entry.signature,
            attack_preference: entry.attack_preference,
            ascension: checked_ascension(entry.ascension, champion)?,
        };
        let key = (champion.id, stars);
        let merged = roster_repository::merge(
            &mut transaction,
            roster.get(&key).copied(),
            game_account_id,
            champion.id,
            stars,
            &fields,
        )
        .await?;
        roster.insert(key, merged.id);
        ids.push(merged.id);
    }
    transaction.commit().await?;
    auto_complete(pool, &ids).await?;

    let saga = current_saga(pool).await?;
    let loaded = roster_repository::with_champions(pool, false, &ids).await?;
    let mut by_id: HashMap<Uuid, ChampionUserDetailResponse> = loaded
        .into_iter()
        .map(|(entry, champion)| {
            let roles = saga.get(&champion.id).copied().unwrap_or_default();
            (
                entry.id,
                ChampionUserDetailResponse::new(&entry, champion, roles),
            )
        })
        .collect();
    Ok(ids.iter().filter_map(|id| by_id.remove(id)).collect())
}

/// A game account's roster, champion details and current saga roles included.
// ponytail: Python has no ORDER BY here; apirs reads in heap order (ctid), which is what it gets.
pub async fn roster_of(
    pool: &PgPool,
    game_account_id: Uuid,
) -> ApiResult<Vec<ChampionUserDetailResponse>> {
    let saga = current_saga(pool).await?;
    let rows = roster_repository::with_champions(pool, true, &[game_account_id]).await?;
    Ok(rows
        .into_iter()
        .map(|(entry, champion)| {
            let roles = saga.get(&champion.id).copied().unwrap_or_default();
            ChampionUserDetailResponse::new(&entry, champion, roles)
        })
        .collect())
}

pub async fn set_attack_preference(
    pool: &PgPool,
    id: Uuid,
    value: AttackPreference,
) -> ApiResult<ChampionUser> {
    Ok(roster_repository::set_attack_preference(pool, id, value).await?)
}

/// `PUT /champion-users/{id}`: only rarity and signature change.
// ponytail: the body also carries attack_preference/ascension/game_account_id/champion_id, all ignored.
pub async fn update(
    pool: &PgPool,
    id: Uuid,
    code: &str,
    signature: i32,
) -> ApiResult<ChampionUser> {
    let (stars, rank) = parse(code)?;
    let entry = roster_repository::set_rarity_signature(pool, id, stars, rank, signature).await?;
    auto_complete(pool, &[id]).await?;
    Ok(entry)
}

/// Defense plan nodes keep the champion; only its player leaves. Then the entry goes.
// ponytail: an entry with an upgrade request or a war assignment fails with a 500, as in Python.
pub async fn delete(pool: &PgPool, id: Uuid) -> ApiResult<()> {
    let mut transaction = pool.begin().await?;
    roster_repository::release_from_defense_plans(&mut *transaction, id).await?;
    roster_repository::delete(&mut *transaction, id).await?;
    transaction.commit().await?;
    Ok(())
}

pub async fn upgrade(pool: &PgPool, entry: &ChampionUser) -> ApiResult<ChampionUser> {
    let current = entry.rarity();
    let (stars, rank) = parse(&current)?;
    if !RARITIES.contains(&rarity(stars, rank + 1).as_str()) {
        return Err(bad_request(format!(
            "Champion is already at maximum rank ({current})"
        )));
    }
    let upgraded = roster_repository::set_rank(pool, entry.id, rank + 1).await?;
    auto_complete(pool, &[entry.id]).await?;
    Ok(upgraded)
}

pub async fn ascend(pool: &PgPool, entry: &ChampionUser) -> ApiResult<ChampionUser> {
    let champion = champion_repository::find(pool, entry.champion_id)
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
    Ok(roster_repository::ascend(pool, entry.id).await?)
}

/// Mark pending upgrade requests done once their entry reached the target.
pub async fn auto_complete<'e>(executor: impl PgExecutor<'e>, ids: &[Uuid]) -> sqlx::Result<()> {
    roster_repository::complete_reached_upgrades(executor, ids).await?;
    Ok(())
}

// ─── Upgrade requests ─────────────────────────────────────────

pub async fn upgrade_request_by_id(
    pool: &PgPool,
    id: Uuid,
) -> sqlx::Result<UpgradeRequestResponse> {
    roster_repository::upgrade_request(pool, id).await
}

pub async fn pending_upgrades(
    pool: &PgPool,
    game_account_id: Uuid,
) -> sqlx::Result<Vec<UpgradeRequestResponse>> {
    // ponytail: no ORDER BY in Python either.
    roster_repository::pending_upgrades(pool, game_account_id).await
}

/// One pending request per champion: a new target retargets it, the same target is a 409.
pub async fn create_upgrade_request(
    pool: &PgPool,
    champion_user_id: Uuid,
    requester: Uuid,
    target_rarity: &str,
) -> ApiResult<Uuid> {
    let code = target_rarity.trim().to_lowercase();
    let (stars, rank) = parse_rarity(&code).ok_or_else(|| {
        bad_request(format!(
            "Invalid rarity '{target_rarity}'. Must be one of: {}",
            valid_rarities()
        ))
    })?;
    let entry = roster_repository::find(pool, champion_user_id)
        .await?
        .ok_or_else(|| not_found("Champion user entry not found"))?;
    if (stars, rank) <= (entry.stars, entry.rank) {
        return Err(bad_request(format!(
            "Requested rarity '{code}' must be higher than current rarity '{}'",
            entry.rarity()
        )));
    }
    let mut transaction = pool.begin().await?;
    let pending = roster_repository::pending_targets(&mut *transaction, champion_user_id).await?;
    if let Some((primary, duplicates)) = pending.split_first() {
        if pending
            .iter()
            .any(|p| (p.requested_stars, p.requested_rank) == (stars, rank))
        {
            return Err(conflict(
                "An upgrade request for this rarity already exists",
            ));
        }
        roster_repository::retarget_upgrade(&mut *transaction, primary.id, stars, rank, requester)
            .await?;
        let stale: Vec<Uuid> = duplicates.iter().map(|d| d.id).collect();
        roster_repository::delete_upgrades(&mut *transaction, &stale).await?;
        transaction.commit().await?;
        return Ok(primary.id);
    }
    let id = Uuid::now_v7();
    roster_repository::insert_upgrade(
        &mut *transaction,
        id,
        champion_user_id,
        requester,
        stars,
        rank,
    )
    .await?;
    transaction.commit().await?;
    Ok(id)
}

/// `POST /champion-users/upgrade-requests`: on one's own entry, or as an officer of the owner's alliance.
pub async fn request_upgrade(
    pool: &PgPool,
    user_id: Uuid,
    champion_user_id: Uuid,
    requested_rarity: &str,
) -> ApiResult<Uuid> {
    let entry = get_entry(pool, champion_user_id).await?;
    let target = game_account_service::find(pool, entry.game_account_id, false)
        .await?
        .ok_or_else(|| not_found(GAME_ACCOUNT_NOT_FOUND))?;
    // ponytail: every account of the caller counts here, deleted ones included.
    let mine = roster_repository::accounts_with_alliance(pool, user_id).await?;
    if target.user_id != user_id {
        let Some(alliance_id) = target.alliance_id else {
            return Err(forbidden("Target is not in an alliance"));
        };
        access_service::guard_rank(pool, alliance_id, user_id, Rank::Officer).await?;
    }
    let requester = target
        .alliance_id
        .and_then(|alliance_id| mine.iter().find(|a| a.alliance_id == Some(alliance_id)))
        .or_else(|| mine.first())
        .map(|a| a.id)
        .ok_or_else(|| bad_request("No game account found"))?;
    create_upgrade_request(pool, champion_user_id, requester, requested_rarity).await
}

/// Officers of the entry owner's alliance only.
pub async fn cancel_upgrade_request(
    pool: &PgPool,
    user_id: Uuid,
    request_id: Uuid,
) -> ApiResult<()> {
    let champion_user_id = roster_repository::upgrade_entry(pool, request_id)
        .await?
        .ok_or_else(|| not_found("Upgrade request not found"))?;
    let entry = get_entry(pool, champion_user_id).await?;
    let target = game_account_service::find(pool, entry.game_account_id, false).await?;
    let Some(alliance_id) = target.and_then(|target| target.alliance_id) else {
        return Err(forbidden("Not authorized to cancel this upgrade request"));
    };
    access_service::guard_rank(pool, alliance_id, user_id, Rank::Officer).await?;
    roster_repository::delete_upgrades(pool, &[request_id]).await?;
    Ok(())
}
