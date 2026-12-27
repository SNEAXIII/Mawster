"""Integration tests for the attackers suggested on a War Node."""

from urllib.parse import urlencode

import pytest

from src.enums.FightStatus import FightStatus
from src.enums.SeasonFormat import SeasonFormat
from src.enums.SeasonStatus import SeasonStatus
from src.Messages.war_messages import NODE_HAS_NO_DEFENDER_PLACE_FIRST, node_exceeds_map
from src.models.champion.ChampionSagaRole import ChampionSagaRole
from src.models.war.Season import Season
from src.models.war.WarBan import WarBan
from src.models.war.WarDefensePlacement import WarDefensePlacement
from src.models.war.WarFightRecordImport import WarFightRecordImport
from src.models.war.WarPrefightAttacker import WarPrefightAttacker
from src.models.war.WarSynergyAttacker import WarSynergyAttacker
from tests.integration.endpoints.setup.defense_setup import (
    push_other_alliance,
    push_plan,
    push_plan_node,
)
from tests.integration.endpoints.setup.fight_record_setup import push_ended_war, push_fight_record
from tests.integration.endpoints.setup.game_setup import (
    push_alliance_with_owner,
    push_champion,
    push_champion_user,
    push_member,
    push_visitor,
)
from tests.integration.endpoints.setup.user_setup import get_generic_user
from tests.integration.endpoints.setup.war_setup import (
    USER3_ID,
    _setup_attacker_scenario,
    _setup_closed_war_scenario,
)
from tests.utils.utils_client import create_auth_headers, execute_get_request
from tests.utils.utils_constant import GAME_PSEUDO_2, USER2_ID
from tests.utils.utils_db import Session, load_objects

NODE = 10


async def _push_season(number=5, fmt=SeasonFormat.REGULAR, status=SeasonStatus.ENDED) -> Season:
    season = Season(number=number, status=status, format=fmt)
    await load_objects([season])
    return season


async def _setup(fmt=SeasonFormat.REGULAR):
    """Spider-Man defends node 10 of the running War; a past War of Season 5 awaits its fights."""
    data = await _setup_attacker_scenario()
    season = await _push_season(fmt=fmt)
    past_war = await push_ended_war(
        data["alliance"].id, data["owner"].id, season_id=season.id, tier=3
    )
    return {**data, "season": season, "past_war": past_war}


async def _fight(data, war=None, node_number=NODE, **kwargs):
    return await push_fight_record(
        war or data["past_war"],
        kwargs.pop("attacker", data["champion_user"]),
        data["champ"],
        node_number=node_number,
        **kwargs,
    )


async def _push_import(data, champion, season_id, node_number=NODE, ko_count=0):
    await load_objects(
        [
            WarFightRecordImport(
                alliance_id=data["alliance"].id,
                season_id=season_id,
                champion_id=champion.id,
                defender_champion_id=data["champ"].id,
                node_number=node_number,
                ko_count=ko_count,
                imported_by_id=data["owner"].id,
            )
        ]
    )


async def _get(data, node_number=NODE, query="", user_id=USER2_ID):
    return await execute_get_request(
        f"/alliances/{data['alliance'].id}/wars/{data['war'].id}/bg/1/node/{node_number}"
        f"/suggested-attackers{query}",
        headers=create_auth_headers(user_id=str(user_id)),
    )


async def _suggest(data, query=""):
    response = await _get(data, query=query)
    assert response.status_code == 200
    return response.json()


async def _attack(data, node_number, champion_user):
    """Another node of the running War, already attacked by the member."""
    guard = await push_champion(name=f"Guard {node_number}", champion_class="Tech")
    await load_objects(
        [
            WarDefensePlacement(
                war_id=data["war"].id,
                battlegroup=1,
                node_number=node_number,
                champion_id=guard.id,
                stars=7,
                rank=3,
                attacker_champion_user_id=champion_user.id,
            )
        ]
    )


async def _attack_with_new_champion(data, node_number):
    champion = await push_champion(name=f"Attacker {node_number}", champion_class="Tech")
    await _attack(data, node_number, await push_champion_user(data["member"], champion))


