"""A closed War: its terms are sealed, its map stays correctable during the Latest Season."""

import pytest
from sqlmodel import col, select
from sqlmodel.ext.asyncio.session import AsyncSession

from src.enums.SeasonFormat import SeasonFormat
from src.enums.SeasonStatus import SeasonStatus
from src.models.champion.ChampionUser import ChampionUser
from src.models.war.Season import Season
from src.models.war.WarDefensePlacement import WarDefensePlacement
from src.models.war.WarFightRecord import WarFightRecord
from tests.integration.endpoints.alliance.war.war_synergy_test import (
    _add_synergy_on_attacker,
    _synergy_url,
)
from tests.integration.endpoints.setup.game_setup import (
    push_champion,
    push_champion_user,
    push_strategist,
)
from tests.integration.endpoints.setup.war_setup import (
    _setup_attacker_scenario,
    _setup_closed_war_scenario,
)
from tests.utils.utils_client import (
    create_auth_headers,
    execute_delete_request,
    execute_get_request,
    execute_patch_request,
    execute_post_request,
)
from tests.utils.utils_constant import GAME_PSEUDO_2, USER2_ID, USER_ID
from tests.utils.utils_db import load_objects, sqlite_async_engine

OWNER = create_auth_headers(user_id=str(USER_ID))
MEMBER = create_auth_headers(user_id=str(USER2_ID))


async def _end_season(season: Season) -> None:
    async with AsyncSession(sqlite_async_engine) as session:
        db_season = await session.get_one(Season, season.id)
        db_season.status = SeasonStatus.ENDED
        session.add(db_season)
        await session.commit()


async def _replace_latest_season(season: Season) -> None:
    await _end_season(season)
    await load_objects([Season(number=season.number + 1, status=SeasonStatus.ACTIVE)])


class TestClosedWarTermsAreSealed:
    @pytest.mark.asyncio
    async def test_update_war_conflicts(self):
        data = await _setup_closed_war_scenario()
        response = await execute_patch_request(
            data["base"],
            payload={"opponent_name": "Renamed", "banned_champion_ids": []},
            headers=OWNER,
        )
        assert response.status_code == 409

    @pytest.mark.asyncio
    async def test_clear_bg_conflicts(self):
        data = await _setup_closed_war_scenario()
        response = await execute_delete_request(f"{data['base']}/bg/1/clear", headers=OWNER)
        assert response.status_code == 409

    @pytest.mark.asyncio
    async def test_opponent_deaths_stays_editable(self):
        data = await _setup_closed_war_scenario()
        response = await execute_patch_request(
            f"{data['base']}/opponent-deaths", payload={"opponent_deaths": 12}, headers=OWNER
        )
        assert response.status_code == 200


class TestClosedWarMapAccess:
    @pytest.mark.asyncio
    async def test_officer_corrects_ko(self):
        data = await _setup_closed_war_scenario()
        response = await execute_patch_request(
            f"{data['base']}/bg/1/node/10/ko", payload={"ko_count": 2}, headers=OWNER
        )
        assert response.status_code == 200
        assert response.json()["ko_count"] == 2

    @pytest.mark.asyncio
    async def test_strategist_corrects_ko(self):
        data = await _setup_closed_war_scenario()
        await push_strategist(data["alliance"], data["member"])
        response = await execute_patch_request(
            f"{data['base']}/bg/1/node/10/ko", payload={"ko_count": 1}, headers=MEMBER
        )
        assert response.status_code == 200

    @pytest.mark.asyncio
    async def test_plain_member_is_read_only(self):
        data = await _setup_closed_war_scenario()
        response = await execute_patch_request(
            f"{data['base']}/bg/1/node/10/ko", payload={"ko_count": 1}, headers=MEMBER
        )
        assert response.status_code == 403

    @pytest.mark.asyncio
    async def test_map_sealed_once_next_season_goes_live(self):
        data = await _setup_closed_war_scenario()
        await _replace_latest_season(data["season"])
        response = await execute_patch_request(
            f"{data['base']}/bg/1/node/10/ko", payload={"ko_count": 1}, headers=OWNER
        )
        assert response.status_code == 409

    @pytest.mark.asyncio
    async def test_map_still_correctable_while_next_season_is_upcoming(self):
        data = await _setup_closed_war_scenario()
        await _end_season(data["season"])
        await load_objects([Season(number=2, status=SeasonStatus.UPCOMING)])
        response = await execute_patch_request(
            f"{data['base']}/bg/1/node/10/ko", payload={"ko_count": 1}, headers=OWNER
        )
        assert response.status_code == 200


