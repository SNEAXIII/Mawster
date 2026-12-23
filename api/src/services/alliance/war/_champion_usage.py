"""Champion usage query shared by the alliance and player stats."""

from sqlalchemy import Integer, Select, case, cast, func
from sqlmodel import col, select

from src.models.champion.Champion import Champion
from src.models.champion.ChampionUser import ChampionUser
from src.models.war.WarDefensePlacement import WarDefensePlacement
from src.models.war.WarFightRecord import WarFightRecord
from src.services.knowledge._fight_context import join_fight_context


def champion_usage_statement(
    conditions: list,
    deathless: bool | None,
    perspective: str,
    *,
    defender_includes_assists: bool = False,
) -> Select:
    """Fights and KOs per champion: the one used (`attacker`) or the one faced (`defender`).

    The attacker side credits the Assistor's champion with its own fight and KOs; the defender
    side counts both KOs of the node. `defender_includes_assists` also lists the nodes the
    filtered account assisted: only safe under a single-account filter, or nodes count twice.
    """
    is_defender = perspective == "defender"
    if is_defender:
        group_by_col = WarDefensePlacement.champion_id
        kos = WarDefensePlacement.ko_count + WarDefensePlacement.assist_ko_count
    else:
        group_by_col = ChampionUser.champion_id
        kos = case(
            (
                ChampionUser.id == WarDefensePlacement.assist_champion_user_id,
                WarDefensePlacement.assist_ko_count,
            ),
            else_=WarDefensePlacement.ko_count,
        )
    if deathless is True:
        conditions = [*conditions, kos == 0]

    return (
        join_fight_context(
            select(
                group_by_col.label("champion_id"),
                col(Champion.name).label("champion_name"),
                Champion.image_url,
                cast(func.count(col(WarFightRecord.id)), Integer).label("fight_count"),
                cast(func.sum(kos), Integer).label("total_kos"),
            ),
            with_assistor=not is_defender or defender_includes_assists,
        )
        .join(Champion, Champion.id == group_by_col)
        .where(*conditions)
        .group_by(group_by_col, Champion.name, Champion.image_url)
        .order_by(func.count(col(WarFightRecord.id)).desc())
    )
