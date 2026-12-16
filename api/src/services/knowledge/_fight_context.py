"""The one join path from a Fight Record to the war data it no longer copies."""

from sqlalchemy import or_
from sqlmodel import col

from src.enums.FightStatus import FightStatus
from src.models.champion.ChampionUser import ChampionUser
from src.models.war.War import War
from src.models.war.WarDefensePlacement import WarDefensePlacement
from src.models.war.WarFightRecord import WarFightRecord


def join_fight_context[S](stmt: S, *, with_assistor: bool = False) -> S:
    """Join a statement to each record's placement, war and attacker's roster entry.

    Inner join on the attacker: a placement that lost its attacker drops out of every read.
    `with_assistor` also joins the assistor's roster entry, as a second row of the record.
    """
    fighter = WarDefensePlacement.attacker_champion_user_id == ChampionUser.id
    if with_assistor:
        fighter = or_(fighter, WarDefensePlacement.assist_champion_user_id == ChampionUser.id)
    return (
        stmt.select_from(WarFightRecord)
        .join(
            WarDefensePlacement,
            WarFightRecord.war_defense_placement_id == WarDefensePlacement.id,
        )
        .join(War, WarDefensePlacement.war_id == War.id)
        .join(ChampionUser, fighter)
        .where(col(WarDefensePlacement.fight_status) != FightStatus.NOT_DONE)
    )