async def _setup_closed_war_with_assistor():
    data = await _setup_closed_war_scenario()
    assist_champ = await push_champion(name="Deadpool", champion_class="Mutant")
    assist_cu = await push_champion_user(data["owner"], assist_champ, stars=7, rank=3)
    async with AsyncSession(sqlite_async_engine) as session:
        placement = (
            await session.exec(
                select(WarDefensePlacement).where(
                    WarDefensePlacement.war_id == data["war"].id,
                    WarDefensePlacement.node_number == 10,
                )
            )
        ).one()
        placement.assist_champion_user_id = assist_cu.id
        session.add(placement)
        await session.commit()
    return data


class TestClosedWarAssistKo:
    @pytest.mark.asyncio
    async def test_officer_corrects_assist_ko(self):
        data = await _setup_closed_war_with_assistor()
        response = await execute_patch_request(
            f"{data['base']}/bg/1/node/10/assist/ko", payload={"ko_count": 1}, headers=OWNER
        )
        assert response.status_code == 200
        assert response.json()["assist_ko_count"] == 1

    @pytest.mark.asyncio
    async def test_plain_member_is_read_only(self):
        data = await _setup_closed_war_with_assistor()
        response = await execute_patch_request(
            f"{data['base']}/bg/1/node/10/assist/ko", payload={"ko_count": 1}, headers=MEMBER
        )
        assert response.status_code == 403

    @pytest.mark.asyncio
    async def test_sealed_once_next_season_goes_live(self):
        data = await _setup_closed_war_with_assistor()
        await _replace_latest_season(data["season"])
        response = await execute_patch_request(
            f"{data['base']}/bg/1/node/10/assist/ko", payload={"ko_count": 1}, headers=OWNER
        )
        assert response.status_code == 409


async def _record_of_node(war_id, battlegroup: int, node: int) -> WarFightRecord | None:
    async with AsyncSession(sqlite_async_engine) as session:
        return (
            await session.exec(
                select(WarFightRecord)
                .join(
                    WarDefensePlacement,
                    col(WarFightRecord.war_defense_placement_id) == WarDefensePlacement.id,
                )
                .where(
                    WarDefensePlacement.war_id == war_id,
                    WarDefensePlacement.battlegroup == battlegroup,
                    WarDefensePlacement.node_number == node,
                )
            )
        ).first()


async def _placement_id_of_node(war_id, battlegroup: int, node: int):
    async with AsyncSession(sqlite_async_engine) as session:
        return (
            await session.exec(
                select(WarDefensePlacement.id).where(
                    WarDefensePlacement.war_id == war_id,
                    WarDefensePlacement.battlegroup == battlegroup,
                    WarDefensePlacement.node_number == node,
                )
            )
        ).first()


async def _place_on_node_10(data, champion_id, *, rank=3, ascension=0, headers=OWNER):
    return await execute_post_request(
        f"{data['base']}/bg/1/place",
        payload={
            "node_number": 10,
            "champion_id": str(champion_id),
            "stars": 7,
            "rank": rank,
            "ascension": ascension,
        },
        headers=headers,
    )


async def _record_by_placement_id(placement_id) -> WarFightRecord | None:
    """No join through the placement: SQLite in tests never enables foreign_keys,
    so a deleted placement would otherwise leave an orphaned record invisible."""
    async with AsyncSession(sqlite_async_engine) as session:
        return (
            await session.exec(
                select(WarFightRecord).where(
                    WarFightRecord.war_defense_placement_id == placement_id
                )
            )
        ).first()


