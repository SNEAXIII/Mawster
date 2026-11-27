"""Integration tests for war pre-fight endpoints."""

import uuid

import pytest

from src.Messages.war_messages import CHAMPION_ALREADY_PREFIGHT_ON_NODE, node_outside_member_lanes
from src.models.war.War import War
from tests.integration.endpoints.setup.defense_setup import push_plan, push_plan_node
from tests.integration.endpoints.setup.game_setup import (
    push_alliance_with_owner,
    push_champion,
    push_champion_user,
    push_member,
    push_officer,
)
from tests.integration.endpoints.setup.user_setup import get_generic_user, push_user2
from tests.utils.utils_client import (
    create_auth_headers,
    execute_delete_request,
    execute_get_request,
    execute_patch_request,
    execute_post_request,
)
from tests.utils.utils_constant import (
    ALLIANCE_NAME,
    ALLIANCE_TAG,
    GAME_PSEUDO,
    GAME_PSEUDO_2,
    USER2_ID,
    USER_ID,
)
from tests.utils.utils_db import load_objects

OPPONENT = "Enemy Alliance"


def _prefight_url(alliance_id, war_id, battlegroup=1):
    return f"/alliances/{alliance_id}/wars/{war_id}/bg/{battlegroup}/prefight"


async def _setup_prefight_scenario():
    """
    Sets up:
    - owner (BG1) + member (BG1) in same alliance
    - a war
    - defender on node 5, attacker assigned to node 5 (member's champion)
    - prefight_cu: member's second champion (for pre-fight)
    """
    await load_objects([get_generic_user(is_base_id=True)])
    await push_user2()

    alliance, owner = await push_alliance_with_owner(
        user_id=USER_ID,
        game_pseudo=GAME_PSEUDO,
        alliance_name=ALLIANCE_NAME,
        alliance_tag=ALLIANCE_TAG,
    )
    await push_officer(alliance, owner)
    member = await push_member(alliance, user_id=USER2_ID, game_pseudo=GAME_PSEUDO_2)

    headers_owner = create_auth_headers(user_id=str(USER_ID))
    headers_member = create_auth_headers(user_id=str(USER2_ID))

    # Assign both to BG1
    await execute_patch_request(
        f"/alliances/{alliance.id}/members/{owner.id}/group",
        payload={"group": 1},
        headers=headers_owner,
    )
    await execute_patch_request(
        f"/alliances/{alliance.id}/members/{member.id}/group",
        payload={"group": 1},
        headers=headers_owner,
    )

    # Declare war
    war = War(
        id=uuid.uuid4(),
        alliance_id=alliance.id,
        opponent_name=OPPONENT,
        created_by_id=owner.id,
    )
    await load_objects([war])

    # Place defender on node 5
    defender_champ = await push_champion(name="Iron Man", champion_class="Tech")
    await execute_post_request(
        f"/alliances/{alliance.id}/wars/{war.id}/bg/1/place",
        payload={
            "node_number": 5,
            "champion_id": str(defender_champ.id),
            "stars": 7,
            "rank": 3,
            "ascension": 0,
        },
        headers=headers_owner,
    )

    # Assign node attacker (member's champion on node 5)
    attacker_champ = await push_champion(name="Wolverine", champion_class="Mutant")
    attacker_cu = await push_champion_user(member, attacker_champ, stars=7, rank=3)
    await execute_post_request(
        f"/alliances/{alliance.id}/wars/{war.id}/bg/1/node/5/attacker",
        payload={"champion_user_id": str(attacker_cu.id)},
        headers=headers_member,
    )

    # Member's second champion for pre-fight
    prefight_champ = await push_champion(name="Quake", champion_class="Science", has_prefight=True)
    prefight_cu = await push_champion_user(member, prefight_champ, stars=7, rank=3)

    return {
        "owner": owner,
        "member": member,
        "alliance": alliance,
        "war": war,
        "attacker_cu": attacker_cu,
        "prefight_cu": prefight_cu,
        "prefight_champ": prefight_champ,
        "headers_member": headers_member,
        "headers_owner": headers_owner,
    }


