//! SQL of rosters (champion users) and upgrade requests.

use sqlx::{PgConnection, PgExecutor};
use uuid::Uuid;

use crate::dto::champion_user_dto::UpgradeRequestResponse;
use crate::enums::game::AttackPreference;
use crate::models::champion_model::Champion;
use crate::models::champion_user_model::ChampionUser;

pub async fn find(executor: impl PgExecutor<'_>, id: Uuid) -> sqlx::Result<Option<ChampionUser>> {
    sqlx::query_as!(
        ChampionUser,
        r"
        SELECT
            cu.id,
            cu.game_account_id,
            cu.champion_id,
            cu.stars,
            cu.rank,
            cu.signature,
            cu.ascension,
            cu.attack_preference
        FROM champion_user cu
        WHERE cu.id = $1
        ",
        id
    )
    .fetch_optional(executor)
    .await
}

pub struct SagaRole {
    pub champion_id: Uuid,
    pub is_saga_attacker: bool,
    pub is_saga_defender: bool,
}

pub async fn current_saga_roles(executor: impl PgExecutor<'_>) -> sqlx::Result<Vec<SagaRole>> {
    sqlx::query_as!(
        SagaRole,
        r"
        SELECT
            r.champion_id,
            r.is_saga_attacker,
            r.is_saga_defender
        FROM champion_saga_role r
        WHERE r.season_id = (
            SELECT id FROM season
            WHERE status <> 'ENDED' LIMIT 1
        )
        "
    )
    .fetch_all(executor)
    .await
}

/// What a player states about one roster entry.
pub struct RosterFields {
    pub rank: i32,
    pub signature: i32,
    pub attack_preference: AttackPreference,
    pub ascension: i32,
}

/// One entry per champion and star level: update the given one, else insert.
pub async fn merge(
    transaction: &mut PgConnection,
    existing: Option<Uuid>,
    game_account_id: Uuid,
    champion_id: Uuid,
    stars: i32,
    fields: &RosterFields,
) -> sqlx::Result<ChampionUser> {
    if let Some(id) = existing {
        return sqlx::query_as!(
            ChampionUser,
            r"
            UPDATE champion_user cu SET
                rank = $2, signature = $3, attack_preference = $4, ascension = $5
            WHERE cu.id = $1 RETURNING
                cu.id,
                cu.game_account_id,
                cu.champion_id,
                cu.stars,
                cu.rank,
                cu.signature,
                cu.ascension,
                cu.attack_preference
            ",
            id,
            fields.rank,
            fields.signature,
            fields.attack_preference,
            fields.ascension
        )
        .fetch_one(&mut *transaction)
        .await;
    }
    sqlx::query_as!(
        ChampionUser,
        r"
        INSERT INTO
            champion_user AS cu (
                id,
                game_account_id,
                champion_id,
                stars,
                rank,
                signature,
                attack_preference,
                ascension
            )
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8) RETURNING
            cu.id,
            cu.game_account_id,
            cu.champion_id,
            cu.stars,
            cu.rank,
            cu.signature,
            cu.ascension,
            cu.attack_preference
        ",
        Uuid::now_v7(),
        game_account_id,
        champion_id,
        stars,
        fields.rank,
        fields.signature,
        fields.attack_preference,
        fields.ascension
    )
    .fetch_one(&mut *transaction)
    .await
}

/// Deleted accounts included.
pub async fn account_exists(
    executor: impl PgExecutor<'_>,
    game_account_id: Uuid,
) -> sqlx::Result<bool> {
    sqlx::query_scalar!(
        r#"
        SELECT EXISTS(
            SELECT 1 FROM game_account
            WHERE id = $1
        ) AS "value!"
        "#,
        game_account_id
    )
    .fetch_one(executor)
    .await
}