class TestClosedWarFightRecordSync:
    @pytest.mark.asyncio
    async def test_changing_attacker_refreezes_current_stats(self):
        data = await _setup_closed_war_scenario()
        other = await push_champion(name="Hulk", champion_class="Science")
        cu = await push_champion_user(data["member"], other, stars=7, rank=5)
        response = await execute_post_request(
            f"{data['base']}/bg/1/node/10/attacker",
            payload={"champion_user_id": str(cu.id)},
            headers=OWNER,
        )
        assert response.status_code == 200
        record = await _record_of_node(data["war"].id, 1, 10)
        assert record is not None
        assert record.rank == 5

    @pytest.mark.asyncio
    async def test_removing_attacker_drops_record(self):
        data = await _setup_closed_war_scenario()
        response = await execute_delete_request(
            f"{data['base']}/bg/1/node/10/attacker", headers=OWNER
        )
        assert response.status_code == 200
        assert await _record_of_node(data["war"].id, 1, 10) is None

    @pytest.mark.asyncio
    async def test_fight_not_done_toggles_record(self):
        data = await _setup_closed_war_scenario()
        url = f"{data['base']}/bg/1/node/10/fight-not-done"
        assert (await execute_patch_request(url, {}, headers=OWNER)).status_code == 200
        assert await _record_of_node(data["war"].id, 1, 10) is None
        assert (await execute_patch_request(url, {}, headers=OWNER)).status_code == 200
        assert await _record_of_node(data["war"].id, 1, 10) is not None

    @pytest.mark.asyncio
    async def test_removing_defender_drops_record(self):
        data = await _setup_closed_war_scenario()
        placement_id = await _placement_id_of_node(data["war"].id, 1, 10)
        response = await execute_delete_request(f"{data['base']}/bg/1/node/10", headers=OWNER)
        assert response.status_code == 204
        assert await _record_by_placement_id(placement_id) is None

    @pytest.mark.asyncio
    async def test_replacing_defender_drops_old_record(self):
        data = await _setup_closed_war_scenario()
        old_placement_id = await _placement_id_of_node(data["war"].id, 1, 10)
        champ = await push_champion(name="Iron Man", champion_class="Tech")
        response = await _place_on_node_10(data, champ.id)
        assert response.status_code == 201
        assert response.json()["attacker_champion_user_id"] is None
        assert await _record_by_placement_id(old_placement_id) is None

    @pytest.mark.asyncio
    async def test_same_defender_new_rank_keeps_the_fight(self):
        data = await _setup_closed_war_scenario()
        await push_strategist(data["alliance"], data["member"])
        deadpool = await push_champion(name="Deadpool", champion_class="Mutant")
        synergy = {
            **data,
            "attacker_cu": data["champion_user"],
            "synergy_cu": await push_champion_user(data["member"], deadpool, stars=7, rank=3),
            "headers_member": MEMBER,
        }
        await _add_synergy_on_attacker(synergy)
        placement_id = await _placement_id_of_node(data["war"].id, 1, 10)
        response = await _place_on_node_10(
            data, data["champ"].id, rank=4, ascension=1, headers=MEMBER
        )
        assert response.status_code == 201
        body = response.json()
        assert (body["rarity"], body["ascension"]) == ("7r4", 1)
        assert body["placed_by_pseudo"] == GAME_PSEUDO_2
        assert body["attacker_champion_user_id"] == str(data["champion_user"].id)
        assert await _record_by_placement_id(placement_id) is not None
        synergies = await execute_get_request(
            _synergy_url(data["alliance"].id, data["war"].id), headers=MEMBER
        )
        assert len(synergies.json()) == 1

    @pytest.mark.asyncio
    async def test_reassigning_same_attacker_keeps_old_rank(self):
        data = await _setup_closed_war_scenario()
        async with AsyncSession(sqlite_async_engine) as session:
            cu = await session.get_one(ChampionUser, data["champion_user"].id)
            cu.rank = 6
            session.add(cu)
            await session.commit()
        response = await execute_post_request(
            f"{data['base']}/bg/1/node/10/attacker",
            payload={"champion_user_id": str(data["champion_user"].id)},
            headers=OWNER,
        )
        assert response.status_code == 200
        record = await _record_of_node(data["war"].id, 1, 10)
        assert record is not None
        assert record.rank == 3

    @pytest.mark.asyncio
    async def test_assigning_attacker_on_running_war_creates_no_record(self):
        data = await _setup_attacker_scenario()
        base = f"/alliances/{data['alliance'].id}/wars/{data['war'].id}"
        response = await execute_post_request(
            f"{base}/bg/1/node/10/attacker",
            payload={"champion_user_id": str(data["champion_user"].id)},
            headers=OWNER,
        )
        assert response.status_code == 200
        assert await _record_of_node(data["war"].id, 1, 10) is None


