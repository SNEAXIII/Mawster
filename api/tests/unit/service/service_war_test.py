"""Unit tests for WarService – business rules without DB."""

import uuid

import pytest
from pydantic import ValidationError

from src.dto.alliance.war.dto_war import WarPlacementCreateRequest, WarSynergyCreateRequest
from src.enums.AttackerUnavailableReason import AttackerUnavailableReason
from src.enums.SeasonFormat import SeasonFormat
from src.game_types import MAX_ASCENSION
from src.models.champion.ChampionUser import ChampionUser
from src.models.user.GameAccount import GameAccount
from src.models.war.War import War
from src.models.war.WarBan import WarBan
from src.services.alliance.war.WarService import WarService

# ─── WarPlacementCreateRequest validation ─────────────────


class TestWarPlacementCreateRequest:
    def test_valid_7r3(self):
        req = WarPlacementCreateRequest(
            node_number=10,
            champion_id=uuid.uuid4(),
            stars=7,
            rank=3,
            ascension=0,
        )
        assert req.stars == 7
        assert req.rank == 3
        assert req.ascension == 0

    def test_valid_6r4(self):
        req = WarPlacementCreateRequest(
            node_number=1,
            champion_id=uuid.uuid4(),
            stars=6,
            rank=4,
        )
        assert req.stars == 6

    def test_node_number_min(self):
        req = WarPlacementCreateRequest(
            node_number=1,
            champion_id=uuid.uuid4(),
            stars=7,
            rank=3,
        )
        assert req.node_number == 1

    def test_node_number_max(self):
        req = WarPlacementCreateRequest(
            node_number=50,
            champion_id=uuid.uuid4(),
            stars=7,
            rank=3,
        )
        assert req.node_number == 50

    def test_node_number_too_low_raises(self):
        champion_id = uuid.uuid4()

        with pytest.raises(ValidationError):
            WarPlacementCreateRequest(
                node_number=0,
                champion_id=champion_id,
                stars=7,
                rank=3,
            )

    def test_node_number_too_high_raises(self):
        champion_id = uuid.uuid4()

        with pytest.raises(ValidationError):
            WarPlacementCreateRequest(
                node_number=56,
                champion_id=champion_id,
                stars=7,
                rank=3,
            )

    def test_stars_below_6_raises(self):
        champion_id = uuid.uuid4()

        with pytest.raises(ValidationError):
            WarPlacementCreateRequest(
                node_number=10,
                champion_id=champion_id,
                stars=5,
                rank=3,
            )

    def test_stars_above_7_raises(self):
        champion_id = uuid.uuid4()

        with pytest.raises(ValidationError):
            WarPlacementCreateRequest(
                node_number=10,
                champion_id=champion_id,
                stars=8,
                rank=3,
            )

    def test_rank_below_1_raises(self):
        champion_id = uuid.uuid4()

        with pytest.raises(ValidationError):
            WarPlacementCreateRequest(
                node_number=10,
                champion_id=champion_id,
                stars=7,
                rank=0,
            )

    def test_rank_above_6_raises(self):
        champion_id = uuid.uuid4()

        with pytest.raises(ValidationError):
            WarPlacementCreateRequest(
                node_number=10,
                champion_id=champion_id,
                stars=7,
                rank=7,
            )

    def test_ascension_defaults_to_zero(self):
        req = WarPlacementCreateRequest(
            node_number=10,
            champion_id=uuid.uuid4(),
            stars=7,
            rank=3,
        )
        assert req.ascension == 0

    def test_ascension_max_2(self):
        req = WarPlacementCreateRequest(
            node_number=10,
            champion_id=uuid.uuid4(),
            stars=7,
            rank=3,
            ascension=2,
        )
        assert req.ascension == 2

    def test_ascension_above_max_raises(self):
        champion_id = uuid.uuid4()

        with pytest.raises(ValidationError):
            WarPlacementCreateRequest(
                node_number=10,
                champion_id=champion_id,
                stars=7,
                rank=3,
                ascension=MAX_ASCENSION + 1,
            )


