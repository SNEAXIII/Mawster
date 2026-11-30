"""Integration tests for war attacker endpoints."""

import uuid
from dataclasses import replace
from typing import ClassVar

import pytest

from src.enums.Roles import Roles
from src.enums.SeasonFormat import SeasonFormat
from src.enums.SeasonStatus import SeasonStatus
from src.enums.WarBoost import WarBoost
from src.Messages.war_messages import member_max_fights_reached, node_outside_member_lanes
from src.models import User
from src.models.war.Season import Season
from src.models.war.War import War
from src.services.alliance.war import WarFormatConfig
from tests.integration.endpoints.setup.defense_setup import push_plan, push_plan_node
from tests.integration.endpoints.setup.game_setup import (
    get_game_account,
    push_champion,
    push_champion_user,
)
from tests.integration.endpoints.setup.user_setup import (
    STANDALONE_ADMIN_HEADERS,
    push_standalone_admin,
)
from tests.integration.endpoints.setup.war_setup import (
    USER3_ID,
    _setup_alliance,
    _setup_attacker_scenario,
)
from tests.utils.utils_client import (
    create_auth_headers,
    execute_delete_request,
    execute_get_request,
    execute_patch_request,
    execute_post_request,
    execute_put_request,
)
from tests.utils.utils_constant import (
    USER2_ID,
    USER_ID,
)
from tests.utils.utils_db import load_objects

# Two tier 1 nodes, two tier 2 nodes, three mini boss (one per group), three boss (one pattern).
TEN_VALID_NODES = (1, 10, 19, 28, 37, 40, 43, 46, 48, 50)


async def _attack_nodes_with_wolverine(data, nodes) -> None:
    for node in nodes:
        if node != 10:  # node 10 is already defended by the scenario
            await _place_defender(data, node, f"Guard {node}")
        response = await _assign_node(data, node)
        assert response.status_code == 200


# ─── Attacker helpers ─────────────────────────────────────


async def _assign(data):
    """The member assigns their Wolverine on node 10 of BG1."""
    return await execute_post_request(
        f"/alliances/{data['alliance'].id}/wars/{data['war'].id}/bg/1/node/10/attacker",
        payload={"champion_user_id": str(data["champion_user"].id)},
        headers=create_auth_headers(user_id=str(USER2_ID)),
    )


async def _available_names(data) -> list[str]:
    response = await execute_get_request(
        f"/alliances/{data['alliance'].id}/wars/{data['war'].id}/bg/1/available-attackers",
        headers=create_auth_headers(user_id=str(USER2_ID)),
    )
    assert response.status_code == 200
    return [a["champion_name"] for a in response.json()]


async def _plan_wolverine(data, fmt: SeasonFormat = SeasonFormat.REGULAR, active: bool = True):
    plan = await push_plan(data["alliance"].id, battlegroup=1, fmt=fmt, active=active)
    await push_plan_node(plan, 5, data["champion_user"])