async def _war_banning(data, champion_id) -> str:
    """End the scenario's war and open one banning `champion_id`, node 5 defended and attacked."""
    alliance_id = data["alliance"].id
    await execute_post_request(
        f"/alliances/{alliance_id}/wars/{data['war'].id}/end",
        payload={"win": True},
        headers=data["headers_owner"],
    )
    new_war_resp = await execute_post_request(
        f"/alliances/{alliance_id}/wars",
        payload={"opponent_name": "Ban Prefight War", "banned_champion_ids": [str(champion_id)]},
        headers=data["headers_owner"],
    )
    assert new_war_resp.status_code == 201
    new_war_id = new_war_resp.json()["id"]
    fresh_champ = await push_champion(name="Black Panther", champion_class="Skill")
    await execute_post_request(
        f"/alliances/{alliance_id}/wars/{new_war_id}/bg/1/place",
        payload={
            "node_number": 5,
            "champion_id": str(fresh_champ.id),
            "stars": 7,
            "rank": 3,
            "ascension": 0,
        },
        headers=data["headers_owner"],
    )
    await execute_post_request(
        f"/alliances/{alliance_id}/wars/{new_war_id}/bg/1/node/5/attacker",
        payload={"champion_user_id": str(data["attacker_cu"].id)},
        headers=data["headers_member"],
    )
    return new_war_id


async def _occupy_node_19(data):
    """Defender on node 19 (tier 2), attacked by the owner: a second pre-fight target."""
    alliance_id, war_id = data["alliance"].id, data["war"].id
    second_defender = await push_champion(name="Hulk", champion_class="Science")
    await execute_post_request(
        f"/alliances/{alliance_id}/wars/{war_id}/bg/1/place",
        payload={
            "node_number": 19,
            "champion_id": str(second_defender.id),
            "stars": 7,
            "rank": 3,
            "ascension": 0,
        },
        headers=data["headers_owner"],
    )
    owner_attacker = await push_champion(name="Cyclops", champion_class="Mutant")
    owner_attacker_cu = await push_champion_user(data["owner"], owner_attacker, stars=7, rank=3)
    await execute_post_request(
        f"/alliances/{alliance_id}/wars/{war_id}/bg/1/node/19/attacker",
        payload={"champion_user_id": str(owner_attacker_cu.id)},
        headers=data["headers_owner"],
    )


class TestGetPrefight:
    @pytest.mark.asyncio
    async def test_get_prefight_empty(self):
        data = await _setup_prefight_scenario()
        response = await execute_get_request(
            _prefight_url(data["alliance"].id, data["war"].id),
            headers=data["headers_member"],
        )
        assert response.status_code == 200
        assert response.json() == []

    @pytest.mark.asyncio
    async def test_get_prefight_returns_added(self):
        data = await _setup_prefight_scenario()
        await execute_post_request(
            _prefight_url(data["alliance"].id, data["war"].id),
            payload={
                "champion_user_id": str(data["prefight_cu"].id),
                "target_node_number": 5,
            },
            headers=data["headers_member"],
        )
        response = await execute_get_request(
            _prefight_url(data["alliance"].id, data["war"].id),
            headers=data["headers_member"],
        )
        assert response.status_code == 200
        body = response.json()
        assert len(body) == 1
        assert body[0]["champion_name"] == "Quake"
        assert body[0]["target_node_number"] == 5


