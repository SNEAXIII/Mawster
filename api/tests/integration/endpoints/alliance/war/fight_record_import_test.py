"""Integration tests for POST /alliances/{alliance_id}/fight-records/import."""

import uuid

import pytest

from src.enums.SeasonFormat import SeasonFormat
from src.models.champion.Champion import Champion
from src.models.champion.ChampionUser import ChampionUser
from src.models.war.Season import Season
from src.models.war.WarFightRecordImport import WarFightRecordImport
from tests.integration.endpoints.setup.fight_record_setup import push_ended_war, push_fight_record
from tests.integration.endpoints.setup.game_setup import (
    push_alliance_with_owner,
    push_member,
    push_officer,
)
from tests.integration.endpoints.setup.user_setup import get_generic_user
from tests.utils.utils_client import (
    create_auth_headers,
    execute_get_request,
    execute_post_request,
)
from tests.utils.utils_constant import (
    DISCORD_ID_2,
    GAME_PSEUDO,
    USER2_EMAIL,
    USER2_ID,
    USER2_LOGIN,
    USER_ID,
)
from tests.utils.utils_db import load_objects

HEADERS_USER1 = create_auth_headers(user_id=str(USER_ID))
HEADERS_USER2 = create_auth_headers(user_id=str(USER2_ID))


async def _setup_two_users():
    u1 = get_generic_user(is_base_id=True)
    u2 = get_generic_user(login=USER2_LOGIN, email=USER2_EMAIL)
    u2.id = USER2_ID
    u2.discord_id = DISCORD_ID_2
    await load_objects([u1, u2])


class TestImportFightRecords:
    @pytest.mark.asyncio
    async def test_officer_can_import(self, officer_with_champions):
        alliance_id, _officer_acc_id, champ_id, defender_id, _season_id = officer_with_champions
        payload = {
            "rows": [
                {
                    "champion_id": str(champ_id),
                    "defender_champion_id": str(defender_id),
                    "node_number": 15,
                    "season_name": "S1",
                    "ko_count": 2,
                }
            ]
        }
        url = f"/alliances/{alliance_id}/fight-records/import"
        response = await execute_post_request(url, payload, HEADERS_USER2)
        assert response.status_code == 201
        assert response.json()["imported"] == 1

    @pytest.mark.asyncio
    async def test_owner_can_import(self, owner_with_champions):
        alliance_id, champ_id, defender_id, _season_id = owner_with_champions
        payload = {
            "rows": [
                {
                    "champion_id": str(champ_id),
                    "defender_champion_id": str(defender_id),
                    "node_number": 15,
                    "season_name": "S1",
                    "ko_count": 0,
                }
            ]
        }
        url = f"/alliances/{alliance_id}/fight-records/import"
        response = await execute_post_request(url, payload, HEADERS_USER1)
        assert response.status_code == 201

    @pytest.mark.asyncio
    async def test_member_cannot_import(self, member_with_champions):
        alliance_id, champ_id, defender_id, _season_id = member_with_champions
        payload = {
            "rows": [
                {
                    "champion_id": str(champ_id),
                    "defender_champion_id": str(defender_id),
                    "node_number": 15,
                    "season_name": "S1",
                    "ko_count": 0,
                }
            ]
        }
        url = f"/alliances/{alliance_id}/fight-records/import"
        response = await execute_post_request(url, payload, HEADERS_USER2)
        assert response.status_code == 403

    @pytest.mark.asyncio
    async def test_unknown_season_returns_422(self, officer_with_champions):
        alliance_id, _officer_acc_id, champ_id, defender_id, _season_id = officer_with_champions
        payload = {
            "rows": [
                {
                    "champion_id": str(champ_id),
                    "defender_champion_id": str(defender_id),
                    "node_number": 15,
                    "season_name": "S999",
                    "ko_count": 0,
                }
            ]
        }
        url = f"/alliances/{alliance_id}/fight-records/import"
        response = await execute_post_request(url, payload, HEADERS_USER2)
        assert response.status_code == 422

    @pytest.mark.asyncio
    @pytest.mark.parametrize("ko_count", [4, 99])
    async def test_ko_count_above_max_returns_422(self, officer_with_champions, ko_count):
        alliance_id, _officer_acc_id, champ_id, defender_id, _season_id = officer_with_champions
        payload = {
            "rows": [
                {
                    "champion_id": str(champ_id),
                    "defender_champion_id": str(defender_id),
                    "node_number": 15,
                    "season_name": "S1",
                    "ko_count": ko_count,
                }
            ]
        }
        url = f"/alliances/{alliance_id}/fight-records/import"
        response = await execute_post_request(url, payload, HEADERS_USER2)
        assert response.status_code == 422

    @pytest.mark.asyncio
    @pytest.mark.parametrize(("ko_count", "expected"), [(10, 201), (11, 422)])
    async def test_big_thing_season_caps_ko_count_at_10(
        self, officer_with_champions, ko_count, expected
    ):
        alliance_id, _officer_acc_id, champ_id, defender_id, _season_id = officer_with_champions
        await load_objects([Season(number=2, format=SeasonFormat.BIG_THING)])
        payload = {"rows": [_row(champ_id, defender_id, season_name="S2", ko_count=ko_count)]}
        response = await execute_post_request(
            f"/alliances/{alliance_id}/fight-records/import", payload, HEADERS_USER2
        )
        assert response.status_code == expected

    @pytest.mark.asyncio
    async def test_wrong_alliance_returns_404(self, officer_with_champions):
        other_alliance_id = uuid.uuid4()
        _alliance_id, _officer_acc_id, champ_id, defender_id, _season_id = officer_with_champions
        payload = {
            "rows": [
                {
                    "champion_id": str(champ_id),
                    "defender_champion_id": str(defender_id),
                    "node_number": 15,
                    "season_name": "S1",
                    "ko_count": 0,
                }
            ]
        }
        url = f"/alliances/{other_alliance_id}/fight-records/import"
        response = await execute_post_request(url, payload, HEADERS_USER2)
        assert response.status_code == 404