class TestAvailableAttackers:
    @pytest.mark.asyncio
    async def test_available_attackers_member_can_view(self):
        data = await _setup_attacker_scenario()
        headers = create_auth_headers(user_id=str(USER2_ID))

        response = await execute_get_request(
            f"/alliances/{data['alliance'].id}/wars/{data['war'].id}/bg/1/available-attackers",
            headers=headers,
        )
        assert response.status_code == 200
        body = response.json()
        assert isinstance(body, list)
        # Wolverine is in member's roster and not a defender
        names = [a["champion_name"] for a in body]
        assert "Wolverine" in names
        # Spider-Man is a defender → must be excluded
        assert "Spider-Man" not in names

    @pytest.mark.asyncio
    async def test_available_attackers_non_member_forbidden(self):
        data = await _setup_attacker_scenario()
        user3 = User(
            id=USER3_ID,
            login="user3",
            email="user3@test.com",
            role=Roles.USER,
            discord_id="discord_user3_atk",
        )
        acc3 = get_game_account(user_id=USER3_ID, game_pseudo="OutsiderAtk")
        await load_objects([user3, acc3])

        response = await execute_get_request(
            f"/alliances/{data['alliance'].id}/wars/{data['war'].id}/bg/1/available-attackers",
            headers=create_auth_headers(user_id=str(USER3_ID)),
        )
        assert response.status_code == 403

    @pytest.mark.asyncio
    async def test_available_attackers_for_user_returns_own_champions_only(self):
        """GET available-attackers/{attacker_id} returns only that attacker's champions."""
        data = await _setup_attacker_scenario()
        # Give owner a champion so there are 2 accounts with champions in BG1
        extra_champ = await push_champion(name="Iron Man", champion_class="Tech")
        await push_champion_user(data["owner"], extra_champ, stars=6, rank=3)

        headers = create_auth_headers(user_id=str(USER2_ID))
        response = await execute_get_request(
            f"/alliances/{data['alliance'].id}/wars/{data['war'].id}/bg/1/available-attackers?attacker_id={data['member'].id}",
            headers=headers,
        )
        assert response.status_code == 200
        body = response.json()
        assert isinstance(body, list)
        names = [a["champion_name"] for a in body]
        assert "Wolverine" in names
        assert "Iron Man" not in names  # owner's champion must not appear

    @pytest.mark.asyncio
    async def test_available_attackers_for_player_of_another_alliance_is_empty(self):
        """attacker_id outside the alliance leaks nothing — same answer as an unknown id."""
        data = await _setup_attacker_scenario()
        user3 = User(
            id=USER3_ID,
            login="user3leak",
            email="user3leak@test.com",
            role=Roles.USER,
            discord_id="discord_user3_leak",
        )
        outsider = get_game_account(user_id=USER3_ID, game_pseudo="OutsiderLeak")
        await load_objects([user3, outsider])
        hidden = await push_champion(name="Hidden Champ", champion_class="Cosmic")
        await push_champion_user(outsider, hidden, stars=7, rank=3)

        response = await execute_get_request(
            f"/alliances/{data['alliance'].id}/wars/{data['war'].id}/bg/1/available-attackers?attacker_id={outsider.id}",
            headers=create_auth_headers(user_id=str(USER2_ID)),
        )
        assert response.status_code == 200
        assert response.json() == []

    @pytest.mark.asyncio
    async def test_available_attackers_for_player_of_another_battlegroup_is_empty(self):
        data = await _setup_attacker_scenario()
        await execute_patch_request(
            f"/alliances/{data['alliance'].id}/members/{data['member'].id}/group",
            payload={"group": 2},
            headers=create_auth_headers(user_id=str(USER_ID)),
        )

        response = await execute_get_request(
            f"/alliances/{data['alliance'].id}/wars/{data['war'].id}/bg/1/available-attackers?attacker_id={data['member'].id}",
            headers=create_auth_headers(user_id=str(USER_ID)),
        )
        assert response.status_code == 200
        assert response.json() == []

    @pytest.mark.asyncio
    async def test_available_attackers_for_user_non_member_forbidden(self):
        """GET available-attackers/{attacker_id} returns 403 for non-members."""
        data = await _setup_attacker_scenario()
        user3 = User(
            id=USER3_ID,
            login="user3b",
            email="user3b@test.com",
            role=Roles.USER,
            discord_id="discord_user3_atk_filtered",
        )
        acc3 = get_game_account(user_id=USER3_ID, game_pseudo="OutsiderAtkF")
        await load_objects([user3, acc3])

        response = await execute_get_request(
            f"/alliances/{data['alliance'].id}/wars/{data['war'].id}/bg/1/available-attackers?attacker_id={data['member'].id}",
            headers=create_auth_headers(user_id=str(USER3_ID)),
        )
        assert response.status_code == 403

    @pytest.mark.asyncio
    async def test_available_attackers_replacement_slot_excluded_from_limit(self):
        data = await _setup_attacker_scenario()
        headers_member = create_auth_headers(user_id=str(USER2_ID))
        await execute_post_request(
            f"/alliances/{data['alliance'].id}/wars/{data['war'].id}/bg/1/node/10/attacker",
            payload={"champion_user_id": str(data["champion_user"].id)},
            headers=headers_member,
        )
        resp = await execute_get_request(
            f"/alliances/{data['alliance'].id}/wars/{data['war'].id}/bg/1/available-attackers?node_number=10",
            headers=headers_member,
        )
        assert resp.status_code == 200
        ids = [a["champion_user_id"] for a in resp.json()]
        assert str(data["champion_user"].id) in ids

    @pytest.mark.asyncio
    async def test_available_attackers_filters_champion_at_three_limit(self):
        data = await _setup_attacker_scenario()
        headers_member = create_auth_headers(user_id=str(USER2_ID))
        headers_owner = create_auth_headers(user_id=str(USER_ID))
        alliance = data["alliance"]
        war = data["war"]
        await execute_post_request(
            f"/alliances/{alliance.id}/wars/{war.id}/bg/1/node/10/attacker",
            payload={"champion_user_id": str(data["champion_user"].id)},
            headers=headers_member,
        )
        for node, name in ((19, "Iron Man"), (37, "Captain America")):
            champ = await push_champion(name=name, champion_class="Tech")
            cu = await push_champion_user(data["member"], champ)
            await execute_post_request(
                f"/alliances/{alliance.id}/wars/{war.id}/bg/1/place",
                payload={
                    "node_number": node,
                    "champion_id": str(champ.id),
                    "stars": 7,
                    "rank": 3,
                    "ascension": 0,
                },
                headers=headers_owner,
            )
            resp = await execute_post_request(
                f"/alliances/{alliance.id}/wars/{war.id}/bg/1/node/{node}/attacker",
                payload={"champion_user_id": str(cu.id)},
                headers=headers_member,
            )
            assert resp.status_code == 200
        champ4 = await push_champion(name="Thor", champion_class="Cosmic")
        cu4 = await push_champion_user(data["member"], champ4)
        resp = await execute_get_request(
            f"/alliances/{alliance.id}/wars/{war.id}/bg/1/available-attackers",
            headers=headers_member,
        )
        assert resp.status_code == 200
        ids = [a["champion_user_id"] for a in resp.json()]
        assert str(cu4.id) not in ids


# ─── TestAssignAttacker ───────────────────────────────────