class TestAddPrefight:
    @pytest.mark.asyncio
    async def test_add_prefight_success(self):
        data = await _setup_prefight_scenario()
        response = await execute_post_request(
            _prefight_url(data["alliance"].id, data["war"].id),
            payload={
                "champion_user_id": str(data["prefight_cu"].id),
                "target_node_number": 5,
            },
            headers=data["headers_member"],
        )
        assert response.status_code == 201
        body = response.json()
        assert body["champion_name"] == "Quake"
        assert body["target_node_number"] == 5
        assert body["game_pseudo"] == GAME_PSEUDO_2

    @pytest.mark.asyncio
    async def test_add_prefight_target_node_no_defender_rejected(self):
        """Target node must have a defender placed."""
        data = await _setup_prefight_scenario()
        response = await execute_post_request(
            _prefight_url(data["alliance"].id, data["war"].id),
            payload={
                "champion_user_id": str(data["prefight_cu"].id),
                "target_node_number": 99,
            },
            headers=data["headers_member"],
        )
        assert response.status_code == 422

    @pytest.mark.asyncio
    async def test_add_prefight_target_node_no_attacker_rejected(self):
        """Target node must have an attacker assigned."""
        data = await _setup_prefight_scenario()
        extra_champ = await push_champion(name="Hulk", champion_class="Science")
        await execute_post_request(
            f"/alliances/{data['alliance'].id}/wars/{data['war'].id}/bg/1/place",
            payload={
                "node_number": 10,
                "champion_id": str(extra_champ.id),
                "stars": 7,
                "rank": 3,
                "ascension": 0,
            },
            headers=data["headers_owner"],
        )
        response = await execute_post_request(
            _prefight_url(data["alliance"].id, data["war"].id),
            payload={
                "champion_user_id": str(data["prefight_cu"].id),
                "target_node_number": 10,
            },
            headers=data["headers_member"],
        )
        assert response.status_code == 422

    @pytest.mark.asyncio
    async def test_add_prefight_teammate_champion_allowed(self):
        """Any BG member can use any other BG member's champion as pre-fight provider."""
        data = await _setup_prefight_scenario()
        owner_champ = await push_champion(name="Thor", champion_class="Cosmic", has_prefight=True)
        owner_cu = await push_champion_user(data["owner"], owner_champ, stars=7, rank=3)
        response = await execute_post_request(
            _prefight_url(data["alliance"].id, data["war"].id),
            payload={
                "champion_user_id": str(owner_cu.id),
                "target_node_number": 5,
            },
            headers=data["headers_member"],
        )
        assert response.status_code == 201

    @pytest.mark.asyncio
    async def test_add_prefight_any_bg_member_can_target_any_node(self):
        """Owner can pre-fight a node where member is the attacker."""
        data = await _setup_prefight_scenario()
        owner_champ = await push_champion(name="Gamora", champion_class="Cosmic", has_prefight=True)
        owner_cu = await push_champion_user(data["owner"], owner_champ, stars=7, rank=3)
        response = await execute_post_request(
            _prefight_url(data["alliance"].id, data["war"].id),
            payload={
                "champion_user_id": str(owner_cu.id),
                "target_node_number": 5,
            },
            headers=data["headers_owner"],
        )
        assert response.status_code == 201

    @pytest.mark.asyncio
    async def test_add_prefight_defense_conflict_rejected(self):
        """Champion already in alliance defense cannot be pre-fight provider."""
        data = await _setup_prefight_scenario()
        defense_champ = await push_champion(
            name="Captain America", champion_class="Science", has_prefight=True
        )
        defense_cu = await push_champion_user(data["member"], defense_champ, stars=7, rank=3)
        plan = await push_plan(data["alliance"].id, battlegroup=1, active=True)
        await push_plan_node(plan, 3, defense_cu)
        response = await execute_post_request(
            _prefight_url(data["alliance"].id, data["war"].id),
            payload={
                "champion_user_id": str(defense_cu.id),
                "target_node_number": 5,
            },
            headers=data["headers_member"],
        )
        assert response.status_code == 409

    @pytest.mark.asyncio
    async def test_add_prefight_slot_limit_enforced(self):
        """Member cannot exceed 3 combined node+synergy+prefight slots."""
        data = await _setup_prefight_scenario()
        alliance = data["alliance"]
        war = data["war"]
        member = data["member"]
        headers_member = data["headers_member"]
        headers_owner = data["headers_owner"]

        # member already has 1 node attacker (attacker_cu on node 5, tier 1 lane 5)
        # add 2 more node attackers on other zones (tier 2 lane 1, mini boss group 1) (total 3)
        for node, (name, cls) in zip(
            (19, 37), [("Black Panther", "Cosmic"), ("Captain Marvel", "Cosmic")], strict=True
        ):
            champ = await push_champion(name=name, champion_class=cls)
            cu = await push_champion_user(member, champ, stars=7, rank=3)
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
            await execute_post_request(
                f"/alliances/{alliance.id}/wars/{war.id}/bg/1/node/{node}/attacker",
                payload={"champion_user_id": str(cu.id)},
                headers=headers_member,
            )

        # Now member has 3 node attackers → adding pre-fight must fail
        extra_champ = await push_champion(
            name="Black Widow", champion_class="Skill", has_prefight=True
        )
        extra_cu = await push_champion_user(member, extra_champ, stars=7, rank=3)
        response = await execute_post_request(
            _prefight_url(alliance.id, war.id),
            payload={"champion_user_id": str(extra_cu.id), "target_node_number": 5},
            headers=headers_member,
        )
        assert response.status_code == 409

    @pytest.mark.asyncio
    async def test_add_prefight_duplicate_rejected(self):
        """Same champion cannot be pre-fight provider twice."""
        data = await _setup_prefight_scenario()
        payload = {"champion_user_id": str(data["prefight_cu"].id), "target_node_number": 5}
        await execute_post_request(
            _prefight_url(data["alliance"].id, data["war"].id),
            payload=payload,
            headers=data["headers_member"],
        )
        response = await execute_post_request(
            _prefight_url(data["alliance"].id, data["war"].id),
            payload=payload,
            headers=data["headers_member"],
        )
        assert response.status_code == 409


