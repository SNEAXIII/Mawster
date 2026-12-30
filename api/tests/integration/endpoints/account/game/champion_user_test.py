"""Integration tests for /champion-users endpoints (CRUD, roster, upgrade, ascend, preferred attacker, alliance visibility)."""

import uuid

import pytest
from sqlmodel import select

from main import app
from src.enums.AttackPreference import AttackPreference
from src.enums.Roles import Roles
from src.enums.WarStatus import WarStatus
from src.game_types import MAX_ASCENSION
from src.models.alliance.AllianceVisitor import AllianceVisitor
from src.models.Base import utcnow
from src.models.champion.ChampionUser import ChampionUser
from src.models.champion.RequestedUpgrade import RequestedUpgrade
from src.models.war.War import War
from src.models.war.WarDefensePlacement import WarDefensePlacement
from src.models.war.WarPrefightAttacker import WarPrefightAttacker
from src.models.war.WarSynergyAttacker import WarSynergyAttacker
from src.utils.db import get_session
from tests.integration.endpoints.setup.defense_setup import (
    push_plan,
    push_plan_node,
    setup_defense_bg,
)
from tests.integration.endpoints.setup.game_setup import (
    push_alliance_with_owner,
    push_champion,
    push_game_account,
    push_member,
)
from tests.integration.endpoints.setup.user_setup import push_one_user, push_user2
from tests.utils.utils_client import (
    create_auth_headers,
    execute_delete_request,
    execute_get_request,
    execute_patch_request,
    execute_post_request,
    execute_put_request,
    execute_request,
)
from tests.utils.utils_constant import (
    GAME_PSEUDO,
    GAME_PSEUDO_2,
    USER2_ID,
    USER_ID,
)
from tests.utils.utils_db import get_test_session, load_objects

app.dependency_overrides[get_session] = get_test_session

HEADERS = create_auth_headers()
USER2_HEADERS = create_auth_headers(user_id=str(USER2_ID), role=Roles.USER)

CHAMPION_USERS_ROUTE = "/champion-users"


# ---------------------------------------------------------------------------
# Helpers
# ---------------------------------------------------------------------------


def _war_reference(
    role: str,
    war: War,
    account_id: uuid.UUID,
    champion_id: uuid.UUID,
    used_id: uuid.UUID,
    other_id: uuid.UUID,
) -> WarDefensePlacement | WarPrefightAttacker | WarSynergyAttacker:
    """The war row that makes `used_id` play `role`."""
    common = {"war_id": war.id, "battlegroup": 1, "champion_id": champion_id}
    if role in ("attacker", "assistor"):
        column = "attacker" if role == "attacker" else "assist"
        return WarDefensePlacement(
            **common, node_number=1, stars=7, rank=3, **{f"{column}_champion_user_id": used_id}
        )
    if role == "prefight":
        return WarPrefightAttacker(
            **common, game_account_id=account_id, target_node_number=1, champion_user_id=used_id
        )
    carrier, target = (used_id, other_id) if role == "synergy_carrier" else (other_id, used_id)
    return WarSynergyAttacker(
        **common,
        game_account_id=account_id,
        champion_user_id=carrier,
        target_champion_user_id=target,
    )


async def _push_champion_user(
    game_account_id: uuid.UUID,
    champion_id: uuid.UUID,
    rarity: str = "6r4",
    signature: int = 0,
) -> ChampionUser:
    stars = int(rarity.split("r", maxsplit=1)[0])
    rank = int(rarity.split("r")[1])
    entry = ChampionUser(
        id=uuid.uuid4(),
        game_account_id=game_account_id,
        champion_id=champion_id,
        stars=stars,
        rank=rank,
        signature=signature,
    )
    await load_objects([entry])
    return entry


# =========================================================================
# Access control — 401 for all /champion-users routes
# =========================================================================

_FAKE_ID = str(uuid.uuid4())

_CHAMPION_USER_ROUTES_NO_AUTH = [
    (
        "POST",
        CHAMPION_USERS_ROUTE,
        {"game_account_id": _FAKE_ID, "champion_id": _FAKE_ID, "rarity": "6r4"},
        "create",
    ),
    (
        "POST",
        f"{CHAMPION_USERS_ROUTE}/bulk",
        {
            "game_account_id": _FAKE_ID,
            "champions": [{"champion_name": "X", "rarity": "6r4"}],
        },
        "bulk",
    ),
    (
        "PUT",
        f"{CHAMPION_USERS_ROUTE}/{_FAKE_ID}",
        {"game_account_id": _FAKE_ID, "champion_id": _FAKE_ID, "rarity": "6r4"},
        "update",
    ),
    ("DELETE", f"{CHAMPION_USERS_ROUTE}/{_FAKE_ID}", None, "delete"),
    ("PATCH", f"{CHAMPION_USERS_ROUTE}/{_FAKE_ID}/upgrade", {}, "upgrade"),
]


class TestChampionUserAccessControl:
    """All /champion-users endpoints require authentication."""

    @pytest.mark.asyncio
    @pytest.mark.parametrize(
        ("method", "url", "payload"),
        [(action, route, payload) for action, route, payload, _ in _CHAMPION_USER_ROUTES_NO_AUTH],
        ids=[name for _, _, _, name in _CHAMPION_USER_ROUTES_NO_AUTH],
    )
    async def test_no_auth_returns_401(self, session, method, url, payload):
        response = await execute_request(method, url, payload)
        assert response.status_code == 401


# =========================================================================
# POST /champion-users (single)
# =========================================================================


