"""Integration tests for alliance member endpoints."""

import uuid

import pytest
from sqlmodel import col, select

from main import app
from src.enums.SeasonFormat import SeasonFormat
from src.Messages.alliance_messages import (
    CANNOT_CLEAR_OWN_DEFENSE,
    OFFICER_CANNOT_REMOVE_OFFICER,
)
from src.models.alliance.DefensePlan import DefensePlan, DefensePlanNode
from src.models.Base import utcnow
from src.models.champion.RequestedUpgrade import RequestedUpgrade
from src.models.user.GameAccount import GameAccount
from src.utils.db import get_session
from tests.integration.endpoints.setup.defense_setup import (
    push_plan,
    push_plan_node,
    setup_defense_bg,
)
from tests.integration.endpoints.setup.game_setup import (
    push_alliance_with_owner,
    push_champion,
    push_champion_user,
    push_game_account,
    push_member,
    push_officer,
)
from tests.integration.endpoints.setup.user_setup import get_generic_user
from tests.utils.utils_client import (
    create_auth_headers,
    execute_delete_request,
    execute_get_request,
    execute_patch_request,
    execute_post_request,
    execute_put_request,
)
from tests.utils.utils_constant import (
    DISCORD_ID_2,
    GAME_PSEUDO,
    GAME_PSEUDO_2,
    GAME_PSEUDO_3,
    USER2_EMAIL,
    USER2_ID,
    USER2_LOGIN,
    USER_ID,
)
from tests.utils.utils_db import get_test_session, load_objects

app.dependency_overrides[get_session] = get_test_session

HEADERS_USER1 = create_auth_headers(user_id=str(USER_ID))
HEADERS_USER2 = create_auth_headers(user_id=str(USER2_ID))

ENDPOINT = "/alliances"
USER3_EMAIL = "user3@gmail.com"

# ---------------------------------------------------------------------------
# Helpers
# ---------------------------------------------------------------------------


async def _setup_2_users():
    """Insert two standard test users."""
    u1 = get_generic_user(is_base_id=True)
    u2 = get_generic_user(login=USER2_LOGIN, email=USER2_EMAIL)
    u2.id = USER2_ID
    u2.discord_id = DISCORD_ID_2
    await load_objects([u1, u2])


async def _push_placement(alliance, account, node_number, champion_name, battlegroup=1):
    """Put one of the account's champions on a node of its own plan. Returns the node."""
    champion = await push_champion(name=champion_name, champion_class="Science")
    champion_user = await push_champion_user(account, champion)
    plan = await push_plan(alliance.id, battlegroup, name=f"Plan {node_number}")
    return await push_plan_node(plan, node_number, champion_user)


async def _push_member_in_group(alliance, user_id, game_pseudo, group):
    """Add a member to the alliance, already assigned to a battlegroup."""
    member = await push_member(alliance, user_id=user_id, game_pseudo=game_pseudo)
    member.alliance_group = group
    await load_objects([member])
    return member


async def _push_upgrade_request(account, champion_name, requester, rarity="7r5", done_at=None):
    """Ask for a rank-up on one of the account's champions. Returns the request."""
    champion = await push_champion(name=champion_name, champion_class="Science")
    champion_user = await push_champion_user(account, champion)
    request = RequestedUpgrade(
        champion_user_id=champion_user.id,
        requester_game_account_id=requester.id,
        requested_stars=int(rarity[0]),
        requested_rank=int(rarity[2]),
        done_at=done_at,
    )
    await load_objects([request])
    return request


async def _upgrade_request_ids(session):
    result = await session.exec(select(RequestedUpgrade))
    return {r.id for r in result.all()}


async def _node_players(session, alliance_id) -> dict[uuid.UUID, uuid.UUID | None]:
    """Every node of the alliance's plans, mapped to the Player's roster entry on it."""
    result = await session.exec(
        select(DefensePlanNode.id, DefensePlanNode.champion_user_id)
        .join(DefensePlan, col(DefensePlan.id) == DefensePlanNode.plan_id)
        .where(DefensePlan.alliance_id == alliance_id)
    )
    return dict(result.all())


# =========================================================================
# POST /alliances  (create)
# =========================================================================


