from enum import StrEnum


class AttackerUnavailableReason(StrEnum):
    """Declared in order of precedence: an entry reports the first reason that applies."""

    BANNED = "banned"
    ON_DEFENSE = "on_defense"
    LANE = "lane"
    MAX_FIGHTS = "max_fights"
    TEAM_FULL = "team_full"
