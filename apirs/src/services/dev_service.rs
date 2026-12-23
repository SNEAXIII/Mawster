//! `/dev/*`: test and E2E helpers, mounted in dev only (`dev_controller.py`).

use std::collections::BTreeMap;
use std::fmt::Write as _;

use http::StatusCode;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use sqlx::PgPool;
use uuid::Uuid;
use validator::Validate;

use crate::dto::champion_dto::ChampionLoadRequest;
use crate::enums::game::{AttackPreference, SeasonFormat, SeasonStatus};
use crate::enums::role::Role;
use crate::models::user_model::User;
use crate::repositories::user_repository;
use crate::services::war_service::WarEndRequest;
use crate::services::{
    alliance_service, champion_service, game_account_service, login_generator, roster_service, season_service, war_service,
};
use crate::shared::error::{ApiError, ApiResult, http_error, not_found, unprocessable};

pub const MAX_FIGHTS_PER_WAR: i64 = 150;
pub const MAX_BULK_ROWS: i64 = 1000;

const fn user_role() -> Role {
    Role::User
}
const fn admin_role() -> Role {
    Role::Admin
}
fn default_rarity() -> String {
    "7r3".to_owned()
}
fn default_opponent() -> String {
    "Opp".to_owned()
}
const fn default_true() -> bool {
    true
}
const fn default_tier() -> i32 {
    1
}

#[derive(Debug, Deserialize, Validate)]
pub struct PromoteRequest {
    pub user_id: Uuid,
    #[serde(default = "admin_role")]
    pub role: Role,
}

#[derive(Debug, Deserialize)]
pub struct SetupAllianceSpec {
    pub name: String,
    pub tag: String,
}

