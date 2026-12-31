//! SQL of the `/dev` helpers: emptying the base, seeding fixtures, shortcuts.

use sqlx::{PgConnection, PgExecutor};
use uuid::Uuid;

use crate::dto::dev_dto::DevUserResponse;

/// Every table of the schema but sqlx's own.
pub async fn public_tables(executor: impl PgExecutor<'_>) -> sqlx::Result<Vec<String>> {
    sqlx::query_scalar!(
        r#"
        SELECT tablename::text AS "tablename!"
        FROM pg_tables
        WHERE schemaname = 'public' AND tablename <> '_sqlx_migrations'
        "#
    )
    .fetch_all(executor)
    .await
}

/// DELETE rather than TRUNCATE, FK triggers off for the transaction.
pub async fn delete_all_rows(
    transaction: &mut PgConnection,
    tables: &[String],
) -> sqlx::Result<()> {
    sqlx::query!("SET LOCAL session_replication_role = replica")
        .execute(&mut *transaction)
        .await?;
    for table in tables {
        let quoted = table.replace('"', "\"\"");
        sqlx::query(sqlx::AssertSqlSafe(format!("DELETE FROM \"{quoted}\"")))
            .execute(&mut *transaction)
            .await?;
    }
    Ok(())
}

/// Put the account in the alliance; its pseudo, `None` when the account is unknown.
pub async fn force_alliance(
    executor: impl PgExecutor<'_>,
    game_account_id: Uuid,
    alliance_id: Uuid,
) -> sqlx::Result<Option<String>> {
    sqlx::query_scalar!(
        r"
        UPDATE game_account SET alliance_id = $2
        WHERE id = $1 RETURNING game_pseudo
        ",
        game_account_id,
        alliance_id
    )
    .fetch_optional(executor)
    .await
}

pub async fn log_login(executor: impl PgExecutor<'_>, user_id: Uuid) -> sqlx::Result<()> {
    sqlx::query!(
        r"
        INSERT INTO login_log (id, user_id, date_connexion, kind) VALUES
            ($1, $2, now(), 'LOGIN')
        ",
        Uuid::now_v7(),
        user_id
    )
    .execute(executor)
    .await?;
    Ok(())
}

pub struct ChampionId {
    pub name: String,
    pub id: Uuid,
}

pub async fn champion_ids_by_name(
    executor: impl PgExecutor<'_>,
    names: &[String],
) -> sqlx::Result<Vec<ChampionId>> {
    sqlx::query_as!(
        ChampionId,
        r"
        SELECT
            name,
            id
        FROM champion
        WHERE name = ANY($1)
        ",
        names
    )
    .fetch_all(executor)
    .await
}

/// An ended, snapshotted war to hang seeded fight records on.
pub async fn insert_seeded_war(
    executor: impl PgExecutor<'_>,
    war: Uuid,
    alliance: Uuid,
    season_id: Option<Uuid>,
    acc: Uuid,
    tier: i32,
) -> sqlx::Result<()> {
    sqlx::query!(
        r"
        INSERT INTO
            war (
                id,
                created_at,
                alliance_id,
                season_id,
                opponent_name,
                status,
                created_by_id,
                tier,
                snapshotted_at
            )
        VALUES ($1, now(), $2, $3, 'Seeded fights', 'ENDED', $4, $5, now())
        ",
        war,
        alliance,
        season_id,
        acc,
        tier
    )
    .execute(executor)
    .await?;
    Ok(())
}

pub async fn first_champions(executor: impl PgExecutor<'_>, limit: i64) -> sqlx::Result<Vec<Uuid>> {
    sqlx::query_scalar!(
        r"
        SELECT id FROM champion
        ORDER BY ctid LIMIT $1
        ",
        limit
    )
    .fetch_all(executor)
    .await
}

