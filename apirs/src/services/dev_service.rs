//! `/dev/*`: test and E2E helpers, mounted in dev only (`dev_controller.py`).

use std::collections::BTreeMap;
use std::fmt::Write as _;

use http::StatusCode;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sha2::{Digest, Sha256};
use sqlx::PgPool;
use uuid::Uuid;
use validator::Validate;

use crate::auth::jwt::JwtCodec;
use crate::config::Config;
use crate::dto::champion_dto::ChampionLoadRequest;
use crate::enums::game::{AttackPreference, LoginEventKind, SeasonFormat, SeasonStatus};
use crate::enums::role::Role;
use crate::models::user_model::User;
use crate::repositories::{dev_repository, user_repository};
use crate::services::war_service::WarEndRequest;
use crate::services::{
    alliance_service, champion_service, game_account_service, login_generator, roster_service,
    season_service, user_service, war_service,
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

#[derive(Debug, Deserialize, Validate, utoipa::ToSchema)]
pub struct PromoteRequest {
    pub user_id: Uuid,
    #[serde(default = "admin_role")]
    pub role: Role,
}

#[derive(Debug, Deserialize, utoipa::ToSchema)]
pub struct SetupAllianceSpec {
    pub name: String,
    pub tag: String,
}

#[derive(Debug, Deserialize, utoipa::ToSchema)]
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

#[derive(Debug, Deserialize, utoipa::ToSchema)]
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

#[derive(Debug, Deserialize, utoipa::ToSchema)]
pub struct SetupSeasonSpec {
    pub number: i32,
    #[serde(default = "upcoming")]
    pub status: SeasonStatus,
}

const fn upcoming() -> SeasonStatus {
    SeasonStatus::Upcoming
}

#[derive(Debug, Deserialize, Validate, utoipa::ToSchema)]
pub struct SetupFightRecordsSpec {
    #[validate(range(min = 1, max = MAX_FIGHTS_PER_WAR))]
    pub count: i64,
    #[serde(default)]
    pub season_number: Option<i32>,
    #[serde(default = "default_tier")]
    pub tier: i32,
}

#[derive(Debug, Deserialize, utoipa::ToSchema)]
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

#[derive(Debug, Deserialize, Validate, utoipa::ToSchema)]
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

#[derive(Debug, Serialize, utoipa::ToSchema)]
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

#[derive(Debug, Deserialize, Validate, utoipa::ToSchema)]
pub struct BulkFillWarAttackersRequest {
    pub war_id: Uuid,
    pub battlegroup: i32,
    pub game_account_id: Uuid,
    #[validate(range(min = 1, max = MAX_BULK_ROWS))]
    pub count: i64,
}

/// `_empty_all_tables`: DELETE rather than TRUNCATE, FK triggers off for the transaction.
pub async fn empty_all_tables(pool: &PgPool) -> ApiResult<()> {
    let tables = dev_repository::public_tables(pool).await?;
    let mut transaction = pool.begin().await?;
    dev_repository::delete_all_rows(&mut transaction, &tables).await?;
    transaction.commit().await?;
    Ok(())
}

/// `{"message", "game_account_id"}` or `{"message", "user_id"}`: a dev action and the row it touched.
#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct DevActionResponse {
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub game_account_id: Option<Uuid>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub user_id: Option<Uuid>,
}

pub async fn force_join(
    pool: &PgPool,
    game_account_id: Uuid,
    alliance_id: Uuid,
) -> ApiResult<DevActionResponse> {
    // ponytail: no check that the alliance exists — an unknown id is an FK violation (500), as in Python.
    let pseudo = dev_repository::force_alliance(pool, game_account_id, alliance_id).await?;
    let pseudo = pseudo.ok_or_else(|| not_found("Game account not found"))?;
    Ok(DevActionResponse {
        message: format!("Game account {pseudo} forced to join alliance {alliance_id}"),
        game_account_id: Some(game_account_id),
        user_id: None,
    })
}

pub async fn promote(pool: &PgPool, body: &PromoteRequest) -> ApiResult<DevActionResponse> {
    if user_repository::find_by_id(pool, body.user_id)
        .await?
        .is_none()
    {
        return Err(not_found("User not found"));
    }
    user_repository::set_role(pool, body.user_id, body.role).await?;
    Ok(DevActionResponse {
        message: format!("User promoted to {}", body.role.as_str()),
        game_account_id: None,
        user_id: Some(body.user_id),
    })
}