class TestResponse:
    @pytest.mark.asyncio
    async def test_full_shape(self):
        data = await _setup()
        data["champ2"].alias = "logan"
        await load_objects([data["champ2"]])
        await _fight(data)
        assert await _suggest(data) == {
            "all_nodes": False,
            "is_fallback": False,
            "items": [
                {
                    "champion_id": str(data["champ2"].id),
                    "champion_name": "Wolverine",
                    "champion_alias": "logan",
                    "champion_class": "Mutant",
                    "image_url": None,
                    "is_saga_attacker": False,
                    "is_saga_defender": False,
                    "success_rate": 100.0,
                    "fight_count": 1,
                    "ko_count": 0,
                    "node_fight_count": 1,
                    "seasons": [5],
                    "tiers": [3],
                    "reference_fight": {
                        "is_imported": False,
                        "attacker_stars": 7,
                        "attacker_rank": 3,
                        "attacker_ascension": 0,
                        "defender_stars": 6,
                        "defender_rank": 3,
                        "defender_ascension": 0,
                    },
                    "synergy_carriers": [],
                    "prefights": [],
                    "players": [
                        {
                            "game_account_id": str(data["member"].id),
                            "game_pseudo": GAME_PSEUDO_2,
                            "champion_user_id": str(data["champion_user"].id),
                            "rarity": "7r3",
                            "ascension": 0,
                            "signature": 0,
                            "attack_preference": "neutral",
                            "has_fought": True,
                            "unavailable_reason": None,
                        }
                    ],
                }
            ],
        }

    @pytest.mark.asyncio
    async def test_saga_roles_follow_the_current_season(self):
        data = await _setup()
        await _fight(data)
        current = await _push_season(number=6, status=SeasonStatus.ACTIVE)
        role = ChampionSagaRole(
            season_id=current.id,
            champion_id=data["champ2"].id,
            is_saga_attacker=True,
            is_saga_defender=False,
        )
        await load_objects([role])
        [item] = (await _suggest(data))["items"]
        assert item["is_saga_attacker"] is True
        assert item["is_saga_defender"] is False

    @pytest.mark.asyncio
    async def test_items_are_ordered_by_rate(self):
        data = await _setup()
        await _fight(data, ko_count=1)
        hulk = await push_champion(name="Hulk", champion_class="Science")
        await _push_import(data, hulk, data["season"].id)
        items = (await _suggest(data))["items"]
        assert [(i["champion_name"], i["success_rate"]) for i in items] == [
            ("Hulk", 100),
            ("Wolverine", 0),
        ]