async def _place_defender(data, node: int, name: str) -> None:
    champ = await push_champion(name=name, champion_class="Tech")
    response = await execute_post_request(
        f"/alliances/{data['alliance'].id}/wars/{data['war'].id}/bg/1/place",
        payload={
            "node_number": node,
            "champion_id": str(champ.id),
            "stars": 7,
            "rank": 3,
            "ascension": 0,
        },
        headers=create_auth_headers(user_id=str(USER_ID)),
    )
    assert response.status_code == 201


async def _assign_node(data, node: int):
    return await execute_post_request(
        f"/alliances/{data['alliance'].id}/wars/{data['war'].id}/bg/1/node/{node}/attacker",
        payload={"champion_user_id": str(data["champion_user"].id)},
        headers=create_auth_headers(user_id=str(USER2_ID)),
    )


async def _attack_with(data, node: int, name: str):
    champ = await push_champion(name=name, champion_class="Mutant")
    cu = await push_champion_user(data["member"], champ, stars=7, rank=3)
    return await execute_post_request(
        f"/alliances/{data['alliance'].id}/wars/{data['war'].id}/bg/1/node/{node}/attacker",
        payload={"champion_user_id": str(cu.id)},
        headers=create_auth_headers(user_id=str(USER2_ID)),
    )