class TestRemoveMember:
    @pytest.mark.asyncio
    async def test_owner_can_remove_regular_member(self):
        await _setup_2_users()
        alliance, _ = await push_alliance_with_owner(user_id=USER_ID)
        member = await push_member(alliance, user_id=USER2_ID, game_pseudo=GAME_PSEUDO_2)

        response = await execute_delete_request(
            f"{ENDPOINT}/{alliance.id}/members/{member.id}",
            headers=HEADERS_USER1,
        )
        assert response.status_code == 200

    @pytest.mark.asyncio
    async def test_owner_can_remove_officer(self):
        await _setup_2_users()
        alliance, _ = await push_alliance_with_owner(user_id=USER_ID)
        member = await push_member(alliance, user_id=USER2_ID, game_pseudo=GAME_PSEUDO_2)
        await push_officer(alliance, member)

        response = await execute_delete_request(
            f"{ENDPOINT}/{alliance.id}/members/{member.id}",
            headers=HEADERS_USER1,
        )
        assert response.status_code == 200

    @pytest.mark.asyncio
    async def test_officer_can_remove_regular_member(self):
        await _setup_2_users()
        alliance, _ = await push_alliance_with_owner(user_id=USER_ID)
        officer_acc = await push_member(alliance, user_id=USER2_ID, game_pseudo=GAME_PSEUDO_2)
        await push_officer(alliance, officer_acc)

        # Add a third user as regular member
        u3_id = uuid.uuid4()
        u3 = get_generic_user(login="user3", email=USER3_EMAIL)
        u3.id = u3_id
        u3.discord_id = "discord_789"
        await load_objects([u3])
        regular = await push_member(alliance, user_id=u3_id, game_pseudo=GAME_PSEUDO_3)

        response = await execute_delete_request(
            f"{ENDPOINT}/{alliance.id}/members/{regular.id}",
            headers=HEADERS_USER2,
        )
        assert response.status_code == 200

    @pytest.mark.asyncio
    async def test_officer_cannot_remove_another_officer(self):
        """Key access control test: officers must not remove other officers."""
        await _setup_2_users()
        alliance, _ = await push_alliance_with_owner(user_id=USER_ID)

        officer1_acc = await push_member(alliance, user_id=USER2_ID, game_pseudo=GAME_PSEUDO_2)
        await push_officer(alliance, officer1_acc)

        u3_id = uuid.uuid4()
        u3 = get_generic_user(login="user3", email=USER3_EMAIL)
        u3.id = u3_id
        u3.discord_id = "discord_789"
        await load_objects([u3])
        officer2_acc = await push_member(alliance, user_id=u3_id, game_pseudo=GAME_PSEUDO_3)
        await push_officer(alliance, officer2_acc)

        # officer1 (user2) tries to remove officer2
        response = await execute_delete_request(
            f"{ENDPOINT}/{alliance.id}/members/{officer2_acc.id}",
            headers=HEADERS_USER2,
        )
        assert response.status_code == 403

    @pytest.mark.asyncio
    async def test_regular_member_cannot_remove(self):
        await _setup_2_users()
        alliance, _ = await push_alliance_with_owner(user_id=USER_ID)
        await push_member(alliance, user_id=USER2_ID, game_pseudo=GAME_PSEUDO_2)

        u3_id = uuid.uuid4()
        u3 = get_generic_user(login="user3", email=USER3_EMAIL)
        u3.id = u3_id
        u3.discord_id = "discord_789"
        await load_objects([u3])
        target = await push_member(alliance, user_id=u3_id, game_pseudo=GAME_PSEUDO_3)

        response = await execute_delete_request(
            f"{ENDPOINT}/{alliance.id}/members/{target.id}",
            headers=HEADERS_USER2,
        )
        assert response.status_code == 403

    @pytest.mark.asyncio
    async def test_cannot_remove_owner(self):
        await _setup_2_users()
        alliance, owner = await push_alliance_with_owner(user_id=USER_ID)

        response = await execute_delete_request(
            f"{ENDPOINT}/{alliance.id}/members/{owner.id}",
            headers=HEADERS_USER1,
        )
        assert response.status_code == 400

    @pytest.mark.asyncio
    async def test_regular_member_can_leave(self):
        """A member can always pull out their own game account."""
        await _setup_2_users()
        alliance, _ = await push_alliance_with_owner(user_id=USER_ID)
        member = await push_member(alliance, user_id=USER2_ID, game_pseudo=GAME_PSEUDO_2)

        response = await execute_delete_request(
            f"{ENDPOINT}/{alliance.id}/members/{member.id}",
            headers=HEADERS_USER2,
        )
        assert response.status_code == 200

    @pytest.mark.asyncio
    async def test_officer_can_leave(self):
        """An officer is not blocked by the officer-vs-officer rule on their own account."""
        await _setup_2_users()
        alliance, _ = await push_alliance_with_owner(user_id=USER_ID)
        officer_acc = await push_member(alliance, user_id=USER2_ID, game_pseudo=GAME_PSEUDO_2)
        await push_officer(alliance, officer_acc)

        response = await execute_delete_request(
            f"{ENDPOINT}/{alliance.id}/members/{officer_acc.id}",
            headers=HEADERS_USER2,
        )
        assert response.status_code == 200

    @pytest.mark.asyncio
    async def test_owner_cannot_leave_without_transferring(self):
        """The owner must transfer ownership first — leaving is still rejected."""
        await _setup_2_users()
        alliance, owner = await push_alliance_with_owner(user_id=USER_ID)

        response = await execute_delete_request(
            f"{ENDPOINT}/{alliance.id}/members/{owner.id}",
            headers=HEADERS_USER1,
        )
        assert response.status_code == 400


# =========================================================================
# Leaving / being kicked drops the Player from the defense nodes
# =========================================================================