class TestCountedFights:
    @pytest.mark.asyncio
    async def test_other_alliance_ignored_even_when_visited(self):
        data = await _setup()
        other = await push_other_alliance()
        await push_visitor(other, user_id=USER2_ID)
        war = await push_ended_war(other.id, data["owner"].id, season_id=data["season"].id)
        await _fight(data, war=war)
        await _push_import({**data, "alliance": other}, data["champ2"], data["season"].id)
        assert (await _suggest(data))["items"] == []

    @pytest.mark.asyncio
    async def test_off_season_and_other_format_ignored(self):
        data = await _setup()
        big_thing = await _push_season(number=4, fmt=SeasonFormat.BIG_THING)
        for season_id in (None, big_thing.id):
            war = await push_ended_war(data["alliance"].id, data["owner"].id, season_id=season_id)
            await _fight(data, war=war)
            await _push_import(data, data["champ2"], season_id)
        assert (await _suggest(data))["items"] == []

    @pytest.mark.asyncio
    async def test_other_defender_ignored(self):
        data = await _setup()
        hulk = await push_champion(name="Hulk", champion_class="Science")
        await push_fight_record(data["past_war"], data["champion_user"], hulk, node_number=NODE)
        await _push_import({**data, "champ": hulk}, data["champ2"], data["season"].id)
        assert (await _suggest(data))["items"] == []

    @pytest.mark.asyncio
    async def test_not_done_planning_error_and_assisted_ignored(self):
        data = await _setup()
        await _fight(data, node_number=1, is_planning_error=True)
        await _fight(data, node_number=2, assist_cu=data["champion_user"], assist_ko_count=1)
        record = await _fight(data, node_number=3)
        async with Session() as session:
            placement = await session.get_one(WarDefensePlacement, record.war_defense_placement_id)
            placement.fight_status = FightStatus.NOT_DONE
            await session.commit()
        assert (await _suggest(data, "?all_nodes=true"))["items"] == []

    @pytest.mark.asyncio
    async def test_edited_closed_war_ignored(self):
        data = await _setup_closed_war_scenario()
        assert (await _suggest(data))["items"] == []

        past_war = await push_ended_war(
            data["alliance"].id, data["owner"].id, season_id=data["season"].id
        )
        await _fight(data, war=past_war, ko_count=1)
        [item] = (await _suggest(data))["items"]
        assert item["fight_count"] == 1
        assert item["success_rate"] == 0

    @pytest.mark.asyncio
    async def test_imports_count_with_the_recorded_fights(self):
        data = await _setup()
        await _fight(data, ko_count=3)
        old_season = await _push_season(number=2)
        await _push_import(data, data["champ2"], old_season.id)
        [item] = (await _suggest(data))["items"]
        assert item["success_rate"] == 25
        assert item["fight_count"] == 2
        assert item["ko_count"] == 3
        assert item["seasons"] == [2, 5]
        assert item["tiers"] == [3]
        assert item["reference_fight"] == {
            "is_imported": True,
            "attacker_stars": None,
            "attacker_rank": None,
            "attacker_ascension": None,
            "defender_stars": None,
            "defender_rank": None,
            "defender_ascension": None,
        }

    @pytest.mark.asyncio
    async def test_running_big_thing_war_reads_big_thing_history(self):
        data = await _setup(fmt=SeasonFormat.BIG_THING)
        await _push_season(number=6, fmt=SeasonFormat.BIG_THING, status=SeasonStatus.ACTIVE)
        await _fight(data)
        [item] = (await _suggest(data))["items"]
        assert item["fight_count"] == 1


class TestNodes:
    @pytest.mark.asyncio
    async def test_only_this_node_by_default(self):
        data = await _setup()
        await _fight(data)
        await _fight(data, node_number=11, ko_count=1)
        body = await _suggest(data)
        assert (body["all_nodes"], body["is_fallback"]) == (False, False)
        assert (body["items"][0]["fight_count"], body["items"][0]["success_rate"]) == (1, 100)

    @pytest.mark.asyncio
    async def test_all_nodes_adds_the_other_nodes(self):
        data = await _setup()
        await _fight(data)
        await _fight(data, node_number=11, ko_count=1)
        body = await _suggest(data, "?all_nodes=true")
        assert (body["all_nodes"], body["is_fallback"]) == (True, False)
        [item] = body["items"]
        assert (item["fight_count"], item["node_fight_count"]) == (2, 1)
        assert item["success_rate"] == 50

    @pytest.mark.asyncio
    async def test_falls_back_when_the_node_has_no_fight(self):
        data = await _setup()
        await _fight(data, node_number=11)
        body = await _suggest(data)
        assert (body["all_nodes"], body["is_fallback"]) == (True, True)
        [item] = body["items"]
        assert (item["fight_count"], item["node_fight_count"]) == (1, 0)

    @pytest.mark.asyncio
    async def test_has_fought_ignores_the_node(self):
        data = await _setup()
        await _fight(data, node_number=11)
        await _push_import(data, data["champ2"], data["season"].id)
        [item] = (await _suggest(data))["items"]
        assert item["fight_count"] == 1
        assert item["players"][0]["has_fought"] is True