def _row(champ_id, defender_id, node_number=15, season_name="S1", ko_count=0):
    return {
        "champion_id": str(champ_id),
        "defender_champion_id": str(defender_id),
        "node_number": node_number,
        "season_name": season_name,
        "ko_count": ko_count,
    }


class TestImportDeduplication:
    @pytest.mark.asyncio
    async def test_reimport_same_row_is_skipped(self, officer_with_champions):
        alliance_id, _, champ_id, defender_id, _ = officer_with_champions
        url = f"/alliances/{alliance_id}/fight-records/import"
        payload = {"rows": [_row(champ_id, defender_id)]}

        first = await execute_post_request(url, payload, HEADERS_USER2)
        assert first.status_code == 201
        assert first.json() == {"imported": 1, "skipped": 0}

        second = await execute_post_request(url, payload, HEADERS_USER2)
        assert second.status_code == 201
        assert second.json() == {"imported": 0, "skipped": 1}

    @pytest.mark.asyncio
    async def test_mixed_new_and_duplicate(self, officer_with_champions):
        alliance_id, _, champ_id, defender_id, _ = officer_with_champions
        url = f"/alliances/{alliance_id}/fight-records/import"

        await execute_post_request(
            url, {"rows": [_row(champ_id, defender_id, node_number=10)]}, HEADERS_USER2
        )
        response = await execute_post_request(
            url,
            {
                "rows": [
                    _row(champ_id, defender_id, node_number=10),  # duplicate
                    _row(champ_id, defender_id, node_number=20),  # new
                ]
            },
            HEADERS_USER2,
        )
        assert response.status_code == 201
        assert response.json() == {"imported": 1, "skipped": 1}

    @pytest.mark.asyncio
    async def test_same_combo_different_season_not_deduplicated(self, officer_with_champions):

        alliance_id, _, champ_id, defender_id, _ = officer_with_champions
        await load_objects([Season(number=2, is_active=False)])
        url = f"/alliances/{alliance_id}/fight-records/import"
        payload = {
            "rows": [
                _row(champ_id, defender_id, season_name="S1"),
                _row(champ_id, defender_id, season_name="S2"),
            ]
        }
        response = await execute_post_request(url, payload, HEADERS_USER2)
        assert response.status_code == 201
        assert response.json() == {"imported": 2, "skipped": 0}

    @pytest.mark.asyncio
    async def test_duplicate_rows_in_same_payload_are_deduplicated(self, officer_with_champions):
        alliance_id, _, champ_id, defender_id, _ = officer_with_champions
        url = f"/alliances/{alliance_id}/fight-records/import"
        payload = {"rows": [_row(champ_id, defender_id), _row(champ_id, defender_id)]}
        response = await execute_post_request(url, payload, HEADERS_USER2)
        assert response.status_code == 201
        # The second identical row in the same payload is skipped, not inserted twice.
        assert response.json() == {"imported": 1, "skipped": 1}