async def _owner_attacks(data, node: int):
    """Owner defends and attacks `node`, so it can be a pre-fight target."""
    alliance_id, war_id = data["alliance"].id, data["war"].id
    defender = await push_champion(name=f"Defender {node}", champion_class="Science")
    await execute_post_request(
        f"/alliances/{alliance_id}/wars/{war_id}/bg/1/place",
        payload={
            "node_number": node,
            "champion_id": str(defender.id),
            "stars": 7,
            "rank": 3,
            "ascension": 0,
        },
        headers=data["headers_owner"],
    )
    attacker = await push_champion(name=f"Attacker {node}", champion_class="Mutant")
    attacker_cu = await push_champion_user(data["owner"], attacker, stars=7, rank=3)
    await execute_post_request(
        f"/alliances/{alliance_id}/wars/{war_id}/bg/1/node/{node}/attacker",
        payload={"champion_user_id": str(attacker_cu.id)},
        headers=data["headers_owner"],
    )


class TestPrefightProviderLanes:
    @pytest.mark.asyncio
    async def test_prefight_rejected_outside_provider_lane(self):
        """The provider attacks node 5 (tier 1 lane 5): pre-fighting node 2 (lane 2) is a 409."""
        data = await _setup_prefight_scenario()
        await _owner_attacks(data, 2)
        response = await execute_post_request(
            _prefight_url(data["alliance"].id, data["war"].id),
            payload={"champion_user_id": str(data["prefight_cu"].id), "target_node_number": 2},
            headers=data["headers_member"],
        )
        assert response.status_code == 409
        assert response.json()["message"] == node_outside_member_lanes(2)

    @pytest.mark.asyncio
    async def test_prefight_accepted_on_same_lane_for_provider(self):
        """Provider attacks node 5 (lane 5); pre-fighting node 14 (same lane) is accepted."""
        data = await _setup_prefight_scenario()
        await _owner_attacks(data, 14)
        response = await execute_post_request(
            _prefight_url(data["alliance"].id, data["war"].id),
            payload={"champion_user_id": str(data["prefight_cu"].id), "target_node_number": 14},
            headers=data["headers_member"],
        )
        assert response.status_code == 201

    @pytest.mark.asyncio
    async def test_repeated_prefight_on_own_node_is_not_a_lane_conflict(self):
        """Second pre-fight of the same champion on node 14: the duplicate check answers, not lanes."""
        data = await _setup_prefight_scenario()
        await _owner_attacks(data, 14)
        url = _prefight_url(data["alliance"].id, data["war"].id)
        payload = {"champion_user_id": str(data["prefight_cu"].id), "target_node_number": 14}
        assert (
            await execute_post_request(url, payload=payload, headers=data["headers_member"])
        ).status_code == 201
        response = await execute_post_request(url, payload=payload, headers=data["headers_member"])
        assert response.status_code == 409
        assert response.json()["message"] == CHAMPION_ALREADY_PREFIGHT_ON_NODE

    @pytest.mark.asyncio
    async def test_prefight_accepted_on_tier_2_for_same_provider(self):
        """Node 19 is tier 2, independent of the provider's tier 1 lane: accepted."""
        data = await _setup_prefight_scenario()
        await _owner_attacks(data, 19)
        response = await execute_post_request(
            _prefight_url(data["alliance"].id, data["war"].id),
            payload={"champion_user_id": str(data["prefight_cu"].id), "target_node_number": 19},
            headers=data["headers_member"],
        )
        assert response.status_code == 201