/// The account's entry for this champion at this star level.
pub async fn entry_at_stars(
    executor: impl PgExecutor<'_>,
    game_account_id: Uuid,
    champion_id: Uuid,
    stars: i32,
) -> sqlx::Result<Option<Uuid>> {
    sqlx::query_scalar!(
        r"
        SELECT id
        FROM champion_user
        WHERE game_account_id = $1 AND champion_id = $2 AND stars = $3
        ORDER BY ctid
        LIMIT 1
        ",
        game_account_id,
        champion_id,
        stars
    )
    .fetch_optional(executor)
    .await
}

pub async fn champions_by_lower_name(
    executor: impl PgExecutor<'_>,
    names: &[String],
) -> sqlx::Result<Vec<Champion>> {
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
        WHERE lower(c.name) = any($1)
        ",
        names
    )
    .fetch_all(executor)
    .await
}

pub struct AccountEntry {
    pub id: Uuid,
    pub champion_id: Uuid,
    pub stars: i32,
}

pub async fn entries_of_account(
    executor: impl PgExecutor<'_>,
    game_account_id: Uuid,
) -> sqlx::Result<Vec<AccountEntry>> {
    sqlx::query_as!(
        AccountEntry,
        r"
        SELECT
            id,
            champion_id,
            stars
        FROM champion_user
        WHERE game_account_id = $1
        ORDER BY ctid
        ",
        game_account_id
    )
    .fetch_all(executor)
    .await
}

/// Entries with their champion, by entry ids or by game account ids.
pub async fn with_champions(
    executor: impl PgExecutor<'_>,
    by_account: bool,
    ids: &[Uuid],
) -> sqlx::Result<Vec<(ChampionUser, Champion)>> {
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
            c.name,
            c.champion_class,
            c.image_url,
            c.is_7_stars_available,
            c.is_ascendable,
            c.has_prefight,
            c.alias
        FROM champion_user cu
        JOIN champion c ON c.id = cu.champion_id
        WHERE (NOT $2 AND cu.id = ANY($1)) OR ($2 AND cu.game_account_id = ANY($1))
        ORDER BY cu.ctid
        ",
        ids,
        by_account
    )
    .fetch_all(executor)
    .await?;
    Ok(rows
        .into_iter()
        .map(|r| {
            let champion = Champion {
                id: r.champion_id,
                name: r.name,
                champion_class: r.champion_class,
                image_url: r.image_url,
                is_7_stars_available: r.is_7_stars_available,
                is_ascendable: r.is_ascendable,
                has_prefight: r.has_prefight,
                alias: r.alias,
            };
            let entry = ChampionUser {
                id: r.id,
                game_account_id: r.game_account_id,
                champion_id: r.champion_id,
                stars: r.stars,
                rank: r.rank,
                signature: r.signature,
                ascension: r.ascension,
                attack_preference: r.attack_preference,
            };
            (entry, champion)
        })
        .collect())
}

pub async fn set_attack_preference(
    executor: impl PgExecutor<'_>,
    id: Uuid,
    value: AttackPreference,
) -> sqlx::Result<ChampionUser> {
    sqlx::query_as!(
        ChampionUser,
        r"
        UPDATE champion_user cu SET attack_preference = $2
        WHERE cu.id = $1 RETURNING
            cu.id,
            cu.game_account_id,
            cu.champion_id,
            cu.stars,
            cu.rank,
            cu.signature,
            cu.ascension,
            cu.attack_preference
        ",
        id,
        value
    )
    .fetch_one(executor)
    .await
}

pub async fn set_rarity_signature(
    executor: impl PgExecutor<'_>,
    id: Uuid,
    stars: i32,
    rank: i32,
    signature: i32,
) -> sqlx::Result<ChampionUser> {
    sqlx::query_as!(
        ChampionUser,
        r"
        UPDATE champion_user cu SET stars = $2, rank = $3, signature = $4
        WHERE cu.id = $1 RETURNING
            cu.id,
            cu.game_account_id,
            cu.champion_id,
            cu.stars,
            cu.rank,
            cu.signature,
            cu.ascension,
            cu.attack_preference
        ",
        id,
        stars,
        rank,
        signature
    )
    .fetch_one(executor)
    .await
}

