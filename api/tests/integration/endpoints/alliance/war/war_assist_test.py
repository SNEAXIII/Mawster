"""Integration tests for war assist endpoints — covers WarService lines 932-994."""

import uuid

import pytest
from sqlmodel import col, select
from sqlmodel.ext.asyncio.session import AsyncSession

from src.enums.Roles import Roles
from src.enums.SeasonFormat import SeasonFormat
from src.enums.SeasonStatus import SeasonStatus
from src.Messages.war_messages import (
    KO_COUNT_NO_ASSIST_ASSIGNED,
    ko_total_exceeds_format,
    node_outside_member_lanes,
)
from src.models import User
from src.models.war.Season import Season
from src.models.war.War import War
from src.models.war.WarDefensePlacement import WarDefensePlacement
from tests.integration.endpoints.setup.game_setup import (
    get_game_account,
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
from tests.utils.utils_db import load_objects, sqlite_async_engine

USER3_ID = uuid.UUID("00000000-0000-0000-0000-000000000003")
OPPONENT = "Enemy Alliance"


def _assist_url(alliance_id, war_id, battlegroup=1, node_number=10):
    return f"/alliances/{alliance_id}/wars/{war_id}/bg/{battlegroup}/node/{node_number}/assist"


async def _node10(war_id) -> WarDefensePlacement:
    async with AsyncSession(sqlite_async_engine) as session:
        return (
            await session.exec(
                select(WarDefensePlacement).where(
                    WarDefensePlacement.war_id == war_id, WarDefensePlacement.node_number == 10
                )
            )
        ).one()


async def _set_assist_ko(war_id, assist_ko_count: int) -> None:
    placement = await _node10(war_id)
    placement.assist_ko_count = assist_ko_count
    await load_objects([placement])


def _war_url(data, suffix: str) -> str:
    return f"/alliances/{data['alliance'].id}/wars/{data['war'].id}/bg/1/node/10/{suffix}"


async def _patch_ko(data, suffix: str, ko_count: int, headers=None):
    return await execute_patch_request(
        _war_url(data, suffix),
        payload={"ko_count": ko_count},
        headers=headers or data["headers_user3"],
    )


async def _assign(data, champion_user_id, headers=None):
    return await execute_post_request(
        _assist_url(data["alliance"].id, data["war"].id),
        payload={"champion_user_id": str(champion_user_id)},
        headers=headers or data["headers_user3"],
    )


async def _setup_assist_scenario():
    """
    Setup:
    - owner (officer, BG1) + member (BG1) in same alliance
    - war declared
    - defender placed on node 10 (owner places)
    - attacker assigned on node 10 (member's champion)
    - USER3 in BG1 with their own champion (for assist, different game account)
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

    # USER3: second member with a different game account, force into alliance BG1
    user3 = User(
        id=USER3_ID,
        login="user3",
        email="user3@test.com",
        role=Roles.USER,
        discord_id="discord_user3_assist",
    )
    acc3 = get_game_account(user_id=USER3_ID, game_pseudo="Assistor")
    acc3.alliance_id = alliance.id
    acc3.alliance_group = 1
    await load_objects([user3, acc3])

    headers_owner = create_auth_headers(user_id=str(USER_ID))
    headers_member = create_auth_headers(user_id=str(USER2_ID))
    headers_user3 = create_auth_headers(user_id=str(USER3_ID))

    # Put owner + member in BG1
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

    war = War(
        id=uuid.uuid4(),
        alliance_id=alliance.id,
        opponent_name=OPPONENT,
        created_by_id=owner.id,
    )
    await load_objects([war])

    # Place defender on node 10
    defender_champ = await push_champion(name="Spider-Man", champion_class="Science")
    await execute_post_request(
        f"/alliances/{alliance.id}/wars/{war.id}/bg/1/place",
        payload={
            "node_number": 10,
            "champion_id": str(defender_champ.id),
            "stars": 7,
            "rank": 3,
            "ascension": 0,
        },
        headers=headers_owner,
    )

    # Assign attacker: member's champion
    attacker_champ = await push_champion(name="Wolverine", champion_class="Mutant")
    attacker_cu = await push_champion_user(member, attacker_champ, stars=7, rank=3)
    await execute_post_request(
        f"/alliances/{alliance.id}/wars/{war.id}/bg/1/node/10/attacker",
        payload={"champion_user_id": str(attacker_cu.id)},
        headers=headers_member,
    )

    # Assistor: acc3's champion (different game account, same BG as BG1)
    assist_champ = await push_champion(name="Deadpool", champion_class="Mutant")
    assist_cu = await push_champion_user(acc3, assist_champ, stars=7, rank=3)

    return {
        "alliance": alliance,
        "owner": owner,
        "member": member,
        "user3": user3,
        "acc3": acc3,
        "war": war,
        "attacker_cu": attacker_cu,
        "assist_cu": assist_cu,
        "headers_owner": headers_owner,
        "headers_member": headers_member,
        "headers_user3": headers_user3,
    }


class TestAssignAssist:
    @pytest.mark.asyncio
    async def test_assign_assist_success(self):
        """USER3 (different game account, same BG) can assign assist on node 10 (L932-973)."""
        data = await _setup_assist_scenario()
        response = await execute_post_request(
            _assist_url(data["alliance"].id, data["war"].id),
            payload={"champion_user_id": str(data["assist_cu"].id)},
            headers=data["headers_user3"],
        )
        assert response.status_code == 200
        body = response.json()
        assert body["assistor_champion_user_id"] == str(data["assist_cu"].id)
        assert body["is_assisted"] is True
        assert body["assist_ko_count"] == 0

    @pytest.mark.asyncio
    async def test_assign_assist_no_defender_on_node_returns_404(self):
        """Node with no defender placed returns 404 (L933-934)."""
        data = await _setup_assist_scenario()
        response = await execute_post_request(
            _assist_url(data["alliance"].id, data["war"].id, node_number=99),
            payload={"champion_user_id": str(data["assist_cu"].id)},
            headers=data["headers_user3"],
        )
        assert response.status_code == 404

    @pytest.mark.asyncio
    async def test_assign_assist_no_attacker_assigned_returns_422(self):
        """Node has a defender but no attacker yet — assist rejected (L935-939)."""
        data = await _setup_assist_scenario()
        # Place a second defender on node 20 with no attacker assigned
        extra_champ = await push_champion(name="Thor", champion_class="Cosmic")
        await execute_post_request(
            f"/alliances/{data['alliance'].id}/wars/{data['war'].id}/bg/1/place",
            payload={
                "node_number": 20,
                "champion_id": str(extra_champ.id),
                "stars": 7,
                "rank": 3,
                "ascension": 0,
            },
            headers=data["headers_owner"],
        )
        response = await execute_post_request(
            _assist_url(data["alliance"].id, data["war"].id, node_number=20),
            payload={"champion_user_id": str(data["assist_cu"].id)},
            headers=data["headers_user3"],
        )
        assert response.status_code == 422

    @pytest.mark.asyncio
    async def test_assign_assist_unknown_champion_user_returns_404(self):
        """Non-existent champion_user_id returns 404 (L947-950)."""
        data = await _setup_assist_scenario()
        response = await execute_post_request(
            _assist_url(data["alliance"].id, data["war"].id),
            payload={"champion_user_id": str(uuid.uuid4())},
            headers=data["headers_user3"],
        )
        assert response.status_code == 404

    @pytest.mark.asyncio
    async def test_assign_assist_champion_not_in_alliance_bg_returns_403(self):
        """Assistor's game account must be in the same alliance+BG (L953-958)."""
        data = await _setup_assist_scenario()
        # Move acc3 to BG2 via the alliance members endpoint
        await execute_patch_request(
            f"/alliances/{data['alliance'].id}/members/{data['acc3'].id}/group",
            payload={"group": 2},
            headers=data["headers_owner"],
        )
        response = await execute_post_request(
            _assist_url(data["alliance"].id, data["war"].id, battlegroup=1),
            payload={"champion_user_id": str(data["assist_cu"].id)},
            headers=data["headers_user3"],
        )
        assert response.status_code == 403

    @pytest.mark.asyncio
    async def test_assign_assist_same_account_as_attacker_returns_409(self):
        """Assistor from same game account as the node attacker is rejected (L965-966)."""
        data = await _setup_assist_scenario()
        # Member assigns their OWN second champion as assist — same game account as the attacker
        second_champ = await push_champion(name="Captain America", champion_class="Science")
        second_cu = await push_champion_user(data["member"], second_champ, stars=7, rank=3)
        response = await execute_post_request(
            _assist_url(data["alliance"].id, data["war"].id),
            payload={"champion_user_id": str(second_cu.id)},
            headers=data["headers_member"],
        )
        assert response.status_code == 409


class TestRemoveAssist:
    @pytest.mark.asyncio
    async def test_remove_assist_success(self):
        """Removing an assigned assist clears it from the placement (L983-994)."""
        data = await _setup_assist_scenario()
        # Assign first
        await execute_post_request(
            _assist_url(data["alliance"].id, data["war"].id),
            payload={"champion_user_id": str(data["assist_cu"].id)},
            headers=data["headers_user3"],
        )
        response = await execute_delete_request(
            _assist_url(data["alliance"].id, data["war"].id),
            headers=data["headers_user3"],
        )
        assert response.status_code == 200
        body = response.json()
        assert body["assistor_champion_user_id"] is None
        assert body["is_assisted"] is False

    @pytest.mark.asyncio
    async def test_remove_assist_no_defender_returns_404(self):
        """Node without a defender returns 404 on remove (L984-985)."""
        data = await _setup_assist_scenario()
        response = await execute_delete_request(
            _assist_url(data["alliance"].id, data["war"].id, node_number=99),
            headers=data["headers_user3"],
        )
        assert response.status_code == 404

    @pytest.mark.asyncio
    async def test_remove_assist_none_assigned_returns_404(self):
        """Removing assist when none is assigned returns 404 (L986-987)."""
        data = await _setup_assist_scenario()
        # Node 10 has defender + attacker but no assist yet
        response = await execute_delete_request(
            _assist_url(data["alliance"].id, data["war"].id),
            headers=data["headers_member"],
        )
        assert response.status_code == 404


class TestAssistKoReset:
    @pytest.mark.asyncio
    async def test_remove_assist_resets_assist_ko(self):
        data = await _setup_assist_scenario()
        await _assign(data, data["assist_cu"].id)
        await _set_assist_ko(data["war"].id, 2)

        response = await execute_delete_request(
            _assist_url(data["alliance"].id, data["war"].id), headers=data["headers_user3"]
        )

        assert response.status_code == 200
        assert response.json()["assist_ko_count"] == 0
        assert (await _node10(data["war"].id)).assist_ko_count == 0

    @pytest.mark.asyncio
    async def test_changing_assistor_resets_assist_ko(self):
        data = await _setup_assist_scenario()
        await _assign(data, data["assist_cu"].id)
        await _set_assist_ko(data["war"].id, 2)
        other_champ = await push_champion(name="Hulk", champion_class="Science")
        other_cu = await push_champion_user(data["owner"], other_champ, stars=7, rank=3)

        response = await _assign(data, other_cu.id, headers=data["headers_owner"])

        assert response.status_code == 200
        assert response.json()["assistor_champion_user_id"] == str(other_cu.id)
        assert response.json()["assist_ko_count"] == 0

    @pytest.mark.asyncio
    async def test_reassigning_same_assistor_keeps_assist_ko(self):
        data = await _setup_assist_scenario()
        await _assign(data, data["assist_cu"].id)
        await _set_assist_ko(data["war"].id, 2)

        response = await _assign(data, data["assist_cu"].id)

        assert response.status_code == 200
        assert response.json()["assist_ko_count"] == 2

    @pytest.mark.asyncio
    async def test_remove_attacker_removes_assistor_and_resets_assist_ko(self):
        data = await _setup_assist_scenario()
        await _assign(data, data["assist_cu"].id)
        await _set_assist_ko(data["war"].id, 2)

        response = await execute_delete_request(
            f"/alliances/{data['alliance'].id}/wars/{data['war'].id}/bg/1/node/10/attacker",
            headers=data["headers_member"],
        )

        assert response.status_code == 200
        body = response.json()
        assert body["attacker_champion_user_id"] is None
        assert body["is_assisted"] is False
        assert body["assistor_champion_user_id"] is None
        assert body["assist_ko_count"] == 0
        placement = await _node10(data["war"].id)
        assert placement.assist_champion_user_id is None
        assert placement.assist_ko_count == 0


class TestUpdateAssistKo:
    @pytest.mark.asyncio
    async def test_update_assist_ko_success(self):
        data = await _setup_assist_scenario()
        await _assign(data, data["assist_cu"].id)

        response = await _patch_ko(data, "assist/ko", 1)

        assert response.status_code == 200
        assert response.json()["assist_ko_count"] == 1
        assert response.json()["ko_count"] == 0
        assert (await _node10(data["war"].id)).assist_ko_count == 1

    @pytest.mark.asyncio
    async def test_update_assist_ko_without_assistor_returns_400(self):
        data = await _setup_assist_scenario()

        response = await _patch_ko(data, "assist/ko", 1)

        assert response.status_code == 400
        assert response.json()["message"] == KO_COUNT_NO_ASSIST_ASSIGNED

    @pytest.mark.asyncio
    async def test_update_assist_ko_without_attacker_returns_400(self):
        data = await _setup_assist_scenario()
        await execute_delete_request(_war_url(data, "attacker"), headers=data["headers_member"])

        response = await _patch_ko(data, "assist/ko", 1)

        assert response.status_code == 400

    @pytest.mark.asyncio
    async def test_update_assist_ko_blocked_when_completed(self):
        data = await _setup_assist_scenario()
        await _assign(data, data["assist_cu"].id)
        await execute_patch_request(
            _war_url(data, "complete"), payload={}, headers=data["headers_member"]
        )

        response = await _patch_ko(data, "assist/ko", 1)

        assert response.status_code == 409

    @pytest.mark.asyncio
    async def test_update_assist_ko_non_member_returns_403(self):
        data = await _setup_assist_scenario()
        await _assign(data, data["assist_cu"].id)
        outsider = User(
            id=uuid.UUID("00000000-0000-0000-0000-000000000009"),
            login="outsider",
            email="outsider@test.com",
            role=Roles.USER,
            discord_id="discord_outsider_assist_ko",
        )
        await load_objects([outsider])

        response = await _patch_ko(
            data, "assist/ko", 1, headers=create_auth_headers(user_id=str(outsider.id))
        )

        assert response.status_code == 403

    @pytest.mark.asyncio
    async def test_war_progress_counts_both_kos(self):
        data = await _setup_assist_scenario()
        await _assign(data, data["assist_cu"].id)
        await _patch_ko(data, "ko", 1)
        await _patch_ko(data, "assist/ko", 2)

        response = await execute_get_request(
            f"/alliances/{data['alliance'].id}/wars/{data['war'].id}/bg/1",
            headers=data["headers_owner"],
        )

        assert response.json()["progress"]["ko_count"] == 3

    @pytest.mark.asyncio
    async def test_assist_ko_capped_by_attacker_ko(self):
        data = await _setup_assist_scenario()
        await _assign(data, data["assist_cu"].id)
        assert (await _patch_ko(data, "ko", 2)).status_code == 200

        response = await _patch_ko(data, "assist/ko", 2)

        assert response.status_code == 422
        assert response.json()["message"] == ko_total_exceeds_format(3)
        assert (await _patch_ko(data, "assist/ko", 1)).status_code == 200

    @pytest.mark.asyncio
    async def test_attacker_ko_capped_by_assist_ko(self):
        data = await _setup_assist_scenario()
        await _assign(data, data["assist_cu"].id)
        assert (await _patch_ko(data, "assist/ko", 2)).status_code == 200

        response = await _patch_ko(data, "ko", 2)

        assert response.status_code == 422
        assert response.json()["message"] == ko_total_exceeds_format(3)
        assert (await _patch_ko(data, "ko", 1)).status_code == 200


async def _attack_node(data, node: int, account, champion_name: str):
    """Places a defender on `node` and makes `account` attack it."""
    base = f"/alliances/{data['alliance'].id}/wars/{data['war'].id}/bg/1"
    defender = await push_champion(name=f"Defender {node}", champion_class="Science")
    await execute_post_request(
        f"{base}/place",
        payload={
            "node_number": node,
            "champion_id": str(defender.id),
            "stars": 7,
            "rank": 3,
            "ascension": 0,
        },
        headers=data["headers_owner"],
    )
    champ = await push_champion(name=champion_name, champion_class="Skill")
    cu = await push_champion_user(account, champ, stars=7, rank=3)
    response = await execute_post_request(
        f"{base}/node/{node}/attacker",
        payload={"champion_user_id": str(cu.id)},
        headers=data["headers_owner"],
    )
    assert response.status_code == 200


class TestAssistLanes:
    """Node 10 sits in tier 1 lane 1 ({1, 10}); node 2 in lane 2 ({2, 11})."""

    @pytest.mark.asyncio
    async def test_assist_outside_assistor_lane_is_refused(self):
        data = await _setup_assist_scenario()
        await _attack_node(data, 2, data["acc3"], "Blade")

        response = await _assign(data, data["assist_cu"].id)

        assert response.status_code == 409
        assert response.json()["message"] == node_outside_member_lanes(10)

    @pytest.mark.asyncio
    async def test_assist_inside_assistor_lane_is_accepted(self):
        data = await _setup_assist_scenario()
        await _attack_node(data, 1, data["acc3"], "Blade")

        response = await _assign(data, data["assist_cu"].id)

        assert response.status_code == 200

    @pytest.mark.asyncio
    async def test_big_thing_accepts_any_assist(self):
        data = await _setup_assist_scenario()
        await load_objects(
            [Season(number=2, status=SeasonStatus.UPCOMING, format=SeasonFormat.BIG_THING)]
        )
        await _attack_node(data, 2, data["acc3"], "Blade")

        response = await _assign(data, data["assist_cu"].id)

        assert response.status_code == 200

    @pytest.mark.asyncio
    async def test_prefight_refused_outside_assisted_node_lane(self):
        data = await _setup_assist_scenario()
        await _attack_node(data, 2, data["owner"], "Blade")
        assert (await _assign(data, data["assist_cu"].id)).status_code == 200
        quake = await push_champion(name="Quake", champion_class="Science", has_prefight=True)
        quake_cu = await push_champion_user(data["acc3"], quake, stars=7, rank=3)

        response = await execute_post_request(
            f"/alliances/{data['alliance'].id}/wars/{data['war'].id}/bg/1/prefight",
            payload={"champion_user_id": str(quake_cu.id), "target_node_number": 2},
            headers=data["headers_user3"],
        )

        assert response.status_code == 409
        assert response.json()["message"] == node_outside_member_lanes(2)


class TestAvailableAttackersForAssist:
    @staticmethod
    async def _accounts(data, query: str = "") -> set[str]:
        response = await execute_get_request(
            f"/alliances/{data['alliance'].id}/wars/{data['war'].id}"
            f"/bg/1/available-attackers{query}",
            headers=data["headers_owner"],
        )
        assert response.status_code == 200
        return {entry["game_account_id"] for entry in response.json()}

    @pytest.mark.asyncio
    async def test_assist_node_hides_off_lane_accounts(self):
        data = await _setup_assist_scenario()
        await _attack_node(data, 2, data["acc3"], "Blade")
        acc3 = str(data["acc3"].id)

        assert acc3 not in await self._accounts(data, "?assist_node_number=10")
        assert acc3 in await self._accounts(data, "?assist_node_number=11")

    @pytest.mark.asyncio
    async def test_listing_unchanged_without_assist_node(self):
        data = await _setup_assist_scenario()
        await _attack_node(data, 2, data["acc3"], "Blade")

        assert str(data["acc3"].id) in await self._accounts(data)

    @pytest.mark.asyncio
    async def test_prefight_listing_hides_provider_off_its_assisted_lane(self):
        data = await _setup_assist_scenario()
        assert (await _assign(data, data["assist_cu"].id)).status_code == 200
        quake = await push_champion(name="Quake", champion_class="Science", has_prefight=True)
        await push_champion_user(data["acc3"], quake, stars=7, rank=3)
        base = f"/alliances/{data['alliance'].id}/wars/{data['war'].id}/bg/1"

        async def providers(node: int) -> set[str]:
            response = await execute_get_request(
                f"{base}/available-prefight-attackers?node_number={node}",
                headers=data["headers_owner"],
            )
            assert response.status_code == 200
            return {entry["game_account_id"] for entry in response.json()}

        assert str(data["acc3"].id) not in await providers(2)
        assert str(data["acc3"].id) in await providers(1)


async def _assisted_placements(war_id) -> list[WarDefensePlacement]:
    async with AsyncSession(sqlite_async_engine) as session:
        return list(
            (
                await session.exec(
                    select(WarDefensePlacement).where(
                        WarDefensePlacement.war_id == war_id,
                        col(WarDefensePlacement.assist_champion_user_id).is_not(None),
                    )
                )
            ).all()
        )


async def _place(data, champion_id, rank: int = 3):
    return await execute_post_request(
        f"/alliances/{data['alliance'].id}/wars/{data['war'].id}/bg/1/place",
        payload={
            "node_number": 10,
            "champion_id": str(champion_id),
            "stars": 7,
            "rank": rank,
            "ascension": 0,
        },
        headers=data["headers_owner"],
    )


class TestDefenderChangeDropsAssist:
    @pytest.mark.asyncio
    async def test_removing_defender_removes_assistor(self):
        data = await _setup_assist_scenario()
        await _assign(data, data["assist_cu"].id)
        await _set_assist_ko(data["war"].id, 2)

        response = await execute_delete_request(
            _war_url(data, "").rstrip("/"), headers=data["headers_owner"]
        )

        assert response.status_code == 204
        assert await _assisted_placements(data["war"].id) == []
        async with AsyncSession(sqlite_async_engine) as session:
            remaining = (
                await session.exec(
                    select(WarDefensePlacement).where(
                        WarDefensePlacement.war_id == data["war"].id,
                        WarDefensePlacement.node_number == 10,
                    )
                )
            ).all()
        assert remaining == []

    @pytest.mark.asyncio
    async def test_clearing_battlegroup_removes_assistors(self):
        data = await _setup_assist_scenario()
        await _assign(data, data["assist_cu"].id)

        response = await execute_delete_request(
            f"/alliances/{data['alliance'].id}/wars/{data['war'].id}/bg/1/clear",
            headers=data["headers_owner"],
        )

        assert response.status_code == 200
        assert await _assisted_placements(data["war"].id) == []

    @pytest.mark.asyncio
    async def test_replacing_defender_with_another_champion_drops_assist(self):
        data = await _setup_assist_scenario()
        await _assign(data, data["assist_cu"].id)
        await _set_assist_ko(data["war"].id, 2)
        other = await push_champion(name="Magneto", champion_class="Mutant")

        response = await _place(data, other.id)

        assert response.status_code == 201
        body = response.json()
        assert body["assistor_champion_user_id"] is None
        assert body["is_assisted"] is False
        assert body["assist_ko_count"] == 0
        placement = await _node10(data["war"].id)
        assert placement.champion_id == other.id
        assert placement.assist_champion_user_id is None
        assert placement.assist_ko_count == 0

    @pytest.mark.asyncio
    async def test_replacing_same_defender_with_another_rank_keeps_assist(self):
        data = await _setup_assist_scenario()
        await _assign(data, data["assist_cu"].id)
        await _set_assist_ko(data["war"].id, 2)
        before = await _node10(data["war"].id)

        response = await _place(data, before.champion_id, rank=4)

        assert response.status_code == 201
        body = response.json()
        assert body["assistor_champion_user_id"] == str(data["assist_cu"].id)
        assert body["assist_ko_count"] == 2
        placement = await _node10(data["war"].id)
        assert placement.rank == 4
        assert placement.assist_champion_user_id == data["assist_cu"].id
        assert placement.assist_ko_count == 2