#[derive(Debug, Deserialize)]
pub struct SetupChampionSpec {
    pub name: String,
    pub champion_class: String,
    #[serde(default)]
    pub is_ascendable: bool,
    #[serde(default)]
    pub has_prefight: bool,
    #[serde(default)]
    pub alias: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct SetupRosterSpec {
    pub champion: String,
    #[serde(default = "default_rarity")]
    pub rarity: String,
    #[serde(default)]
    pub signature: i32,
    #[serde(default)]
    pub ascension: i32,
    #[serde(default)]
    pub attack_preference: AttackPreference,
}

#[derive(Debug, Deserialize)]
pub struct SetupSeasonSpec {
    pub number: i32,
    #[serde(default = "upcoming")]
    pub status: SeasonStatus,
}

const fn upcoming() -> SeasonStatus {
    SeasonStatus::Upcoming
}

#[derive(Debug, Deserialize, Validate)]
pub struct SetupFightRecordsSpec {
    #[validate(range(min = 1, max = MAX_FIGHTS_PER_WAR))]
    pub count: i64,
    #[serde(default)]
    pub season_number: Option<i32>,
    #[serde(default = "default_tier")]
    pub tier: i32,
}

#[derive(Debug, Deserialize)]
pub struct SetupWarSpec {
    #[serde(default = "default_opponent")]
    pub opponent_name: String,
    #[serde(default)]
    pub end: bool,
    #[serde(default = "default_true")]
    pub win: bool,
    #[serde(default)]
    pub elo_change: Option<i32>,
}

#[derive(Debug, Deserialize, Validate)]
pub struct SetupUserSpec {
    pub discord_token: String,
    #[serde(default = "user_role")]
    pub role: Role,
    #[serde(default)]
    pub game_pseudo: Option<String>,
    #[serde(default)]
    pub create_alliance: Option<SetupAllianceSpec>,
    #[serde(default)]
    pub join_alliance_token: Option<String>,
    #[serde(default)]
    pub battlegroup: Option<i32>,
    #[serde(default)]
    pub champions: Vec<SetupChampionSpec>,
    #[serde(default)]
    pub seasons: Vec<SetupSeasonSpec>,
    #[serde(default)]
    pub roster: Vec<SetupRosterSpec>,
    #[serde(default)]
    pub create_war: Option<SetupWarSpec>,
    #[serde(default)]
    #[validate(nested)]
    pub fight_records: Vec<SetupFightRecordsSpec>,
}

#[derive(Debug, Serialize)]
pub struct SetupUserResult {
    pub access_token: String,
    pub refresh_token: String,
    pub user_id: String,
    pub login: String,
    pub discord_id: Option<String>,
    pub account_id: Option<String>,
    pub alliance_id: Option<String>,
    pub champion_user_ids: BTreeMap<String, String>,
    pub war_id: Option<String>,
}

#[derive(Debug, Deserialize, Validate)]
pub struct BulkFillWarAttackersRequest {
    pub war_id: Uuid,
    pub battlegroup: i32,
    pub game_account_id: Uuid,
    #[validate(range(min = 1, max = MAX_BULK_ROWS))]
    pub count: i64,
}

/// `_empty_all_tables`: DELETE rather than TRUNCATE, FK triggers off for the transaction.
pub async fn empty_all_tables(pool: &PgPool) -> ApiResult<()> {
    let tables: Vec<String> = sqlx::query_scalar(
        "SELECT tablename::text FROM pg_tables WHERE schemaname = 'public' AND tablename <> '_sqlx_migrations'",
    )
    .fetch_all(pool)
    .await?;
    let mut tx = pool.begin().await?;
    sqlx::query("SET LOCAL session_replication_role = replica").execute(&mut *tx).await?;
    for table in tables {
        let quoted = table.replace('"', "\"\"");
        sqlx::query(sqlx::AssertSqlSafe(format!("DELETE FROM \"{quoted}\""))).execute(&mut *tx).await?;
    }
    tx.commit().await?;
    Ok(())
}

pub async fn force_join(pool: &PgPool, game_account_id: Uuid, alliance_id: Uuid) -> ApiResult<Value> {
    // ponytail: no check that the alliance exists — an unknown id is an FK violation (500), as in Python.
    let pseudo: Option<String> =
        sqlx::query_scalar("UPDATE game_account SET alliance_id = $2 WHERE id = $1 RETURNING game_pseudo")
            .bind(game_account_id)
            .bind(alliance_id)
            .fetch_optional(pool)
            .await?;
    let pseudo = pseudo.ok_or_else(|| not_found("Game account not found"))?;
    Ok(json!({
        "message": format!("Game account {pseudo} forced to join alliance {alliance_id}"),
        "game_account_id": game_account_id.to_string(),
    }))
}

pub async fn promote(pool: &PgPool, body: &PromoteRequest) -> ApiResult<Value> {
    if user_repository::find_by_id(pool, body.user_id).await?.is_none() {
        return Err(not_found("User not found"));
    }
    user_repository::set_role(pool, body.user_id, body.role).await?;
    Ok(json!({ "message": format!("User promoted to {}", body.role.as_str()), "user_id": body.user_id.to_string() }))
}

/// `_fake_verify` then `DiscordAuthService.get_or_create_user`: the id is the token's sha256 prefix.
async fn discord_user(pool: &PgPool, token: &str) -> ApiResult<User> {
    if token.is_empty() {
        return Err(http_error(StatusCode::UNAUTHORIZED, "Le token Discord est invalide ou expire."));
    }
    let digest = Sha256::digest(token.as_bytes());
    let discord_id = digest.iter().take(8).fold(String::new(), |mut hex, b| {
        let _ = write!(hex, "{b:02x}");
        hex
    });
    let existing = user_repository::find_by_provider_id(pool, Some(&discord_id), None).await?;
    let user = if let Some(user) = existing {
        if user.deleted_at.is_some() || user.disabled_at.is_some() {
            return Err(ApiError::Detail(
                StatusCode::CONFLICT,
                json!({ "code": "ACCOUNT_UNAVAILABLE", "message": "This account is disabled or deleted." }),
            ));
        }
        user
    } else {
        let login = login_generator::unique_login(pool, &login_generator::random_base()).await?;
        user_repository::insert_with_provider(pool, &login, Some(&discord_id), None, None, Some(1)).await?
    };
    sqlx::query("INSERT INTO login_log (id, user_id, date_connexion, kind) VALUES ($1, $2, now(), 'LOGIN')")
        .bind(Uuid::now_v7())
        .bind(user.id)
        .execute(pool)
        .await?;
    Ok(user_repository::touch_last_login(pool, user.id).await?)
}

async fn load_batch_champions(pool: &PgPool, specs: &[SetupUserSpec]) -> ApiResult<BTreeMap<String, String>> {
    let entries: Vec<ChampionLoadRequest> = specs
        .iter()
        .flat_map(|s| &s.champions)
        .map(|c| ChampionLoadRequest {
            name: c.name.clone(),
            champion_class: c.champion_class.clone(),
            image_url: None,
            is_7_stars_available: None,
            is_ascendable: Some(c.is_ascendable),
            has_prefight: Some(c.has_prefight),
            alias: c.alias.clone(),
        })
        .collect();
    if !entries.is_empty() {
        champion_service::load(pool, &entries).await?;
    }
    let mut names: Vec<String> = entries.into_iter().map(|c| c.name).collect();
    names.extend(specs.iter().flat_map(|s| s.roster.iter().map(|r| r.champion.clone())));
    if names.is_empty() {
        return Ok(BTreeMap::new());
    }
    let rows: Vec<(String, Uuid)> = sqlx::query_as("SELECT name, id FROM champion WHERE name = ANY($1)")
        .bind(&names)
        .fetch_all(pool)
        .await?;
    Ok(rows.into_iter().map(|(name, id)| (name, id.to_string())).collect())
}

async fn create_batch_seasons(pool: &PgPool, specs: &[SetupUserSpec]) -> ApiResult<BTreeMap<String, String>> {
    let mut created = BTreeMap::new();
    for entry in specs.iter().flat_map(|s| &s.seasons) {
        let season = season_service::create(pool, entry.number, SeasonFormat::Regular).await?;
        match entry.status {
            SeasonStatus::Active => {
                season_service::open(pool, season.id).await?;
            }
            SeasonStatus::Ended => {
                season_service::close(pool, season.id).await?;
            }
            SeasonStatus::Upcoming => {}
        }
        created.insert(entry.number.to_string(), season.id.to_string());
    }
    Ok(created)
}

/// Python reads `acc` unbound when a spec needs an account it did not ask for: a NameError, so a 500.
fn missing_account() -> ApiError {
    // ponytail: Python crashes (500) on create_alliance / join / battlegroup without game_pseudo.
    ApiError::Internal(anyhow::anyhow!("batch-setup spec uses an account it did not create"))
}

pub async fn batch_setup(pool: &PgPool, jwt: &crate::auth::jwt::JwtCodec, specs: &[SetupUserSpec]) -> ApiResult<Value> {
    let champion_ids = load_batch_champions(pool, specs).await?;
    let season_ids = create_batch_seasons(pool, specs).await?;
    let mut results: BTreeMap<String, SetupUserResult> = BTreeMap::new();

    for spec in specs {
        let mut user = discord_user(pool, &spec.discord_token).await?;
        if spec.role != user.role {
            user = user_repository::set_role(pool, user.id, spec.role).await?;
        }
        let access_token = jwt.access_token(user.id, user.role)?;
        let refresh_token = jwt.refresh_token(user.id)?;

        let account = match spec.game_pseudo.as_deref().filter(|p| !p.is_empty()) {
            Some(pseudo) => Some(game_account_service::create(pool, user.id, pseudo, true).await?.id),
            None => None,
        };

        let mut alliance_id: Option<Uuid> = None;
        if let Some(create) = &spec.create_alliance {
            let owner = account.ok_or_else(missing_account)?;
            alliance_id = Some(alliance_service::create(pool, &create.name, &create.tag, owner, user.id).await?.public.id);
        } else if let Some(token) = &spec.join_alliance_token
            && let Some(target) = results.get(token).and_then(|r| r.alliance_id.as_deref())
        {
            let acc = account.ok_or_else(missing_account)?;
            let target = Uuid::parse_str(target).map_err(anyhow::Error::from)?;
            sqlx::query("UPDATE game_account SET alliance_id = $2 WHERE id = $1").bind(acc).bind(target).execute(pool).await?;
            alliance_id = Some(target);
        }

        if let (Some(group), Some(alliance)) = (spec.battlegroup, alliance_id) {
            let acc = account.ok_or_else(missing_account)?;
            alliance_service::set_member_group(pool, alliance, acc, Some(group)).await?;
        }

        let mut champion_user_ids = BTreeMap::new();
        if let Some(acc) = account {
            for entry in &spec.roster {
                let Some(champion_id) = champion_ids.get(&entry.champion) else {
                    return Err(unprocessable(format!("Roster references an unknown champion: {}", entry.champion)));
                };
                let champion_id = Uuid::parse_str(champion_id).map_err(anyhow::Error::from)?;
                let created = roster_service::create(
                    pool, acc, champion_id, &entry.rarity, entry.signature, entry.attack_preference, entry.ascension,
                )
                .await?;
                champion_user_ids.insert(entry.champion.clone(), created.id.to_string());
            }
        }

        let war_id = match (&spec.create_war, alliance_id, account) {
            (Some(war), Some(alliance), Some(acc)) => Some(create_batch_war(pool, war, alliance, acc).await?.to_string()),
            _ => None,
        };

        if let (Some(alliance), Some(acc)) = (alliance_id, account) {
            for records in &spec.fight_records {
                let season_id = records
                    .season_number
                    .and_then(|n| season_ids.get(&n.to_string()))
                    .map(|id| Uuid::parse_str(id))
                    .transpose()
                    .map_err(anyhow::Error::from)?;
                let war = Uuid::now_v7();
                sqlx::query(
                    "INSERT INTO war (id, created_at, alliance_id, season_id, opponent_name, status, created_by_id, tier, snapshotted_at) \
                     VALUES ($1, now(), $2, $3, 'Seeded fights', 'ENDED', $4, $5, now())",
                )
                .bind(war).bind(alliance).bind(season_id).bind(acc).bind(records.tier)
                .execute(pool)
                .await?;
                insert_fight_records(pool, war, acc, records.count).await?;
            }
        }

        results.insert(
            spec.discord_token.clone(),
            SetupUserResult {
                access_token,
                refresh_token,
                user_id: user.id.to_string(),
                login: user.login,
                discord_id: user.discord_id,
                account_id: account.map(|a| a.to_string()),
                alliance_id: alliance_id.map(|a| a.to_string()),
                champion_user_ids,
                war_id,
            },
        );
    }
    Ok(json!({ "users": results, "champions": champion_ids, "seasons": season_ids }))
}

async fn create_batch_war(pool: &PgPool, spec: &SetupWarSpec, alliance_id: Uuid, account: Uuid) -> ApiResult<Uuid> {
    let war = war_service::create(pool, alliance_id, &spec.opponent_name, account, &[]).await?;
    let id = war
        .get("id")
        .and_then(Value::as_str)
        .and_then(|id| Uuid::parse_str(id).ok())
        .ok_or_else(|| anyhow::anyhow!("war response without an id"))?;
    if spec.end {
        let body = WarEndRequest { opponent_deaths: None, win: spec.win, elo_change: spec.elo_change };
        war_service::end(pool, id, alliance_id, &body).await?;
    }
    Ok(id)
}

async fn first_champions(pool: &PgPool, limit: i64) -> sqlx::Result<Vec<Uuid>> {
    sqlx::query_scalar("SELECT id FROM champion ORDER BY ctid LIMIT $1").bind(limit).fetch_all(pool).await
}

async fn insert_attacker(tx: &mut sqlx::PgConnection, game_account_id: Uuid, champion_id: Uuid) -> sqlx::Result<Uuid> {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO champion_user (id, game_account_id, champion_id, stars, rank, signature, ascension, attack_preference) \
         VALUES ($1, $2, $3, 7, 3, 0, 0, 'NEUTRAL')",
    )
    .bind(id).bind(game_account_id).bind(champion_id)
    .execute(tx)
    .await?;
    Ok(id)
}