class TestAssignAttacker:
    @pytest.mark.asyncio
    async def test_attacker_rejected_on_other_tier_1_lane(self):
        """Attacking node 1 (tier 1 lane 1) then node 2 (lane 2) of the same tier is a 409."""
        data = await _setup_attacker_scenario()
        await _place_defender(data, 1, "Thor")
        await _place_defender(data, 2, "Hulk")
        assert (await _assign_node(data, 1)).status_code == 200

        response = await _attack_with(data, 2, "Iron Man")
        assert response.status_code == 409
        assert response.json()["message"] == node_outside_member_lanes(2)

    @pytest.mark.asyncio
    async def test_attacker_accepted_on_tier_2_same_account(self):
        """Node 19 is tier 2 lane 1, so it stays compatible with a tier 1 lane 1 attack."""
        data = await _setup_attacker_scenario()
        await _place_defender(data, 1, "Thor")
        await _place_defender(data, 19, "Hulk")
        assert (await _assign_node(data, 1)).status_code == 200

        response = await _attack_with(data, 19, "Iron Man")
        assert response.status_code == 200

    @pytest.mark.asyncio
    async def test_assign_attacker_success(self):
        data = await _setup_attacker_scenario()
        headers = create_auth_headers(user_id=str(USER2_ID))

        response = await execute_post_request(
            f"/alliances/{data['alliance'].id}/wars/{data['war'].id}/bg/1/node/10/attacker",
            payload={"champion_user_id": str(data["champion_user"].id)},
            headers=headers,
        )
        assert response.status_code == 200
        body = response.json()
        assert body["attacker_champion_name"] == "Wolverine"
        assert body["node_number"] == 10

    @pytest.mark.asyncio
    async def test_assign_attacker_node_without_defender_rejected(self):
        data = await _setup_attacker_scenario()
        headers = create_auth_headers(user_id=str(USER2_ID))

        response = await execute_post_request(
            f"/alliances/{data['alliance'].id}/wars/{data['war'].id}/bg/1/node/20/attacker",
            payload={"champion_user_id": str(data["champion_user"].id)},
            headers=headers,
        )
        assert response.status_code == 422

    @pytest.mark.asyncio
    async def test_assign_attacker_limit_3_per_member(self):
        """A member cannot have more than 3 attackers in the same BG."""
        data = await _setup_attacker_scenario()
        alliance = data["alliance"]
        war = data["war"]
        member = data["member"]
        headers_officer = create_auth_headers(user_id=str(USER_ID))
        headers_member = create_auth_headers(user_id=str(USER2_ID))

        # Place 3 defenders on nodes 1 (tier 1), 19 (tier 2), 37 (mini boss): one zone each
        for node, (name, cls) in zip(
            (1, 19, 37),
            [("Thor", "Cosmic"), ("Iron Man", "Tech"), ("Hulk", "Science")],
            strict=True,
        ):
            c = await push_champion(name=name, champion_class=cls)
            await execute_post_request(
                f"/alliances/{alliance.id}/wars/{war.id}/bg/1/place",
                payload={
                    "node_number": node,
                    "champion_id": str(c.id),
                    "stars": 7,
                    "rank": 3,
                    "ascension": 0,
                },
                headers=headers_officer,
            )

        # Add DIFFERENT champions to member's roster and assign 3 attackers
        for node, (name, cls) in zip(
            (1, 19, 37),
            [
                ("Black Panther", "Cosmic"),
                ("Captain Marvel", "Cosmic"),
                ("Doctor Strange", "Mystic"),
            ],
            strict=True,
        ):
            ac = await push_champion(name=name, champion_class=cls)
            cu = await push_champion_user(member, ac, stars=7, rank=3)
            resp = await execute_post_request(
                f"/alliances/{alliance.id}/wars/{war.id}/bg/1/node/{node}/attacker",
                payload={"champion_user_id": str(cu.id)},
                headers=headers_member,
            )
            assert resp.status_code == 200

        # Now try a 4th (also a different champion) on node 10, same lane as node 1 → 3-attacker limit
        extra_champ = await push_champion(name="Vision", champion_class="Tech")
        extra_cu = await push_champion_user(member, extra_champ, stars=7, rank=3)
        response = await execute_post_request(
            f"/alliances/{alliance.id}/wars/{war.id}/bg/1/node/10/attacker",
            payload={"champion_user_id": str(extra_cu.id)},
            headers=headers_member,
        )
        assert response.status_code == 409

    @pytest.mark.asyncio
    async def test_assign_attacker_regular_defense_conflict(self):
        """Champion on the Active Plan cannot be assigned as war attacker."""
        data = await _setup_attacker_scenario()
        await _plan_wolverine(data)
        response = await _assign(data)
        assert response.status_code == 409

    @pytest.mark.asyncio
    async def test_available_attackers_excludes_regular_defense_champions(self):
        """Champion on the Active Plan must not appear in available attackers."""
        data = await _setup_attacker_scenario()
        await _plan_wolverine(data)
        assert "Wolverine" not in await _available_names(data)

    @pytest.mark.asyncio
    async def test_available_attackers_keep_champion_on_inactive_plan(self):
        """Only the Active Plan keeps a Roster Entry out of attack."""
        data = await _setup_attacker_scenario()
        await _plan_wolverine(data, active=False)
        assert "Wolverine" in await _available_names(data)

    @pytest.mark.asyncio
    async def test_reassign_attacker_on_occupied_node_does_not_count_as_extra(self):
        """Replacing the attacker on a node already assigned to this member must not
        trigger the 3-attacker limit — the old assignment is being replaced, not added."""
        data = await _setup_attacker_scenario()
        alliance = data["alliance"]
        war = data["war"]
        member = data["member"]
        headers_officer = create_auth_headers(user_id=str(USER_ID))
        headers_member = create_auth_headers(user_id=str(USER2_ID))

        # Place 3 defenders on nodes 1 (tier 1), 19 (tier 2), 37 (mini boss): one zone each
        defender_champs = [("Thor", "Cosmic"), ("Iron Man", "Tech"), ("Hulk", "Science")]
        for node, (name, cls) in zip((1, 19, 37), defender_champs, strict=True):
            c = await push_champion(name=name, champion_class=cls)
            await execute_post_request(
                f"/alliances/{alliance.id}/wars/{war.id}/bg/1/place",
                payload={
                    "node_number": node,
                    "champion_id": str(c.id),
                    "stars": 7,
                    "rank": 3,
                    "ascension": 0,
                },
                headers=headers_officer,
            )

        # Assign 3 different champions from member's roster to nodes 1, 19, 37
        attacker_champs_cu = []
        for node, (name, cls) in zip(
            (1, 19, 37),
            [
                ("Black Panther", "Cosmic"),
                ("Captain Marvel", "Cosmic"),
                ("Doctor Strange", "Mystic"),
            ],
            strict=True,
        ):
            ac = await push_champion(name=name, champion_class=cls)
            cu = await push_champion_user(member, ac, stars=7, rank=3)
            attacker_champs_cu.append(cu)
            resp = await execute_post_request(
                f"/alliances/{alliance.id}/wars/{war.id}/bg/1/node/{node}/attacker",
                payload={"champion_user_id": str(cu.id)},
                headers=headers_member,
            )
            assert resp.status_code == 200

        # Replace the attacker on node 1 with a new champion — member still has 3 total
        # This must NOT be rejected by the limit check (was a bug: counted as 4th attacker)
        replacement_champ = await push_champion(name="Vision", champion_class="Tech")
        replacement_cu = await push_champion_user(member, replacement_champ, stars=7, rank=3)
        response = await execute_post_request(
            f"/alliances/{alliance.id}/wars/{war.id}/bg/1/node/1/attacker",
            payload={"champion_user_id": str(replacement_cu.id)},
            headers=headers_member,
        )
        assert response.status_code == 200
        assert response.json()["attacker_champion_name"] == "Vision"

    @pytest.mark.asyncio
    async def test_assign_attacker_non_member_forbidden(self):
        data = await _setup_attacker_scenario()
        user3 = User(
            id=USER3_ID,
            login="user3-atk2",
            email="user3atk2@test.com",
            role=Roles.USER,
            discord_id="discord_user3_atk2",
        )
        await load_objects([user3])

        response = await execute_post_request(
            f"/alliances/{data['alliance'].id}/wars/{data['war'].id}/bg/1/node/10/attacker",
            payload={"champion_user_id": str(data["champion_user"].id)},
            headers=create_auth_headers(user_id=str(USER3_ID)),
        )
        assert response.status_code == 403

    @pytest.mark.asyncio
    async def test_assign_attacker_unknown_champion_user_returns_404(self):
        data = await _setup_attacker_scenario()
        headers_member = create_auth_headers(user_id=str(USER2_ID))
        resp = await execute_post_request(
            f"/alliances/{data['alliance'].id}/wars/{data['war'].id}/bg/1/node/10/attacker",
            payload={"champion_user_id": str(uuid.uuid4())},
            headers=headers_member,
        )
        assert resp.status_code == 404

    @pytest.mark.asyncio
    async def test_assign_attacker_champion_wrong_bg_returns_403(self):
        data = await _setup_attacker_scenario()
        headers_owner = create_auth_headers(user_id=str(USER_ID))
        headers_member = create_auth_headers(user_id=str(USER2_ID))
        await execute_patch_request(
            f"/alliances/{data['alliance'].id}/members/{data['member'].id}/group",
            payload={"group": 2},
            headers=headers_owner,
        )
        resp = await execute_post_request(
            f"/alliances/{data['alliance'].id}/wars/{data['war'].id}/bg/1/node/10/attacker",
            payload={"champion_user_id": str(data["champion_user"].id)},
            headers=headers_member,
        )
        assert resp.status_code == 403

    @pytest.mark.asyncio
    async def test_champion_on_inactive_plan_can_attack(self):
        data = await _setup_attacker_scenario()
        await _plan_wolverine(data, active=False)
        response = await _assign(data)
        assert response.status_code == 200

    @pytest.mark.asyncio
    async def test_active_plan_of_other_format_does_not_block(self):
        data = await _setup_attacker_scenario()
        await _plan_wolverine(data, fmt=SeasonFormat.BIG_THING)
        response = await _assign(data)
        assert response.status_code == 200


