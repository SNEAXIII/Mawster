"""Presets mapping a season format to its structural war parameters.

This is the single source of truth for the numbers that change between
regular and big_thing formats. No DB / session access here.
"""

from dataclasses import dataclass
from enum import Enum

from src.enums.SeasonFormat import SeasonFormat


@dataclass(frozen=True)
class WarFormatParams:
    max_defenders_per_player: int
    max_attackers_per_member: int
    max_fights_per_member: int
    node_count: int
    max_ko_count: int


_PRESETS: dict[SeasonFormat, WarFormatParams] = {
    SeasonFormat.REGULAR: WarFormatParams(
        max_defenders_per_player=5,
        max_attackers_per_member=3,
        # Lanes already bound a regular account to 10 nodes; this cap is an explicit guard.
        max_fights_per_member=10,
        node_count=50,
        max_ko_count=3,
    ),
    SeasonFormat.BIG_THING: WarFormatParams(
        max_defenders_per_player=1,
        max_attackers_per_member=2,
        max_fights_per_member=2,
        node_count=10,
        max_ko_count=10,
    ),
}


def for_format(fmt: SeasonFormat) -> WarFormatParams:
    return _PRESETS[fmt]


class NodeZone(str, Enum):
    TIER_1 = "tier_1"
    TIER_2 = "tier_2"
    MINI_BOSS = "mini_boss"
    BOSS = "boss"


# Regular format only (50 nodes). Lane k holds k and k+9 (tier 1), k+18 and k+27 (tier 2).
# Indexes are 1-based.
REGULAR_TIER_1_LANES: tuple[frozenset[int], ...] = tuple(
    frozenset({k, k + 9}) for k in range(1, 10)
)
REGULAR_TIER_2_LANES: tuple[frozenset[int], ...] = tuple(
    frozenset({k + 18, k + 27}) for k in range(1, 10)
)
REGULAR_MINI_BOSS_GROUPS: tuple[frozenset[int], ...] = (
    frozenset({37, 38, 39}),
    frozenset({40, 41, 42}),
    frozenset({43, 44, 45}),
)
REGULAR_BOSS_PATTERNS: tuple[frozenset[int], ...] = (
    frozenset({46, 48, 50}),
    frozenset({47, 49, 50}),
)


@dataclass(frozen=True)
class RegularNodeSlot:
    zone: NodeZone
    # Lane (tiers), group (mini boss) or pattern (boss) indexes. Node 50 is in both patterns.
    indexes: frozenset[int]


_REGULAR_ZONES: tuple[tuple[NodeZone, tuple[frozenset[int], ...]], ...] = (
    (NodeZone.TIER_1, REGULAR_TIER_1_LANES),
    (NodeZone.TIER_2, REGULAR_TIER_2_LANES),
    (NodeZone.MINI_BOSS, REGULAR_MINI_BOSS_GROUPS),
    (NodeZone.BOSS, REGULAR_BOSS_PATTERNS),
)


def regular_node_slot(node_number: int) -> RegularNodeSlot:
    for zone, groups in _REGULAR_ZONES:
        indexes = frozenset(i for i, group in enumerate(groups, 1) if node_number in group)
        if indexes:
            return RegularNodeSlot(zone=zone, indexes=indexes)
    message = f"no regular war node {node_number}"
    raise ValueError(message)