/// `_fake_verify` then `DiscordAuthService.get_or_create_user`: the id is the token's sha256 prefix.
async fn discord_user(pool: &PgPool, token: &str) -> ApiResult<User> {
    if token.is_empty() {
        return Err(http_error(
            StatusCode::UNAUTHORIZED,
            "Le token Discord est invalide ou expire.",
        ));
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
        user_repository::insert_with_provider(pool, &login, Some(&discord_id), None, None, Some(1))
            .await?
    };
    user_repository::log_login(pool, user.id, LoginEventKind::Login).await?;
    Ok(user_repository::touch_last_login(pool, user.id).await?)
}

async fn load_batch_champions(
    pool: &PgPool,
    specs: &[SetupUserSpec],
) -> ApiResult<BTreeMap<String, String>> {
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
    names.extend(
        specs
            .iter()
            .flat_map(|s| s.roster.iter().map(|r| r.champion.clone())),
    );
    if names.is_empty() {
        return Ok(BTreeMap::new());
    }
    let rows = dev_repository::champion_ids_by_name(pool, &names).await?;
    Ok(rows
        .into_iter()
        .map(|c| (c.name, c.id.to_string()))
        .collect())
}

async fn create_batch_seasons(
    pool: &PgPool,
    specs: &[SetupUserSpec],
) -> ApiResult<BTreeMap<String, String>> {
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
    ApiError::Internal(anyhow::anyhow!(
        "batch-setup spec uses an account it did not create"
    ))
}

#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct BatchSetupResponse {
    /// Keyed by each spec's `discord_token`.
    pub users: BTreeMap<String, SetupUserResult>,
    /// Champion name → id.
    pub champions: BTreeMap<String, String>,
    /// Season number → id.
    pub seasons: BTreeMap<String, String>,
}

pub async fn batch_setup(
    pool: &PgPool,
    jwt: &JwtCodec,
    specs: &[SetupUserSpec],
) -> ApiResult<BatchSetupResponse> {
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
            Some(pseudo) => Some(
                game_account_service::create(pool, user.id, pseudo, true)
                    .await?
                    .id,
            ),
            None => None,
        };

        let mut alliance_id: Option<Uuid> = None;
        if let Some(create) = &spec.create_alliance {
            let owner = account.ok_or_else(missing_account)?;
            alliance_id = Some(
                alliance_service::create(pool, &create.name, &create.tag, owner, user.id)
                    .await?
                    .public
                    .id,
            );
        } else if let Some(token) = &spec.join_alliance_token
            && let Some(target) = results.get(token).and_then(|r| r.alliance_id.as_deref())
        {
            let acc = account.ok_or_else(missing_account)?;
            let target = Uuid::parse_str(target).map_err(anyhow::Error::from)?;
            dev_repository::force_alliance(pool, acc, target).await?;
            alliance_id = Some(target);
        }

        if let (Some(group), Some(alliance)) = (spec.battlegroup, alliance_id) {
            let acc = account.ok_or_else(missing_account)?;
            alliance_service::set_member_group(pool, alliance, acc, Some(group)).await?;
        }

        let champion_user_ids = match account {
            Some(account) => {
                create_batch_roster(pool, account, &spec.roster, &champion_ids).await?
            }
            None => BTreeMap::new(),
        };

        let war_id = match (&spec.create_war, alliance_id, account) {
            (Some(war), Some(alliance), Some(acc)) => Some(
                create_batch_war(pool, war, alliance, acc)
                    .await?
                    .to_string(),
            ),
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
                dev_repository::insert_seeded_war(
                    pool,
                    war,
                    alliance,
                    season_id,
                    acc,
                    records.tier,
                )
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
    Ok(BatchSetupResponse {
        users: results,
        champions: champion_ids,
        seasons: season_ids,
    })
}