# ─── TestRemoveAttacker ───────────────────────────────────


class TestFightsQuota:
    @pytest.mark.asyncio
    async def test_ten_fights_are_allowed_and_reassign_is_not_extra(self):
        """Ten valid lane nodes take ten fights; re-attacking a held node does not add one."""
        data = await _setup_attacker_scenario()
        await _attack_nodes_with_wolverine(data, TEN_VALID_NODES)

        response = await _attack_with(data, 1, "Iron Man")
        assert response.status_code == 200

    @pytest.mark.asyncio
    async def test_eleventh_fight_on_a_free_node_is_rejected(self):
        """With ten fights placed, a free node is refused by the lane rule first (the cap guards after it)."""
        data = await _setup_attacker_scenario()
        await _attack_nodes_with_wolverine(data, TEN_VALID_NODES)
        await _place_defender(data, 2, "Hulk")

        response = await _attack_with(data, 2, "Iron Man")
        assert response.status_code == 409
        assert response.json()["message"] == node_outside_member_lanes(2)

    @pytest.mark.asyncio
    async def test_fight_over_the_cap_is_rejected(self, monkeypatch):
        """The lanes already stop an 11th node; here the cap is lowered to 9 to prove its check."""
        monkeypatch.setitem(
            WarFormatConfig._PRESETS,
            SeasonFormat.REGULAR,
            replace(WarFormatConfig._PRESETS[SeasonFormat.REGULAR], max_fights_per_member=9),
        )
        data = await _setup_attacker_scenario()
        await _attack_nodes_with_wolverine(data, TEN_VALID_NODES[:9])

        await _place_defender(data, 50, "Guard 50")
        response = await _attack_with(data, 50, "Iron Man")
        assert response.status_code == 409
        assert response.json()["message"] == member_max_fights_reached(9)