class TestCreateChampionUser:
    @pytest.mark.asyncio
    async def test_create_ok(self):
        await push_one_user()
        acc = await push_game_account(user_id=USER_ID, game_pseudo=GAME_PSEUDO)
        champ = await push_champion()

        response = await execute_post_request(
            CHAMPION_USERS_ROUTE,
            {
                "game_account_id": str(acc.id),
                "champion_id": str(champ.id),
                "rarity": "6r4",
                "signature": 200,
            },
            headers=HEADERS,
        )
        assert response.status_code == 201
        body = response.json()
        assert body["rarity"] == "6r4"
        assert body["signature"] == 200

    @pytest.mark.asyncio
    async def test_create_invalid_rarity(self):
        await push_one_user()
        acc = await push_game_account(user_id=USER_ID, game_pseudo=GAME_PSEUDO)
        champ = await push_champion()

        response = await execute_post_request(
            CHAMPION_USERS_ROUTE,
            {
                "game_account_id": str(acc.id),
                "champion_id": str(champ.id),
                "rarity": "invalid",
            },
            headers=HEADERS,
        )
        assert response.status_code == 400

    @pytest.mark.asyncio
    async def test_create_game_account_not_found(self):
        await push_one_user()
        champ = await push_champion()

        response = await execute_post_request(
            CHAMPION_USERS_ROUTE,
            {
                "game_account_id": str(uuid.uuid4()),
                "champion_id": str(champ.id),
                "rarity": "6r4",
            },
            headers=HEADERS,
        )
        assert response.status_code == 404

    @pytest.mark.asyncio
    async def test_create_not_own_account_returns_403(self):
        await push_one_user()
        await push_user2()
        acc = await push_game_account(user_id=USER2_ID, game_pseudo=GAME_PSEUDO_2)
        champ = await push_champion()

        response = await execute_post_request(
            CHAMPION_USERS_ROUTE,
            {
                "game_account_id": str(acc.id),
                "champion_id": str(champ.id),
                "rarity": "6r4",
            },
            headers=HEADERS,
        )
        assert response.status_code == 403

    @pytest.mark.asyncio
    async def test_create_updates_existing_same_rarity(self):
        """Creating with same champion+rarity should update signature."""
        await push_one_user()
        acc = await push_game_account(user_id=USER_ID, game_pseudo=GAME_PSEUDO)
        champ = await push_champion()
        await _push_champion_user(acc.id, champ.id, "6r4")

        response = await execute_post_request(
            CHAMPION_USERS_ROUTE,
            {
                "game_account_id": str(acc.id),
                "champion_id": str(champ.id),
                "rarity": "6r4",
                "signature": 200,
            },
            headers=HEADERS,
        )
        assert response.status_code == 201
        body = response.json()
        assert body["signature"] == 200

    @pytest.mark.asyncio
    async def test_champion_not_found_returns_404(self):
        """Referencing a nonexistent champion_id -> exactly 404."""
        await push_one_user()
        acc = await push_game_account(user_id=USER_ID, game_pseudo=GAME_PSEUDO)
        response = await execute_post_request(
            CHAMPION_USERS_ROUTE,
            {
                "game_account_id": str(acc.id),
                "champion_id": str(uuid.uuid4()),
                "rarity": "6r4",
                "signature": 0,
            },
            headers=HEADERS,
        )
        assert response.status_code == 404

    @pytest.mark.asyncio
    @pytest.mark.parametrize(
        "bad_rarity",
        ["invalid", "6r0", "6r6", "8r1", "5r4", "r4", "6", "", "7R5", "7r"],
        ids=[
            "garbage",
            "rank_zero",
            "rank_six",
            "star_eight",
            "star_five",
            "no_star",
            "just_star",
            "empty",
            "uppercase",
            "no_rank_number",
        ],
    )
    async def test_invalid_rarity_parametrized_returns_400(self, session, bad_rarity):
        """All invalid rarity strings must return exactly 400."""
        await push_one_user()
        acc = await push_game_account(user_id=USER_ID, game_pseudo=GAME_PSEUDO)
        champ = await push_champion()
        response = await execute_post_request(
            CHAMPION_USERS_ROUTE,
            {
                "game_account_id": str(acc.id),
                "champion_id": str(champ.id),
                "rarity": bad_rarity,
                "signature": 0,
            },
            headers=HEADERS,
        )
        assert response.status_code == 400, (
            f"Expected 400 for rarity='{bad_rarity}', got {response.status_code}"
        )

    @pytest.mark.asyncio
    async def test_response_body_structure(self):
        """Verify response contains all expected fields."""
        await push_one_user()
        acc = await push_game_account(user_id=USER_ID, game_pseudo=GAME_PSEUDO)
        champ = await push_champion()
        response = await execute_post_request(
            CHAMPION_USERS_ROUTE,
            {
                "game_account_id": str(acc.id),
                "champion_id": str(champ.id),
                "rarity": "7r5",
                "signature": 200,
            },
            headers=HEADERS,
        )
        assert response.status_code == 201
        body = response.json()
        assert set(body.keys()) == {
            "id",
            "game_account_id",
            "champion_id",
            "rarity",
            "signature",
            "attack_preference",
            "ascension",
        }
        assert body["rarity"] == "7r5"
        assert body["signature"] == 200
        assert body["champion_id"] == str(champ.id)
        assert body["game_account_id"] == str(acc.id)

    @pytest.mark.asyncio
    @pytest.mark.parametrize(
        "rarity",
        ["6r4", "6r5", "7r1", "7r2", "7r3", "7r4", "7r5", "7r6"],
        ids=["6r4", "6r5", "7r1", "7r2", "7r3", "7r4", "7r5", "7r6"],
    )
    async def test_all_valid_rarities_accepted(self, session, rarity):
        """Every valid rarity must succeed with 201."""
        await push_one_user()
        acc = await push_game_account(user_id=USER_ID, game_pseudo=GAME_PSEUDO)
        champ = await push_champion(name=f"Champ-{rarity}")
        response = await execute_post_request(
            CHAMPION_USERS_ROUTE,
            {
                "game_account_id": str(acc.id),
                "champion_id": str(champ.id),
                "rarity": rarity,
                "signature": 0,
            },
            headers=HEADERS,
        )
        assert response.status_code == 201
        assert response.json()["rarity"] == rarity


# =========================================================================
# POST /champion-users/bulk
# =========================================================================