/// Defense plan nodes keep the champion; only its player leaves.
pub async fn release_from_defense_plans(
    executor: impl PgExecutor<'_>,
    id: Uuid,
) -> sqlx::Result<()> {
    sqlx::query!(
        r"
        UPDATE defense_plan_node SET champion_user_id = NULL
        WHERE champion_user_id = $1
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
        DELETE FROM champion_user
        WHERE id = $1
        ",
        id
    )
    .execute(executor)
    .await?;
    Ok(())
}

pub async fn set_rank(
    executor: impl PgExecutor<'_>,
    id: Uuid,
    rank: i32,
) -> sqlx::Result<ChampionUser> {
    sqlx::query_as!(
        ChampionUser,
        r"
        UPDATE champion_user cu SET rank = $2
        WHERE cu.id = $1 RETURNING
            cu.id,
            cu.game_account_id,
            cu.champion_id,
            cu.stars,
            cu.rank,
            cu.signature,
            cu.ascension,
            cu.attack_preference
        ",
        id,
        rank
    )
    .fetch_one(executor)
    .await
}

pub async fn ascend(executor: impl PgExecutor<'_>, id: Uuid) -> sqlx::Result<ChampionUser> {
    sqlx::query_as!(
        ChampionUser,
        r"
        UPDATE champion_user cu SET ascension = ascension + 1
        WHERE cu.id = $1 RETURNING
            cu.id,
            cu.game_account_id,
            cu.champion_id,
            cu.stars,
            cu.rank,
            cu.signature,
            cu.ascension,
            cu.attack_preference
        ",
        id
    )
    .fetch_one(executor)
    .await
}

/// Mark pending upgrade requests done once their entry reached the target.
pub async fn complete_reached_upgrades(
    executor: impl PgExecutor<'_>,
    ids: &[Uuid],
) -> sqlx::Result<()> {
    sqlx::query!(
        r"
        UPDATE requested_upgrade r SET done_at = now()
        FROM champion_user cu
        WHERE
            cu.id = r.champion_user_id
            AND cu.id = any($1)
            AND r.done_at IS NULL
            AND (
                r.requested_stars < cu.stars
                OR (r.requested_stars = cu.stars AND r.requested_rank <= cu.rank)
            )
        ",
        ids
    )
    .execute(executor)
    .await?;
    Ok(())
}

pub async fn upgrade_request(
    executor: impl PgExecutor<'_>,
    id: Uuid,
) -> sqlx::Result<UpgradeRequestResponse> {
    sqlx::query_as!(
        UpgradeRequestResponse,
        r#"
        SELECT
            c.name AS champion_name,
            c.champion_class,
            c.image_url,
            r.id,
            r.champion_user_id,
            r.requester_game_account_id,
            g.game_pseudo AS requester_pseudo,
            r.requested_stars::text
            || 'r'
            || r.requested_rank::text AS "requested_rarity!",
            cu.stars::text || 'r' || cu.rank::text AS "current_rarity!",
            r.created_at,
            r.done_at
        FROM requested_upgrade r
        JOIN champion_user cu ON cu.id = r.champion_user_id
        JOIN champion c ON c.id = cu.champion_id
        JOIN game_account g ON g.id = r.requester_game_account_id
        WHERE r.id = $1
        "#,
        id
    )
    .fetch_one(executor)
    .await
}