class TestFightList:
    """The fight list of a Matchup reads GET /fight-records: it must show the fights counted."""

    @pytest.mark.asyncio
    @pytest.mark.parametrize("all_nodes", [False, True])
    async def test_total_equals_the_fight_count(self, all_nodes):
        data = await _setup_closed_war_scenario()
        season = data["season"]
        big_thing = await _push_season(number=4, fmt=SeasonFormat.BIG_THING)
        hulk = await push_champion(name="Hulk", champion_class="Science")

        async def past_war(season_id=season.id, alliance=data["alliance"]):
            return await push_ended_war(alliance.id, data["owner"].id, season_id=season_id)

        await _fight(data, war=await past_war())
        await _fight(data, war=await past_war(), node_number=11, ko_count=2)
        await _push_import(data, data["champ2"], season.id)
        await _push_import(data, data["champ2"], season.id, node_number=11)

        await _fight(data, war=await past_war(), is_planning_error=True)
        await _fight(data, war=await past_war(), assist_cu=data["champion_user"])
        for season_id in (None, big_thing.id):
            await _fight(data, war=await past_war(season_id))
            await _push_import(data, data["champ2"], season_id)
        await _push_import(data, hulk, season.id)
        other = await push_other_alliance()
        await push_visitor(other, user_id=USER2_ID)
        await _fight(data, war=await past_war(alliance=other))

        body = await _suggest(data, f"?all_nodes={all_nodes}")
        [item] = [i for i in body["items"] if i["champion_name"] == "Wolverine"]
        params = {
            "alliance_id": data["alliance"].id,
            "champion_id": item["champion_id"],
            "defender_champion_id": data["champ"].id,
            "source": "all",
            "season_selector": "all_seasons",
            "season_format": "regular",
            "planning_error_only": "false",
            "assisted": "false",
            "exclude_war_id": data["war"].id,
        }
        if not body["all_nodes"]:
            params["node_number"] = NODE
        response = await execute_get_request(
            f"/fight-records?{urlencode(params)}",
            headers=create_auth_headers(user_id=str(USER2_ID)),
        )
        assert response.status_code == 200
        assert response.json()["total"] == item["fight_count"] == (4 if all_nodes else 2)


class TestSupports:
    @staticmethod
    def _synergy(data, champion, target, war=None, battlegroup=1):
        return WarSynergyAttacker(
            war_id=(war or data["past_war"]).id,
            battlegroup=battlegroup,
            game_account_id=data["member"].id,
            champion_id=champion.id,
            target_champion_user_id=target.id,
        )

    @staticmethod
    def _prefight(data, champion, node_number=NODE, account="member", war=None, battlegroup=1):
        return WarPrefightAttacker(
            war_id=(war or data["past_war"]).id,
            battlegroup=battlegroup,
            game_account_id=data[account].id,
            champion_id=champion.id,
            target_node_number=node_number,
        )

    @staticmethod
    def _uses(item, key):
        return [(use["champion_name"], use["fight_count"]) for use in item[key]]

    @pytest.mark.asyncio
    async def test_only_those_of_the_counted_fights(self):
        data = await _setup()
        await _fight(data)
        await _fight(data, node_number=11)
        ghost, magneto, other = [
            await push_champion(name=name, champion_class="Mystic")
            for name in ("Ghost", "Magneto", "Other")
        ]
        other_attacker = await push_champion_user(data["member"], other)
        await load_objects(
            [
                self._synergy(data, ghost, data["champion_user"]),
                self._synergy(data, magneto, other_attacker),
                self._synergy(data, other, data["champion_user"], battlegroup=2),
                self._synergy(data, other, data["champion_user"], war=data["war"]),
                # The same champion from two Players is one Prefight of the fight.
                self._prefight(data, magneto),
                self._prefight(data, magneto, account="owner"),
                self._prefight(data, magneto, node_number=11),
                self._prefight(data, other, node_number=12),
                self._prefight(data, other, battlegroup=2),
                self._prefight(data, other, war=data["war"]),
            ]
        )
        [item] = (await _suggest(data))["items"]
        assert self._uses(item, "synergy_carriers") == [("Ghost", 1)]
        assert self._uses(item, "prefights") == [("Magneto", 1)]

        # A Synergy Carrier follows the attacker on every node, a Prefight targets one.
        [item] = (await _suggest(data, "?all_nodes=true"))["items"]
        assert self._uses(item, "synergy_carriers") == [("Ghost", 2)]
        assert self._uses(item, "prefights") == [("Magneto", 2)]