# ─── WarSynergyCreateRequest validation ───────────────────


class TestWarSynergyCreateRequest:
    def test_valid_request(self):
        req = WarSynergyCreateRequest(
            champion_user_id=uuid.uuid4(),
            target_champion_user_id=uuid.uuid4(),
        )
        assert req.champion_user_id is not None
        assert req.target_champion_user_id is not None

    def test_missing_champion_user_id_raises(self):
        target_champion_user_id = uuid.uuid4()

        with pytest.raises(ValidationError):
            WarSynergyCreateRequest(target_champion_user_id=target_champion_user_id)  # type: ignore[call-arg]

    def test_missing_target_raises(self):
        champion_user_id = uuid.uuid4()

        with pytest.raises(ValidationError):
            WarSynergyCreateRequest(champion_user_id=champion_user_id)  # ty: ignore[missing-argument]


# ─── Slot counting logic (pure set union) ─────────────────


def _count_slots(node_ids: set, synergy_ids: set, new_id=None) -> int:
    """Mirrors the service's slot-counting union logic."""
    combined = node_ids | synergy_ids
    if new_id is not None:
        combined = combined | {new_id}
    return len(combined)


class TestSynergySlotCounting:
    def test_node_only_one_slot(self):
        node_id = uuid.uuid4()
        assert _count_slots({node_id}, set()) == 1

    def test_synergy_only_one_slot(self):
        synergy_id = uuid.uuid4()
        assert _count_slots(set(), {synergy_id}) == 1

    def test_node_and_synergy_two_slots(self):
        node_id = uuid.uuid4()
        synergy_id = uuid.uuid4()
        assert _count_slots({node_id}, {synergy_id}) == 2

    def test_couteau_suisse_counts_as_one_slot(self):
        """Same champion on a node AND as synergy provider counts once."""
        couteau_id = uuid.uuid4()
        assert _count_slots({couteau_id}, {couteau_id}) == 1

    def test_three_node_attackers_at_limit(self):
        ids = {uuid.uuid4(), uuid.uuid4(), uuid.uuid4()}
        assert _count_slots(ids, set()) == 3

    def test_two_node_one_synergy_at_limit(self):
        n1, n2, s1 = uuid.uuid4(), uuid.uuid4(), uuid.uuid4()
        assert _count_slots({n1, n2}, {s1}) == 3

    def test_couteau_suisse_allows_third_slot(self):
        """Couteau suisse + 1 node + 1 synergy-only = 3 unique slots (not 4)."""
        couteau_id = uuid.uuid4()
        other_node = uuid.uuid4()
        other_synergy = uuid.uuid4()
        assert _count_slots({couteau_id, other_node}, {couteau_id, other_synergy}) == 3

    def test_adding_fourth_exceeds_limit(self):
        n1, n2, n3 = uuid.uuid4(), uuid.uuid4(), uuid.uuid4()
        fourth = uuid.uuid4()
        total = _count_slots({n1, n2, n3}, set(), new_id=fourth)
        assert total > 3

    def test_adding_existing_as_synergy_stays_at_limit(self):
        """Adding couteau suisse as synergy when it's already a node attacker stays at 3."""
        n1, n2, n3 = uuid.uuid4(), uuid.uuid4(), uuid.uuid4()
        total = _count_slots({n1, n2, n3}, set(), new_id=n1)
        assert total == 3


# ─── Attacker availability ────────────────────────────────

NODE = 1
SAME_LANE_NODE = 10
OTHER_LANE_NODE = 2