class TestImportSeasonResolution:
    @pytest.mark.parametrize("season_name", ["S1", "s1", "1", " 1 "])
    @pytest.mark.asyncio
    async def test_season_name_formats_resolve(self, officer_with_champions, season_name):
        alliance_id, _, champ_id, defender_id, _ = officer_with_champions
        url = f"/alliances/{alliance_id}/fight-records/import"
        payload = {"rows": [_row(champ_id, defender_id, season_name=season_name)]}
        response = await execute_post_request(url, payload, HEADERS_USER2)
        assert response.status_code == 201
        assert response.json()["imported"] == 1

    @pytest.mark.parametrize("season_name", ["abc", "S", ""])
    @pytest.mark.asyncio
    async def test_unparsable_season_returns_422(self, officer_with_champions, season_name):
        alliance_id, _, champ_id, defender_id, _ = officer_with_champions
        url = f"/alliances/{alliance_id}/fight-records/import"
        payload = {"rows": [_row(champ_id, defender_id, season_name=season_name)]}
        response = await execute_post_request(url, payload, HEADERS_USER2)
        assert response.status_code == 422


class TestImportPayloadValidation:
    @pytest.mark.asyncio
    async def test_empty_rows_returns_422(self, officer_with_champions):
        alliance_id, *_ = officer_with_champions
        url = f"/alliances/{alliance_id}/fight-records/import"
        response = await execute_post_request(url, {"rows": []}, HEADERS_USER2)
        assert response.status_code == 422

    @pytest.mark.parametrize("node_number", [0, 51])
    @pytest.mark.asyncio
    async def test_node_number_out_of_bounds_returns_422(self, officer_with_champions, node_number):
        alliance_id, _, champ_id, defender_id, _ = officer_with_champions
        url = f"/alliances/{alliance_id}/fight-records/import"
        payload = {"rows": [_row(champ_id, defender_id, node_number=node_number)]}
        response = await execute_post_request(url, payload, HEADERS_USER2)
        assert response.status_code == 422

    @pytest.mark.asyncio
    async def test_negative_ko_count_returns_422(self, officer_with_champions):
        alliance_id, _, champ_id, defender_id, _ = officer_with_champions
        url = f"/alliances/{alliance_id}/fight-records/import"
        payload = {"rows": [_row(champ_id, defender_id, ko_count=-1)]}
        response = await execute_post_request(url, payload, HEADERS_USER2)
        assert response.status_code == 422


class TestImportMultipleRows:
    @pytest.mark.asyncio
    async def test_multiple_distinct_rows_all_imported(self, officer_with_champions):
        alliance_id, _, champ_id, defender_id, _ = officer_with_champions
        url = f"/alliances/{alliance_id}/fight-records/import"
        payload = {
            "rows": [
                _row(champ_id, defender_id, node_number=10),
                _row(champ_id, defender_id, node_number=20),
                _row(champ_id, defender_id, node_number=30),
            ]
        }
        response = await execute_post_request(url, payload, HEADERS_USER2)
        assert response.status_code == 201
        assert response.json() == {"imported": 3, "skipped": 0}


@pytest.fixture
async def owner_with_champions():

    await load_objects([get_generic_user(is_base_id=True)])
    alliance, _owner_acc = await push_alliance_with_owner(user_id=USER_ID)
    season = Season(number=1, is_active=True)
    champ = Champion(
        name="Magik", champion_class="Mystic", is_saga_attacker=False, is_saga_defender=False
    )
    defender = Champion(
        name="Serpent", champion_class="Cosmic", is_saga_attacker=False, is_saga_defender=False
    )
    await load_objects([season, champ, defender])
    return alliance.id, champ.id, defender.id, season.id