class TestPlayers:
    @pytest.mark.asyncio
    async def test_other_battlegroup_history_counts_without_its_players(self):
        data = await _setup()
        other_bg = await push_member(data["alliance"], user_id=USER3_ID, game_pseudo="BG2")
        other_bg.alliance_group = 2
        await load_objects([other_bg])
        attacker = await push_champion_user(other_bg, data["champ2"], rank=5)
        await _fight(data, attacker=attacker, battlegroup=2)
        [item] = (await _suggest(data))["items"]
        assert item["fight_count"] == 1
        assert [(p["game_pseudo"], p["has_fought"]) for p in item["players"]] == [
            (GAME_PSEUDO_2, False)
        ]

    @pytest.mark.asyncio
    async def test_unowned_champion_has_no_player(self):
        data = await _setup()
        hulk = await push_champion(name="Hulk", champion_class="Science")
        await _push_import(data, hulk, data["season"].id)
        [item] = (await _suggest(data))["items"]
        assert item["champion_name"] == "Hulk"
        assert item["players"] == []

    @pytest.mark.asyncio
    async def test_several_copies_give_one_entry(self):
        data = await _setup()
        await _fight(data)
        best = await push_champion_user(data["member"], data["champ2"], rank=5)
        plan = await push_plan(data["alliance"].id, active=True)
        await push_plan_node(plan, 5, best)
        [item] = (await _suggest(data))["items"]
        [player] = item["players"]
        assert player["champion_user_id"] == str(data["champion_user"].id)
        assert player["unavailable_reason"] is None


class TestUnavailableReasons:
    async def _reason(self, data):
        await _fight(data)
        [item] = (await _suggest(data))["items"]
        [player] = item["players"]
        return player["unavailable_reason"]

    @pytest.mark.asyncio
    async def test_banned(self):
        data = await _setup()
        await load_objects([WarBan(war_id=data["war"].id, champion_id=data["champ2"].id)])
        assert await self._reason(data) == "banned"

    @pytest.mark.asyncio
    async def test_on_defense(self):
        data = await _setup()
        plan = await push_plan(data["alliance"].id, active=True)
        await push_plan_node(plan, 5, data["champion_user"])
        assert await self._reason(data) == "on_defense"

    @pytest.mark.asyncio
    async def test_lane(self):
        data = await _setup()
        await _attack_with_new_champion(data, 2)
        assert await self._reason(data) == "lane"

    @pytest.mark.asyncio
    async def test_max_fights(self):
        data = await _setup(fmt=SeasonFormat.BIG_THING)
        await _push_season(number=6, fmt=SeasonFormat.BIG_THING, status=SeasonStatus.ACTIVE)
        for node_number in (1, 2):
            await _attack(data, node_number, data["champion_user"])
        assert await self._reason(data) == "max_fights"

    @pytest.mark.asyncio
    async def test_team_full(self):
        data = await _setup()
        for node_number in (1, 19, 37):
            await _attack_with_new_champion(data, node_number)
        assert await self._reason(data) == "team_full"


class TestAccess:
    @pytest.mark.asyncio
    async def test_outsider_forbidden(self):
        data = await _setup()
        outsider = get_generic_user(login="user3", email="user3@test.com")
        outsider.id = USER3_ID
        outsider.discord_id = "discord-user3"
        await load_objects([outsider])
        await push_alliance_with_owner(
            user_id=USER3_ID, game_pseudo="Outsider", alliance_name="Other", alliance_tag="OTH"
        )
        assert (await _get(data, user_id=USER3_ID)).status_code == 403

    @pytest.mark.asyncio
    async def test_visitor_allowed(self):
        data = await _setup()
        visitor = get_generic_user(login="user3", email="user3@test.com")
        visitor.id = USER3_ID
        visitor.discord_id = "discord-user3"
        await load_objects([visitor])
        await push_visitor(data["alliance"], user_id=USER3_ID)
        assert (await _get(data, user_id=USER3_ID)).status_code == 200

    @pytest.mark.asyncio
    async def test_node_without_defender(self):
        data = await _setup()
        response = await _get(data, node_number=11)
        assert response.status_code == 422
        assert NODE_HAS_NO_DEFENDER_PLACE_FIRST in response.text

    @pytest.mark.asyncio
    @pytest.mark.parametrize("node_number", [0, 51])
    async def test_node_off_the_map(self, node_number):
        data = await _setup()
        response = await _get(data, node_number=node_number)
        assert response.status_code == 422
        assert node_exceeds_map(50) in response.text

    @pytest.mark.asyncio
    async def test_war_of_another_alliance_not_found(self):
        data = await _setup()
        other = await push_other_alliance()
        assert (await _get({**data, "alliance": other})).status_code == 404