class TestRemoveMemberReleasesDefense:
    """A departed member's champions stay on the plans; only the Player leaves them."""

    @pytest.mark.asyncio
    async def test_kicked_member_defense_is_released(self, session):
        await _setup_2_users()
        alliance, owner = await push_alliance_with_owner(user_id=USER_ID)
        member = await push_member(alliance, user_id=USER2_ID, game_pseudo=GAME_PSEUDO_2)
        owner_node = await _push_placement(alliance, owner, 1, "Spider-Man")
        member_node = await _push_placement(alliance, member, 2, "Wolverine")

        response = await execute_delete_request(
            f"{ENDPOINT}/{alliance.id}/members/{member.id}",
            headers=HEADERS_USER1,
        )
        assert response.status_code == 200
        assert await _node_players(session, alliance.id) == {
            owner_node.id: owner_node.champion_user_id,
            member_node.id: None,
        }

    @pytest.mark.asyncio
    async def test_member_leaving_releases_own_defense(self, session):
        await _setup_2_users()
        alliance, owner = await push_alliance_with_owner(user_id=USER_ID)
        member = await push_member(alliance, user_id=USER2_ID, game_pseudo=GAME_PSEUDO_2)
        owner_node = await _push_placement(alliance, owner, 1, "Spider-Man")
        bg1_node = await _push_placement(alliance, member, 2, "Wolverine")
        bg2_node = await _push_placement(alliance, member, 3, "Iron Man", battlegroup=2)

        response = await execute_delete_request(
            f"{ENDPOINT}/{alliance.id}/members/{member.id}",
            headers=HEADERS_USER2,
        )
        assert response.status_code == 200
        # Every battlegroup is released, not just the one they were placed in
        assert await _node_players(session, alliance.id) == {
            owner_node.id: owner_node.champion_user_id,
            bg1_node.id: None,
            bg2_node.id: None,
        }

    @pytest.mark.asyncio
    async def test_other_alliance_defense_is_untouched(self, session):
        """The member is only cleaned out of the alliance they are leaving."""
        await _setup_2_users()
        alliance, _owner = await push_alliance_with_owner(user_id=USER_ID)
        member = await push_member(alliance, user_id=USER2_ID, game_pseudo=GAME_PSEUDO_2)
        other_alliance, other_owner = await push_alliance_with_owner(
            user_id=USER_ID,
            game_pseudo=GAME_PSEUDO_3,
            alliance_name="OtherAlliance",
            alliance_tag="OTHR",
        )
        member_node = await _push_placement(alliance, member, 1, "Spider-Man")
        other_node = await _push_placement(other_alliance, other_owner, 1, "Wolverine")

        response = await execute_delete_request(
            f"{ENDPOINT}/{alliance.id}/members/{member.id}",
            headers=HEADERS_USER1,
        )
        assert response.status_code == 200
        assert await _node_players(session, alliance.id) == {member_node.id: None}
        assert await _node_players(session, other_alliance.id) == {
            other_node.id: other_node.champion_user_id
        }