class TestRemoveAttacker:
    @pytest.mark.asyncio
    async def test_remove_attacker_success(self):
        data = await _setup_attacker_scenario()
        headers = create_auth_headers(user_id=str(USER2_ID))

        # Assign attacker
        await execute_post_request(
            f"/alliances/{data['alliance'].id}/wars/{data['war'].id}/bg/1/node/10/attacker",
            payload={"champion_user_id": str(data["champion_user"].id)},
            headers=headers,
        )
        # Set some KOs
        await execute_patch_request(
            f"/alliances/{data['alliance'].id}/wars/{data['war'].id}/bg/1/node/10/ko",
            payload={"ko_count": 2},
            headers=headers,
        )
        # Remove attacker — should also reset KOs
        response = await execute_delete_request(
            f"/alliances/{data['alliance'].id}/wars/{data['war'].id}/bg/1/node/10/attacker",
            headers=headers,
        )
        assert response.status_code == 200
        assert response.json()["attacker_champion_user_id"] is None
        assert response.json()["ko_count"] == 0

    @pytest.mark.asyncio
    async def test_remove_attacker_not_assigned_returns_404(self):
        data = await _setup_attacker_scenario()
        headers = create_auth_headers(user_id=str(USER_ID))

        response = await execute_delete_request(
            f"/alliances/{data['alliance'].id}/wars/{data['war'].id}/bg/1/node/10/attacker",
            headers=headers,
        )
        assert response.status_code == 404

    @pytest.mark.asyncio
    async def test_remove_attacker_node_without_placement_returns_404(self):
        data = await _setup_attacker_scenario()
        headers_member = create_auth_headers(user_id=str(USER2_ID))
        resp = await execute_delete_request(
            f"/alliances/{data['alliance'].id}/wars/{data['war'].id}/bg/1/node/99/attacker",
            headers=headers_member,
        )
        assert resp.status_code == 404

    @pytest.mark.asyncio
    async def test_remove_attacker_cleans_up_prefight_entries(self):
        data = await _setup_attacker_scenario()
        headers_member = create_auth_headers(user_id=str(USER2_ID))
        alliance = data["alliance"]
        war = data["war"]
        await execute_post_request(
            f"/alliances/{alliance.id}/wars/{war.id}/bg/1/node/10/attacker",
            payload={"champion_user_id": str(data["champion_user"].id)},
            headers=headers_member,
        )
        prefight_champ = await push_champion(
            name="Medusa", champion_class="Cosmic", has_prefight=True
        )
        prefight_cu = await push_champion_user(data["member"], prefight_champ)
        await execute_post_request(
            f"/alliances/{alliance.id}/wars/{war.id}/bg/1/prefight",
            payload={"champion_user_id": str(prefight_cu.id), "target_node_number": 10},
            headers=headers_member,
        )
        await execute_delete_request(
            f"/alliances/{alliance.id}/wars/{war.id}/bg/1/node/10/attacker",
            headers=headers_member,
        )
        prefight_resp = await execute_get_request(
            f"/alliances/{alliance.id}/wars/{war.id}/bg/1/prefight",
            headers=headers_member,
        )
        assert prefight_resp.json() == []

    @pytest.mark.asyncio
    async def test_remove_attacker_cleans_up_target_synergy(self):
        """Removing an attacker cascades and deletes synergy entries that targeted that attacker (L796-798)."""
        data = await _setup_attacker_scenario()
        headers_member = create_auth_headers(user_id=str(USER2_ID))
        alliance = data["alliance"]
        war = data["war"]

        # Assign attacker on node 10
        await execute_post_request(
            f"/alliances/{alliance.id}/wars/{war.id}/bg/1/node/10/attacker",
            payload={"champion_user_id": str(data["champion_user"].id)},
            headers=headers_member,
        )

        # Add member's second champion as synergy provider targeting the node attacker
        synergy_champ = await push_champion(name="Deadpool", champion_class="Mutant")
        synergy_cu = await push_champion_user(data["member"], synergy_champ, stars=7, rank=3)
        await execute_post_request(
            f"/alliances/{alliance.id}/wars/{war.id}/bg/1/synergy",
            payload={
                "champion_user_id": str(synergy_cu.id),
                "target_champion_user_id": str(data["champion_user"].id),
            },
            headers=headers_member,
        )

        # Verify synergy exists
        synergy_resp = await execute_get_request(
            f"/alliances/{alliance.id}/wars/{war.id}/bg/1/synergy",
            headers=headers_member,
        )
        assert len(synergy_resp.json()) == 1

        # Remove the attacker — must cascade-delete the synergy targeting them
        await execute_delete_request(
            f"/alliances/{alliance.id}/wars/{war.id}/bg/1/node/10/attacker",
            headers=headers_member,
        )

        # Synergy must be gone
        synergy_resp2 = await execute_get_request(
            f"/alliances/{alliance.id}/wars/{war.id}/bg/1/synergy",
            headers=headers_member,
        )
        assert synergy_resp2.json() == []


# ─── TestUpdateKo ─────────────────────────────────────────


class TestUpdateKo:
    @pytest.mark.asyncio
    async def test_update_ko_success_by_member(self):
        """Non-officer member can update KO count when an attacker is assigned."""
        data = await _setup_attacker_scenario()
        headers = create_auth_headers(user_id=str(USER2_ID))

        await execute_post_request(
            f"/alliances/{data['alliance'].id}/wars/{data['war'].id}/bg/1/node/10/attacker",
            payload={"champion_user_id": str(data["champion_user"].id)},
            headers=headers,
        )

        response = await execute_patch_request(
            f"/alliances/{data['alliance'].id}/wars/{data['war'].id}/bg/1/node/10/ko",
            payload={"ko_count": 3},
            headers=headers,
        )
        assert response.status_code == 200
        assert response.json()["ko_count"] == 3

    @pytest.mark.asyncio
    async def test_update_ko_without_attacker_returns_400(self):
        """KO update is rejected when no attacker is assigned to the node."""
        data = await _setup_attacker_scenario()
        headers = create_auth_headers(user_id=str(USER2_ID))

        response = await execute_patch_request(
            f"/alliances/{data['alliance'].id}/wars/{data['war'].id}/bg/1/node/10/ko",
            payload={"ko_count": 2},
            headers=headers,
        )
        assert response.status_code == 400

    @pytest.mark.asyncio
    async def test_update_ko_negative_rejected(self):
        data = await _setup_attacker_scenario()
        headers = create_auth_headers(user_id=str(USER_ID))

        response = await execute_patch_request(
            f"/alliances/{data['alliance'].id}/wars/{data['war'].id}/bg/1/node/10/ko",
            payload={"ko_count": -1},
            headers=headers,
        )
        assert response.status_code == 422

    @pytest.mark.asyncio
    @pytest.mark.parametrize(
        ("fmt", "ko_count", "expected"),
        [
            (SeasonFormat.REGULAR, 4, 422),
            (SeasonFormat.BIG_THING, 10, 200),
            (SeasonFormat.BIG_THING, 11, 422),
        ],
    )
    async def test_update_ko_capped_by_war_format(self, fmt, ko_count, expected):
        """Regular caps KOs at 3, Big Thing at 10."""
        await load_objects([Season(number=99, status=SeasonStatus.ACTIVE, format=fmt)])
        data = await _setup_attacker_scenario()
        assert (await _assign(data)).status_code == 200

        response = await execute_patch_request(
            f"/alliances/{data['alliance'].id}/wars/{data['war'].id}/bg/1/node/10/ko",
            payload={"ko_count": ko_count},
            headers=create_auth_headers(user_id=str(USER2_ID)),
        )
        assert response.status_code == expected

    @pytest.mark.asyncio
    async def test_update_ko_node_not_found(self):
        data = await _setup_attacker_scenario()
        headers = create_auth_headers(user_id=str(USER_ID))

        response = await execute_patch_request(
            f"/alliances/{data['alliance'].id}/wars/{data['war'].id}/bg/1/node/55/ko",
            payload={"ko_count": 2},
            headers=headers,
        )
        assert response.status_code == 404