class TestBulkAddChampions:
    @pytest.mark.asyncio
    async def test_bulk_add_ok(self):
        await push_one_user()
        acc = await push_game_account(user_id=USER_ID, game_pseudo=GAME_PSEUDO)
        await push_champion("Spider-Man", "Science")
        await push_champion("Wolverine", "Mutant")

        response = await execute_post_request(
            f"{CHAMPION_USERS_ROUTE}/bulk",
            {
                "game_account_id": str(acc.id),
                "champions": [
                    {"champion_name": "Spider-Man", "rarity": "6r4", "signature": 0},
                    {"champion_name": "Wolverine", "rarity": "7r3", "signature": 200},
                ],
            },
            headers=HEADERS,
        )
        assert response.status_code == 201
        body = response.json()
        assert len(body) == 2

    @pytest.mark.asyncio
    async def test_bulk_dedup_same_request(self):
        """Same champion+rarity in one request -> only first kept."""
        await push_one_user()
        acc = await push_game_account(user_id=USER_ID, game_pseudo=GAME_PSEUDO)
        await push_champion()

        response = await execute_post_request(
            f"{CHAMPION_USERS_ROUTE}/bulk",
            {
                "game_account_id": str(acc.id),
                "champions": [
                    {"champion_name": "Spider-Man", "rarity": "6r4", "signature": 100},
                    {"champion_name": "Spider-Man", "rarity": "6r4", "signature": 150},
                ],
            },
            headers=HEADERS,
        )
        assert response.status_code == 201
        body = response.json()
        assert len(body) == 1
        assert body[0]["signature"] == 100

    @pytest.mark.asyncio
    async def test_bulk_updates_existing_db_entry(self):
        """If champion+rarity already in DB -> update signature."""
        await push_one_user()
        acc = await push_game_account(user_id=USER_ID, game_pseudo=GAME_PSEUDO)
        champ = await push_champion()
        await _push_champion_user(acc.id, champ.id, "6r4")

        response = await execute_post_request(
            f"{CHAMPION_USERS_ROUTE}/bulk",
            {
                "game_account_id": str(acc.id),
                "champions": [
                    {"champion_name": "Spider-Man", "rarity": "6r4", "signature": 200},
                ],
            },
            headers=HEADERS,
        )
        assert response.status_code == 201
        body = response.json()
        assert len(body) == 1
        assert body[0]["signature"] == 200

    @pytest.mark.asyncio
    async def test_bulk_mixes_inserts_and_updates_in_input_order(self):
        await push_one_user()
        acc = await push_game_account(user_id=USER_ID, game_pseudo=GAME_PSEUDO)
        spider = await push_champion("Spider-Man", "Science")
        await push_champion("Wolverine", "Mutant")
        await push_champion("Hulk", "Science")
        existing = await _push_champion_user(acc.id, spider.id, "6r4")

        response = await execute_post_request(
            f"{CHAMPION_USERS_ROUTE}/bulk",
            {
                "game_account_id": str(acc.id),
                "champions": [
                    {"champion_name": "Wolverine", "rarity": "7r3"},
                    {"champion_name": "Spider-Man", "rarity": "6r5", "signature": 20},
                    {"champion_name": "Hulk", "rarity": "6r4"},
                ],
            },
            headers=HEADERS,
        )

        assert response.status_code == 201
        body = response.json()
        assert [e["champion_name"] for e in body] == ["Wolverine", "Spider-Man", "Hulk"]
        assert body[1]["id"] == str(existing.id)
        assert (body[1]["rarity"], body[1]["signature"]) == ("6r5", 20)

    @pytest.mark.asyncio
    async def test_bulk_not_own_account_returns_403(self):
        await push_one_user()
        await push_user2()
        acc = await push_game_account(user_id=USER2_ID, game_pseudo=GAME_PSEUDO_2)
        await push_champion()

        response = await execute_post_request(
            f"{CHAMPION_USERS_ROUTE}/bulk",
            {
                "game_account_id": str(acc.id),
                "champions": [
                    {"champion_name": "Spider-Man", "rarity": "6r4"},
                ],
            },
            headers=HEADERS,
        )
        assert response.status_code == 403

    @pytest.mark.asyncio
    async def test_bulk_same_champion_different_rarities_ok(self):
        """Same champion with different rarities should create separate entries."""
        await push_one_user()
        acc = await push_game_account(user_id=USER_ID, game_pseudo=GAME_PSEUDO)
        await push_champion()

        response = await execute_post_request(
            f"{CHAMPION_USERS_ROUTE}/bulk",
            {
                "game_account_id": str(acc.id),
                "champions": [
                    {"champion_name": "Spider-Man", "rarity": "6r4", "signature": 0},
                    {"champion_name": "Spider-Man", "rarity": "7r3", "signature": 200},
                ],
            },
            headers=HEADERS,
        )
        assert response.status_code == 201
        body = response.json()
        assert len(body) == 2
        rarities = {e["rarity"] for e in body}
        assert rarities == {"6r4", "7r3"}

    @pytest.mark.asyncio
    async def test_bulk_champion_not_found_returns_404(self):
        """Referencing nonexistent champion in bulk -> 404."""
        await push_one_user()
        acc = await push_game_account(user_id=USER_ID, game_pseudo=GAME_PSEUDO)
        response = await execute_post_request(
            f"{CHAMPION_USERS_ROUTE}/bulk",
            {
                "game_account_id": str(acc.id),
                "champions": [
                    {"champion_name": "NonExistentChampion", "rarity": "6r4"},
                ],
            },
            headers=HEADERS,
        )
        assert response.status_code == 404

    @pytest.mark.asyncio
    async def test_bulk_invalid_rarity_returns_400(self):
        await push_one_user()
        acc = await push_game_account(user_id=USER_ID, game_pseudo=GAME_PSEUDO)
        await push_champion()
        response = await execute_post_request(
            f"{CHAMPION_USERS_ROUTE}/bulk",
            {
                "game_account_id": str(acc.id),
                "champions": [
                    {"champion_name": "Spider-Man", "rarity": "invalid"},
                ],
            },
            headers=HEADERS,
        )
        assert response.status_code == 400

    @pytest.mark.asyncio
    async def test_bulk_empty_champions_list_returns_422(self):
        """Empty champions list violates min_length=1 -> 422."""
        await push_one_user()
        acc = await push_game_account(user_id=USER_ID, game_pseudo=GAME_PSEUDO)
        response = await execute_post_request(
            f"{CHAMPION_USERS_ROUTE}/bulk",
            {
                "game_account_id": str(acc.id),
                "champions": [],
            },
            headers=HEADERS,
        )
        assert response.status_code == 422

    @pytest.mark.asyncio
    async def test_bulk_missing_champions_field_returns_422(self):
        """Missing 'champions' field -> 422."""
        await push_one_user()
        acc = await push_game_account(user_id=USER_ID, game_pseudo=GAME_PSEUDO)
        response = await execute_post_request(
            f"{CHAMPION_USERS_ROUTE}/bulk",
            {"game_account_id": str(acc.id)},
            headers=HEADERS,
        )
        assert response.status_code == 422

    @pytest.mark.asyncio
    async def test_bulk_game_account_not_found_returns_404(self):
        await push_one_user()
        await push_champion()
        response = await execute_post_request(
            f"{CHAMPION_USERS_ROUTE}/bulk",
            {
                "game_account_id": str(uuid.uuid4()),
                "champions": [
                    {"champion_name": "Spider-Man", "rarity": "6r4"},
                ],
            },
            headers=HEADERS,
        )
        assert response.status_code == 404

    @pytest.mark.asyncio
    async def test_bulk_response_body_structure(self):
        """Verify bulk response is a list of ChampionUserResponse objects."""
        await push_one_user()
        acc = await push_game_account(user_id=USER_ID, game_pseudo=GAME_PSEUDO)
        await push_champion("Hulk", "Science")
        await push_champion("Thor", "Cosmic")
        response = await execute_post_request(
            f"{CHAMPION_USERS_ROUTE}/bulk",
            {
                "game_account_id": str(acc.id),
                "champions": [
                    {"champion_name": "Hulk", "rarity": "6r4", "signature": 0},
                    {"champion_name": "Thor", "rarity": "7r3", "signature": 200},
                ],
            },
            headers=HEADERS,
        )
        assert response.status_code == 201
        body = response.json()
        assert isinstance(body, list)
        assert len(body) == 2
        for entry in body:
            assert set(entry.keys()) == {
                "id",
                "game_account_id",
                "champion_id",
                "rarity",
                "signature",
                "champion_name",
                "champion_class",
                "alias",
                "image_url",
                "attack_preference",
                "ascension",
                "is_ascendable",
                "is_saga_defender",
                "is_saga_attacker",
                "deletion_blocker",
            }

    @pytest.mark.asyncio
    async def test_bulk_mixed_valid_and_invalid_champion_returns_404(self):
        """If any champion in the bulk request is invalid, the whole request should fail atomically."""
        await push_one_user()
        acc = await push_game_account(user_id=USER_ID, game_pseudo=GAME_PSEUDO)
        await push_champion()
        response = await execute_post_request(
            f"{CHAMPION_USERS_ROUTE}/bulk",
            {
                "game_account_id": str(acc.id),
                "champions": [
                    {"champion_name": "Spider-Man", "rarity": "6r4"},
                    {"champion_name": "NonExistentChampion", "rarity": "6r4"},
                ],
            },
            headers=HEADERS,
        )
        assert response.status_code == 404


