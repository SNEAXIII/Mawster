"""Win streak: a Player's latest fights in a row without a KO."""

from collections.abc import Iterable
from typing import NamedTuple

from src.enums.FightStatus import FightStatus


class StreakFight(NamedTuple):
    ko_count: int
    fight_status: FightStatus


def current_win_streak(fights_newest_first: Iterable[StreakFight]) -> int:
    streak = 0
    for fight in fights_newest_first:
        if fight.ko_count > 0 or fight.fight_status == FightStatus.NOT_DONE:
            break
        streak += 1
    return streak