class TestRemoveMemberClearsDefense:
    """A kick with `clear_defense` empties the member's nodes, Champion and all."""

    @pytest.mark.asyncio
    async def test_owner_kick_clears_member_nodes_in_every_battlegroup(self, session):
        await _setup_2_users()
        alliance, owner = await push_alliance_with_owner(user_id=USER_ID)
        member = await push_member(alliance, user_id=USER2_ID, game_pseudo=GAME_PSEUDO_2)
        owner_node = await _push_placement(alliance, owner, 1, "Spider-Man")
        await _push_placement(alliance, member, 2, "Wolverine")
        await _push_placement(alliance, member, 3, "Iron Man", battlegroup=2)

        response = await execute_delete_request(
            f"{ENDPOINT}/{alliance.id}/members/{member.id}?clear_defense=true",
            headers=HEADERS_USER1,
        )
        assert response.status_code == 200
        assert await _node_players(session, alliance.id) == {
            owner_node.id: owner_node.champion_user_id,
        }

    @pytest.mark.asyncio
    async def test_officer_kick_clears_member_nodes(self, session):
        await _setup_2_users()
        alliance, owner = await push_alliance_with_owner(user_id=USER_ID)
        officer = await push_member(alliance, user_id=USER2_ID, game_pseudo=GAME_PSEUDO_2)
        await push_officer(alliance, officer)
        u3 = get_generic_user(login="user3", email=USER3_EMAIL)
        u3.id = uuid.uuid4()
        u3.discord_id = "discord_789"
        await load_objects([u3])
        regular = await push_member(alliance, user_id=u3.id, game_pseudo=GAME_PSEUDO_3)
        owner_node = await _push_placement(alliance, owner, 1, "Spider-Man")
        await _push_placement(alliance, regular, 2, "Wolverine")

        response = await execute_delete_request(
            f"{ENDPOINT}/{alliance.id}/members/{regular.id}?clear_defense=true",
            headers=HEADERS_USER2,
        )
        assert response.status_code == 200
        assert await _node_players(session, alliance.id) == {
            owner_node.id: owner_node.champion_user_id,
        }

    @pytest.mark.asyncio
    async def test_active_plan_with_every_remaining_member_at_cap_stays_active_and_validated(
        self,
    ):
        bg = await setup_defense_bg()
        plan = await push_plan(bg.alliance.id, fmt=SeasonFormat.BIG_THING, active=True)
        await push_plan_node(plan, 1, bg.owner_spider)
        await push_plan_node(plan, 2, bg.member_iron_man)
        plan_route = f"{ENDPOINT}/{bg.alliance.id}/defense/plans/{plan.id}"
        before = (await execute_get_request(plan_route, headers=HEADERS_USER1)).json()
        assert before["state"] == "validated"

        response = await execute_delete_request(
            f"{ENDPOINT}/{bg.alliance.id}/members/{bg.member.id}?clear_defense=true",
            headers=HEADERS_USER1,
        )
        assert response.status_code == 200
        body = (await execute_get_request(plan_route, headers=HEADERS_USER1)).json()
        assert [n["node_number"] for n in body["nodes"]] == [1]
        assert (body["is_active"], body["state"]) == (True, "validated")

    @pytest.mark.asyncio
    async def test_officer_cannot_clear_another_officer(self, session):
        await _setup_2_users()
        alliance, _owner = await push_alliance_with_owner(user_id=USER_ID)
        officer = await push_member(alliance, user_id=USER2_ID, game_pseudo=GAME_PSEUDO_2)
        await push_officer(alliance, officer)
        u3 = get_generic_user(login="user3", email=USER3_EMAIL)
        u3.id = uuid.uuid4()
        u3.discord_id = "discord_789"
        await load_objects([u3])
        target = await push_member(alliance, user_id=u3.id, game_pseudo=GAME_PSEUDO_3)
        await push_officer(alliance, target)
        target_node = await _push_placement(alliance, target, 1, "Wolverine")

        response = await execute_delete_request(
            f"{ENDPOINT}/{alliance.id}/members/{target.id}?clear_defense=true",
            headers=HEADERS_USER2,
        )
        assert response.status_code == 403
        assert response.json()["message"] == OFFICER_CANNOT_REMOVE_OFFICER
        alliance_of_target = (
            await session.exec(select(GameAccount.alliance_id).where(GameAccount.id == target.id))
        ).one()
        assert alliance_of_target == alliance.id
        assert await _node_players(session, alliance.id) == {
            target_node.id: target_node.champion_user_id,
        }

    @pytest.mark.asyncio
    async def test_member_leaving_cannot_clear_own_defense(self, session):
        await _setup_2_users()
        alliance, _owner = await push_alliance_with_owner(user_id=USER_ID)
        member = await push_member(alliance, user_id=USER2_ID, game_pseudo=GAME_PSEUDO_2)
        member_node = await _push_placement(alliance, member, 1, "Wolverine")

        response = await execute_delete_request(
            f"{ENDPOINT}/{alliance.id}/members/{member.id}?clear_defense=true",
            headers=HEADERS_USER2,
        )
        assert response.status_code == 403
        assert response.json()["message"] == CANNOT_CLEAR_OWN_DEFENSE
        alliance_of_member = (
            await session.exec(select(GameAccount.alliance_id).where(GameAccount.id == member.id))
        ).one()
        assert alliance_of_member == alliance.id
        assert await _node_players(session, alliance.id) == {
            member_node.id: member_node.champion_user_id,
        }


# =========================================================================
# Leaving / being kicked cancels the pending upgrade requests
# =========================================================================


class TestRemoveMemberCancelsUpgradeRequests:
    """A rank-up request is the alliance asking a member for a champion. Once
    the member is out, the request is moot — and unreachable, since cancelling
    it goes through an officer of the champion owner's alliance."""

    @pytest.mark.asyncio
    async def test_kicked_member_pending_requests_are_cancelled(self, session):
        await _setup_2_users()
        alliance, owner = await push_alliance_with_owner(user_id=USER_ID)
        member = await push_member(alliance, user_id=USER2_ID, game_pseudo=GAME_PSEUDO_2)
        owner_request = await _push_upgrade_request(owner, "Spider-Man", requester=owner)
        await _push_upgrade_request(member, "Wolverine", requester=owner)

        response = await execute_delete_request(
            f"{ENDPOINT}/{alliance.id}/members/{member.id}",
            headers=HEADERS_USER1,
        )
        assert response.status_code == 200
        assert await _upgrade_request_ids(session) == {owner_request.id}

    @pytest.mark.asyncio
    async def test_member_leaving_cancels_own_pending_requests(self, session):
        await _setup_2_users()
        alliance, owner = await push_alliance_with_owner(user_id=USER_ID)
        member = await push_member(alliance, user_id=USER2_ID, game_pseudo=GAME_PSEUDO_2)
        owner_request = await _push_upgrade_request(owner, "Spider-Man", requester=owner)
        await _push_upgrade_request(member, "Wolverine", requester=owner)
        await _push_upgrade_request(member, "Iron Man", requester=member)

        response = await execute_delete_request(
            f"{ENDPOINT}/{alliance.id}/members/{member.id}",
            headers=HEADERS_USER2,
        )
        assert response.status_code == 200
        # Their own self-request goes too — it was an alliance-visible ask
        assert await _upgrade_request_ids(session) == {owner_request.id}

    @pytest.mark.asyncio
    async def test_completed_requests_are_kept(self, session):
        """A request already marked done is history, not a pending ask."""
        await _setup_2_users()
        alliance, _owner = await push_alliance_with_owner(user_id=USER_ID)
        member = await push_member(alliance, user_id=USER2_ID, game_pseudo=GAME_PSEUDO_2)
        done_request = await _push_upgrade_request(
            member, "Spider-Man", requester=_owner, done_at=utcnow()
        )
        await _push_upgrade_request(member, "Wolverine", requester=_owner)

        response = await execute_delete_request(
            f"{ENDPOINT}/{alliance.id}/members/{member.id}",
            headers=HEADERS_USER1,
        )
        assert response.status_code == 200
        assert await _upgrade_request_ids(session) == {done_request.id}

    @pytest.mark.asyncio
    async def test_requests_the_member_made_for_others_are_kept(self, session):
        """The alliance still wants that rank-up: only the requester left, not
        the champion."""
        await _setup_2_users()
        alliance, owner = await push_alliance_with_owner(user_id=USER_ID)
        member = await push_member(alliance, user_id=USER2_ID, game_pseudo=GAME_PSEUDO_2)
        owner_request = await _push_upgrade_request(owner, "Spider-Man", requester=member)

        response = await execute_delete_request(
            f"{ENDPOINT}/{alliance.id}/members/{member.id}",
            headers=HEADERS_USER1,
        )
        assert response.status_code == 200
        assert await _upgrade_request_ids(session) == {owner_request.id}