# =========================================================================
# GET /champion-users/by-account/{id}
# =========================================================================


class TestGetRosterByGameAccount:
    @pytest.mark.asyncio
    async def test_get_roster_empty(self):
        await push_one_user()
        acc = await push_game_account(user_id=USER_ID, game_pseudo=GAME_PSEUDO)

        response = await execute_get_request(
            f"{CHAMPION_USERS_ROUTE}/by-account/{acc.id}", headers=HEADERS
        )
        assert response.status_code == 200
        assert response.json() == []

    @pytest.mark.asyncio
    async def test_get_roster_with_entries(self):
        await push_one_user()
        acc = await push_game_account(user_id=USER_ID, game_pseudo=GAME_PSEUDO)
        champ = await push_champion()
        await _push_champion_user(acc.id, champ.id, "6r4", signature=200)

        response = await execute_get_request(
            f"{CHAMPION_USERS_ROUTE}/by-account/{acc.id}", headers=HEADERS
        )
        assert response.status_code == 200
        body = response.json()
        assert len(body) == 1
        assert body[0]["rarity"] == "6r4"
        assert body[0]["signature"] == 200
        assert body[0]["champion_name"] == "Spider-Man"
        assert body[0]["champion_class"] == "Science"

    @pytest.mark.asyncio
    async def test_get_roster_not_own_account_403(self):
        await push_one_user()
        await push_user2()
        acc = await push_game_account(user_id=USER2_ID, game_pseudo=GAME_PSEUDO_2)

        response = await execute_get_request(
            f"{CHAMPION_USERS_ROUTE}/by-account/{acc.id}", headers=HEADERS
        )
        assert response.status_code == 403

    @pytest.mark.asyncio
    async def test_get_roster_nonexistent_account_404(self):
        await push_one_user()
        response = await execute_get_request(
            f"{CHAMPION_USERS_ROUTE}/by-account/{uuid.uuid4()}", headers=HEADERS
        )
        assert response.status_code == 404

    @pytest.mark.asyncio
    async def test_invalid_uuid_returns_422(self):
        await push_one_user()
        response = await execute_get_request(
            f"{CHAMPION_USERS_ROUTE}/by-account/not-a-uuid", headers=HEADERS
        )
        assert response.status_code == 422

    @pytest.mark.asyncio
    async def test_detail_response_structure(self):
        """Verify the detail response includes champion name/class/image."""
        await push_one_user()
        acc = await push_game_account(user_id=USER_ID, game_pseudo=GAME_PSEUDO)
        champ = await push_champion("Doctor Doom", "Mystic")
        await _push_champion_user(acc.id, champ.id, "7r5", signature=200)
        response = await execute_get_request(
            f"{CHAMPION_USERS_ROUTE}/by-account/{acc.id}", headers=HEADERS
        )
        assert response.status_code == 200
        body = response.json()
        assert len(body) == 1
        entry = body[0]
        expected_fields = {
            "id",
            "game_account_id",
            "champion_id",
            "rarity",
            "signature",
            "champion_name",
            "champion_class",
            "image_url",
        }
        assert expected_fields.issubset(entry.keys())
        assert entry["champion_name"] == "Doctor Doom"
        assert entry["champion_class"] == "Mystic"

    @pytest.mark.asyncio
    async def test_multiple_entries_sorted(self):
        """Multiple roster entries should all be returned."""
        await push_one_user()
        acc = await push_game_account(user_id=USER_ID, game_pseudo=GAME_PSEUDO)
        c1 = await push_champion("Spider-Man", "Science")
        c2 = await push_champion("Wolverine", "Mutant")
        c3 = await push_champion("Thor", "Cosmic")
        await _push_champion_user(acc.id, c1.id, "6r4")
        await _push_champion_user(acc.id, c2.id, "7r3")
        await _push_champion_user(acc.id, c3.id, "7r5")
        response = await execute_get_request(
            f"{CHAMPION_USERS_ROUTE}/by-account/{acc.id}", headers=HEADERS
        )
        assert response.status_code == 200
        body = response.json()
        assert len(body) == 3


# =========================================================================
# GET /champion-users/{id}
# =========================================================================


class TestGetChampionUser:
    @pytest.mark.asyncio
    async def test_get_ok(self):
        await push_one_user()
        acc = await push_game_account(user_id=USER_ID, game_pseudo=GAME_PSEUDO)
        champ = await push_champion()
        entry = await _push_champion_user(acc.id, champ.id, "7r3", signature=200)

        response = await execute_get_request(f"{CHAMPION_USERS_ROUTE}/{entry.id}", headers=HEADERS)
        assert response.status_code == 200
        body = response.json()
        assert body["rarity"] == "7r3"
        assert body["signature"] == 200

    @pytest.mark.asyncio
    async def test_get_not_found_404(self):
        await push_one_user()
        response = await execute_get_request(
            f"{CHAMPION_USERS_ROUTE}/{uuid.uuid4()}", headers=HEADERS
        )
        assert response.status_code == 404

    @pytest.mark.asyncio
    async def test_get_not_own_champion_403(self):
        await push_one_user()
        await push_user2()
        acc = await push_game_account(user_id=USER2_ID, game_pseudo=GAME_PSEUDO_2)
        champ = await push_champion()
        entry = await _push_champion_user(acc.id, champ.id, "6r4")

        response = await execute_get_request(f"{CHAMPION_USERS_ROUTE}/{entry.id}", headers=HEADERS)
        assert response.status_code == 403

    @pytest.mark.asyncio
    async def test_get_invalid_uuid_returns_422(self):
        await push_one_user()
        response = await execute_get_request(f"{CHAMPION_USERS_ROUTE}/not-a-uuid", headers=HEADERS)
        assert response.status_code == 422