/// Champion name → id of its new roster entry.
async fn create_batch_roster(
    pool: &PgPool,
    account: Uuid,
    roster: &[SetupRosterSpec],
    champion_ids: &BTreeMap<String, String>,
) -> ApiResult<BTreeMap<String, String>> {
    let mut entry_ids = BTreeMap::new();
    for entry in roster {
        let Some(champion_id) = champion_ids.get(&entry.champion) else {
            return Err(unprocessable(format!(
                "Roster references an unknown champion: {}",
                entry.champion
            )));
        };
        let champion_id = Uuid::parse_str(champion_id).map_err(anyhow::Error::from)?;
        let created = roster_service::create(
            pool,
            account,
            champion_id,
            &entry.rarity,
            entry.signature,
            entry.attack_preference,
            entry.ascension,
        )
        .await?;
        entry_ids.insert(entry.champion.clone(), created.id.to_string());
    }
    Ok(entry_ids)
}

async fn create_batch_war(
    pool: &PgPool,
    spec: &SetupWarSpec,
    alliance_id: Uuid,
    account: Uuid,
) -> ApiResult<Uuid> {
    let id = war_service::create(pool, alliance_id, &spec.opponent_name, account, &[])
        .await?
        .id;
    if spec.end {
        let body = WarEndRequest {
            opponent_deaths: None,
            win: spec.win,
            elo_change: spec.elo_change,
        };
        war_service::end(pool, id, alliance_id, &body).await?;
    }
    Ok(id)
}

/// `_insert_fight_records`: N fought placements alternating two champions, and their records.
async fn insert_fight_records(
    pool: &PgPool,
    war_id: Uuid,
    game_account_id: Uuid,
    count: i64,
) -> ApiResult<()> {
    let champions = dev_repository::first_champions(pool, 2).await?;
    let [first, second] = champions[..] else {
        return Err(not_found("Need at least 2 champions"));
    };
    let mut transaction = pool.begin().await?;
    let attackers = [
        dev_repository::insert_attacker(&mut transaction, game_account_id, first).await?,
        dev_repository::insert_attacker(&mut transaction, game_account_id, second).await?,
    ];
    for index in 0..count.min(MAX_FIGHTS_PER_WAR) {
        let index = i32::try_from(index).unwrap_or(i32::MAX);
        let position = (index / 50 + 1, index % 50 + 1);
        let ko_count = (index + 1) % 4;
        let (attacker, defender) = if index % 2 == 0 {
            (attackers[0], second)
        } else {
            (attackers[1], first)
        };
        let placement = Uuid::now_v7();
        dev_repository::insert_placement(
            &mut *transaction,
            placement,
            war_id,
            position,
            defender,
            attacker,
            ko_count,
        )
        .await?;
        dev_repository::insert_fight_record(&mut *transaction, placement).await?;
    }
    transaction.commit().await?;
    Ok(())
}

/// `bulk_fill_war_attackers`: a fresh dummy attacker on nodes 1..=count, bypassing the war rules.
#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct BulkFillResponse {
    pub assigned: i64,
}

pub async fn bulk_fill_war_attackers(
    pool: &PgPool,
    body: &BulkFillWarAttackersRequest,
) -> ApiResult<BulkFillResponse> {
    let champion = dev_repository::first_champions(pool, 1)
        .await?
        .into_iter()
        .next()
        .ok_or_else(|| not_found("No champion found"))?;
    let rows = body.count.min(MAX_BULK_ROWS);
    let mut transaction = pool.begin().await?;
    for node in 1..=rows {
        let node = i32::try_from(node).unwrap_or(i32::MAX);
        let attacker =
            dev_repository::insert_attacker(&mut transaction, body.game_account_id, champion)
                .await?;
        let updated = dev_repository::set_node_attacker(
            &mut *transaction,
            body.war_id,
            body.battlegroup,
            node,
            attacker,
        )
        .await?;
        if !updated {
            let position = (body.battlegroup, node);
            dev_repository::insert_placement(
                &mut *transaction,
                Uuid::now_v7(),
                body.war_id,
                position,
                champion,
                attacker,
                0,
            )
            .await?;
        }
    }
    transaction.commit().await?;
    Ok(BulkFillResponse { assigned: rows })
}

#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct DevMasteryResponse {
    pub id: Uuid,
    pub name: String,
    pub max_value: i32,
    pub order: i32,
}

pub async fn create_mastery(
    pool: &PgPool,
    name: &str,
    max_value: i32,
    order: i32,
) -> sqlx::Result<DevMasteryResponse> {
    let id = Uuid::now_v7();
    dev_repository::insert_mastery(pool, id, name, max_value, order).await?;
    Ok(DevMasteryResponse {
        id,
        name: name.to_owned(),
        max_value,
        order,
    })
}