# =========================================================================
# POST /alliances/{id}/officers  (add officer — owner only)
# =========================================================================


class TestAddOfficer:
    @pytest.mark.asyncio
    async def test_owner_can_add_officer(self):
        await _setup_2_users()
        alliance, _ = await push_alliance_with_owner(user_id=USER_ID)
        member = await push_member(alliance, user_id=USER2_ID, game_pseudo=GAME_PSEUDO_2)

        response = await execute_post_request(
            f"{ENDPOINT}/{alliance.id}/officers",
            {"game_account_id": str(member.id)},
            headers=HEADERS_USER1,
        )
        assert response.status_code == 201

    @pytest.mark.asyncio
    async def test_officer_cannot_add_officer(self):
        await _setup_2_users()
        alliance, _ = await push_alliance_with_owner(user_id=USER_ID)
        officer_acc = await push_member(alliance, user_id=USER2_ID, game_pseudo=GAME_PSEUDO_2)
        await push_officer(alliance, officer_acc)

        u3_id = uuid.uuid4()
        u3 = get_generic_user(login="user3", email=USER3_EMAIL)
        u3.id = u3_id
        u3.discord_id = "discord_789"
        await load_objects([u3])
        regular = await push_member(alliance, user_id=u3_id, game_pseudo=GAME_PSEUDO_3)

        response = await execute_post_request(
            f"{ENDPOINT}/{alliance.id}/officers",
            {"game_account_id": str(regular.id)},
            headers=HEADERS_USER2,
        )
        assert response.status_code == 403


# =========================================================================
# DELETE /alliances/{id}/officers  (remove officer — owner only)
# =========================================================================


class TestRemoveOfficer:
    @pytest.mark.asyncio
    async def test_owner_can_remove_officer(self):
        await _setup_2_users()
        alliance, _ = await push_alliance_with_owner(user_id=USER_ID)
        member = await push_member(alliance, user_id=USER2_ID, game_pseudo=GAME_PSEUDO_2)
        await push_officer(alliance, member)

        response = await execute_delete_request(
            f"{ENDPOINT}/{alliance.id}/officers",
            headers=HEADERS_USER1,
            payload={"game_account_id": str(member.id)},
        )
        assert response.status_code == 200

    @pytest.mark.asyncio
    async def test_officer_cannot_remove_officer(self):
        await _setup_2_users()
        alliance, _ = await push_alliance_with_owner(user_id=USER_ID)
        officer_acc = await push_member(alliance, user_id=USER2_ID, game_pseudo=GAME_PSEUDO_2)
        await push_officer(alliance, officer_acc)

        response = await execute_delete_request(
            f"{ENDPOINT}/{alliance.id}/officers",
            headers=HEADERS_USER2,
            payload={"game_account_id": str(officer_acc.id)},
        )
        assert response.status_code == 403


# =========================================================================
# PATCH /alliances/{id}/members/{ga_id}/group  (set group)
# =========================================================================