/// A dummy 7r3 roster entry to attack with.
pub async fn insert_attacker(
    transaction: &mut PgConnection,
    game_account_id: Uuid,
    champion_id: Uuid,
) -> sqlx::Result<Uuid> {
    let id = Uuid::now_v7();
    sqlx::query!(
        r"
        INSERT INTO
            champion_user (
                id,
                game_account_id,
                champion_id,
                stars,
                rank,
                signature,
                ascension,
                attack_preference
            )
        VALUES ($1, $2, $3, 7, 3, 0, 0, 'NEUTRAL')
        ",
        id,
        game_account_id,
        champion_id
    )
    .execute(transaction)
    .await?;
    Ok(id)
}

/// A pending fight between two 7r3.
pub async fn insert_placement(
    executor: impl PgExecutor<'_>,
    placement: Uuid,
    war_id: Uuid,
    (battlegroup, node): (i32, i32),
    defender: Uuid,
    attacker: Uuid,
    ko_count: i32,
) -> sqlx::Result<()> {
    sqlx::query!(
        r"
        INSERT INTO
            war_defense_placement (
                id,
                created_at,
                war_id,
                battlegroup,
                node_number,
                champion_id,
                stars,
                rank,
                ascension,
                attacker_champion_user_id,
                ko_count,
                assist_ko_count,
                has_defense_boost,
                has_power_boost,
                has_specials_boost,
                is_planning_error,
                fight_status
            )
        VALUES
            (
                $1,
                now(),
                $2,
                $3,
                $4,
                $5,
                7,
                3,
                0,
                $6,
                $7,
                0,
                false,
                false,
                false,
                false,
                'PENDING'
            )
        ",
        placement,
        war_id,
        battlegroup,
        node,
        defender,
        attacker,
        ko_count
    )
    .execute(executor)
    .await?;
    Ok(())
}

pub async fn insert_fight_record(
    executor: impl PgExecutor<'_>,
    placement: Uuid,
) -> sqlx::Result<()> {
    sqlx::query!(
        r"
        INSERT INTO
            war_fight_record (id, created_at, war_defense_placement_id, rank, ascension)
        VALUES ($1, now(), $2, 3, 0)
        ",
        Uuid::now_v7(),
        placement
    )
    .execute(executor)
    .await?;
    Ok(())
}

/// True if the node had a placement to update.
pub async fn set_node_attacker(
    executor: impl PgExecutor<'_>,
    war_id: Uuid,
    battlegroup: i32,
    node: i32,
    attacker: Uuid,
) -> sqlx::Result<bool> {
    sqlx::query!(
        r"
        UPDATE war_defense_placement SET attacker_champion_user_id = $4
        WHERE id = (
            SELECT id FROM war_defense_placement
            WHERE war_id = $1 AND battlegroup = $2 AND node_number = $3
            ORDER BY ctid LIMIT 1
        )
        ",
        war_id,
        battlegroup,
        node,
        attacker
    )
    .execute(executor)
    .await
    .map(|r| r.rows_affected() > 0)
}

pub async fn insert_mastery(
    executor: impl PgExecutor<'_>,
    id: Uuid,
    name: &str,
    max_value: i32,
    order: i32,
) -> sqlx::Result<()> {
    sqlx::query!(
        r#"INSERT INTO mastery (id, name, max_value, "order") VALUES ($1, $2, $3, $4)"#,
        id,
        name,
        max_value,
        order
    )
    .execute(executor)
    .await?;
    Ok(())
}

/// Heap order, like Python's bare `select(User)`.
pub async fn users(executor: impl PgExecutor<'_>) -> sqlx::Result<Vec<DevUserResponse>> {
    sqlx::query_as!(
        DevUserResponse,
        r#"
        SELECT
            id,
            login,
            email_hash,
            role
        FROM "user"
        ORDER BY ctid
        "#
    )
    .fetch_all(executor)
    .await
}

/// Deleted accounts included.
pub async fn owner_of_pseudo(
    executor: impl PgExecutor<'_>,
    pseudo: &str,
) -> sqlx::Result<Option<Uuid>> {
    sqlx::query_scalar!(
        r"
        SELECT user_id FROM game_account
        WHERE game_pseudo = $1
        ORDER BY ctid LIMIT 1
        ",
        pseudo
    )
    .fetch_optional(executor)
    .await
}