# ─── TestBigThingFormat ───────────────────────────────────


class TestBigThingFormat:
    """Under an active big_thing season, the attacker cap is 2 (not 3)."""

    @pytest.mark.asyncio
    async def test_big_thing_attacker_cap_is_2(self):
        """Member can assign 2 attackers; the 3rd returns 409."""
        # Setup: alliance + war + defenders (big_thing has nodes 1-10)
        data = await _setup_alliance()
        alliance = data["alliance"]
        member = data["member"]
        headers_owner = create_auth_headers(user_id=str(USER_ID))
        headers_member = create_auth_headers(user_id=str(USER2_ID))
        await push_standalone_admin()

        # Activate a big_thing season
        create_resp = await execute_post_request(
            "/admin/seasons",
            payload={"number": 99, "format": "big_thing"},
            headers=STANDALONE_ADMIN_HEADERS,
        )
        assert create_resp.status_code == 201
        season_id = create_resp.json()["id"]
        activate_resp = await execute_patch_request(
            f"/admin/seasons/{season_id}/open",
            payload={},
            headers=STANDALONE_ADMIN_HEADERS,
        )
        assert activate_resp.status_code == 200

        # Assign BG1 to owner and member
        await execute_patch_request(
            f"/alliances/{alliance.id}/members/{data['owner'].id}/group",
            payload={"group": 1},
            headers=headers_owner,
        )
        await execute_patch_request(
            f"/alliances/{alliance.id}/members/{member.id}/group",
            payload={"group": 1},
            headers=headers_owner,
        )

        # Create war
        war = War(
            id=uuid.uuid4(),
            alliance_id=alliance.id,
            opponent_name="Big Enemy",
            created_by_id=data["owner"].id,
        )
        await load_objects([war])

        # Place defenders on nodes 1, 2, 3 using 3 distinct defender champions
        defender_champs = [
            ("Defender One", "Cosmic"),
            ("Defender Two", "Tech"),
            ("Defender Three", "Mystic"),
        ]
        for node, (name, cls) in enumerate(defender_champs, start=1):
            dc = await push_champion(name=name, champion_class=cls)
            resp = await execute_post_request(
                f"/alliances/{alliance.id}/wars/{war.id}/bg/1/place",
                payload={
                    "node_number": node,
                    "champion_id": str(dc.id),
                    "stars": 6,
                    "rank": 3,
                    "ascension": 0,
                },
                headers=headers_owner,
            )
            assert resp.status_code == 201, f"Place defender on node {node} failed: {resp.json()}"

        # Create 3 attacker champion_users for member
        attacker_cus = []
        for _i, (name, cls) in enumerate(
            [("Attacker A", "Science"), ("Attacker B", "Mutant"), ("Attacker C", "Skill")]
        ):
            ac = await push_champion(name=name, champion_class=cls)
            cu = await push_champion_user(member, ac, stars=6, rank=3)
            attacker_cus.append(cu)

        # Assign attacker 1 → node 1: must succeed
        r1 = await execute_post_request(
            f"/alliances/{alliance.id}/wars/{war.id}/bg/1/node/1/attacker",
            payload={"champion_user_id": str(attacker_cus[0].id)},
            headers=headers_member,
        )
        assert r1.status_code == 200, f"1st attacker failed: {r1.json()}"

        # Assign attacker 2 → node 2: must succeed
        r2 = await execute_post_request(
            f"/alliances/{alliance.id}/wars/{war.id}/bg/1/node/2/attacker",
            payload={"champion_user_id": str(attacker_cus[1].id)},
            headers=headers_member,
        )
        assert r2.status_code == 200, f"2nd attacker failed: {r2.json()}"

        # Assign attacker 3 → node 3: must fail with 409 (cap is 2 in big_thing)
        r3 = await execute_post_request(
            f"/alliances/{alliance.id}/wars/{war.id}/bg/1/node/3/attacker",
            payload={"champion_user_id": str(attacker_cus[2].id)},
            headers=headers_member,
        )
        assert r3.status_code == 409, f"Expected 409 but got {r3.status_code}: {r3.json()}"