class TestSetMemberGroup:
    @pytest.mark.asyncio
    @pytest.mark.parametrize(
        "group",
        [1, 2, 3, None],
        ids=["group_1", "group_2", "group_3", "remove_group"],
    )
    async def test_owner_can_set_group(self, session, group):
        await _setup_2_users()
        alliance, _owner = await push_alliance_with_owner(user_id=USER_ID)
        member = await push_member(alliance, user_id=USER2_ID, game_pseudo=GAME_PSEUDO_2)

        response = await execute_patch_request(
            f"{ENDPOINT}/{alliance.id}/members/{member.id}/group",
            {"group": group},
            headers=HEADERS_USER1,
        )
        assert response.status_code == 200

    @pytest.mark.asyncio
    async def test_regular_member_cannot_set_group(self):
        await _setup_2_users()
        alliance, _owner = await push_alliance_with_owner(user_id=USER_ID)
        member = await push_member(alliance, user_id=USER2_ID, game_pseudo=GAME_PSEUDO_2)

        response = await execute_patch_request(
            f"{ENDPOINT}/{alliance.id}/members/{member.id}/group",
            {"group": 1},
            headers=HEADERS_USER2,
        )
        assert response.status_code == 403

    @pytest.mark.asyncio
    async def test_officer_can_set_group(self):
        """T2: the endpoint is officer-gated (require_officer), so an officer — not
        just the owner — can manage groups."""
        await _setup_2_users()
        alliance, _ = await push_alliance_with_owner(user_id=USER_ID)
        officer_acc = await push_member(alliance, user_id=USER2_ID, game_pseudo=GAME_PSEUDO_2)
        await push_officer(alliance, officer_acc)

        u3_id = uuid.uuid4()
        u3 = get_generic_user(login="user3", email=USER3_EMAIL)
        u3.id = u3_id
        u3.discord_id = "discord_789"
        await load_objects([u3])
        member = await push_member(alliance, user_id=u3_id, game_pseudo=GAME_PSEUDO_3)

        response = await execute_patch_request(
            f"{ENDPOINT}/{alliance.id}/members/{member.id}/group",
            {"group": 2},
            headers=HEADERS_USER2,
        )
        assert response.status_code == 200

    @pytest.mark.asyncio
    async def test_invalid_group_value_returns_422(self):
        """T3: group is constrained to 1..3|null by the DTO (Field ge=1, le=3), so an
        out-of-range value is rejected by request validation before the service."""
        await _setup_2_users()
        alliance, _ = await push_alliance_with_owner(user_id=USER_ID)
        member = await push_member(alliance, user_id=USER2_ID, game_pseudo=GAME_PSEUDO_2)

        response = await execute_patch_request(
            f"{ENDPOINT}/{alliance.id}/members/{member.id}/group",
            {"group": 4},
            headers=HEADERS_USER1,
        )
        assert response.status_code == 422

    @pytest.mark.asyncio
    async def test_group_over_capacity_returns_409(self):
        """T3: a group is capped at MAX_MEMBERS_PER_GROUP (10). Adding one more past
        the cap must be rejected with 409."""

        await _setup_2_users()
        alliance, _ = await push_alliance_with_owner(user_id=USER_ID)

        # Fill group 1 with the maximum number of members.
        filler = []
        for i in range(10):
            uid = uuid.uuid4()
            u = get_generic_user(login=f"grp{i}", email=f"grp{i}@test.com")
            u.id = uid
            u.discord_id = f"discord_grp{i}"
            acc = GameAccount(
                user_id=uid,
                game_pseudo=f"grpmember{i}",
                alliance_id=alliance.id,
                alliance_group=1,
            )
            filler.extend([u, acc])
        await load_objects(filler)

        # One more member (currently ungrouped) tries to join the full group.
        target = await push_member(alliance, user_id=USER2_ID, game_pseudo=GAME_PSEUDO_2)
        response = await execute_patch_request(
            f"{ENDPOINT}/{alliance.id}/members/{target.id}/group",
            {"group": 1},
            headers=HEADERS_USER1,
        )
        assert response.status_code == 409


# =========================================================================
# Changing battlegroup frees the defense nodes of the old one
# =========================================================================


class TestSetMemberGroupReleasesDefense:
    """Moving a member out of a battlegroup drops them from its plans; their champions stay."""

    @pytest.mark.asyncio
    async def test_moving_to_another_group_releases_defense(self, session):
        await _setup_2_users()
        alliance, owner = await push_alliance_with_owner(user_id=USER_ID)
        owner.alliance_group = 1
        await load_objects([owner])
        member = await _push_member_in_group(alliance, USER2_ID, GAME_PSEUDO_2, group=1)
        owner_node = await _push_placement(alliance, owner, 1, "Spider-Man")
        member_node = await _push_placement(alliance, member, 2, "Wolverine")

        response = await execute_patch_request(
            f"{ENDPOINT}/{alliance.id}/members/{member.id}/group",
            {"group": 2},
            headers=HEADERS_USER1,
        )
        assert response.status_code == 200
        assert await _node_players(session, alliance.id) == {
            owner_node.id: owner_node.champion_user_id,
            member_node.id: None,
        }

    @pytest.mark.asyncio
    async def test_removing_from_group_releases_defense(self, session):
        await _setup_2_users()
        alliance, owner = await push_alliance_with_owner(user_id=USER_ID)
        owner.alliance_group = 1
        await load_objects([owner])
        member = await _push_member_in_group(alliance, USER2_ID, GAME_PSEUDO_2, group=1)
        owner_node = await _push_placement(alliance, owner, 1, "Spider-Man")
        member_node = await _push_placement(alliance, member, 2, "Wolverine")

        response = await execute_patch_request(
            f"{ENDPOINT}/{alliance.id}/members/{member.id}/group",
            {"group": None},
            headers=HEADERS_USER1,
        )
        assert response.status_code == 200
        assert await _node_players(session, alliance.id) == {
            owner_node.id: owner_node.champion_user_id,
            member_node.id: None,
        }

    @pytest.mark.asyncio
    async def test_setting_the_same_group_keeps_defense(self, session):
        """Re-sending the group the member already has is a no-op — their
        defenders are still on the right map and must survive."""
        await _setup_2_users()
        alliance, _owner = await push_alliance_with_owner(user_id=USER_ID)
        member = await _push_member_in_group(alliance, USER2_ID, GAME_PSEUDO_2, group=1)
        node = await _push_placement(alliance, member, 2, "Wolverine")

        response = await execute_patch_request(
            f"{ENDPOINT}/{alliance.id}/members/{member.id}/group",
            {"group": 1},
            headers=HEADERS_USER1,
        )
        assert response.status_code == 200
        assert await _node_players(session, alliance.id) == {node.id: node.champion_user_id}