# =========================================================================
# PUT /champion-users/{id}
# =========================================================================


class TestUpdateChampionUser:
    @pytest.mark.asyncio
    async def test_update_ok(self):
        await push_one_user()
        acc = await push_game_account(user_id=USER_ID, game_pseudo=GAME_PSEUDO)
        champ = await push_champion()
        entry = await _push_champion_user(acc.id, champ.id, "6r4")

        response = await execute_put_request(
            f"{CHAMPION_USERS_ROUTE}/{entry.id}",
            {
                "game_account_id": str(acc.id),
                "champion_id": str(champ.id),
                "rarity": "7r5",
                "signature": 200,
            },
            headers=HEADERS,
        )
        assert response.status_code == 200
        body = response.json()
        assert body["rarity"] == "7r5"
        assert body["signature"] == 200

    @pytest.mark.asyncio
    async def test_update_not_found_404(self):
        await push_one_user()
        response = await execute_put_request(
            f"{CHAMPION_USERS_ROUTE}/{uuid.uuid4()}",
            {
                "game_account_id": str(uuid.uuid4()),
                "champion_id": str(uuid.uuid4()),
                "rarity": "6r4",
            },
            headers=HEADERS,
        )
        assert response.status_code == 404

    @pytest.mark.asyncio
    async def test_update_not_own_champion_403(self):
        await push_one_user()
        await push_user2()
        acc = await push_game_account(user_id=USER2_ID, game_pseudo=GAME_PSEUDO_2)
        champ = await push_champion()
        entry = await _push_champion_user(acc.id, champ.id, "6r4")

        response = await execute_put_request(
            f"{CHAMPION_USERS_ROUTE}/{entry.id}",
            {
                "game_account_id": str(acc.id),
                "champion_id": str(champ.id),
                "rarity": "7r3",
            },
            headers=HEADERS,
        )
        assert response.status_code == 403

    @pytest.mark.asyncio
    async def test_update_invalid_rarity_returns_400(self):
        """Updating with invalid rarity should return exactly 400."""
        await push_one_user()
        acc = await push_game_account(user_id=USER_ID, game_pseudo=GAME_PSEUDO)
        champ = await push_champion()
        entry = await _push_champion_user(acc.id, champ.id, "6r4")
        response = await execute_put_request(
            f"{CHAMPION_USERS_ROUTE}/{entry.id}",
            {
                "game_account_id": str(acc.id),
                "champion_id": str(champ.id),
                "rarity": "invalid",
                "signature": 0,
            },
            headers=HEADERS,
        )
        assert response.status_code == 400

    @pytest.mark.asyncio
    async def test_update_invalid_uuid_returns_422(self):
        await push_one_user()
        response = await execute_put_request(
            f"{CHAMPION_USERS_ROUTE}/not-a-uuid",
            {
                "game_account_id": str(uuid.uuid4()),
                "champion_id": str(uuid.uuid4()),
                "rarity": "6r4",
            },
            headers=HEADERS,
        )
        assert response.status_code == 422

    @pytest.mark.asyncio
    async def test_update_response_body_matches_request(self):
        """After update, the response body should reflect the new values."""
        await push_one_user()
        acc = await push_game_account(user_id=USER_ID, game_pseudo=GAME_PSEUDO)
        champ = await push_champion()
        entry = await _push_champion_user(acc.id, champ.id, "6r4", signature=0)
        response = await execute_put_request(
            f"{CHAMPION_USERS_ROUTE}/{entry.id}",
            {
                "game_account_id": str(acc.id),
                "champion_id": str(champ.id),
                "rarity": "7r5",
                "signature": 200,
            },
            headers=HEADERS,
        )
        assert response.status_code == 200
        body = response.json()
        assert body["rarity"] == "7r5"
        assert body["signature"] == 200
        assert body["id"] == str(entry.id)


# =========================================================================
# DELETE /champion-users/{id}
# =========================================================================


