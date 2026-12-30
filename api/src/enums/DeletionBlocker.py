from enum import Enum


class DeletionBlocker(str, Enum):
    """What keeps a roster entry from being deleted."""

    WAR = "war"
    ACTIVE_DEFENSE = "active_defense"
