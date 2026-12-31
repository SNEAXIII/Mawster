-- One row per player and fight: the attacker's side, then the assistor's. Every statistic reads it.
CREATE VIEW player_fight AS
SELECT
    p.id AS placement_id,
    p.war_id,
    p.node_number,
    cu.game_account_id,
    cu.champion_id,
    p.champion_id AS defender_champion_id,
    false AS is_assist,
    p.assist_champion_user_id IS NOT null AS was_helped,
    p.ko_count,
    p.ko_count + p.assist_ko_count AS node_ko_count,
    p.is_planning_error,
    p.fight_status = 'NOT_DONE' AS is_not_done,
    p.fight_status <> 'NOT_DONE' AND NOT p.is_planning_error AS is_normal
FROM war_defense_placement AS p
INNER JOIN champion_user AS cu ON p.attacker_champion_user_id = cu.id
UNION ALL
SELECT
    p.id,
    p.war_id,
    p.node_number,
    cu.game_account_id,
    cu.champion_id,
    p.champion_id,
    true,
    false,
    p.assist_ko_count,
    p.ko_count + p.assist_ko_count,
    p.is_planning_error,
    p.fight_status = 'NOT_DONE',
    p.fight_status <> 'NOT_DONE' AND NOT p.is_planning_error
FROM war_defense_placement AS p
INNER JOIN champion_user AS cu ON p.assist_champion_user_id = cu.id;

-- Percentage of fights won without a KO, 100 without any fight. A fight not done counts as one fight and 3 KOs.
CREATE FUNCTION ratio_percent(kos bigint, fights bigint, not_done bigint) RETURNS double precision
LANGUAGE sql IMMUTABLE
RETURN round(
    coalesce((1 - (kos + 3 * not_done)::numeric / nullif(fights + not_done, 0)) * 100, 100), 1
)::double precision;