class TestAddPrefightHasPrefightFlag:
    @pytest.mark.asyncio
    async def test_add_prefight_champion_without_has_prefight_rejected(self):
        data = await _setup_prefight_scenario()
        no_pf_champ = await push_champion("Thor", "Cosmic", has_prefight=False)
        no_pf_cu = await push_champion_user(
            data["member"],
            no_pf_champ,
        )
        url = _prefight_url(data["alliance"].id, data["war"].id)
        resp = await execute_post_request(
            url,
            payload={"champion_user_id": str(no_pf_cu.id), "target_node_number": 5},
            headers=data["headers_member"],
        )
        assert resp.status_code == 422


class TestPrefightMultiNode:
    @pytest.mark.asyncio
    async def test_same_champion_can_prefight_different_nodes(self):
        data = await _setup_prefight_scenario()
        second_champ = await push_champion("Captain Marvel", "Cosmic")
        second_cu = await push_champion_user(
            data["member"],
            second_champ,
        )
        alliance_id = data["alliance"].id
        war_id = data["war"].id
        # Place defender on node 14 (tier 1 lane 5, same lane as node 5)
        await execute_post_request(
            f"/alliances/{alliance_id}/wars/{war_id}/bg/1/place",
            payload={
                "node_number": 14,
                "champion_id": str(second_champ.id),
                "stars": 7,
                "rank": 3,
                "ascension": 0,
            },
            headers=data["headers_owner"],
        )
        # Assign attacker to node 14
        await execute_post_request(
            f"/alliances/{alliance_id}/wars/{war_id}/bg/1/node/14/attacker",
            payload={"champion_user_id": str(second_cu.id)},
            headers=data["headers_member"],
        )
        url = _prefight_url(alliance_id, war_id)
        resp1 = await execute_post_request(
            url,
            payload={"champion_user_id": str(data["prefight_cu"].id), "target_node_number": 5},
            headers=data["headers_member"],
        )
        assert resp1.status_code == 201
        # Same champion, different node → 201
        resp2 = await execute_post_request(
            url,
            payload={"champion_user_id": str(data["prefight_cu"].id), "target_node_number": 14},
            headers=data["headers_member"],
        )
        assert resp2.status_code == 201

    @pytest.mark.asyncio
    async def test_same_champion_same_node_duplicate_still_rejected(self):
        data = await _setup_prefight_scenario()
        url = _prefight_url(data["alliance"].id, data["war"].id)
        payload = {"champion_user_id": str(data["prefight_cu"].id), "target_node_number": 5}
        resp1 = await execute_post_request(url, payload=payload, headers=data["headers_member"])
        assert resp1.status_code == 201
        resp2 = await execute_post_request(url, payload=payload, headers=data["headers_member"])
        assert resp2.status_code == 409


class TestGetAvailablePrefightAttackers:
    @pytest.mark.asyncio
    async def test_returns_only_has_prefight_champions(self):
        data = await _setup_prefight_scenario()
        url = f"/alliances/{data['alliance'].id}/wars/{data['war'].id}/bg/1/available-prefight-attackers"
        resp = await execute_get_request(url, headers=data["headers_member"])
        assert resp.status_code == 200
        ids = [item["champion_user_id"] for item in resp.json()]
        # prefight_cu has has_prefight=True → included
        assert str(data["prefight_cu"].id) in ids
        # attacker_cu has has_prefight=False → excluded
        assert str(data["attacker_cu"].id) not in ids

    @pytest.mark.asyncio
    async def test_returns_200_list(self):
        data = await _setup_prefight_scenario()
        url = f"/alliances/{data['alliance'].id}/wars/{data['war'].id}/bg/1/available-prefight-attackers"
        resp = await execute_get_request(url, headers=data["headers_member"])
        assert resp.status_code == 200
        assert isinstance(resp.json(), list)

    @pytest.mark.asyncio
    async def test_omits_rank_signature_and_ascension(self):
        data = await _setup_prefight_scenario()
        url = f"/alliances/{data['alliance'].id}/wars/{data['war'].id}/bg/1/available-prefight-attackers"
        resp = await execute_get_request(url, headers=data["headers_member"])
        assert resp.status_code == 200
        for item in resp.json():
            assert {"rarity", "signature", "ascension"}.isdisjoint(item)
            assert item["champion_class"]

    @pytest.mark.asyncio
    async def test_keeps_one_entry_per_player_and_champion(self):
        """Two copies of a champion collapse into the highest one."""
        data = await _setup_prefight_scenario()
        lower_cu = await push_champion_user(data["member"], data["prefight_champ"], stars=6, rank=5)
        url = f"/alliances/{data['alliance'].id}/wars/{data['war'].id}/bg/1/available-prefight-attackers"
        resp = await execute_get_request(url, headers=data["headers_member"])
        assert resp.status_code == 200
        ids = [item["champion_user_id"] for item in resp.json()]
        assert str(data["prefight_cu"].id) in ids
        assert str(lower_cu.id) not in ids

    @pytest.mark.asyncio
    async def test_excludes_banned_champion(self):
        """Champion banned in the war does not appear in available-prefight-attackers."""
        data = await _setup_prefight_scenario()
        prefight_cu = data["prefight_cu"]
        new_war_id = await _war_banning(data, prefight_cu.champion_id)

        url = (
            f"/alliances/{data['alliance'].id}/wars/{new_war_id}/bg/1/available-prefight-attackers"
        )
        resp = await execute_get_request(url, headers=data["headers_member"])
        assert resp.status_code == 200
        ids = [item["champion_user_id"] for item in resp.json()]
        assert str(prefight_cu.id) not in ids