pub use crate::dto::dev_dto::DevUserResponse;

/// `GET /dev/users`, heap order like Python's bare `select(User)`.
pub async fn list_users(pool: &PgPool) -> sqlx::Result<Vec<DevUserResponse>> {
    dev_repository::users(pool).await
}

// ─── Sign-in shortcuts ────────────────────────────────────────

#[derive(Debug, Serialize, utoipa::ToSchema)]
#[schema(as = LoginResponse)]
pub struct DevLoginResponse {
    pub token_type: &'static str,
    pub access_token: String,
    pub refresh_token: String,
}

pub fn tokens(jwt: &JwtCodec, user: &User) -> ApiResult<DevLoginResponse> {
    Ok(DevLoginResponse {
        token_type: "bearer",
        access_token: jwt.access_token(user.id, user.role)?,
        refresh_token: jwt.refresh_token(user.id)?,
    })
}

/// Python's `decode_jwt` takes either token type: it only needs the `user_id`.
pub async fn session_user(pool: &PgPool, jwt: &JwtCodec, token: &str) -> ApiResult<User> {
    let user_id = match jwt.decode_access(token) {
        Ok(claims) => claims.sub,
        Err(_) => jwt.decode_refresh(token)?.sub,
    };
    Ok(user_service::load_active(pool, user_id).await?)
}

/// `/dev/token`: the owner of a game pseudo, else the user with that login.
pub async fn user_for_username(pool: &PgPool, username: &str) -> ApiResult<User> {
    match dev_repository::owner_of_pseudo(pool, username).await? {
        Some(owner) => Ok(user_service::load_active(pool, owner).await?),
        // ponytail: a user found by login skips the validity check a pseudo goes through, as in Python.
        None => user_repository::find_by_login(pool, username)
            .await?
            .ok_or_else(|| not_found("No game account or user found")),
    }
}

pub async fn user_for_pseudo(pool: &PgPool, pseudo: &str) -> ApiResult<User> {
    let owner = dev_repository::owner_of_pseudo(pool, pseudo)
        .await?
        .ok_or_else(|| not_found("Game account not found"))?;
    Ok(user_service::load_active(pool, owner).await?)
}

// ─── Environment and log markers ──────────────────────────────

#[derive(Debug, Serialize, utoipa::ToSchema)]
#[schema(as = EnvInfo)]
pub struct EnvInfoResponse {
    pub mode: String,
    pub api_port: u16,
    pub db_host: String,
    pub db_port: u16,
    pub db_name: String,
    pub db_user: String,
}

/// Where this API runs and which database it talks to (never the password).
pub fn env_info(config: &Config) -> ApiResult<EnvInfoResponse> {
    let db: sqlx::postgres::PgConnectOptions =
        config.database_url.parse().map_err(anyhow::Error::from)?;
    Ok(EnvInfoResponse {
        mode: std::env::var("MODE").unwrap_or_else(|_| "dev".to_owned()),
        api_port: config.bind_addr.port(),
        db_host: db.get_host().to_owned(),
        db_port: db.get_port(),
        db_name: db.get_database().unwrap_or_default().to_owned(),
        db_user: db.get_username().to_owned(),
    })
}

const MAX_LOG_TITLE: usize = 200;

#[derive(Debug, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum MarkerEvent {
    Start,
    End,
}

/// Collapse whitespace runs, drop C0/DEL/C1 control characters, cap the length.
fn printable_title(title: &str) -> String {
    let collapsed = title.split_whitespace().collect::<Vec<_>>().join(" ");
    collapsed
        .chars()
        .filter(|c| !matches!(u32::from(*c), 0..=31 | 127..=159))
        .take(MAX_LOG_TITLE)
        .collect()
}

/// A test start or end line in the server log, so a run's log can be cut per test.
pub fn log_marker(event: &MarkerEvent, title: &str, passed: Option<bool>) {
    let title = printable_title(title);
    match event {
        MarkerEvent::Start => tracing::info!("===TEST_START=== {title}"),
        MarkerEvent::End => {
            let state = if passed == Some(true) { "PASS" } else { "FAIL" };
            tracing::info!("===TEST_END=== {title} {state}");
        }
    }
}