class TestUpdateBoosts:
    BOOSTS: ClassVar[dict[str, object]] = {
        "war_boost": WarBoost.INVULNERABILITY,
        "has_defense_boost": True,
        "has_power_boost": False,
        "has_specials_boost": True,
    }

    @staticmethod
    async def _assign(data, headers, node: int = 10):
        return await execute_post_request(
            f"/alliances/{data['alliance'].id}/wars/{data['war'].id}/bg/1/node/{node}/attacker",
            payload={"champion_user_id": str(data["champion_user"].id)},
            headers=headers,
        )

    @pytest.mark.asyncio
    async def test_update_boosts_success_by_member(self):
        """Non-officer member can set boosts once an attacker is assigned."""
        data = await _setup_attacker_scenario()
        headers = create_auth_headers(user_id=str(USER2_ID))
        await self._assign(data, headers)

        response = await execute_put_request(
            f"/alliances/{data['alliance'].id}/wars/{data['war'].id}/bg/1/node/10/boosts",
            payload=self.BOOSTS,
            headers=headers,
        )
        assert response.status_code == 200
        body = response.json()
        assert body["war_boost"] == WarBoost.INVULNERABILITY
        assert body["has_defense_boost"] is True
        assert body["has_power_boost"] is False
        assert body["has_specials_boost"] is True

    @pytest.mark.asyncio
    async def test_update_boosts_replaces_previous_exclusive(self):
        """The war boost is a slot, not an accumulation: the new value replaces the old."""
        data = await _setup_attacker_scenario()
        headers = create_auth_headers(user_id=str(USER2_ID))
        await self._assign(data, headers)
        url = f"/alliances/{data['alliance'].id}/wars/{data['war'].id}/bg/1/node/10/boosts"

        await execute_put_request(url, payload=self.BOOSTS, headers=headers)
        response = await execute_put_request(
            url, payload={"war_boost": "regeneration"}, headers=headers
        )
        assert response.status_code == 200
        body = response.json()
        assert body["war_boost"] == "regeneration"
        # Omitted fields clear their boost — the request is a full replacement.
        assert body["has_defense_boost"] is False
        assert body["has_specials_boost"] is False

    @pytest.mark.asyncio
    async def test_update_boosts_without_attacker_returns_400(self):
        data = await _setup_attacker_scenario()
        headers = create_auth_headers(user_id=str(USER2_ID))

        response = await execute_put_request(
            f"/alliances/{data['alliance'].id}/wars/{data['war'].id}/bg/1/node/10/boosts",
            payload=self.BOOSTS,
            headers=headers,
        )
        assert response.status_code == 400

    @pytest.mark.asyncio
    async def test_update_boosts_unknown_war_boost_returns_422(self):
        data = await _setup_attacker_scenario()
        headers = create_auth_headers(user_id=str(USER2_ID))
        await self._assign(data, headers)

        response = await execute_put_request(
            f"/alliances/{data['alliance'].id}/wars/{data['war'].id}/bg/1/node/10/boosts",
            payload={"war_boost": "attack"},
            headers=headers,
        )
        assert response.status_code == 422

    @pytest.mark.asyncio
    async def test_removing_attacker_clears_boosts(self):
        """Boosts belong to the attacker, so detaching it must not leave them on the node."""
        data = await _setup_attacker_scenario()
        headers = create_auth_headers(user_id=str(USER2_ID))
        await self._assign(data, headers)
        base = f"/alliances/{data['alliance'].id}/wars/{data['war'].id}/bg/1/node/10"
        await execute_put_request(f"{base}/boosts", payload=self.BOOSTS, headers=headers)

        await execute_delete_request(f"{base}/attacker", headers=headers)
        response = await self._assign(data, headers)

        assert response.status_code == 200
        body = response.json()
        assert body["war_boost"] is None
        assert body["has_defense_boost"] is False
        assert body["has_specials_boost"] is False


class TestAvailableAttackersNodeLanes:
    @pytest.mark.asyncio
    async def test_account_on_other_tier_1_lane_is_hidden_when_node_given(self):
        data = await _setup_attacker_scenario()
        await _place_defender(data, 1, "Thor")
        await _place_defender(data, 2, "Hulk")
        assert (await _assign_node(data, 1)).status_code == 200
        url = f"/alliances/{data['alliance'].id}/wars/{data['war'].id}/bg/1/available-attackers"
        headers = create_auth_headers(user_id=str(USER2_ID))

        scoped = await execute_get_request(f"{url}?node_number=2", headers=headers)
        assert "Wolverine" not in [a["champion_name"] for a in scoped.json()]
        unscoped = await execute_get_request(url, headers=headers)
        assert "Wolverine" in [a["champion_name"] for a in unscoped.json()]

    @pytest.mark.asyncio
    async def test_account_on_same_lane_stays_when_node_given(self):
        data = await _setup_attacker_scenario()
        await _place_defender(data, 1, "Thor")
        await _place_defender(data, 10, "Hulk")
        assert (await _assign_node(data, 1)).status_code == 200
        url = f"/alliances/{data['alliance'].id}/wars/{data['war'].id}/bg/1/available-attackers"
        scoped = await execute_get_request(
            f"{url}?node_number=10", headers=create_auth_headers(user_id=str(USER2_ID))
        )
        assert "Wolverine" in [a["champion_name"] for a in scoped.json()]