class TestRemoveAttackerCascade:
    @pytest.mark.asyncio
    async def test_remove_attacker_deletes_prefight_on_node(self):
        """Removing a node attacker cascades and deletes prefight entries targeting that node."""
        data = await _setup_prefight_scenario()
        alliance = data["alliance"]
        war = data["war"]

        # Add a prefight targeting node 5 (where attacker_cu is assigned)
        await execute_post_request(
            _prefight_url(alliance.id, war.id),
            payload={"champion_user_id": str(data["prefight_cu"].id), "target_node_number": 5},
            headers=data["headers_member"],
        )

        # Verify the prefight exists
        get_resp = await execute_get_request(
            _prefight_url(alliance.id, war.id),
            headers=data["headers_member"],
        )
        assert len(get_resp.json()) == 1

        # Remove the attacker from node 5
        await execute_delete_request(
            f"/alliances/{alliance.id}/wars/{war.id}/bg/1/node/5/attacker",
            headers=data["headers_member"],
        )

        # Prefight targeting node 5 must have been cascade-deleted
        get_resp2 = await execute_get_request(
            _prefight_url(alliance.id, war.id),
            headers=data["headers_member"],
        )
        assert get_resp2.json() == []


class TestRemovePrefight:
    @pytest.mark.asyncio
    async def test_remove_prefight_success(self):
        data = await _setup_prefight_scenario()
        url = _prefight_url(data["alliance"].id, data["war"].id)
        created = await execute_post_request(
            url,
            payload={"champion_user_id": str(data["prefight_cu"].id), "target_node_number": 5},
            headers=data["headers_member"],
        )
        response = await execute_delete_request(
            f"{url}/{created.json()['id']}", headers=data["headers_member"]
        )
        assert response.status_code == 204

    @pytest.mark.asyncio
    async def test_remove_prefight_keeps_the_same_champion_on_other_nodes(self):
        data = await _setup_prefight_scenario()
        alliance_id, war_id = data["alliance"].id, data["war"].id
        await _occupy_node_19(data)
        for node in (5, 19):
            added = await execute_post_request(
                _prefight_url(alliance_id, war_id),
                payload={
                    "champion_user_id": str(data["prefight_cu"].id),
                    "target_node_number": node,
                },
                headers=data["headers_member"],
            )
            assert added.status_code == 201

        response = await execute_delete_request(
            f"{_prefight_url(alliance_id, war_id)}/{added.json()['id']}",
            headers=data["headers_member"],
        )
        assert response.status_code == 204

        remaining = await execute_get_request(
            _prefight_url(alliance_id, war_id), headers=data["headers_member"]
        )
        assert [p["target_node_number"] for p in remaining.json()] == [5]

    @pytest.mark.asyncio
    async def test_remove_prefight_not_found(self):
        data = await _setup_prefight_scenario()
        response = await execute_delete_request(
            f"{_prefight_url(data['alliance'].id, data['war'].id)}/{uuid.uuid4()}",
            headers=data["headers_member"],
        )
        assert response.status_code == 404


# ─── TestPrefightServiceCoverage ──────────────────────────