pub async fn pending_upgrades(
    executor: impl PgExecutor<'_>,
    game_account_id: Uuid,
) -> sqlx::Result<Vec<UpgradeRequestResponse>> {
    sqlx::query_as!(
        UpgradeRequestResponse,
        r#"
        SELECT
            c.name AS champion_name,
            c.champion_class,
            c.image_url,
            r.id,
            r.champion_user_id,
            r.requester_game_account_id,
            g.game_pseudo AS requester_pseudo,
            r.requested_stars::text
            || 'r'
            || r.requested_rank::text AS "requested_rarity!",
            cu.stars::text || 'r' || cu.rank::text AS "current_rarity!",
            r.created_at,
            r.done_at
        FROM requested_upgrade r
        JOIN champion_user cu ON cu.id = r.champion_user_id
        JOIN champion c ON c.id = cu.champion_id
        JOIN game_account g ON g.id = r.requester_game_account_id
        WHERE cu.game_account_id = $1 AND r.done_at IS NULL
        ORDER BY r.ctid
        "#,
        game_account_id
    )
    .fetch_all(executor)
    .await
}

pub struct PendingTarget {
    pub id: Uuid,
    pub requested_stars: i32,
    pub requested_rank: i32,
}

pub async fn pending_targets(
    executor: impl PgExecutor<'_>,
    champion_user_id: Uuid,
) -> sqlx::Result<Vec<PendingTarget>> {
    sqlx::query_as!(
        PendingTarget,
        r"
        SELECT
            id,
            requested_stars,
            requested_rank
        FROM requested_upgrade
        WHERE champion_user_id = $1 AND done_at IS NULL
        ORDER BY ctid
        ",
        champion_user_id
    )
    .fetch_all(executor)
    .await
}

pub async fn retarget_upgrade(
    executor: impl PgExecutor<'_>,
    id: Uuid,
    stars: i32,
    rank: i32,
    requester: Uuid,
) -> sqlx::Result<()> {
    sqlx::query!(
        r"
        UPDATE requested_upgrade SET
            requested_stars = $2, requested_rank = $3, requester_game_account_id = $4
        WHERE id = $1
        ",
        id,
        stars,
        rank,
        requester
    )
    .execute(executor)
    .await?;
    Ok(())
}

pub async fn delete_upgrades(executor: impl PgExecutor<'_>, ids: &[Uuid]) -> sqlx::Result<()> {
    sqlx::query!(
        r"
        DELETE FROM requested_upgrade
        WHERE id = ANY($1)
        ",
        ids
    )
    .execute(executor)
    .await?;
    Ok(())
}

pub async fn insert_upgrade(
    executor: impl PgExecutor<'_>,
    id: Uuid,
    champion_user_id: Uuid,
    requester: Uuid,
    stars: i32,
    rank: i32,
) -> sqlx::Result<()> {
    sqlx::query!(
        r"
        INSERT INTO
            requested_upgrade (
                id,
                created_at,
                champion_user_id,
                requester_game_account_id,
                requested_stars,
                requested_rank
            )
        VALUES ($1, now(), $2, $3, $4, $5)
        ",
        id,
        champion_user_id,
        requester,
        stars,
        rank
    )
    .execute(executor)
    .await?;
    Ok(())
}

pub struct AccountAlliance {
    pub id: Uuid,
    pub alliance_id: Option<Uuid>,
}

pub async fn accounts_with_alliance(
    executor: impl PgExecutor<'_>,
    user_id: Uuid,
) -> sqlx::Result<Vec<AccountAlliance>> {
    sqlx::query_as!(
        AccountAlliance,
        r"
        SELECT
            id,
            alliance_id
        FROM game_account
        WHERE user_id = $1
        ORDER BY created_at, id
        ",
        user_id
    )
    .fetch_all(executor)
    .await
}

/// The roster entry an upgrade request targets.
pub async fn upgrade_entry(
    executor: impl PgExecutor<'_>,
    request_id: Uuid,
) -> sqlx::Result<Option<Uuid>> {
    sqlx::query_scalar!(
        r"
        SELECT champion_user_id FROM requested_upgrade
        WHERE id = $1
        ",
        request_id
    )
    .fetch_optional(executor)
    .await
}