const PLACEMENT_INSERT: &str = "INSERT INTO war_defense_placement (id, created_at, war_id, battlegroup, node_number, champion_id, \
    stars, rank, ascension, attacker_champion_user_id, ko_count, assist_ko_count, has_defense_boost, has_power_boost, \
    has_specials_boost, is_planning_error, fight_status) \
    VALUES ($1, now(), $2, $3, $4, $5, 7, 3, 0, $6, $7, 0, false, false, false, false, 'PENDING')";

/// `_insert_fight_records`: N fought placements alternating two champions, and their records.
async fn insert_fight_records(pool: &PgPool, war_id: Uuid, game_account_id: Uuid, count: i64) -> ApiResult<()> {
    let champions = first_champions(pool, 2).await?;
    let [first, second] = champions[..] else {
        return Err(not_found("Need at least 2 champions"));
    };
    let mut tx = pool.begin().await?;
    let attackers = [insert_attacker(&mut tx, game_account_id, first).await?, insert_attacker(&mut tx, game_account_id, second).await?];
    for index in 0..count.min(MAX_FIGHTS_PER_WAR) {
        let (attacker, defender) = if index % 2 == 0 { (attackers[0], second) } else { (attackers[1], first) };
        let placement = Uuid::now_v7();
        sqlx::query(PLACEMENT_INSERT)
            .bind(placement).bind(war_id)
            .bind(i32::try_from(index / 50 + 1).unwrap_or(i32::MAX))
            .bind(i32::try_from(index % 50 + 1).unwrap_or(i32::MAX))
            .bind(defender).bind(attacker)
            .bind(i32::try_from((index + 1) % 4).unwrap_or(0))
            .execute(&mut *tx)
            .await?;
        sqlx::query("INSERT INTO war_fight_record (id, created_at, war_defense_placement_id, rank, ascension) VALUES ($1, now(), $2, 3, 0)")
            .bind(Uuid::now_v7()).bind(placement)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok(())
}

/// `bulk_fill_war_attackers`: a fresh dummy attacker on nodes 1..=count, bypassing the war rules.
pub async fn bulk_fill_war_attackers(pool: &PgPool, body: &BulkFillWarAttackersRequest) -> ApiResult<Value> {
    let champion = first_champions(pool, 1).await?.into_iter().next().ok_or_else(|| not_found("No champion found"))?;
    let rows = body.count.min(MAX_BULK_ROWS);
    let mut tx = pool.begin().await?;
    for node in 1..=rows {
        let node = i32::try_from(node).unwrap_or(i32::MAX);
        let attacker = insert_attacker(&mut tx, body.game_account_id, champion).await?;
        let updated = sqlx::query(
            "UPDATE war_defense_placement SET attacker_champion_user_id = $4 WHERE id = \
             (SELECT id FROM war_defense_placement WHERE war_id = $1 AND battlegroup = $2 AND node_number = $3 ORDER BY ctid LIMIT 1)",
        )
        .bind(body.war_id).bind(body.battlegroup).bind(node).bind(attacker)
        .execute(&mut *tx)
        .await?;
        if updated.rows_affected() == 0 {
            sqlx::query(PLACEMENT_INSERT)
                .bind(Uuid::now_v7()).bind(body.war_id).bind(body.battlegroup).bind(node)
                .bind(champion).bind(attacker).bind(0)
                .execute(&mut *tx)
                .await?;
        }
    }
    tx.commit().await?;
    Ok(json!({ "assigned": rows }))
}

pub async fn create_mastery(pool: &PgPool, name: &str, max_value: i32, order: i32) -> sqlx::Result<Value> {
    let id = Uuid::now_v7();
    sqlx::query(r#"INSERT INTO mastery (id, name, max_value, "order") VALUES ($1, $2, $3, $4)"#)
        .bind(id).bind(name).bind(max_value).bind(order)
        .execute(pool)
        .await?;
    Ok(json!({ "id": id.to_string(), "name": name, "max_value": max_value, "order": order }))
}

/// `GET /dev/users`, heap order like Python's bare `select(User)`.
pub async fn list_users(pool: &PgPool) -> sqlx::Result<Vec<Value>> {
    let rows: Vec<(Uuid, String, Option<String>, Role)> =
        sqlx::query_as(r#"SELECT id, login, email_hash, role FROM "user" ORDER BY ctid"#).fetch_all(pool).await?;
    Ok(rows
        .into_iter()
        .map(|(id, login, email_hash, role)| json!({ "id": id, "login": login, "email_hash": email_hash, "role": role }))
        .collect())
}

/// Owner of the first account with this pseudo, deleted ones included (Python's bare `select`).
pub async fn owner_of_pseudo(pool: &PgPool, pseudo: &str) -> sqlx::Result<Option<Uuid>> {
    sqlx::query_scalar("SELECT user_id FROM game_account WHERE game_pseudo = $1 ORDER BY ctid LIMIT 1")
        .bind(pseudo)
        .fetch_optional(pool)
        .await
}
