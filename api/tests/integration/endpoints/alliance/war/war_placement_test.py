"""Integration tests for war placement endpoints."""

import uuid

import pytest

from tests.integration.endpoints.setup.game_setup import (
    push_champion,
    push_champion_user,
    push_strategist,
)
from tests.integration.endpoints.setup.war_setup import (
    _setup_alliance,
    _setup_attacker_scenario,
    _setup_war,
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

# ─── Attacker helpers ─────────────────────────────────────


class TestPlaceWarDefender:
    @pytest.mark.asyncio
    async def test_place_defender_success(self):
        data = await _setup_war()
        headers = create_auth_headers(user_id=str(USER_ID))

        response = await execute_post_request(
            f"/alliances/{data['alliance'].id}/wars/{data['war'].id}/bg/1/place",
            payload={
                "node_number": 10,
                "champion_id": str(data["champ"].id),
                "stars": 7,
                "rank": 3,
                "ascension": 0,
            },
            headers=headers,
        )
        assert response.status_code == 201
        body = response.json()
        assert body["node_number"] == 10
        assert body["champion_name"] == "Spider-Man"
        assert body["rarity"] == "7r3"
        assert body["ascension"] == 0

    @pytest.mark.asyncio
    async def test_place_defender_7r6_accepted(self):
        """7r6 placement must succeed — rank 6 is now a valid max rank."""
        data = await _setup_war()
        headers = create_auth_headers(user_id=str(USER_ID))

        response = await execute_post_request(
            f"/alliances/{data['alliance'].id}/wars/{data['war'].id}/bg/1/place",
            payload={
                "node_number": 15,
                "champion_id": str(data["champ"].id),
                "stars": 7,
                "rank": 6,
                "ascension": 0,
            },
            headers=headers,
        )
        assert response.status_code == 201
        body = response.json()
        assert body["rarity"] == "7r6"
        assert body["node_number"] == 15

    @pytest.mark.asyncio
    async def test_place_defender_same_champion_multiple_nodes(self):
        data = await _setup_war()
        headers = create_auth_headers(user_id=str(USER_ID))
        url = f"/alliances/{data['alliance'].id}/wars/{data['war'].id}/bg/1/place"

        await execute_post_request(
            url,
            payload={
                "node_number": 10,
                "champion_id": str(data["champ"].id),
                "stars": 7,
                "rank": 3,
                "ascension": 0,
            },
            headers=headers,
        )
        # Same champion on a different node → allowed
        response = await execute_post_request(
            url,
            payload={
                "node_number": 11,
                "champion_id": str(data["champ"].id),
                "stars": 7,
                "rank": 3,
                "ascension": 0,
            },
            headers=headers,
        )
        assert response.status_code == 201

    @pytest.mark.asyncio
    async def test_place_defender_replaces_node(self):
        data = await _setup_war()
        headers = create_auth_headers(user_id=str(USER_ID))
        champ2 = await push_champion(name="Wolverine", champion_class="Mutant")
        url = f"/alliances/{data['alliance'].id}/wars/{data['war'].id}/bg/1/place"

        await execute_post_request(
            url,
            payload={
                "node_number": 10,
                "champion_id": str(data["champ"].id),
                "stars": 7,
                "rank": 3,
                "ascension": 0,
            },
            headers=headers,
        )
        # Different champion, same node → replaces
        response = await execute_post_request(
            url,
            payload={
                "node_number": 10,
                "champion_id": str(champ2.id),
                "stars": 6,
                "rank": 5,
                "ascension": 0,
            },
            headers=headers,
        )
        assert response.status_code == 201
        assert response.json()["champion_name"] == "Wolverine"

    @pytest.mark.asyncio
    async def test_place_defender_non_officer_forbidden(self):
        data = await _setup_war()
        headers = create_auth_headers(user_id=str(USER2_ID))

        response = await execute_post_request(
            f"/alliances/{data['alliance'].id}/wars/{data['war'].id}/bg/1/place",
            payload={
                "node_number": 10,
                "champion_id": str(data["champ"].id),
                "stars": 7,
                "rank": 3,
                "ascension": 0,
            },
            headers=headers,
        )
        assert response.status_code == 403

    @pytest.mark.asyncio
    async def test_clear_bg(self):
        data = await _setup_war()
        headers = create_auth_headers(user_id=str(USER_ID))
        url_place = f"/alliances/{data['alliance'].id}/wars/{data['war'].id}/bg/1/place"

        await execute_post_request(
            url_place,
            payload={
                "node_number": 10,
                "champion_id": str(data["champ"].id),
                "stars": 7,
                "rank": 3,
                "ascension": 0,
            },
            headers=headers,
        )
        response = await execute_delete_request(
            f"/alliances/{data['alliance'].id}/wars/{data['war'].id}/bg/1/clear",
            headers=headers,
        )
        assert response.status_code == 200
        assert response.json()["deleted"] == 1

    @pytest.mark.asyncio
    async def test_place_defender_unknown_champion_returns_404(self):
        data = await _setup_war()
        headers = create_auth_headers(user_id=str(USER_ID))
        resp = await execute_post_request(
            f"/alliances/{data['alliance'].id}/wars/{data['war'].id}/bg/1/place",
            payload={
                "node_number": 5,
                "champion_id": str(uuid.uuid4()),
                "stars": 7,
                "rank": 3,
                "ascension": 0,
            },
            headers=headers,
        )
        assert resp.status_code == 404


# ─── TestRemoveWarDefender ────────────────────────────────


class TestRemoveWarDefender:
    @pytest.mark.asyncio
    async def test_remove_defender_success(self):
        data = await _setup_war()
        headers = create_auth_headers(user_id=str(USER_ID))

        await execute_post_request(
            f"/alliances/{data['alliance'].id}/wars/{data['war'].id}/bg/1/place",
            payload={
                "node_number": 10,
                "champion_id": str(data["champ"].id),
                "stars": 7,
                "rank": 3,
                "ascension": 0,
            },
            headers=headers,
        )
        response = await execute_delete_request(
            f"/alliances/{data['alliance'].id}/wars/{data['war'].id}/bg/1/node/10",
            headers=headers,
        )
        assert response.status_code == 204

    @pytest.mark.asyncio
    async def test_remove_defender_with_note_succeeds(self):
        """A fight note references the placement via a SET NULL FK, so removing the
        defender must not fail on a foreign-key constraint (the bug returned a 500)."""
        data = await _setup_war()
        headers = create_auth_headers(user_id=str(USER_ID))
        base = f"/alliances/{data['alliance'].id}/wars/{data['war'].id}"

        await execute_post_request(
            f"{base}/bg/1/place",
            payload={
                "node_number": 10,
                "champion_id": str(data["champ"].id),
                "stars": 7,
                "rank": 3,
                "ascension": 0,
            },
            headers=headers,
        )
        note_response = await execute_put_request(
            f"{base}/nodes/1/10/note",
            payload={"content": "bait the special, then unstoppable"},
            headers=headers,
        )
        assert note_response.status_code == 200

        response = await execute_delete_request(
            f"{base}/bg/1/node/10",
            headers=headers,
        )
        assert response.status_code == 204

    @pytest.mark.asyncio
    async def test_remove_defender_not_found(self):
        data = await _setup_war()
        headers = create_auth_headers(user_id=str(USER_ID))

        response = await execute_delete_request(
            f"/alliances/{data['alliance'].id}/wars/{data['war'].id}/bg/1/node/99",
            headers=headers,
        )
        assert response.status_code == 404

    @pytest.mark.asyncio
    async def test_remove_defender_non_officer_forbidden(self):
        data = await _setup_war()
        headers = create_auth_headers(user_id=str(USER2_ID))

        response = await execute_delete_request(
            f"/alliances/{data['alliance'].id}/wars/{data['war'].id}/bg/1/node/10",
            headers=headers,
        )
        assert response.status_code == 403


# ─── TestCreateWarStatus ──────────────────────────────────


class TestWarBans:
    @pytest.mark.asyncio
    async def test_create_war_with_bans_returns_banned_champions(self):
        """War created with bans returns banned_champions in the response."""
        data = await _setup_alliance()
        headers = create_auth_headers(user_id=str(USER_ID))
        champ2 = await push_champion(name="Thor", champion_class="Cosmic")

        response = await execute_post_request(
            f"/alliances/{data['alliance'].id}/wars",
            payload={
                "opponent_name": "Banned Enemy",
                "banned_champion_ids": [str(data["champ"].id), str(champ2.id)],
            },
            headers=headers,
        )
        assert response.status_code == 201
        body = response.json()
        assert "banned_champions" in body
        banned_names = [c["name"] for c in body["banned_champions"]]
        assert "Spider-Man" in banned_names
        assert "Thor" in banned_names

    @pytest.mark.asyncio
    async def test_create_war_without_bans_returns_empty_list(self):
        """War created without bans returns empty banned_champions."""
        data = await _setup_alliance()
        headers = create_auth_headers(user_id=str(USER_ID))

        response = await execute_post_request(
            f"/alliances/{data['alliance'].id}/wars",
            payload={"opponent_name": "No Bans Enemy"},
            headers=headers,
        )
        assert response.status_code == 201
        assert response.json()["banned_champions"] == []

    @pytest.mark.asyncio
    async def test_create_war_with_7_bans_rejected(self):
        """More than 7 bans is rejected."""
        data = await _setup_alliance()
        headers = create_auth_headers(user_id=str(USER_ID))
        extra_champs = [
            await push_champion(name=f"Champ{index}", champion_class="class") for index in range(7)
        ]
        response = await execute_post_request(
            f"/alliances/{data['alliance'].id}/wars",
            payload={
                "opponent_name": "Too Many Bans",
                "banned_champion_ids": [str(data["champ"].id)] + [str(c.id) for c in extra_champs],
            },
            headers=headers,
        )
        assert response.status_code == 422

    @pytest.mark.asyncio
    async def test_create_war_with_duplicate_bans_rejected(self):
        """Duplicate champion in ban list is rejected."""
        data = await _setup_alliance()
        headers = create_auth_headers(user_id=str(USER_ID))

        response = await execute_post_request(
            f"/alliances/{data['alliance'].id}/wars",
            payload={
                "opponent_name": "Duplicate Bans",
                "banned_champion_ids": [str(data["champ"].id), str(data["champ"].id)],
            },
            headers=headers,
        )
        assert response.status_code == 422

    @pytest.mark.asyncio
    async def test_create_war_with_nonexistent_champion_rejected(self):
        """Unknown champion id in bans returns 404."""
        data = await _setup_alliance()
        headers = create_auth_headers(user_id=str(USER_ID))

        response = await execute_post_request(
            f"/alliances/{data['alliance'].id}/wars",
            payload={
                "opponent_name": "Ghost Ban",
                "banned_champion_ids": [str(uuid.uuid4())],
            },
            headers=headers,
        )
        assert response.status_code == 404

    @pytest.mark.asyncio
    async def test_available_attackers_excludes_banned_champion(self):
        """A champion banned in the war must not appear in available attackers."""
        data = await _setup_attacker_scenario()
        headers_officer = create_auth_headers(user_id=str(USER_ID))
        headers_member = create_auth_headers(user_id=str(USER2_ID))

        # End current war, create a new one banning Wolverine (champ2 = data["champ2"])
        await execute_post_request(
            f"/alliances/{data['alliance'].id}/wars/{data['war'].id}/end",
            payload={"win": True},
            headers=headers_officer,
        )
        new_war_resp = await execute_post_request(
            f"/alliances/{data['alliance'].id}/wars",
            payload={
                "opponent_name": "Ban War",
                "banned_champion_ids": [str(data["champ2"].id)],
            },
            headers=headers_officer,
        )
        assert new_war_resp.status_code == 201
        new_war_id = new_war_resp.json()["id"]

        response = await execute_get_request(
            f"/alliances/{data['alliance'].id}/wars/{new_war_id}/bg/1/available-attackers",
            headers=headers_member,
        )
        assert response.status_code == 200
        names = [a["champion_name"] for a in response.json()]
        assert "Wolverine" not in names

    @pytest.mark.asyncio
    async def test_assign_attacker_banned_champion_rejected(self):
        """Assigning a banned champion as attacker is rejected with 409."""
        data = await _setup_attacker_scenario()
        headers_officer = create_auth_headers(user_id=str(USER_ID))
        headers_member = create_auth_headers(user_id=str(USER2_ID))

        # End current war, create a new one banning Wolverine
        await execute_post_request(
            f"/alliances/{data['alliance'].id}/wars/{data['war'].id}/end",
            payload={"win": True},
            headers=headers_officer,
        )
        new_war_resp = await execute_post_request(
            f"/alliances/{data['alliance'].id}/wars",
            payload={
                "opponent_name": "Ban Attacker War",
                "banned_champion_ids": [str(data["champ2"].id)],
            },
            headers=headers_officer,
        )
        new_war_id = new_war_resp.json()["id"]

        # Place a defender on node 10 in the new war
        await execute_post_request(
            f"/alliances/{data['alliance'].id}/wars/{new_war_id}/bg/1/place",
            payload={
                "node_number": 10,
                "champion_id": str(data["champ"].id),
                "stars": 7,
                "rank": 3,
                "ascension": 0,
            },
            headers=headers_officer,
        )

        # Try to assign banned Wolverine as attacker
        response = await execute_post_request(
            f"/alliances/{data['alliance'].id}/wars/{new_war_id}/bg/1/node/10/attacker",
            payload={"champion_user_id": str(data["champion_user"].id)},
            headers=headers_member,
        )
        assert response.status_code == 409


# ─── TestWarSeasonLink ────────────────────────────────────


class TestToggleCombatCompleted:
    """PATCH /alliances/{id}/wars/{id}/bg/{bg}/node/{node}/complete"""

    @pytest.mark.asyncio
    async def test_toggle_marks_combat_completed(self):
        data = await _setup_attacker_scenario()
        headers = create_auth_headers(user_id=str(USER2_ID))

        await execute_post_request(
            f"/alliances/{data['alliance'].id}/wars/{data['war'].id}/bg/1/node/10/attacker",
            payload={"champion_user_id": str(data["champion_user"].id)},
            headers=headers,
        )

        response = await execute_patch_request(
            f"/alliances/{data['alliance'].id}/wars/{data['war'].id}/bg/1/node/10/complete",
            payload={},
            headers=headers,
        )
        assert response.status_code == 200
        assert response.json()["fight_status"] == "completed"

    @pytest.mark.asyncio
    async def test_toggle_twice_marks_combat_not_completed(self):
        data = await _setup_attacker_scenario()
        headers = create_auth_headers(user_id=str(USER2_ID))

        await execute_post_request(
            f"/alliances/{data['alliance'].id}/wars/{data['war'].id}/bg/1/node/10/attacker",
            payload={"champion_user_id": str(data["champion_user"].id)},
            headers=headers,
        )
        await execute_patch_request(
            f"/alliances/{data['alliance'].id}/wars/{data['war'].id}/bg/1/node/10/complete",
            payload={},
            headers=headers,
        )
        response = await execute_patch_request(
            f"/alliances/{data['alliance'].id}/wars/{data['war'].id}/bg/1/node/10/complete",
            payload={},
            headers=headers,
        )
        assert response.status_code == 200
        assert response.json()["fight_status"] == "pending"

    @pytest.mark.asyncio
    async def test_toggle_no_defender_returns_404(self):
        data = await _setup_attacker_scenario()
        headers = create_auth_headers(user_id=str(USER_ID))

        response = await execute_patch_request(
            f"/alliances/{data['alliance'].id}/wars/{data['war'].id}/bg/1/node/20/complete",
            payload={},
            headers=headers,
        )
        assert response.status_code == 404

    @pytest.mark.asyncio
    async def test_toggle_no_attacker_returns_422(self):
        data = await _setup_attacker_scenario()
        headers = create_auth_headers(user_id=str(USER_ID))

        response = await execute_patch_request(
            f"/alliances/{data['alliance'].id}/wars/{data['war'].id}/bg/1/node/10/complete",
            payload={},
            headers=headers,
        )
        assert response.status_code == 422

    @pytest.mark.asyncio
    async def test_assign_attacker_blocked_when_completed(self):
        data = await _setup_attacker_scenario()
        headers = create_auth_headers(user_id=str(USER2_ID))

        await execute_post_request(
            f"/alliances/{data['alliance'].id}/wars/{data['war'].id}/bg/1/node/10/attacker",
            payload={"champion_user_id": str(data["champion_user"].id)},
            headers=headers,
        )
        await execute_patch_request(
            f"/alliances/{data['alliance'].id}/wars/{data['war'].id}/bg/1/node/10/complete",
            payload={},
            headers=headers,
        )

        champ2 = await push_champion(name="Thor", champion_class="Cosmic")
        cu2 = await push_champion_user(data["member"], champ2, stars=7, rank=3)

        response = await execute_post_request(
            f"/alliances/{data['alliance'].id}/wars/{data['war'].id}/bg/1/node/10/attacker",
            payload={"champion_user_id": str(cu2.id)},
            headers=headers,
        )
        assert response.status_code == 409

    @pytest.mark.asyncio
    async def test_remove_attacker_blocked_when_completed(self):
        data = await _setup_attacker_scenario()
        headers = create_auth_headers(user_id=str(USER2_ID))

        await execute_post_request(
            f"/alliances/{data['alliance'].id}/wars/{data['war'].id}/bg/1/node/10/attacker",
            payload={"champion_user_id": str(data["champion_user"].id)},
            headers=headers,
        )
        await execute_patch_request(
            f"/alliances/{data['alliance'].id}/wars/{data['war'].id}/bg/1/node/10/complete",
            payload={},
            headers=headers,
        )

        response = await execute_delete_request(
            f"/alliances/{data['alliance'].id}/wars/{data['war'].id}/bg/1/node/10/attacker",
            headers=headers,
        )
        assert response.status_code == 409

    @pytest.mark.asyncio
    async def test_update_ko_blocked_when_completed(self):
        data = await _setup_attacker_scenario()
        headers = create_auth_headers(user_id=str(USER2_ID))

        await execute_post_request(
            f"/alliances/{data['alliance'].id}/wars/{data['war'].id}/bg/1/node/10/attacker",
            payload={"champion_user_id": str(data["champion_user"].id)},
            headers=headers,
        )
        await execute_patch_request(
            f"/alliances/{data['alliance'].id}/wars/{data['war'].id}/bg/1/node/10/complete",
            payload={},
            headers=headers,
        )

        response = await execute_patch_request(
            f"/alliances/{data['alliance'].id}/wars/{data['war'].id}/bg/1/node/10/ko",
            payload={"ko_count": 2},
            headers=headers,
        )
        assert response.status_code == 409


class TestWarFightFlags:
    """PATCH fight-not-done and planning-error flags — officers and strategists only."""

    @pytest.mark.asyncio
    async def test_toggle_fight_not_done_officer_ok(self):
        data = await _setup_attacker_scenario()
        headers_member = create_auth_headers(user_id=str(USER2_ID))
        headers_officer = create_auth_headers(user_id=str(USER_ID))

        await execute_post_request(
            f"/alliances/{data['alliance'].id}/wars/{data['war'].id}/bg/1/node/10/attacker",
            payload={"champion_user_id": str(data["champion_user"].id)},
            headers=headers_member,
        )

        resp = await execute_patch_request(
            f"/alliances/{data['alliance'].id}/wars/{data['war'].id}/bg/1/node/10/fight-not-done",
            payload={},
            headers=headers_officer,
        )
        assert resp.status_code == 200
        assert resp.json()["fight_status"] == "not_done"

    @pytest.mark.asyncio
    async def test_toggle_fight_not_done_forbidden_for_member(self):
        data = await _setup_attacker_scenario()
        headers_member = create_auth_headers(user_id=str(USER2_ID))

        await execute_post_request(
            f"/alliances/{data['alliance'].id}/wars/{data['war'].id}/bg/1/node/10/attacker",
            payload={"champion_user_id": str(data["champion_user"].id)},
            headers=headers_member,
        )

        resp = await execute_patch_request(
            f"/alliances/{data['alliance'].id}/wars/{data['war'].id}/bg/1/node/10/fight-not-done",
            payload={},
            headers=headers_member,
        )
        assert resp.status_code == 403

    @pytest.mark.asyncio
    async def test_toggle_fight_not_done_strategist_ok(self):
        data = await _setup_attacker_scenario()
        await push_strategist(data["alliance"], data["member"])
        headers_strategist = create_auth_headers(user_id=str(USER2_ID))

        await execute_post_request(
            f"/alliances/{data['alliance'].id}/wars/{data['war'].id}/bg/1/node/10/attacker",
            payload={"champion_user_id": str(data["champion_user"].id)},
            headers=headers_strategist,
        )

        resp = await execute_patch_request(
            f"/alliances/{data['alliance'].id}/wars/{data['war'].id}/bg/1/node/10/fight-not-done",
            payload={},
            headers=headers_strategist,
        )
        assert resp.status_code == 200
        assert resp.json()["fight_status"] == "not_done"

    @pytest.mark.asyncio
    async def test_toggle_fight_not_done_no_attacker_returns_422(self):
        data = await _setup_attacker_scenario()
        headers_officer = create_auth_headers(user_id=str(USER_ID))

        resp = await execute_patch_request(
            f"/alliances/{data['alliance'].id}/wars/{data['war'].id}/bg/1/node/10/fight-not-done",
            payload={},
            headers=headers_officer,
        )
        assert resp.status_code == 422

    @pytest.mark.asyncio
    async def test_toggle_fight_not_done_blocked_when_combat_completed(self):
        data = await _setup_attacker_scenario()
        headers_member = create_auth_headers(user_id=str(USER2_ID))
        headers_officer = create_auth_headers(user_id=str(USER_ID))

        await execute_post_request(
            f"/alliances/{data['alliance'].id}/wars/{data['war'].id}/bg/1/node/10/attacker",
            payload={"champion_user_id": str(data["champion_user"].id)},
            headers=headers_member,
        )
        await execute_patch_request(
            f"/alliances/{data['alliance'].id}/wars/{data['war'].id}/bg/1/node/10/complete",
            payload={},
            headers=headers_member,
        )

        resp = await execute_patch_request(
            f"/alliances/{data['alliance'].id}/wars/{data['war'].id}/bg/1/node/10/fight-not-done",
            payload={},
            headers=headers_officer,
        )
        assert resp.status_code == 409

    @pytest.mark.asyncio
    async def test_toggle_combat_completed_blocked_when_fight_not_done(self):
        data = await _setup_attacker_scenario()
        headers_member = create_auth_headers(user_id=str(USER2_ID))
        headers_officer = create_auth_headers(user_id=str(USER_ID))
        node_url = f"/alliances/{data['alliance'].id}/wars/{data['war'].id}/bg/1/node/10"

        await execute_post_request(
            f"{node_url}/attacker",
            payload={"champion_user_id": str(data["champion_user"].id)},
            headers=headers_member,
        )
        await execute_patch_request(
            f"{node_url}/fight-not-done", payload={}, headers=headers_officer
        )

        resp = await execute_patch_request(
            f"{node_url}/complete", payload={}, headers=headers_member
        )
        assert resp.status_code == 409

    @pytest.mark.asyncio
    async def test_toggle_fight_not_done_blocked_when_planning_error_set(self):
        data = await _setup_attacker_scenario()
        headers_member = create_auth_headers(user_id=str(USER2_ID))
        headers_officer = create_auth_headers(user_id=str(USER_ID))

        await execute_post_request(
            f"/alliances/{data['alliance'].id}/wars/{data['war'].id}/bg/1/node/10/attacker",
            payload={"champion_user_id": str(data["champion_user"].id)},
            headers=headers_member,
        )
        await execute_patch_request(
            f"/alliances/{data['alliance'].id}/wars/{data['war'].id}/bg/1/node/10/planning-error",
            payload={},
            headers=headers_officer,
        )

        resp = await execute_patch_request(
            f"/alliances/{data['alliance'].id}/wars/{data['war'].id}/bg/1/node/10/fight-not-done",
            payload={},
            headers=headers_officer,
        )
        assert resp.status_code == 409

    @pytest.mark.asyncio
    async def test_toggle_fight_not_done_is_idempotent(self):
        data = await _setup_attacker_scenario()
        headers_member = create_auth_headers(user_id=str(USER2_ID))
        headers_officer = create_auth_headers(user_id=str(USER_ID))

        await execute_post_request(
            f"/alliances/{data['alliance'].id}/wars/{data['war'].id}/bg/1/node/10/attacker",
            payload={"champion_user_id": str(data["champion_user"].id)},
            headers=headers_member,
        )
        await execute_patch_request(
            f"/alliances/{data['alliance'].id}/wars/{data['war'].id}/bg/1/node/10/fight-not-done",
            payload={},
            headers=headers_officer,
        )

        resp = await execute_patch_request(
            f"/alliances/{data['alliance'].id}/wars/{data['war'].id}/bg/1/node/10/fight-not-done",
            payload={},
            headers=headers_officer,
        )
        assert resp.status_code == 200
        assert resp.json()["fight_status"] == "pending"

    @pytest.mark.asyncio
    async def test_toggle_planning_error_officer_ok(self):
        data = await _setup_attacker_scenario()
        headers_officer = create_auth_headers(user_id=str(USER_ID))

        resp = await execute_patch_request(
            f"/alliances/{data['alliance'].id}/wars/{data['war'].id}/bg/1/node/10/planning-error",
            payload={},
            headers=headers_officer,
        )
        assert resp.status_code == 200
        assert resp.json()["is_planning_error"] is True

    @pytest.mark.asyncio
    async def test_toggle_planning_error_strategist_ok(self):
        data = await _setup_attacker_scenario()
        await push_strategist(data["alliance"], data["member"])
        headers_strategist = create_auth_headers(user_id=str(USER2_ID))

        resp = await execute_patch_request(
            f"/alliances/{data['alliance'].id}/wars/{data['war'].id}/bg/1/node/10/planning-error",
            payload={},
            headers=headers_strategist,
        )
        assert resp.status_code == 200
        assert resp.json()["is_planning_error"] is True

    @pytest.mark.asyncio
    async def test_toggle_planning_error_forbidden_for_member(self):
        data = await _setup_attacker_scenario()
        headers_member = create_auth_headers(user_id=str(USER2_ID))

        resp = await execute_patch_request(
            f"/alliances/{data['alliance'].id}/wars/{data['war'].id}/bg/1/node/10/planning-error",
            payload={},
            headers=headers_member,
        )
        assert resp.status_code == 403

    @pytest.mark.asyncio
    async def test_toggle_planning_error_blocked_when_fight_not_done_set(self):
        data = await _setup_attacker_scenario()
        headers_member = create_auth_headers(user_id=str(USER2_ID))
        headers_officer = create_auth_headers(user_id=str(USER_ID))

        await execute_post_request(
            f"/alliances/{data['alliance'].id}/wars/{data['war'].id}/bg/1/node/10/attacker",
            payload={"champion_user_id": str(data["champion_user"].id)},
            headers=headers_member,
        )
        await execute_patch_request(
            f"/alliances/{data['alliance'].id}/wars/{data['war'].id}/bg/1/node/10/fight-not-done",
            payload={},
            headers=headers_officer,
        )

        resp = await execute_patch_request(
            f"/alliances/{data['alliance'].id}/wars/{data['war'].id}/bg/1/node/10/planning-error",
            payload={},
            headers=headers_officer,
        )
        assert resp.status_code == 409

    @pytest.mark.asyncio
    async def test_toggle_planning_error_is_idempotent(self):
        data = await _setup_attacker_scenario()
        headers_officer = create_auth_headers(user_id=str(USER_ID))

        await execute_patch_request(
            f"/alliances/{data['alliance'].id}/wars/{data['war'].id}/bg/1/node/10/planning-error",
            payload={},
            headers=headers_officer,
        )
        resp = await execute_patch_request(
            f"/alliances/{data['alliance'].id}/wars/{data['war'].id}/bg/1/node/10/planning-error",
            payload={},
            headers=headers_officer,
        )
        assert resp.status_code == 200
        assert resp.json()["is_planning_error"] is False

    @pytest.mark.asyncio
    async def test_toggle_fight_not_done_missing_placement_returns_404(self):
        data = await _setup_attacker_scenario()
        headers_owner = create_auth_headers(user_id=str(USER_ID))
        resp = await execute_patch_request(
            f"/alliances/{data['alliance'].id}/wars/{data['war'].id}/bg/1/node/99/fight-not-done",
            payload={},
            headers=headers_owner,
        )
        assert resp.status_code == 404

    @pytest.mark.asyncio
    async def test_toggle_planning_error_missing_placement_returns_404(self):
        data = await _setup_attacker_scenario()
        headers_owner = create_auth_headers(user_id=str(USER_ID))
        resp = await execute_patch_request(
            f"/alliances/{data['alliance'].id}/wars/{data['war'].id}/bg/1/node/99/planning-error",
            payload={},
            headers=headers_owner,
        )
        assert resp.status_code == 404


class TestWarProgress:
    """GET /alliances/{id}/wars/{id}/bg/{bg} — the live fight / KO counters."""

    @staticmethod
    async def _progress(data, headers):
        response = await execute_get_request(
            f"/alliances/{data['alliance'].id}/wars/{data['war'].id}/bg/1",
            headers=headers,
        )
        assert response.status_code == 200
        return response.json()["progress"]

    @staticmethod
    async def _scenario_with_attacker():
        """Attacker scenario with the member's champion already on BG1 node 10."""
        data = await _setup_attacker_scenario()
        headers = create_auth_headers(user_id=str(USER2_ID))
        await execute_post_request(
            f"/alliances/{data['alliance'].id}/wars/{data['war'].id}/bg/1/node/10/attacker",
            payload={"champion_user_id": str(data["champion_user"].id)},
            headers=headers,
        )
        return data, headers

    @staticmethod
    async def _patch_node(data, headers, action, payload=None):
        await execute_patch_request(
            f"/alliances/{data['alliance'].id}/wars/{data['war'].id}/bg/1/node/10/{action}",
            payload=payload or {},
            headers=headers,
        )

    @pytest.mark.asyncio
    async def test_progress_reports_every_battlegroup_on_an_untouched_war(self):
        data = await _setup_war()

        progress = await self._progress(data, create_auth_headers(user_id=str(USER_ID)))
        assert progress["completed"] == 0
        assert progress["ko_count"] == 0
        assert progress["total"] == 150
        assert [bg["battlegroup"] for bg in progress["battlegroups"]] == [1, 2, 3]
        assert all(bg["total"] == 50 for bg in progress["battlegroups"])
        assert all(bg["completed"] == 0 for bg in progress["battlegroups"])

    @pytest.mark.asyncio
    async def test_progress_counts_a_completed_fight_and_its_kos(self):
        data, headers = await self._scenario_with_attacker()
        await self._patch_node(data, headers, "ko", {"ko_count": 3})
        await self._patch_node(data, headers, "complete")

        progress = await self._progress(data, headers)
        assert progress["completed"] == 1
        assert progress["ko_count"] == 3
        assert progress["battlegroups"][0] == {
            "battlegroup": 1,
            "completed": 1,
            "total": 50,
            "ko_count": 3,
        }

    @pytest.mark.asyncio
    async def test_progress_counts_a_fight_flagged_not_done_as_handled(self):
        data, _ = await self._scenario_with_attacker()
        officer_headers = create_auth_headers(user_id=str(USER_ID))
        await self._patch_node(data, officer_headers, "fight-not-done")

        progress = await self._progress(data, officer_headers)
        assert progress["completed"] == 1
        assert progress["ko_count"] == 0

    @pytest.mark.asyncio
    async def test_progress_ignores_a_fight_that_is_only_assigned(self):
        data, headers = await self._scenario_with_attacker()
        await self._patch_node(data, headers, "ko", {"ko_count": 2})

        progress = await self._progress(data, headers)
        assert progress["completed"] == 0
        assert progress["ko_count"] == 2