class TestDeleteChampionUser:
    @pytest.mark.asyncio
    async def test_delete_ok(self):
        await push_one_user()
        acc = await push_game_account(user_id=USER_ID, game_pseudo=GAME_PSEUDO)
        champ = await push_champion()
        entry = await _push_champion_user(acc.id, champ.id, "6r4")

        response = await execute_delete_request(
            f"{CHAMPION_USERS_ROUTE}/{entry.id}", headers=HEADERS
        )
        assert response.status_code == 204

    @pytest.mark.asyncio
    @pytest.mark.parametrize("done", [False, True], ids=["pending", "done"])
    async def test_delete_drops_upgrade_requests(self, session, done):
        await push_one_user()
        acc = await push_game_account(user_id=USER_ID, game_pseudo=GAME_PSEUDO)
        champ = await push_champion()
        entry = await _push_champion_user(acc.id, champ.id, "7r3")
        await load_objects(
            [
                RequestedUpgrade(
                    champion_user_id=entry.id,
                    requester_game_account_id=acc.id,
                    requested_stars=7,
                    requested_rank=3,
                    done_at=utcnow() if done else None,
                )
            ]
        )

        response = await execute_delete_request(
            f"{CHAMPION_USERS_ROUTE}/{entry.id}", headers=HEADERS
        )
        assert response.status_code == 204
        assert (await session.exec(select(RequestedUpgrade))).all() == []

    @pytest.mark.asyncio
    @pytest.mark.parametrize("war_status", list(WarStatus))
    @pytest.mark.parametrize(
        "role", ["attacker", "assistor", "prefight", "synergy_carrier", "synergy_target"]
    )
    async def test_delete_used_in_war_409(self, role, war_status):
        """Only the copy a war refers to is locked: the other star level stays deletable."""
        await push_one_user()
        alliance, acc = await push_alliance_with_owner(user_id=USER_ID, game_pseudo=GAME_PSEUDO)
        champ = await push_champion()
        used = await _push_champion_user(acc.id, champ.id, "7r5")
        free = await _push_champion_user(acc.id, champ.id, "6r4")
        war = War(
            id=uuid.uuid4(),
            alliance_id=alliance.id,
            opponent_name="Enemy",
            created_by_id=acc.id,
            status=war_status,
        )
        await load_objects([war])
        await load_objects([_war_reference(role, war, acc.id, champ.id, used.id, free.id)])
        # A synergy names two entries, so it locks both.
        locked = {str(used.id), str(free.id)} if role.startswith("synergy") else {str(used.id)}

        roster = await execute_get_request(
            f"{CHAMPION_USERS_ROUTE}/by-account/{acc.id}", headers=HEADERS
        )
        assert {e["id"] for e in roster.json() if e["deletion_blocker"] == "war"} == locked

        response = await execute_delete_request(
            f"{CHAMPION_USERS_ROUTE}/{used.id}", headers=HEADERS
        )
        assert response.status_code == 409
        if str(free.id) not in locked:
            other = await execute_delete_request(
                f"{CHAMPION_USERS_ROUTE}/{free.id}", headers=HEADERS
            )
            assert other.status_code == 204

    @pytest.mark.asyncio
    async def test_war_outranks_active_defense(self):
        bg = await setup_defense_bg()
        plan = await push_plan(bg.alliance.id, active=True)
        await push_plan_node(plan, 1, bg.owner_spider)
        war = War(alliance_id=bg.alliance.id, opponent_name="Enemy", created_by_id=bg.owner.id)
        await load_objects([war])
        entry_id = bg.owner_spider.id
        await load_objects(
            [_war_reference("attacker", war, bg.owner.id, bg.spider.id, entry_id, entry_id)]
        )

        roster = await execute_get_request(
            f"{CHAMPION_USERS_ROUTE}/by-account/{bg.owner.id}", headers=HEADERS
        )
        blockers = {e["id"]: e["deletion_blocker"] for e in roster.json()}
        assert blockers == {str(entry_id): "war", str(bg.owner_wolverine.id): None}

    @pytest.mark.asyncio
    async def test_delete_not_found_404(self):
        await push_one_user()
        response = await execute_delete_request(
            f"{CHAMPION_USERS_ROUTE}/{uuid.uuid4()}", headers=HEADERS
        )
        assert response.status_code == 404

    @pytest.mark.asyncio
    async def test_delete_not_own_champion_403(self):
        await push_one_user()
        await push_user2()
        acc = await push_game_account(user_id=USER2_ID, game_pseudo=GAME_PSEUDO_2)
        champ = await push_champion()
        entry = await _push_champion_user(acc.id, champ.id, "6r4")

        response = await execute_delete_request(
            f"{CHAMPION_USERS_ROUTE}/{entry.id}", headers=HEADERS
        )
        assert response.status_code == 403

    @pytest.mark.asyncio
    async def test_redelete_returns_404(self):
        """Deleting the same entry twice -> second should 404."""
        await push_one_user()
        acc = await push_game_account(user_id=USER_ID, game_pseudo=GAME_PSEUDO)
        champ = await push_champion()
        entry = await _push_champion_user(acc.id, champ.id)
        r1 = await execute_delete_request(f"{CHAMPION_USERS_ROUTE}/{entry.id}", headers=HEADERS)
        assert r1.status_code == 204
        r2 = await execute_delete_request(f"{CHAMPION_USERS_ROUTE}/{entry.id}", headers=HEADERS)
        assert r2.status_code == 404

    @pytest.mark.asyncio
    async def test_delete_invalid_uuid_returns_422(self):
        await push_one_user()
        response = await execute_delete_request(
            f"{CHAMPION_USERS_ROUTE}/not-a-uuid", headers=HEADERS
        )
        assert response.status_code == 422

    @pytest.mark.asyncio
    async def test_delete_verifies_roster_empty_after(self):
        """After deleting the only entry, roster should be empty."""
        await push_one_user()
        acc = await push_game_account(user_id=USER_ID, game_pseudo=GAME_PSEUDO)
        champ = await push_champion()
        entry = await _push_champion_user(acc.id, champ.id)
        await execute_delete_request(f"{CHAMPION_USERS_ROUTE}/{entry.id}", headers=HEADERS)
        roster_resp = await execute_get_request(
            f"{CHAMPION_USERS_ROUTE}/by-account/{acc.id}", headers=HEADERS
        )
        assert roster_resp.status_code == 200
        assert roster_resp.json() == []


# =========================================================================
# PATCH /champion-users/{id}/upgrade
# =========================================================================