class TestAttackerAvailability:
    @pytest.fixture
    def entry(self):
        return ChampionUser(id=uuid.uuid4(), champion_id=uuid.uuid4(), game_account_id=uuid.uuid4())

    @pytest.fixture
    def check(self, mocker, entry):
        """Returns the entry's reason, given what its Player already does in the War."""

        async def _check(
            banned=False,
            on_defense=False,
            attacks=(),
            provides=(),
            used=(),
            fmt=SeasonFormat.REGULAR,
            node_number: int | None = NODE,
            **kwargs,
        ):
            account_id = entry.game_account_id
            account = GameAccount(id=account_id, game_pseudo="Player", roster=[entry])
            war = War(id=uuid.uuid4())
            if banned:
                war.bans = [WarBan(war_id=war.id, champion_id=entry.champion_id)]
            session = mocker.AsyncMock()
            session.exec.return_value = mocker.MagicMock(all=lambda: [account])
            for name, value in {
                "_war_format": fmt,
                "_defender_ids": {entry.id} if on_defense else set(),
                "_taken_attackers": {account_id: set(used)},
                "_attacker_nodes_by_account": {account_id: set(attacks)},
                "_provider_nodes_by_account": {account_id: set(provides)},
            }.items():
                mocker.patch.object(WarService, name, mocker.AsyncMock(return_value=value))
            [result] = await WarService.get_attacker_availability(
                session, uuid.uuid4(), 1, war=war, node_number=node_number, **kwargs
            )
            assert result.game_account is account
            assert result.champion_user is entry
            assert result.is_on_defense is on_defense
            return result.reason

        return _check

    @pytest.mark.asyncio
    async def test_free_entry_has_no_reason(self, check):
        assert await check(attacks={SAME_LANE_NODE}) is None

    @pytest.mark.asyncio
    async def test_reasons_follow_their_precedence(self, check):
        """Every rule is broken at first, then the winning one is lifted at each step."""
        state = {
            "banned": True,
            "on_defense": True,
            # Ten other nodes break the fight cap, and node 2 the lane of node 1.
            "attacks": {OTHER_LANE_NODE, SAME_LANE_NODE, 19, 28, 37, 40, 43, 46, 48, 50},
            "used": {uuid.uuid4() for _ in range(3)},
        }
        assert await check(**state) is AttackerUnavailableReason.BANNED
        state["banned"] = False
        assert await check(**state) is AttackerUnavailableReason.ON_DEFENSE
        state["on_defense"] = False
        assert await check(**state) is AttackerUnavailableReason.LANE
        # Big Thing has no lanes, and caps a Player at two fights.
        state["fmt"] = SeasonFormat.BIG_THING
        assert await check(**state) is AttackerUnavailableReason.MAX_FIGHTS
        state["attacks"] = set()
        assert await check(**state) is AttackerUnavailableReason.TEAM_FULL
        state["used"] = set()
        assert await check(**state) is None

    @pytest.mark.asyncio
    async def test_node_already_held_is_not_an_extra_fight(self, check):
        assert await check(attacks={NODE, 2}, fmt=SeasonFormat.BIG_THING) is None

    @pytest.mark.asyncio
    async def test_full_team_can_reuse_its_own_champion(self, check, entry):
        assert await check(used={entry.id, uuid.uuid4(), uuid.uuid4()}) is None

    @pytest.mark.asyncio
    async def test_include_defense_lifts_on_defense(self, check):
        assert await check(on_defense=True, include_defense=True) is None

    @pytest.mark.asyncio
    async def test_full_team_reuses_a_defender_through_its_unrecorded_copy(self, check, entry):
        used = {entry.champion_id, uuid.uuid4(), uuid.uuid4()}
        assert await check(on_defense=True, include_defense=True, used=used) is None
        assert await check(used=used) is AttackerUnavailableReason.TEAM_FULL

    @pytest.mark.asyncio
    async def test_assist_checks_the_lane_of_every_provided_node(self, check):
        reason = await check(provides={OTHER_LANE_NODE}, node_number=None, assist_node_number=NODE)
        assert reason is AttackerUnavailableReason.LANE

    @pytest.mark.asyncio
    async def test_without_a_node_lanes_and_fights_are_ignored(self, check):
        attacks = {OTHER_LANE_NODE, *range(20, 30)}
        assert await check(attacks=attacks, node_number=None) is None