class TestPrefightServiceCoverage:
    """Targets uncovered WarService prefight lines: L1206, L1220, L1230, L1249."""

    @pytest.mark.asyncio
    async def test_add_prefight_unknown_champion_user_returns_404(self):  # L1206
        data = await _setup_prefight_scenario()
        resp = await execute_post_request(
            _prefight_url(data["alliance"].id, data["war"].id),
            payload={"champion_user_id": str(uuid.uuid4()), "target_node_number": 5},
            headers=data["headers_member"],
        )
        assert resp.status_code == 404

    @pytest.mark.asyncio
    async def test_add_prefight_champion_without_prefight_ability_returns_422(self):  # L1220
        data = await _setup_prefight_scenario()
        # Push a champion where has_prefight=False (the default)
        no_prefight_champ = await push_champion(name="Gamora", champion_class="Cosmic")
        no_prefight_cu = await push_champion_user(data["member"], no_prefight_champ)
        resp = await execute_post_request(
            _prefight_url(data["alliance"].id, data["war"].id),
            payload={"champion_user_id": str(no_prefight_cu.id), "target_node_number": 5},
            headers=data["headers_member"],
        )
        assert resp.status_code == 422

    @pytest.mark.asyncio
    async def test_add_prefight_provider_wrong_bg_returns_403(self):  # L1230
        data = await _setup_prefight_scenario()
        # Move member to BG2 — game_account.alliance_group becomes 2
        await execute_patch_request(
            f"/alliances/{data['alliance'].id}/members/{data['member'].id}/group",
            payload={"group": 2},
            headers=data["headers_owner"],
        )
        # Prefight_cu (now BG2) targeting BG1 node → 403
        resp = await execute_post_request(
            _prefight_url(data["alliance"].id, data["war"].id, battlegroup=1),
            payload={"champion_user_id": str(data["prefight_cu"].id), "target_node_number": 5},
            headers=data["headers_member"],
        )
        assert resp.status_code == 403

    @pytest.mark.asyncio
    async def test_add_prefight_target_node_without_attacker_returns_422(self):  # L1249
        data = await _setup_prefight_scenario()
        # Place defender on node 6 but do NOT assign an attacker
        await execute_post_request(
            f"/alliances/{data['alliance'].id}/wars/{data['war'].id}/bg/1/place",
            payload={
                "node_number": 6,
                "champion_id": str(data["prefight_cu"].champion_id),
                "stars": 7,
                "rank": 3,
                "ascension": 0,
            },
            headers=data["headers_owner"],
        )
        resp = await execute_post_request(
            _prefight_url(data["alliance"].id, data["war"].id),
            payload={"champion_user_id": str(data["prefight_cu"].id), "target_node_number": 6},
            headers=data["headers_member"],
        )
        assert resp.status_code == 422

    @pytest.mark.asyncio
    async def test_add_prefight_target_node_no_defender_returns_422(self):  # L1319
        """Target node with no defender placed in this war+BG returns 422."""
        data = await _setup_prefight_scenario()
        resp = await execute_post_request(
            _prefight_url(data["alliance"].id, data["war"].id),
            payload={"champion_user_id": str(data["prefight_cu"].id), "target_node_number": 42},
            headers=data["headers_member"],
        )
        assert resp.status_code == 422

    @pytest.mark.asyncio
    async def test_add_prefight_banned_champion_returns_409(self):  # L1338
        """Prefight provider whose champion is banned in the war is rejected with 409."""
        data = await _setup_prefight_scenario()
        prefight_cu = data["prefight_cu"]
        new_war_id = await _war_banning(data, prefight_cu.champion_id)
        resp = await execute_post_request(
            _prefight_url(data["alliance"].id, new_war_id),
            payload={"champion_user_id": str(prefight_cu.id), "target_node_number": 5},
            headers=data["headers_member"],
        )
        assert resp.status_code == 409


class TestAvailablePrefightAttackersNodeLanes:
    @pytest.mark.asyncio
    async def test_provider_on_other_lane_is_hidden_when_node_given(self):
        data = await _setup_prefight_scenario()
        await _owner_attacks(data, 2)
        url = f"/alliances/{data['alliance'].id}/wars/{data['war'].id}/bg/1/available-prefight-attackers"
        headers = data["headers_member"]

        scoped = await execute_get_request(f"{url}?node_number=2", headers=headers)
        assert "Quake" not in [a["champion_name"] for a in scoped.json()]
        unscoped = await execute_get_request(url, headers=headers)
        assert "Quake" in [a["champion_name"] for a in unscoped.json()]