class TestUpgradeChampionRank:
    @pytest.mark.asyncio
    async def test_upgrade_ok(self):
        """7r2 -> 7r3"""
        await push_one_user()
        acc = await push_game_account(user_id=USER_ID, game_pseudo=GAME_PSEUDO)
        champ = await push_champion()
        entry = await _push_champion_user(acc.id, champ.id, "7r2", signature=50)

        response = await execute_patch_request(
            f"{CHAMPION_USERS_ROUTE}/{entry.id}/upgrade", {}, headers=HEADERS
        )
        assert response.status_code == 200
        body = response.json()
        assert body["rarity"] == "7r3"
        assert body["signature"] == 50  # signature preserved

    @pytest.mark.asyncio
    async def test_upgrade_6r4_to_6r5(self):
        """6r4 -> 6r5"""
        await push_one_user()
        acc = await push_game_account(user_id=USER_ID, game_pseudo=GAME_PSEUDO)
        champ = await push_champion()
        entry = await _push_champion_user(acc.id, champ.id, "6r4")

        response = await execute_patch_request(
            f"{CHAMPION_USERS_ROUTE}/{entry.id}/upgrade", {}, headers=HEADERS
        )
        assert response.status_code == 200
        assert response.json()["rarity"] == "6r5"

    @pytest.mark.asyncio
    async def test_upgrade_max_rank_returns_400(self):
        """7r5 is max -> 400"""
        await push_one_user()
        acc = await push_game_account(user_id=USER_ID, game_pseudo=GAME_PSEUDO)
        champ = await push_champion()
        entry = await _push_champion_user(acc.id, champ.id, "7r6")

        response = await execute_patch_request(
            f"{CHAMPION_USERS_ROUTE}/{entry.id}/upgrade", {}, headers=HEADERS
        )
        assert response.status_code == 400
        assert "maximum rank" in response.json()["message"].lower()

    @pytest.mark.asyncio
    @pytest.mark.parametrize("rarity", ["6r5", "7r6"])
    async def test_upgrade_all_max_rarities_return_400(self, session, rarity):
        """Both 6r5 and 7r6 are ceilings for their star level."""
        await push_one_user()
        acc = await push_game_account(user_id=USER_ID, game_pseudo=GAME_PSEUDO)
        champ = await push_champion()
        entry = await _push_champion_user(acc.id, champ.id, rarity)
        response = await execute_patch_request(
            f"{CHAMPION_USERS_ROUTE}/{entry.id}/upgrade", {}, headers=HEADERS
        )
        assert response.status_code == 400

    @pytest.mark.asyncio
    async def test_upgrade_not_found_404(self):
        await push_one_user()
        response = await execute_patch_request(
            f"{CHAMPION_USERS_ROUTE}/{uuid.uuid4()}/upgrade", {}, headers=HEADERS
        )
        assert response.status_code == 404

    @pytest.mark.asyncio
    async def test_upgrade_not_own_champion_403(self):
        await push_one_user()
        await push_user2()
        acc = await push_game_account(user_id=USER2_ID, game_pseudo=GAME_PSEUDO_2)
        champ = await push_champion()
        entry = await _push_champion_user(acc.id, champ.id, "7r1")

        response = await execute_patch_request(
            f"{CHAMPION_USERS_ROUTE}/{entry.id}/upgrade", {}, headers=HEADERS
        )
        assert response.status_code == 403

    @pytest.mark.asyncio
    async def test_upgrade_preserves_champion_id(self):
        """Ensure upgrade only changes rank, not champion_id or game_account_id."""
        await push_one_user()
        acc = await push_game_account(user_id=USER_ID, game_pseudo=GAME_PSEUDO)
        champ = await push_champion()
        entry = await _push_champion_user(acc.id, champ.id, "7r1", signature=100)

        response = await execute_patch_request(
            f"{CHAMPION_USERS_ROUTE}/{entry.id}/upgrade", {}, headers=HEADERS
        )
        assert response.status_code == 200
        body = response.json()
        assert body["champion_id"] == str(champ.id)
        assert body["game_account_id"] == str(acc.id)
        assert body["rarity"] == "7r2"
        assert body["signature"] == 100

    @pytest.mark.asyncio
    async def test_upgrade_invalid_uuid_returns_422(self):
        await push_one_user()
        response = await execute_patch_request(
            f"{CHAMPION_USERS_ROUTE}/not-a-uuid/upgrade", {}, headers=HEADERS
        )
        assert response.status_code == 422

    @pytest.mark.asyncio
    async def test_upgrade_response_body_structure(self):
        """Ensure upgrade response has all expected fields."""
        await push_one_user()
        acc = await push_game_account(user_id=USER_ID, game_pseudo=GAME_PSEUDO)
        champ = await push_champion()
        entry = await _push_champion_user(acc.id, champ.id, "7r1")
        response = await execute_patch_request(
            f"{CHAMPION_USERS_ROUTE}/{entry.id}/upgrade", {}, headers=HEADERS
        )
        assert response.status_code == 200
        body = response.json()
        assert set(body.keys()) == {
            "id",
            "game_account_id",
            "champion_id",
            "rarity",
            "signature",
            "attack_preference",
            "ascension",
        }
        assert body["id"] == str(entry.id)
        assert body["rarity"] == "7r2"

    @pytest.mark.asyncio
    async def test_upgrade_successive_ranks(self):
        """Chain upgrades: 7r1 -> 7r2 -> 7r3 -> 7r4 -> 7r5 -> 7r6 -> 400."""
        await push_one_user()
        acc = await push_game_account(user_id=USER_ID, game_pseudo=GAME_PSEUDO)
        champ = await push_champion()
        entry = await _push_champion_user(acc.id, champ.id, "7r1")
        expected_rarities = ["7r2", "7r3", "7r4", "7r5", "7r6"]
        for expected in expected_rarities:
            r = await execute_patch_request(
                f"{CHAMPION_USERS_ROUTE}/{entry.id}/upgrade", {}, headers=HEADERS
            )
            assert r.status_code == 200
            assert r.json()["rarity"] == expected
        r = await execute_patch_request(
            f"{CHAMPION_USERS_ROUTE}/{entry.id}/upgrade", {}, headers=HEADERS
        )
        assert r.status_code == 400


# =========================================================================
# Attack Preference — PATCH /champion-users/{id}/attack-preference
# =========================================================================


class TestAttackPreference:
    """PATCH /champion-users/{id}/attack-preference"""

    @pytest.mark.parametrize("value", ["preferred", "neutral", "detested"])
    @pytest.mark.asyncio
    async def test_owner_sets_each_value(self, value):
        await push_one_user()
        acc = await push_game_account(user_id=USER_ID, game_pseudo=GAME_PSEUDO)
        champ = await push_champion()
        entry = await _push_champion_user(acc.id, champ.id, "7r3")
        assert entry.attack_preference == AttackPreference.NEUTRAL

        response = await execute_patch_request(
            f"{CHAMPION_USERS_ROUTE}/{entry.id}/attack-preference",
            {"attack_preference": value},
            headers=HEADERS,
        )
        assert response.status_code == 200
        body = response.json()
        assert body["attack_preference"] == value
        assert body["id"] == str(entry.id)

    @pytest.mark.asyncio
    async def test_set_attack_preference_not_owner_denied(self):
        """Another user cannot set someone else's Attack Preference."""
        await push_one_user()
        await push_user2()
        acc = await push_game_account(user_id=USER2_ID, game_pseudo=GAME_PSEUDO_2)
        champ = await push_champion()
        entry = await _push_champion_user(acc.id, champ.id, "7r1")

        response = await execute_patch_request(
            f"{CHAMPION_USERS_ROUTE}/{entry.id}/attack-preference",
            {"attack_preference": "detested"},
            headers=HEADERS,
        )
        assert response.status_code == 403

    @pytest.mark.asyncio
    async def test_set_attack_preference_not_found(self):
        await push_one_user()
        response = await execute_patch_request(
            f"{CHAMPION_USERS_ROUTE}/{uuid.uuid4()}/attack-preference",
            {"attack_preference": "preferred"},
            headers=HEADERS,
        )
        assert response.status_code == 404

    @pytest.mark.asyncio
    async def test_set_attack_preference_rejects_unknown_value(self):
        await push_one_user()
        acc = await push_game_account(user_id=USER_ID, game_pseudo=GAME_PSEUDO)
        champ = await push_champion()
        entry = await _push_champion_user(acc.id, champ.id, "7r1")
        response = await execute_patch_request(
            f"{CHAMPION_USERS_ROUTE}/{entry.id}/attack-preference",
            {"attack_preference": "favourite"},
            headers=HEADERS,
        )
        assert response.status_code == 422


# =========================================================================
# PATCH /champion-users/{id}/ascend — champion ascension
# =========================================================================