# =========================================================================
# GET /alliances/my-roles
# =========================================================================


class TestGetMyRoles:
    @pytest.mark.asyncio
    async def test_my_roles_owner(self):
        """Owner of an alliance → is_owner=True, can_manage=True."""
        await _setup_2_users()
        alliance, owner = await push_alliance_with_owner(user_id=USER_ID)

        response = await execute_get_request(f"{ENDPOINT}/my-roles", headers=HEADERS_USER1)
        assert response.status_code == 200
        body = response.json()
        assert str(alliance.id) in body["roles"]
        role = body["roles"][str(alliance.id)]
        assert role["is_owner"] is True
        assert role["can_manage"] is True
        assert str(owner.id) in body["my_account_ids"]

    @pytest.mark.asyncio
    async def test_my_roles_officer(self):
        """Officer of an alliance → is_officer=True, can_manage=True, is_owner=False."""
        await _setup_2_users()
        alliance, _ = await push_alliance_with_owner(user_id=USER_ID)
        officer_acc = await push_member(alliance, user_id=USER2_ID, game_pseudo=GAME_PSEUDO_2)
        await push_officer(alliance, officer_acc)

        response = await execute_get_request(f"{ENDPOINT}/my-roles", headers=HEADERS_USER2)
        assert response.status_code == 200
        body = response.json()
        role = body["roles"][str(alliance.id)]
        assert role["is_owner"] is False
        assert role["is_officer"] is True
        assert role["can_manage"] is True

    @pytest.mark.asyncio
    async def test_my_roles_regular_member(self):
        """Regular member → is_owner=False, is_officer=False, can_manage=False."""
        await _setup_2_users()
        alliance, _ = await push_alliance_with_owner(user_id=USER_ID)
        await push_member(alliance, user_id=USER2_ID, game_pseudo=GAME_PSEUDO_2)

        response = await execute_get_request(f"{ENDPOINT}/my-roles", headers=HEADERS_USER2)
        assert response.status_code == 200
        body = response.json()
        role = body["roles"][str(alliance.id)]
        assert role["is_owner"] is False
        assert role["is_officer"] is False
        assert role["can_manage"] is False

    @pytest.mark.asyncio
    async def test_my_roles_no_alliance(self):
        """User with no alliance → empty roles dict."""
        await _setup_2_users()
        await push_game_account(user_id=USER_ID, game_pseudo=GAME_PSEUDO)

        response = await execute_get_request(f"{ENDPOINT}/my-roles", headers=HEADERS_USER1)
        assert response.status_code == 200
        body = response.json()
        assert body["roles"] == {}
        assert len(body["my_account_ids"]) == 1

    @pytest.mark.asyncio
    async def test_my_roles_without_auth(self):
        """No auth header → 401 (router-level dependency rejects)."""
        response = await execute_get_request(f"{ENDPOINT}/my-roles")
        assert response.status_code == 401


# =========================================================================
# Eligibility endpoints
# =========================================================================


class TestGetUserAccountInAlliance:
    @pytest.mark.asyncio
    async def test_non_member_cannot_edit_a_defense_plan(self):
        """
        PUT /alliances/{id}/defense/plans/{plan_id}/nodes/1 requires the placement
        right. A user with no account in this alliance at all is an outsider, not
        just a non-strategist member, so `require_strategist_account` reports it
        as if the alliance did not exist (404), never a success.
        """
        await _setup_2_users()
        alliance, _ = await push_alliance_with_owner(user_id=USER_ID)
        # USER2 has a game account but NOT in this alliance
        await push_game_account(user_id=USER2_ID, game_pseudo=GAME_PSEUDO_2)
        plan = await push_plan(alliance.id)

        resp = await execute_put_request(
            f"{ENDPOINT}/{alliance.id}/defense/plans/{plan.id}/nodes/1",
            {"champion_user_id": str(uuid.uuid4())},
            headers=HEADERS_USER2,
        )
        assert resp.status_code == 404


# =========================================================================
# delete_alliance with officers — covers loop at line 509
# =========================================================================


# =========================================================================
# Cross-alliance isolation (IDOR guards)
# =========================================================================


