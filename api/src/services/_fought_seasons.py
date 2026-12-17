import uuid
from collections.abc import Sequence

from sqlalchemy import Select, Subquery, union
from sqlmodel import col, select

from src.enums.WarStatus import WarStatus
from src.models.champion.ChampionUser import ChampionUser
from src.models.war.Season import Season
from src.models.war.War import War
from src.models.war.WarDefensePlacement import WarDefensePlacement


def fought_season_ids(game_account_ids: Sequence[uuid.UUID] | Select) -> Subquery:
    """Seasons where one of these Players was the Attacker or the Assistor in an ended War."""

    def leg(fighter_column):
        return (
            select(Season.id)
            .join(War, col(War.season_id) == Season.id)
            .join(WarDefensePlacement, col(WarDefensePlacement.war_id) == War.id)
            .join(ChampionUser, col(ChampionUser.id) == fighter_column)
            .where(col(ChampionUser.game_account_id).in_(game_account_ids))
            .where(War.status == WarStatus.ENDED)
        )

    # UNION deduplicates seasons reached by both legs.
    return union(
        leg(WarDefensePlacement.attacker_champion_user_id),
        leg(WarDefensePlacement.assist_champion_user_id),
    ).subquery()