class TestAscendChampion:
    @pytest.mark.asyncio
    async def test_ascend_ok(self):
        """Ascend an ascendable champion: 0 → 1."""
        await push_one_user()
        acc = await push_game_account(user_id=USER_ID, game_pseudo=GAME_PSEUDO)
        champ = await push_champion("Hercules", "Cosmic", is_ascendable=True)
        entry = await _push_champion_user(acc.id, champ.id, "7r5")

        response = await execute_patch_request(
            f"{CHAMPION_USERS_ROUTE}/{entry.id}/ascend", {}, headers=HEADERS
        )
        assert response.status_code == 200
        body = response.json()
        assert body["ascension"] == 1

    @pytest.mark.asyncio
    async def test_ascend_1_to_2(self):
        """Ascend from 1 → 2."""
        await push_one_user()
        acc = await push_game_account(user_id=USER_ID, game_pseudo=GAME_PSEUDO)
        champ = await push_champion("Hercules", "Cosmic", is_ascendable=True)
        entry = await _push_champion_user(acc.id, champ.id, "7r5")

        # First ascend
        await execute_patch_request(
            f"{CHAMPION_USERS_ROUTE}/{entry.id}/ascend", {}, headers=HEADERS
        )
        # Second ascend
        response = await execute_patch_request(
            f"{CHAMPION_USERS_ROUTE}/{entry.id}/ascend", {}, headers=HEADERS
        )
        assert response.status_code == 200
        body = response.json()
        assert body["ascension"] == 2

    @pytest.mark.asyncio
    async def test_ascend_max_returns_400(self):
        """Ascension at MAX_ASCENSION → 400."""
        await push_one_user()
        acc = await push_game_account(user_id=USER_ID, game_pseudo=GAME_PSEUDO)
        champ = await push_champion("Hercules", "Cosmic", is_ascendable=True)
        entry = await _push_champion_user(acc.id, champ.id, "7r5")

        for _ in range(MAX_ASCENSION):
            await execute_patch_request(
                f"{CHAMPION_USERS_ROUTE}/{entry.id}/ascend", {}, headers=HEADERS
            )

        response = await execute_patch_request(
            f"{CHAMPION_USERS_ROUTE}/{entry.id}/ascend", {}, headers=HEADERS
        )
        assert response.status_code == 400
        assert "maximum ascension" in response.json()["message"].lower()

    @pytest.mark.asyncio
    async def test_ascend_not_ascendable_returns_400(self):
        """Non-ascendable champion → 400."""
        await push_one_user()
        acc = await push_game_account(user_id=USER_ID, game_pseudo=GAME_PSEUDO)
        champ = await push_champion("Spider-Man", "Science", is_ascendable=False)
        entry = await _push_champion_user(acc.id, champ.id, "7r5")

        response = await execute_patch_request(
            f"{CHAMPION_USERS_ROUTE}/{entry.id}/ascend", {}, headers=HEADERS
        )
        assert response.status_code == 400
        assert "cannot be ascended" in response.json()["message"].lower()

    @pytest.mark.asyncio
    async def test_ascend_not_found_404(self):
        await push_one_user()
        response = await execute_patch_request(
            f"{CHAMPION_USERS_ROUTE}/{uuid.uuid4()}/ascend", {}, headers=HEADERS
        )
        assert response.status_code == 404

    @pytest.mark.asyncio
    async def test_ascend_not_own_champion_403(self):
        await push_one_user()
        await push_user2()
        acc = await push_game_account(user_id=USER2_ID, game_pseudo=GAME_PSEUDO_2)
        champ = await push_champion("Hercules", "Cosmic", is_ascendable=True)
        entry = await _push_champion_user(acc.id, champ.id, "7r5")

        response = await execute_patch_request(
            f"{CHAMPION_USERS_ROUTE}/{entry.id}/ascend", {}, headers=HEADERS
        )
        assert response.status_code == 403


# =========================================================================
# Alliance member can view another member's roster
# =========================================================================


class TestAllianceMemberRosterView:
    """GET /champion-users/by-account/{id} — alliance member access."""

    @pytest.mark.asyncio
    async def test_ally_can_view_roster(self):
        """A user in the same alliance can view another member's roster."""
        await push_one_user()
        await push_user2()
        alliance, _ = await push_alliance_with_owner(user_id=USER_ID)
        member_acc = await push_member(alliance, user_id=USER2_ID, game_pseudo=GAME_PSEUDO_2)
        champ = await push_champion()
        await _push_champion_user(member_acc.id, champ.id, "7r3")

        response = await execute_get_request(
            f"{CHAMPION_USERS_ROUTE}/by-account/{member_acc.id}", headers=HEADERS
        )
        assert response.status_code == 200
        assert len(response.json()) == 1

    @pytest.mark.asyncio
    async def test_non_ally_cannot_view_roster(self):
        """A user NOT in the same alliance cannot view another member's roster."""
        await push_one_user()
        await push_user2()
        _alliance, _owner = await push_alliance_with_owner(
            user_id=USER2_ID, game_pseudo=GAME_PSEUDO_2
        )
        # USER_ID has no game account in this alliance
        await push_game_account(user_id=USER_ID, game_pseudo=GAME_PSEUDO)

        response = await execute_get_request(
            f"{CHAMPION_USERS_ROUTE}/by-account/{_owner.id}", headers=HEADERS
        )
        assert response.status_code == 403

    @pytest.mark.asyncio
    async def test_member_can_view_visitor_roster(self):
        """A member of an alliance can view a visitor's roster."""
        await push_one_user()
        await push_user2()
        alliance, _ = await push_alliance_with_owner(user_id=USER_ID)
        visitor_acc = await push_game_account(user_id=USER2_ID, game_pseudo=GAME_PSEUDO_2)
        await load_objects(
            [AllianceVisitor(alliance_id=alliance.id, game_account_id=visitor_acc.id)]
        )
        champ = await push_champion()
        await _push_champion_user(visitor_acc.id, champ.id, "6r4")

        response = await execute_get_request(
            f"{CHAMPION_USERS_ROUTE}/by-account/{visitor_acc.id}", headers=HEADERS
        )
        assert response.status_code == 200

    @pytest.mark.asyncio
    async def test_visitor_can_view_member_roster(self):
        """A visitor to an alliance can view a member's roster."""
        await push_one_user()
        await push_user2()
        alliance, owner_acc = await push_alliance_with_owner(user_id=USER_ID)
        visitor_acc = await push_game_account(user_id=USER2_ID, game_pseudo=GAME_PSEUDO_2)
        await load_objects(
            [AllianceVisitor(alliance_id=alliance.id, game_account_id=visitor_acc.id)]
        )
        champ = await push_champion()
        await _push_champion_user(owner_acc.id, champ.id, "6r4")

        response = await execute_get_request(
            f"{CHAMPION_USERS_ROUTE}/by-account/{owner_acc.id}", headers=USER2_HEADERS
        )
        assert response.status_code == 200