class TestCrossAllianceIsolation:
    """T1: acting on a game account that belongs to another alliance must 404,
    even for a privileged caller. The guard is AllianceService.assert_is_alliance_member."""

    @pytest.mark.asyncio
    async def test_owner_cannot_remove_member_of_other_alliance(self):
        await _setup_2_users()
        alliance_a, _ = await push_alliance_with_owner(user_id=USER_ID)
        # USER2 owns a different alliance; owner_b is a member of B, not of A.
        _, owner_b = await push_alliance_with_owner(
            user_id=USER2_ID,
            game_pseudo=GAME_PSEUDO_2,
            alliance_name="OtherAlliance",
            alliance_tag="OTHR",
        )

        response = await execute_delete_request(
            f"{ENDPOINT}/{alliance_a.id}/members/{owner_b.id}",
            headers=HEADERS_USER1,
        )
        assert response.status_code == 404

    @pytest.mark.asyncio
    async def test_owner_cannot_set_group_for_member_of_other_alliance(self):
        await _setup_2_users()
        alliance_a, _ = await push_alliance_with_owner(user_id=USER_ID)
        _, owner_b = await push_alliance_with_owner(
            user_id=USER2_ID,
            game_pseudo=GAME_PSEUDO_2,
            alliance_name="OtherAlliance",
            alliance_tag="OTHR",
        )

        response = await execute_patch_request(
            f"{ENDPOINT}/{alliance_a.id}/members/{owner_b.id}/group",
            {"group": 1},
            headers=HEADERS_USER1,
        )
        assert response.status_code == 404

    @pytest.mark.asyncio
    async def test_owner_cannot_remove_officer_of_other_alliance(self):
        """The officer row is looked up by (alliance_id, game_account_id), so an
        officer of another alliance simply does not exist here → 404."""
        await _setup_2_users()
        alliance_a, _ = await push_alliance_with_owner(user_id=USER_ID)
        alliance_b, _ = await push_alliance_with_owner(
            user_id=USER2_ID,
            game_pseudo=GAME_PSEUDO_2,
            alliance_name="OtherAlliance",
            alliance_tag="OTHR",
        )
        officer_b = await push_member(alliance_b, user_id=USER2_ID, game_pseudo=GAME_PSEUDO_3)
        await push_officer(alliance_b, officer_b)

        response = await execute_delete_request(
            f"{ENDPOINT}/{alliance_a.id}/officers",
            headers=HEADERS_USER1,
            payload={"game_account_id": str(officer_b.id)},
        )
        assert response.status_code == 404

    @pytest.mark.asyncio
    async def test_owner_cannot_add_officer_from_other_alliance(self):
        """`add_officer` rejects a target whose alliance_id is not this one → 400."""
        await _setup_2_users()
        alliance_a, _ = await push_alliance_with_owner(user_id=USER_ID)
        _, owner_b = await push_alliance_with_owner(
            user_id=USER2_ID,
            game_pseudo=GAME_PSEUDO_2,
            alliance_name="OtherAlliance",
            alliance_tag="OTHR",
        )

        response = await execute_post_request(
            f"{ENDPOINT}/{alliance_a.id}/officers",
            {"game_account_id": str(owner_b.id)},
            headers=HEADERS_USER1,
        )
        assert response.status_code == 400


# =========================================================================
# Officer management edge cases
# =========================================================================


class TestOfficerEdgeCases:
    """T4: officer add/remove edge cases (owner-gated at the controller)."""

    @pytest.mark.asyncio
    async def test_add_officer_non_member_returns_400(self):
        await _setup_2_users()
        alliance, _ = await push_alliance_with_owner(user_id=USER_ID)
        # USER2 has a game account but it is NOT a member of the alliance.
        outsider = await push_game_account(user_id=USER2_ID, game_pseudo=GAME_PSEUDO_2)

        response = await execute_post_request(
            f"{ENDPOINT}/{alliance.id}/officers",
            {"game_account_id": str(outsider.id)},
            headers=HEADERS_USER1,
        )
        assert response.status_code == 400

    @pytest.mark.asyncio
    async def test_add_already_officer_returns_409(self):
        await _setup_2_users()
        alliance, _ = await push_alliance_with_owner(user_id=USER_ID)
        member = await push_member(alliance, user_id=USER2_ID, game_pseudo=GAME_PSEUDO_2)
        await push_officer(alliance, member)

        response = await execute_post_request(
            f"{ENDPOINT}/{alliance.id}/officers",
            {"game_account_id": str(member.id)},
            headers=HEADERS_USER1,
        )
        assert response.status_code == 409

    @pytest.mark.asyncio
    async def test_remove_non_officer_returns_404(self):
        await _setup_2_users()
        alliance, _ = await push_alliance_with_owner(user_id=USER_ID)
        member = await push_member(alliance, user_id=USER2_ID, game_pseudo=GAME_PSEUDO_2)

        response = await execute_delete_request(
            f"{ENDPOINT}/{alliance.id}/officers",
            headers=HEADERS_USER1,
            payload={"game_account_id": str(member.id)},
        )
        assert response.status_code == 404