class TestDepartedAttackerLock:
    async def _move_member_out(self, data) -> None:
        await execute_patch_request(
            f"/alliances/{data['alliance'].id}/members/{data['member'].id}/group",
            payload={"group": 2},
            headers=OWNER,
        )

    @pytest.mark.asyncio
    async def test_remove_attacker_locked(self):
        data = await _setup_closed_war_scenario()
        await self._move_member_out(data)
        response = await execute_delete_request(
            f"{data['base']}/bg/1/node/10/attacker", headers=OWNER
        )
        assert response.status_code == 409

    @pytest.mark.asyncio
    async def test_remove_defender_locked(self):
        data = await _setup_closed_war_scenario()
        await self._move_member_out(data)
        placement_id = await _placement_id_of_node(data["war"].id, 1, 10)
        response = await execute_delete_request(f"{data['base']}/bg/1/node/10", headers=OWNER)
        assert response.status_code == 409
        assert await _record_by_placement_id(placement_id) is not None

    @pytest.mark.asyncio
    @pytest.mark.parametrize("champion_key", ["champ2", "champ"])
    async def test_replace_defender_locked(self, champion_key):
        data = await _setup_closed_war_scenario()
        await self._move_member_out(data)
        response = await _place_on_node_10(data, data[champion_key].id)
        assert response.status_code == 409

    @pytest.mark.asyncio
    async def test_ko_still_editable_and_flag_exposed(self):
        data = await _setup_closed_war_scenario()
        await self._move_member_out(data)
        response = await execute_patch_request(
            f"{data['base']}/bg/1/node/10/ko", payload={"ko_count": 1}, headers=OWNER
        )
        assert response.status_code == 200
        assert response.json()["is_attacker_locked"] is True

    @pytest.mark.asyncio
    async def test_running_war_player_moved_is_not_locked(self):
        data = await _setup_attacker_scenario()
        base = f"/alliances/{data['alliance'].id}/wars/{data['war'].id}"
        await execute_post_request(
            f"{base}/bg/1/node/10/attacker",
            payload={"champion_user_id": str(data["champion_user"].id)},
            headers=OWNER,
        )
        await self._move_member_out(data)
        response = await execute_delete_request(f"{base}/bg/1/node/10/attacker", headers=OWNER)
        assert response.status_code == 200


class TestClosedWarFormat:
    @pytest.mark.asyncio
    async def test_correction_uses_the_wars_own_season_format(self):
        """Season 1 regular is over, Season 2 is prepared as Big Thing (10 nodes)."""
        data = await _setup_closed_war_scenario()
        await _end_season(data["season"])
        await load_objects(
            [Season(number=2, status=SeasonStatus.UPCOMING, format=SeasonFormat.BIG_THING)]
        )
        await execute_post_request(
            f"{data['base']}/bg/1/place",
            payload={
                "node_number": 30,
                "champion_id": str(data["champ2"].id),
                "stars": 7,
                "rank": 3,
                "ascension": 0,
            },
            headers=OWNER,
        )
        other = await push_champion(name="Thor", champion_class="Cosmic")
        cu = await push_champion_user(data["member"], other, stars=7, rank=3)
        response = await execute_post_request(
            f"{data['base']}/bg/1/node/30/attacker",
            payload={"champion_user_id": str(cu.id)},
            headers=OWNER,
        )
        assert response.status_code == 200

    @pytest.mark.asyncio
    async def test_list_gives_each_war_its_own_format(self):
        """Closed regular War vs a running War prepared for the upcoming Big Thing Season."""
        data = await _setup_closed_war_scenario()
        await _end_season(data["season"])
        await load_objects(
            [Season(number=2, status=SeasonStatus.UPCOMING, format=SeasonFormat.BIG_THING)]
        )
        created = await execute_post_request(
            f"/alliances/{data['alliance'].id}/wars",
            payload={"opponent_name": "PreSeason"},
            headers=OWNER,
        )
        assert created.status_code == 201
        response = await execute_get_request(
            f"/alliances/{data['alliance'].id}/wars", headers=MEMBER
        )
        wars = {w["id"]: w for w in response.json()}
        closed = wars[str(data["war"].id)]
        running = wars[created.json()["id"]]
        assert (closed["format"], closed["node_count"], closed["max_ko_count"]) == (
            "regular",
            50,
            3,
        )
        assert (running["format"], running["node_count"], running["max_ko_count"]) == (
            "big_thing",
            10,
            10,
        )


class TestWarListExposesCorrectability:
    @pytest.mark.asyncio
    async def test_list_marks_closed_war_of_latest_season(self):
        data = await _setup_closed_war_scenario()
        response = await execute_get_request(
            f"/alliances/{data['alliance'].id}/wars", headers=MEMBER
        )
        war = next(w for w in response.json() if w["id"] == str(data["war"].id))
        assert war["is_map_correctable"] is True
        assert war["node_count"] == 50

    @pytest.mark.asyncio
    async def test_list_marks_war_of_older_season_sealed(self):
        data = await _setup_closed_war_scenario()
        await _replace_latest_season(data["season"])
        response = await execute_get_request(
            f"/alliances/{data['alliance'].id}/wars", headers=MEMBER
        )
        war = next(w for w in response.json() if w["id"] == str(data["war"].id))
        assert war["is_map_correctable"] is False