@pytest.fixture
async def owner_with_mixed_records():
    """Alliance owner with one regular war fight record (tier + pseudo) and one imported record."""

    await load_objects([get_generic_user(is_base_id=True)])
    alliance, owner_acc = await push_alliance_with_owner(user_id=USER_ID, game_pseudo=GAME_PSEUDO)
    season = Season(number=1, is_active=True)
    attacker = Champion(
        name="Magik", champion_class="Mystic", is_saga_attacker=False, is_saga_defender=False
    )
    defender = Champion(
        name="Serpent", champion_class="Cosmic", is_saga_attacker=False, is_saga_defender=False
    )
    await load_objects([season, attacker, defender])

    war = await push_ended_war(alliance.id, owner_acc.id, season_id=season.id, tier=5)
    attacker_cu = ChampionUser(
        game_account_id=owner_acc.id, champion_id=attacker.id, stars=7, rank=4
    )
    await load_objects([attacker_cu])
    await push_fight_record(war, attacker_cu, defender, node_number=10, ko_count=1)
    imported = WarFightRecordImport(
        alliance_id=alliance.id,
        season_id=season.id,
        node_number=11,
        champion_id=attacker.id,
        defender_champion_id=defender.id,
        ko_count=0,
        imported_by_id=owner_acc.id,
    )
    await load_objects([imported])
    return alliance.id


class TestFightRecordFiltersExcludeImported:
    @pytest.mark.asyncio
    async def test_source_all_returns_both(self, owner_with_mixed_records):
        response = await execute_get_request("/fight-records?source=all", HEADERS_USER1)
        assert response.status_code == 200
        assert response.json()["total"] == 2

    @pytest.mark.asyncio
    async def test_imported_record_has_no_assist_ko(self, owner_with_mixed_records):
        response = await execute_get_request("/fight-records?source=imported", HEADERS_USER1)
        assert response.status_code == 200
        assert [it["assist_ko_count"] for it in response.json()["items"]] == [0]

    @pytest.mark.asyncio
    async def test_player_filter_excludes_imported(self, owner_with_mixed_records):
        # Imported records have no game account → must be excluded by a player-pseudo filter
        url = f"/fight-records?source=all&game_account_pseudo={GAME_PSEUDO}"
        response = await execute_get_request(url, HEADERS_USER1)
        assert response.status_code == 200
        body = response.json()
        assert body["total"] == 1
        assert body["items"][0]["is_imported"] is False

    @pytest.mark.asyncio
    async def test_tier_filter_excludes_imported(self, owner_with_mixed_records):
        # Imported records have no tier → must be excluded by a tier filter
        response = await execute_get_request("/fight-records?source=all&tier=5", HEADERS_USER1)
        assert response.status_code == 200
        body = response.json()
        assert body["total"] == 1
        assert body["items"][0]["is_imported"] is False

    @pytest.mark.asyncio
    async def test_player_filter_with_imported_source_returns_empty(self, owner_with_mixed_records):
        # source=imported + player filter → nothing matches, must not error
        url = f"/fight-records?source=imported&game_account_pseudo={GAME_PSEUDO}"
        response = await execute_get_request(url, HEADERS_USER1)
        assert response.status_code == 200
        assert response.json()["total"] == 0


@pytest.fixture
async def officer_with_champions():

    await _setup_two_users()
    alliance, _ = await push_alliance_with_owner(user_id=USER_ID)
    officer_acc = await push_member(alliance=alliance, user_id=USER2_ID)
    await push_officer(alliance=alliance, game_account=officer_acc)
    season = Season(number=1, is_active=True)
    champ = Champion(
        name="Magik", champion_class="Mystic", is_saga_attacker=False, is_saga_defender=False
    )
    defender = Champion(
        name="Serpent", champion_class="Cosmic", is_saga_attacker=False, is_saga_defender=False
    )
    await load_objects([season, champ, defender])
    return alliance.id, officer_acc.id, champ.id, defender.id, season.id


@pytest.fixture
async def member_with_champions():

    await _setup_two_users()
    alliance, _ = await push_alliance_with_owner(user_id=USER_ID)
    await push_member(alliance=alliance, user_id=USER2_ID)
    season = Season(number=1, is_active=True)
    champ = Champion(
        name="Magik", champion_class="Mystic", is_saga_attacker=False, is_saga_defender=False
    )
    defender = Champion(
        name="Serpent", champion_class="Cosmic", is_saga_attacker=False, is_saga_defender=False
    )
    await load_objects([season, champ, defender])
    return alliance.id, champ.id, defender.id, season.id
