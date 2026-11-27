"""Unit tests for WarFormatConfig presets and regular node lanes."""

import pytest

from src.enums.SeasonFormat import SeasonFormat
from src.services.alliance.war.WarFormatConfig import (
    REGULAR_TIER_1_LANES,
    REGULAR_TIER_2_LANES,
    NodeZone,
    for_format,
    regular_node_slot,
)


class TestWarFormatConfig:
    def test_regular_preset(self):
        params = for_format(SeasonFormat.REGULAR)
        assert params.max_defenders_per_player == 5
        assert params.max_attackers_per_member == 3
        assert params.node_count == 50
        assert params.max_ko_count == 3

    def test_big_thing_preset(self):
        params = for_format(SeasonFormat.BIG_THING)
        assert params.max_defenders_per_player == 1
        assert params.max_attackers_per_member == 2
        assert params.node_count == 10
        assert params.max_ko_count == 10


class TestRegularNodeSlot:
    @pytest.mark.parametrize(
        ("node", "zone", "indexes"),
        [
            (1, NodeZone.TIER_1, {1}),
            (10, NodeZone.TIER_1, {1}),
            (9, NodeZone.TIER_1, {9}),
            (18, NodeZone.TIER_1, {9}),
            (23, NodeZone.TIER_2, {5}),
            (19, NodeZone.TIER_2, {1}),
            (32, NodeZone.TIER_2, {5}),
            (36, NodeZone.TIER_2, {9}),
            (37, NodeZone.MINI_BOSS, {1}),
            (42, NodeZone.MINI_BOSS, {2}),
            (45, NodeZone.MINI_BOSS, {3}),
            (46, NodeZone.BOSS, {1}),
            (47, NodeZone.BOSS, {2}),
            (48, NodeZone.BOSS, {1}),
            (50, NodeZone.BOSS, {1, 2}),
        ],
    )
    def test_node_zone_and_index(self, node, zone, indexes):
        slot = regular_node_slot(node)
        assert slot.zone == zone
        assert slot.indexes == indexes

    def test_tier_lanes_cover_each_tier_node_once(self):
        assert len(REGULAR_TIER_1_LANES) == len(REGULAR_TIER_2_LANES) == 9
        tier_1 = [node for lane in REGULAR_TIER_1_LANES for node in lane]
        tier_2 = [node for lane in REGULAR_TIER_2_LANES for node in lane]
        assert sorted(tier_1 + tier_2) == list(range(1, 37))

    @pytest.mark.parametrize("node", [0, 51])
    def test_node_outside_regular_map_is_rejected(self, node):
        with pytest.raises(ValueError, match="no regular war node"):
            regular_node_slot(node)
