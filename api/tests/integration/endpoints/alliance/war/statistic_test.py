"""Integration tests for statistics endpoints."""

import uuid

import pytest

from main import app
from src.enums.FightStatus import FightStatus
from src.enums.Roles import Roles
from src.enums.SeasonStatus import SeasonStatus
from src.enums.WarStatus import WarStatus
from src.models.champion.ChampionUser import ChampionUser
from src.models.user.GameAccount import GameAccount
from src.models.war.Season import Season
from src.models.war.War import War
from src.models.war.WarDefensePlacement import WarDefensePlacement
from src.models.war.WarFightRecord import WarFightRecord
from src.utils.db import get_session
from tests.integration.endpoints.setup.fight_record_setup import push_fight_record
from tests.integration.endpoints.setup.game_setup import (
    push_alliance_with_owner,
    push_champion,
    push_champion_user,
    push_member,
    push_visitor,
)
from tests.integration.endpoints.setup.user_setup import get_generic_user, push_user2
from tests.utils.utils_client import create_auth_headers, execute_get_request
from tests.utils.utils_constant import USER2_ID, USER_ID
from tests.utils.utils_db import get_test_session, load_objects

app.dependency_overrides[get_session] = get_test_session

USER_HEADERS = create_auth_headers(user_id=str(USER_ID), role=Roles.USER)
USER2_HEADERS = create_auth_headers(user_id=str(USER2_ID), role=Roles.USER)

STATS_URL = "/statistics/current_season"
CHAMPION_USAGE_URL = "/statistics/champion-usage"
SEASON_WARS_URL = "/statistics/season-wars"


async def _base_setup():
    await load_objects([get_generic_user(is_base_id=True)])
    alliance, owner = await push_alliance_with_owner(user_id=USER_ID)
    champ = await push_champion(name="Spider-Man", champion_class="Science")
    return {"alliance": alliance, "owner": owner, "champ": champ}


async def _setup_with_active_season(status=SeasonStatus.ACTIVE):
    data = await _base_setup()
    season = Season(number=64, status=status)
    war = War(
        id=uuid.uuid4(),
        alliance_id=data["alliance"].id,
        opponent_name="Enemy",
        created_by_id=data["owner"].id,
        season_id=season.id,
        status=WarStatus.ENDED,
    )
    await load_objects([season, war])
    cu = await push_champion_user(data["owner"], data["champ"])
    return {**data, "season": season, "war": war, "cu": cu}


async def _add_placement(
    war_id,
    champion_user_id,
    champion_id,
    node_number,
    battlegroup=1,
    ko_count=0,
    fight_status=FightStatus.PENDING,
):
    placement = WarDefensePlacement(
        war_id=war_id,
        battlegroup=battlegroup,
        node_number=node_number,
        champion_id=champion_id,
        stars=7,
        rank=3,
        attacker_champion_user_id=champion_user_id,
        ko_count=ko_count,
        fight_status=fight_status,
    )
    await load_objects([placement])
    return placement


class TestGetCurrentSeasonStatistics:
    @pytest.mark.anyio
    async def test_returns_empty_when_no_active_season(self):
        data = await _base_setup()
        response = await execute_get_request(f"{STATS_URL}/{data['alliance'].id}", USER_HEADERS)
        assert response.status_code == 200
        assert response.json() == []

    @pytest.mark.anyio
    async def test_returns_empty_when_season_is_inactive(self):
        data = await _base_setup()
        season = Season(number=64, status=SeasonStatus.ENDED)
        war = War(
            id=uuid.uuid4(),
            alliance_id=data["alliance"].id,
            opponent_name="Enemy",
            created_by_id=data["owner"].id,
            season_id=season.id,
        )
        await load_objects([season, war])
        cu = await push_champion_user(data["owner"], data["champ"])
        await _add_placement(war.id, cu.id, data["champ"].id, node_number=10)

        response = await execute_get_request(f"{STATS_URL}/{data['alliance'].id}", USER_HEADERS)
        assert response.status_code == 200
        assert response.json() == []

    @pytest.mark.anyio
    async def test_returns_stats_for_player_with_fights(self):
        data = await _setup_with_active_season()
        await _add_placement(
            data["war"].id,
            data["cu"].id,
            data["champ"].id,
            node_number=10,
            battlegroup=1,
            ko_count=1,
        )
        await _add_placement(
            data["war"].id,
            data["cu"].id,
            data["champ"].id,
            node_number=11,
            battlegroup=2,
            ko_count=0,
        )

        response = await execute_get_request(f"{STATS_URL}/{data['alliance'].id}", USER_HEADERS)
        assert response.status_code == 200
        stats = response.json()
        assert len(stats) == 1
        p = stats[0]
        assert p["game_pseudo"] == data["owner"].game_pseudo
        assert p["total_fights"] == 2
        assert p["total_kos"] == 1
        assert p["ratio"] == 50  # (1 - 1/2) * 100

    @pytest.mark.anyio
    async def test_ratio_keeps_one_decimal(self):
        data = await _setup_with_active_season()
        for node_number, ko_count in ((10, 1), (11, 0), (12, 0)):
            await _add_placement(
                data["war"].id, data["cu"].id, data["champ"].id, node_number, ko_count=ko_count
            )

        response = await execute_get_request(f"{STATS_URL}/{data['alliance'].id}", USER_HEADERS)
        assert response.status_code == 200
        assert response.json()[0]["ratio"] == 66.7  # (1 - 1/3) * 100

    @pytest.mark.anyio
    async def test_preseason_returns_previous_ended_season_stats(self):
        # No active season exists; the ended season should be used as a fallback.
        data = await _setup_with_active_season(status=SeasonStatus.ENDED)
        await _add_placement(
            data["war"].id,
            data["cu"].id,
            data["champ"].id,
            node_number=10,
            battlegroup=1,
            ko_count=1,
        )

        response = await execute_get_request(f"{STATS_URL}/{data['alliance'].id}", USER_HEADERS)
        assert response.status_code == 200
        stats = response.json()
        assert len(stats) == 1
        p = stats[0]
        assert p["game_pseudo"] == data["owner"].game_pseudo
        assert p["total_fights"] == 1
        assert p["total_kos"] == 1

    @pytest.mark.anyio
    async def test_not_done_fight_counts_as_three_kos_in_ratio(self):
        # 1 clean done fight + 1 not-done fight. The not-done fight is treated
        # as a fight with 3 KOs, so it tanks the ratio.
        data = await _setup_with_active_season()
        await _add_placement(
            data["war"].id, data["cu"].id, data["champ"].id, node_number=10, ko_count=0
        )
        await _add_placement(
            data["war"].id,
            data["cu"].id,
            data["champ"].id,
            node_number=11,
            battlegroup=2,
            fight_status=FightStatus.NOT_DONE,
        )

        response = await execute_get_request(f"{STATS_URL}/{data['alliance'].id}", USER_HEADERS)
        assert response.status_code == 200
        p = response.json()[0]
        assert p["total_fights"] == 1  # not-done excluded from the fight tally
        assert p["total_kos"] == 0
        assert p["total_not_fought"] == 1
        assert p["ratio"] == -50  # (1 - (0 + 3 * 1) / (1 + 1)) * 100

    @pytest.mark.anyio
    async def test_miniboss_and_boss_counted_separately(self):
        data = await _setup_with_active_season()
        # node 40 = miniboss (37-49), node 50 = boss, node 10 = regular
        await _add_placement(
            data["war"].id, data["cu"].id, data["champ"].id, node_number=40, battlegroup=1
        )
        await _add_placement(
            data["war"].id, data["cu"].id, data["champ"].id, node_number=50, battlegroup=2
        )
        await _add_placement(
            data["war"].id, data["cu"].id, data["champ"].id, node_number=10, battlegroup=3
        )

        response = await execute_get_request(f"{STATS_URL}/{data['alliance'].id}", USER_HEADERS)
        assert response.status_code == 200
        p = response.json()[0]
        assert p["total_miniboss"] == 1
        assert p["total_boss"] == 1
        assert p["total_fights"] == 3

    @pytest.mark.anyio
    async def test_player_absent_when_no_fights(self):
        # Player with no ended-war placements → not in response at all
        data = await _setup_with_active_season()

        response = await execute_get_request(f"{STATS_URL}/{data['alliance'].id}", USER_HEADERS)
        assert response.json() == []

    @pytest.mark.anyio
    async def test_active_war_excluded(self):
        data = await _base_setup()
        season = Season(number=64, status=SeasonStatus.ACTIVE)
        active_war = War(
            id=uuid.uuid4(),
            alliance_id=data["alliance"].id,
            opponent_name="Enemy",
            created_by_id=data["owner"].id,
            season_id=season.id,
            status=WarStatus.ACTIVE,
        )
        await load_objects([season, active_war])
        cu = await push_champion_user(data["owner"], data["champ"])
        await _add_placement(active_war.id, cu.id, data["champ"].id, node_number=10)

        response = await execute_get_request(f"{STATS_URL}/{data['alliance'].id}", USER_HEADERS)
        assert response.status_code == 200
        assert response.json() == []

    @pytest.mark.anyio
    async def test_only_ended_wars_counted_when_mixed(self):
        """Ended war placements are counted; active war placements are excluded."""
        data = await _base_setup()
        season = Season(number=64, status=SeasonStatus.ACTIVE)
        ended_war = War(
            id=uuid.uuid4(),
            alliance_id=data["alliance"].id,
            opponent_name="Ended",
            created_by_id=data["owner"].id,
            season_id=season.id,
            status=WarStatus.ENDED,
        )
        active_war = War(
            id=uuid.uuid4(),
            alliance_id=data["alliance"].id,
            opponent_name="Active",
            created_by_id=data["owner"].id,
            season_id=season.id,
            status=WarStatus.ACTIVE,
        )
        await load_objects([season, ended_war, active_war])
        cu = await push_champion_user(data["owner"], data["champ"])
        await _add_placement(ended_war.id, cu.id, data["champ"].id, node_number=10, ko_count=0)
        await _add_placement(active_war.id, cu.id, data["champ"].id, node_number=11, ko_count=1)

        response = await execute_get_request(f"{STATS_URL}/{data['alliance'].id}", USER_HEADERS)
        assert response.status_code == 200
        row = response.json()[0]
        assert row["total_fights"] == 1
        assert row["total_kos"] == 0
        assert row["ratio"] == 100

    @pytest.mark.anyio
    async def test_war_id_filters_stats_to_that_war(self):
        """war_id narrows the table to a single war, like the champion chart."""
        data = await _base_setup()
        season = Season(number=64, status=SeasonStatus.ACTIVE)
        war_one = War(
            id=uuid.uuid4(),
            alliance_id=data["alliance"].id,
            opponent_name="First",
            created_by_id=data["owner"].id,
            season_id=season.id,
            status=WarStatus.ENDED,
        )
        war_two = War(
            id=uuid.uuid4(),
            alliance_id=data["alliance"].id,
            opponent_name="Second",
            created_by_id=data["owner"].id,
            season_id=season.id,
            status=WarStatus.ENDED,
        )
        await load_objects([season, war_one, war_two])
        cu = await push_champion_user(data["owner"], data["champ"])
        await _add_placement(war_one.id, cu.id, data["champ"].id, node_number=10, ko_count=0)
        await _add_placement(war_two.id, cu.id, data["champ"].id, node_number=11, ko_count=1)

        response = await execute_get_request(
            f"{STATS_URL}/{data['alliance'].id}?war_id={war_two.id}", USER_HEADERS
        )
        assert response.status_code == 200
        rows = response.json()
        assert len(rows) == 1
        assert rows[0]["total_fights"] == 1
        assert rows[0]["total_kos"] == 1
        assert rows[0]["wars_participated"] == 1

    @pytest.mark.anyio
    async def test_season_id_selects_a_past_season(self):
        """Without season_id the display (active) season wins; season_id overrides it."""
        data = await _base_setup()
        past = Season(number=63, status=SeasonStatus.ENDED)
        current = Season(number=64, status=SeasonStatus.ACTIVE)
        past_war = War(
            id=uuid.uuid4(),
            alliance_id=data["alliance"].id,
            opponent_name="Old",
            created_by_id=data["owner"].id,
            season_id=past.id,
            status=WarStatus.ENDED,
        )
        current_war = War(
            id=uuid.uuid4(),
            alliance_id=data["alliance"].id,
            opponent_name="New",
            created_by_id=data["owner"].id,
            season_id=current.id,
            status=WarStatus.ENDED,
        )
        await load_objects([past, current, past_war, current_war])
        cu = await push_champion_user(data["owner"], data["champ"])
        await _add_placement(past_war.id, cu.id, data["champ"].id, node_number=10, ko_count=3)
        await _add_placement(current_war.id, cu.id, data["champ"].id, node_number=11, ko_count=0)

        default = await execute_get_request(f"{STATS_URL}/{data['alliance'].id}", USER_HEADERS)
        assert default.status_code == 200
        assert default.json()[0]["total_kos"] == 0

        past_only = await execute_get_request(
            f"{STATS_URL}/{data['alliance'].id}?season_id={past.id}", USER_HEADERS
        )
        assert past_only.status_code == 200
        rows = past_only.json()
        assert len(rows) == 1
        assert rows[0]["total_kos"] == 3
        assert rows[0]["wars_participated"] == 1

    @pytest.mark.anyio
    async def test_unknown_season_id_returns_empty(self):
        data = await _setup_with_active_season()
        await _add_placement(data["war"].id, data["cu"].id, data["champ"].id, node_number=10)

        response = await execute_get_request(
            f"{STATS_URL}/{data['alliance'].id}?season_id={uuid.uuid4()}", USER_HEADERS
        )
        assert response.status_code == 200
        assert response.json() == []

    @pytest.mark.anyio
    async def test_war_id_of_another_alliance_returns_empty(self):
        data = await _setup_with_active_season()
        await _add_placement(data["war"].id, data["cu"].id, data["champ"].id, node_number=10)

        response = await execute_get_request(
            f"{STATS_URL}/{data['alliance'].id}?war_id={uuid.uuid4()}", USER_HEADERS
        )
        assert response.status_code == 200
        assert response.json() == []

    @pytest.mark.anyio
    async def test_non_member_gets_404(self):
        data = await _base_setup()
        await push_user2()
        response = await execute_get_request(f"{STATS_URL}/{data['alliance'].id}", USER2_HEADERS)
        assert response.status_code == 404

    @pytest.mark.anyio
    async def test_unknown_alliance_gets_404(self):
        await load_objects([get_generic_user(is_base_id=True)])
        response = await execute_get_request(f"{STATS_URL}/{uuid.uuid4()}", USER_HEADERS)
        assert response.status_code == 404


async def _push_fight_record(
    war: War,
    game_account_id,
    champion,
    defender_champion,
    ko_count: int = 0,
) -> WarFightRecord:
    attacker_cu = ChampionUser(game_account_id=game_account_id, champion_id=champion.id)
    await load_objects([attacker_cu])
    return await push_fight_record(war, attacker_cu, defender_champion, ko_count=ko_count)


class TestGetChampionUsage:
    @pytest.mark.anyio
    async def test_returns_empty_when_no_records(self):
        data = await _base_setup()
        response = await execute_get_request(
            f"{CHAMPION_USAGE_URL}/{data['alliance'].id}", USER_HEADERS
        )
        assert response.status_code == 200
        assert response.json() == []

    @pytest.mark.anyio
    async def test_returns_aggregated_champion_usage(self):
        data = await _setup_with_active_season()
        defender = await push_champion(name="Wolverine", champion_class="Mutant")
        await _push_fight_record(
            data["war"],
            data["owner"].id,
            data["champ"],
            defender,
            ko_count=1,
        )
        await _push_fight_record(
            data["war"],
            data["owner"].id,
            data["champ"],
            defender,
            ko_count=0,
        )
        response = await execute_get_request(
            f"{CHAMPION_USAGE_URL}/{data['alliance'].id}", USER_HEADERS
        )
        assert response.status_code == 200
        body = response.json()
        assert len(body) == 1
        assert body[0]["champion_name"] == "Spider-Man"
        assert body[0]["fight_count"] == 2
        assert body[0]["total_kos"] == 1

    @pytest.mark.anyio
    async def test_filters_by_game_account_id(self):
        data = await _setup_with_active_season()
        other_champ = await push_champion(name="Iron Man", champion_class="Tech")
        defender = await push_champion(name="Wolverine", champion_class="Mutant")
        await push_user2()
        ga2 = GameAccount(
            user_id=USER2_ID,
            game_pseudo="User2Acc",
            alliance_id=data["alliance"].id,
        )
        await load_objects([ga2])
        await _push_fight_record(
            data["war"],
            data["owner"].id,
            data["champ"],
            defender,
        )
        await _push_fight_record(
            data["war"],
            ga2.id,
            other_champ,
            defender,
        )
        response = await execute_get_request(
            f"{CHAMPION_USAGE_URL}/{data['alliance'].id}?game_account_id={data['owner'].id}",
            USER_HEADERS,
        )
        assert response.status_code == 200
        body = response.json()
        assert len(body) == 1
        assert body[0]["champion_name"] == "Spider-Man"

    @pytest.mark.anyio
    async def test_filters_by_war_id(self):
        data = await _setup_with_active_season()
        defender = await push_champion(name="Wolverine", champion_class="Mutant")
        other_champ = await push_champion(name="Iron Man", champion_class="Tech")
        war2 = War(
            id=uuid.uuid4(),
            alliance_id=data["alliance"].id,
            opponent_name="Enemy2",
            created_by_id=data["owner"].id,
            season_id=data["season"].id,
            status=WarStatus.ENDED,
        )
        await load_objects([war2])
        await _push_fight_record(
            data["war"],
            data["owner"].id,
            data["champ"],
            defender,
        )
        await _push_fight_record(
            war2,
            data["owner"].id,
            other_champ,
            defender,
        )
        response = await execute_get_request(
            f"{CHAMPION_USAGE_URL}/{data['alliance'].id}?war_id={data['war'].id}",
            USER_HEADERS,
        )
        assert response.status_code == 200
        body = response.json()
        assert len(body) == 1
        assert body[0]["champion_name"] == "Spider-Man"

    @pytest.mark.anyio
    async def test_unknown_alliance_gets_404(self):
        await load_objects([get_generic_user(is_base_id=True)])
        response = await execute_get_request(f"{CHAMPION_USAGE_URL}/{uuid.uuid4()}", USER_HEADERS)
        assert response.status_code == 404

    @pytest.mark.anyio
    async def test_stranger_gets_403(self):
        data = await _base_setup()
        await push_user2()
        response = await execute_get_request(
            f"{CHAMPION_USAGE_URL}/{data['alliance'].id}", USER2_HEADERS
        )
        assert response.status_code == 403

    @pytest.mark.anyio
    async def test_visitor_can_access(self):
        data = await _setup_with_active_season()
        await push_user2()
        await push_visitor(data["alliance"], USER2_ID, game_pseudo="Visitor1")
        defender = await push_champion(name="Wolverine", champion_class="Mutant")
        await _push_fight_record(
            data["war"],
            data["owner"].id,
            data["champ"],
            defender,
        )
        response = await execute_get_request(
            f"{CHAMPION_USAGE_URL}/{data['alliance'].id}", USER2_HEADERS
        )
        assert response.status_code == 200
        assert len(response.json()) == 1

    @pytest.mark.anyio
    async def test_filters_by_alliance_group(self):
        data = await _setup_with_active_season()
        other_champ = await push_champion(name="Iron Man", champion_class="Tech")
        defender = await push_champion(name="Wolverine", champion_class="Mutant")

        data["owner"].alliance_group = 1
        await load_objects([data["owner"]])

        await push_user2()
        ga2 = GameAccount(
            user_id=USER2_ID,
            game_pseudo="G2Player",
            alliance_id=data["alliance"].id,
            alliance_group=2,
        )
        await load_objects([ga2])

        await _push_fight_record(data["war"], data["owner"].id, data["champ"], defender)
        await _push_fight_record(data["war"], ga2.id, other_champ, defender)

        response_g1 = await execute_get_request(
            f"{CHAMPION_USAGE_URL}/{data['alliance'].id}?alliance_group=1", USER_HEADERS
        )
        assert response_g1.status_code == 200
        g1_body = response_g1.json()
        assert len(g1_body) == 1
        assert g1_body[0]["champion_name"] == "Spider-Man"

        response_g2 = await execute_get_request(
            f"{CHAMPION_USAGE_URL}/{data['alliance'].id}?alliance_group=2", USER_HEADERS
        )
        assert response_g2.status_code == 200
        g2_body = response_g2.json()
        assert len(g2_body) == 1
        assert g2_body[0]["champion_name"] == "Iron Man"

    @pytest.mark.anyio
    async def test_deathless_filters_out_fights_with_kos(self):
        data = await _setup_with_active_season()
        other_champ = await push_champion(name="Iron Man", champion_class="Tech")
        defender = await push_champion(name="Wolverine", champion_class="Mutant")

        # Spider-Man: 1 deathless fight (ko_count=0)
        await _push_fight_record(data["war"], data["owner"].id, data["champ"], defender, ko_count=0)
        # Iron Man: 1 fight with a KO (ko_count=1)
        await _push_fight_record(data["war"], data["owner"].id, other_champ, defender, ko_count=1)

        response = await execute_get_request(
            f"{CHAMPION_USAGE_URL}/{data['alliance'].id}?deathless=true", USER_HEADERS
        )
        assert response.status_code == 200
        body = response.json()
        assert len(body) == 1
        assert body[0]["champion_name"] == "Spider-Man"
        assert body[0]["fight_count"] == 1
        assert body[0]["total_kos"] == 0

    @pytest.mark.anyio
    async def test_deathless_returns_empty_when_all_fights_have_kos(self):
        data = await _setup_with_active_season()
        defender = await push_champion(name="Wolverine", champion_class="Mutant")

        await _push_fight_record(data["war"], data["owner"].id, data["champ"], defender, ko_count=2)

        response = await execute_get_request(
            f"{CHAMPION_USAGE_URL}/{data['alliance'].id}?deathless=true", USER_HEADERS
        )
        assert response.status_code == 200
        assert response.json() == []

    @pytest.mark.anyio
    async def test_defender_perspective_groups_by_defender_champion(self):
        data = await _setup_with_active_season()
        defender = await push_champion(name="Iron Man", champion_class="Tech")
        await _push_fight_record(data["war"], data["owner"].id, data["champ"], defender)
        await _push_fight_record(data["war"], data["owner"].id, data["champ"], defender)
        response = await execute_get_request(
            f"{CHAMPION_USAGE_URL}/{data['alliance'].id}?perspective=defender", USER_HEADERS
        )
        assert response.status_code == 200
        body = response.json()
        assert len(body) == 1
        assert body[0]["champion_name"] == "Iron Man"
        assert body[0]["fight_count"] == 2

    @pytest.mark.anyio
    async def test_defender_perspective_with_deathless_filter(self):
        data = await _setup_with_active_season()
        defender1 = await push_champion(name="Iron Man", champion_class="Tech")
        defender2 = await push_champion(name="Wolverine", champion_class="Mutant")
        # Iron Man defended twice: once deathless, once with KO
        await _push_fight_record(
            data["war"], data["owner"].id, data["champ"], defender1, ko_count=0
        )
        await _push_fight_record(
            data["war"], data["owner"].id, data["champ"], defender1, ko_count=1
        )
        # Wolverine defended once with KO only
        await _push_fight_record(
            data["war"], data["owner"].id, data["champ"], defender2, ko_count=2
        )
        response = await execute_get_request(
            f"{CHAMPION_USAGE_URL}/{data['alliance'].id}?perspective=defender&deathless=true",
            USER_HEADERS,
        )
        assert response.status_code == 200
        body = response.json()
        assert len(body) == 1
        assert body[0]["champion_name"] == "Iron Man"
        assert body[0]["fight_count"] == 1
        assert body[0]["total_kos"] == 0

    @pytest.mark.anyio
    async def test_deathless_aggregates_multiple_deathless_fights_per_champion(self):
        data = await _setup_with_active_season()
        defender = await push_champion(name="Wolverine", champion_class="Mutant")
        other_champ = await push_champion(name="Iron Man", champion_class="Tech")

        # Spider-Man: 2 deathless fights, 1 fight with KO → deathless=true returns 2
        await _push_fight_record(data["war"], data["owner"].id, data["champ"], defender, ko_count=0)
        await _push_fight_record(data["war"], data["owner"].id, data["champ"], defender, ko_count=0)
        await _push_fight_record(data["war"], data["owner"].id, data["champ"], defender, ko_count=1)
        # Iron Man: only fights with KOs → excluded
        await _push_fight_record(data["war"], data["owner"].id, other_champ, defender, ko_count=3)

        response = await execute_get_request(
            f"{CHAMPION_USAGE_URL}/{data['alliance'].id}?deathless=true", USER_HEADERS
        )
        assert response.status_code == 200
        body = response.json()
        assert len(body) == 1
        assert body[0]["champion_name"] == "Spider-Man"
        assert body[0]["fight_count"] == 2
        assert body[0]["total_kos"] == 0


# ─── Assist helpers ───────────────────────────────────────────────────────────


async def _setup_with_assist():
    """Owner attacks, member assists. Returns both champion_users."""
    data = await _setup_with_active_season()
    champ2 = await push_champion(name="Wolverine", champion_class="Mutant")
    await push_user2()
    member_acc = await push_member(data["alliance"], USER2_ID)
    assistor_cu = await push_champion_user(member_acc, champ2)
    return {**data, "champ2": champ2, "member_acc": member_acc, "assistor_cu": assistor_cu}


async def _add_assisted_placement(
    war_id,
    attacker_cu_id,
    assistor_cu_id,
    champion_id,
    node_number,
    battlegroup=1,
    ko_count=0,
    assist_ko_count=0,
):
    placement = WarDefensePlacement(
        war_id=war_id,
        battlegroup=battlegroup,
        node_number=node_number,
        champion_id=champion_id,
        stars=7,
        rank=3,
        attacker_champion_user_id=attacker_cu_id,
        assist_champion_user_id=assistor_cu_id,
        ko_count=ko_count,
        assist_ko_count=assist_ko_count,
    )
    await load_objects([placement])
    return placement


# ─── Assist integration tests ─────────────────────────────────────────────────


class TestAssistStatistics:
    @pytest.mark.anyio
    async def test_assistor_appears_in_stats(self):
        data = await _setup_with_assist()
        await _add_assisted_placement(
            data["war"].id, data["cu"].id, data["assistor_cu"].id, data["champ"].id, node_number=10
        )
        response = await execute_get_request(f"{STATS_URL}/{data['alliance'].id}", USER_HEADERS)
        assert response.status_code == 200
        pseudos = {r["game_pseudo"] for r in response.json()}
        assert "MemberPseudo" in pseudos or data["member_acc"].game_pseudo in pseudos

    @pytest.mark.anyio
    async def test_total_assists_counted(self):
        data = await _setup_with_assist()
        await _add_assisted_placement(
            data["war"].id, data["cu"].id, data["assistor_cu"].id, data["champ"].id, node_number=10
        )
        await _add_assisted_placement(
            data["war"].id,
            data["cu"].id,
            data["assistor_cu"].id,
            data["champ"].id,
            node_number=11,
            battlegroup=2,
        )
        response = await execute_get_request(f"{STATS_URL}/{data['alliance'].id}", USER_HEADERS)
        rows = {r["game_pseudo"]: r for r in response.json()}
        assistor_row = rows[data["member_acc"].game_pseudo]
        assert assistor_row["total_assists"] == 2

    @pytest.mark.anyio
    async def test_total_times_helped_counted(self):
        data = await _setup_with_assist()
        await _add_assisted_placement(
            data["war"].id, data["cu"].id, data["assistor_cu"].id, data["champ"].id, node_number=10
        )
        response = await execute_get_request(f"{STATS_URL}/{data['alliance'].id}", USER_HEADERS)
        rows = {r["game_pseudo"]: r for r in response.json()}
        attacker_row = rows[data["owner"].game_pseudo]
        assert attacker_row["total_times_helped"] == 1

    @pytest.mark.anyio
    async def test_assisted_fight_counts_one_fight_for_each_side(self):
        data = await _setup_with_assist()
        await _add_assisted_placement(
            data["war"].id, data["cu"].id, data["assistor_cu"].id, data["champ"].id, node_number=10
        )
        response = await execute_get_request(f"{STATS_URL}/{data['alliance'].id}", USER_HEADERS)
        rows = {r["game_pseudo"]: r for r in response.json()}
        assert rows[data["owner"].game_pseudo]["total_fights"] == 1.0
        assert rows[data["member_acc"].game_pseudo]["total_fights"] == 1.0

    @pytest.mark.anyio
    async def test_assist_kos_and_fights_move_the_assistor_ratio(self):
        data = await _setup_with_assist()
        await _add_assisted_placement(
            data["war"].id,
            data["cu"].id,
            data["assistor_cu"].id,
            data["champ"].id,
            node_number=10,
            ko_count=1,
            assist_ko_count=1,
        )
        await _add_assisted_placement(
            data["war"].id, data["cu"].id, data["assistor_cu"].id, data["champ"].id, node_number=11
        )
        response = await execute_get_request(f"{STATS_URL}/{data['alliance'].id}", USER_HEADERS)
        rows = {r["game_pseudo"]: r for r in response.json()}
        assistor = rows[data["member_acc"].game_pseudo]
        attacker = rows[data["owner"].game_pseudo]
        assert (assistor["total_kos"], assistor["total_fights"], assistor["ratio"]) == (
            1,
            2.0,
            50.0,
        )
        assert (attacker["total_kos"], attacker["total_fights"], attacker["ratio"]) == (
            1,
            2.0,
            50.0,
        )

    @pytest.mark.anyio
    async def test_not_fought_stays_attacker_only(self):
        data = await _setup_with_assist()
        placement = await _add_assisted_placement(
            data["war"].id, data["cu"].id, data["assistor_cu"].id, data["champ"].id, node_number=10
        )
        placement.fight_status = FightStatus.NOT_DONE
        await load_objects([placement])
        response = await execute_get_request(f"{STATS_URL}/{data['alliance'].id}", USER_HEADERS)
        rows = {r["game_pseudo"]: r for r in response.json()}
        assistor = rows[data["member_acc"].game_pseudo]
        assert rows[data["owner"].game_pseudo]["total_not_fought"] == 1
        assert (assistor["total_not_fought"], assistor["total_fights"]) == (0, 0.0)

    @pytest.mark.anyio
    async def test_one_assist_ko_on_one_assisted_fight_is_zero_percent(self):
        data = await _setup_with_assist()
        await _add_assisted_placement(
            data["war"].id,
            data["cu"].id,
            data["assistor_cu"].id,
            data["champ"].id,
            node_number=10,
            assist_ko_count=1,
        )
        response = await execute_get_request(f"{STATS_URL}/{data['alliance'].id}", USER_HEADERS)
        rows = {r["game_pseudo"]: r for r in response.json()}
        assert rows[data["member_acc"].game_pseudo]["ratio"] == 0.0
        assert rows[data["owner"].game_pseudo]["ratio"] == 100.0

    @pytest.mark.anyio
    async def test_assist_kos_on_a_planning_error_are_ignored(self):
        data = await _setup_with_assist()
        placement = await _add_assisted_placement(
            data["war"].id,
            data["cu"].id,
            data["assistor_cu"].id,
            data["champ"].id,
            node_number=10,
            assist_ko_count=2,
        )
        placement.is_planning_error = True
        await load_objects([placement])
        response = await execute_get_request(f"{STATS_URL}/{data['alliance'].id}", USER_HEADERS)
        rows = {r["game_pseudo"]: r for r in response.json()}
        assistor = rows[data["member_acc"].game_pseudo]
        assert (assistor["total_kos"], assistor["ratio"]) == (0, 100.0)

    @pytest.mark.anyio
    async def test_wars_participated_counts_assist_only_war(self):
        data = await _setup_with_assist()
        await _add_assisted_placement(
            data["war"].id, data["cu"].id, data["assistor_cu"].id, data["champ"].id, node_number=10
        )
        response = await execute_get_request(f"{STATS_URL}/{data['alliance'].id}", USER_HEADERS)
        rows = {r["game_pseudo"]: r for r in response.json()}
        assert rows[data["member_acc"].game_pseudo]["wars_participated"] == 1

    @pytest.mark.anyio
    async def test_assist_only_player_excluded_from_other_alliances(self):
        data = await _setup_with_assist()
        await _add_assisted_placement(
            data["war"].id, data["cu"].id, data["assistor_cu"].id, data["champ"].id, node_number=10
        )
        other_alliance, _other_owner = await push_alliance_with_owner(user_id=USER_ID)
        response = await execute_get_request(f"{STATS_URL}/{other_alliance.id}", USER_HEADERS)
        assert response.status_code == 200
        assert response.json() == []


class TestPlayerStatsColumns:
    """The columns and boundaries of the season table, one player row at a time."""

    @staticmethod
    async def _rows(data) -> dict:
        response = await execute_get_request(f"{STATS_URL}/{data['alliance'].id}", USER_HEADERS)
        assert response.status_code == 200
        return {row["game_pseudo"]: row for row in response.json()}

    @pytest.mark.anyio
    async def test_attacks_and_assists_of_one_player_add_up_without_mixing(self):
        data = await _setup_with_assist()
        await _add_placement(
            data["war"].id, data["cu"].id, data["champ"].id, node_number=50, ko_count=1
        )
        # The member attacks a miniboss, the owner assists.
        await _add_assisted_placement(
            data["war"].id,
            data["assistor_cu"].id,
            data["cu"].id,
            data["champ"].id,
            node_number=40,
            assist_ko_count=2,
        )

        rows = await self._rows(data)

        expected_owner = {
            "total_kos": 3,
            "total_fights": 2.0,
            "total_fights_weighted": 1.5,
            "total_assists": 1,
            "total_times_helped": 0,
            "total_miniboss": 0,
            "total_boss": 1,
            "ratio": -50.0,
            "wars_participated": 1,
            "avg_fights_per_war": 2.0,
            "avg_boss_miniboss_per_war": 1.0,
        }
        expected_member = {
            "total_kos": 0,
            "total_fights": 1.0,
            "total_fights_weighted": 0.5,
            "total_assists": 0,
            "total_times_helped": 1,
            "total_miniboss": 1,
            "total_boss": 0,
            "ratio": 100.0,
            "wars_participated": 1,
            "avg_fights_per_war": 1.0,
            "avg_boss_miniboss_per_war": 1.0,
        }
        owner = rows[data["owner"].game_pseudo]
        member = rows[data["member_acc"].game_pseudo]
        assert {key: owner[key] for key in expected_owner} == expected_owner
        assert {key: member[key] for key in expected_member} == expected_member

    @pytest.mark.anyio
    async def test_averages_are_per_war(self):
        data = await _setup_with_active_season()
        second_war = War(
            id=uuid.uuid4(),
            alliance_id=data["alliance"].id,
            opponent_name="Second",
            created_by_id=data["owner"].id,
            season_id=data["season"].id,
            status=WarStatus.ENDED,
        )
        await load_objects([second_war])
        await _add_placement(data["war"].id, data["cu"].id, data["champ"].id, node_number=10)
        await _add_placement(data["war"].id, data["cu"].id, data["champ"].id, node_number=11)
        await _add_placement(second_war.id, data["cu"].id, data["champ"].id, node_number=50)

        row = (await self._rows(data))[data["owner"].game_pseudo]

        assert row["wars_participated"] == 2
        assert row["avg_fights_per_war"] == 1.5
        assert row["avg_boss_miniboss_per_war"] == 0.5

    @pytest.mark.anyio
    async def test_former_member_stays_listed_and_flagged(self):
        data = await _setup_with_assist()
        await _add_assisted_placement(
            data["war"].id, data["cu"].id, data["assistor_cu"].id, data["champ"].id, node_number=10
        )
        data["member_acc"].alliance_id = None
        await load_objects([data["member_acc"]])

        rows = await self._rows(data)

        assert rows[data["owner"].game_pseudo]["is_current_member"] is True
        assert rows[data["member_acc"].game_pseudo]["is_current_member"] is False

    @pytest.mark.anyio
    @pytest.mark.parametrize("fight_status", [FightStatus.PENDING, FightStatus.NOT_DONE])
    async def test_attacker_planning_error_only_counts_the_war(self, fight_status):
        data = await _setup_with_active_season()
        placement = await _add_placement(
            data["war"].id,
            data["cu"].id,
            data["champ"].id,
            node_number=50,
            ko_count=2,
            fight_status=fight_status,
        )
        placement.is_planning_error = True
        await load_objects([placement])

        row = (await self._rows(data))[data["owner"].game_pseudo]

        assert row["wars_participated"] == 1
        assert (row["total_kos"], row["total_fights"], row["total_fights_weighted"]) == (
            0,
            0.0,
            0.0,
        )
        assert (row["total_boss"], row["total_not_fought"]) == (0, 0)
        assert row["ratio"] == 100.0

    @pytest.mark.anyio
    async def test_assist_on_a_planning_error_still_counts_as_an_assist(self):
        data = await _setup_with_assist()
        placement = await _add_assisted_placement(
            data["war"].id, data["cu"].id, data["assistor_cu"].id, data["champ"].id, node_number=10
        )
        placement.is_planning_error = True
        await load_objects([placement])

        rows = await self._rows(data)

        assistor = rows[data["member_acc"].game_pseudo]
        assert assistor["total_assists"] == 1
        assert (assistor["total_fights"], assistor["total_fights_weighted"]) == (0.0, 0.5)
        assert rows[data["owner"].game_pseudo]["total_times_helped"] == 0

    @pytest.mark.anyio
    @pytest.mark.parametrize(
        ("node_number", "miniboss", "boss"),
        [(36, 0, 0), (37, 1, 0), (49, 1, 0), (50, 0, 1)],
    )
    async def test_miniboss_and_boss_node_boundaries(self, node_number, miniboss, boss):
        data = await _setup_with_active_season()
        await _add_placement(
            data["war"].id, data["cu"].id, data["champ"].id, node_number=node_number
        )

        row = (await self._rows(data))[data["owner"].game_pseudo]

        assert (row["total_miniboss"], row["total_boss"]) == (miniboss, boss)

    @pytest.mark.anyio
    async def test_not_done_boss_is_not_a_boss_fight(self):
        data = await _setup_with_active_season()
        await _add_placement(
            data["war"].id,
            data["cu"].id,
            data["champ"].id,
            node_number=50,
            fight_status=FightStatus.NOT_DONE,
        )

        row = (await self._rows(data))[data["owner"].game_pseudo]

        assert (row["total_boss"], row["total_not_fought"]) == (0, 1)


class TestAssistChampionUsage:
    @staticmethod
    async def _assisted_fight(data, ko_count=1, assist_ko_count=2):
        defender = await push_champion(name="Venom", champion_class="Cosmic")
        await push_fight_record(
            data["war"],
            data["cu"],
            defender,
            ko_count=ko_count,
            assist_cu=data["assistor_cu"],
            assist_ko_count=assist_ko_count,
        )

    @staticmethod
    async def _usage(data, query: str = "") -> dict:
        response = await execute_get_request(
            f"{CHAMPION_USAGE_URL}/{data['alliance'].id}{query}", USER_HEADERS
        )
        assert response.status_code == 200
        return {r["champion_name"]: (r["fight_count"], r["total_kos"]) for r in response.json()}

    @pytest.mark.anyio
    async def test_attacker_perspective_credits_the_assistor_champion(self):
        data = await _setup_with_assist()
        await self._assisted_fight(data)
        assert await self._usage(data) == {"Spider-Man": (1, 1), "Wolverine": (1, 2)}

    @pytest.mark.anyio
    async def test_assistor_account_filter_keeps_its_own_champion(self):
        data = await _setup_with_assist()
        await self._assisted_fight(data)
        query = f"?game_account_id={data['member_acc'].id}"
        assert await self._usage(data, query) == {"Wolverine": (1, 2)}

    @pytest.mark.anyio
    async def test_defender_perspective_sums_both_kos(self):
        data = await _setup_with_assist()
        await self._assisted_fight(data)
        assert await self._usage(data, "?perspective=defender") == {"Venom": (1, 3)}

    @pytest.mark.anyio
    async def test_deathless_checks_the_ko_of_each_champion(self):
        data = await _setup_with_assist()
        await self._assisted_fight(data, ko_count=0, assist_ko_count=1)
        assert await self._usage(data, "?deathless=true") == {"Spider-Man": (1, 0)}
        assert await self._usage(data, "?perspective=defender&deathless=true") == {}


class TestGetSeasonWarStats:
    @pytest.mark.anyio
    async def test_returns_empty_when_no_season(self):
        data = await _base_setup()
        response = await execute_get_request(
            f"{SEASON_WARS_URL}/{data['alliance'].id}", USER_HEADERS
        )
        assert response.status_code == 200
        assert response.json() == []

    @pytest.mark.anyio
    async def test_splits_deaths_per_battlegroup(self):
        data = await _setup_with_active_season()
        await _add_placement(data["war"].id, data["cu"].id, data["champ"].id, 1, 1, ko_count=1)
        await _add_placement(data["war"].id, data["cu"].id, data["champ"].id, 2, 2, ko_count=2)
        await _add_placement(data["war"].id, data["cu"].id, data["champ"].id, 3, 3, ko_count=3)

        response = await execute_get_request(
            f"{SEASON_WARS_URL}/{data['alliance'].id}", USER_HEADERS
        )
        assert response.status_code == 200
        rows = response.json()
        assert len(rows) == 1
        assert rows[0]["war_number"] == 1
        assert rows[0]["opponent_name"] == "Enemy"
        assert rows[0]["total_deaths"] == 6
        assert {bg["battlegroup"]: bg["deaths"] for bg in rows[0]["battlegroups"]} == {
            1: 1,
            2: 2,
            3: 3,
        }

    @pytest.mark.anyio
    async def test_counts_planning_errors(self):
        """Deaths are the alliance's real toll, so a misplanned fight still counts."""
        data = await _setup_with_active_season()
        placement = await _add_placement(
            data["war"].id, data["cu"].id, data["champ"].id, 1, 1, ko_count=2
        )
        placement.is_planning_error = True
        await load_objects([placement])

        response = await execute_get_request(
            f"{SEASON_WARS_URL}/{data['alliance'].id}", USER_HEADERS
        )
        assert response.json()[0]["total_deaths"] == 2

    @pytest.mark.anyio
    async def test_counts_assist_kos(self):
        data = await _setup_with_assist()
        await _add_assisted_placement(
            data["war"].id,
            data["cu"].id,
            data["assistor_cu"].id,
            data["champ"].id,
            node_number=10,
            ko_count=1,
            assist_ko_count=2,
        )

        response = await execute_get_request(
            f"{SEASON_WARS_URL}/{data['alliance'].id}", USER_HEADERS
        )
        assert response.json()[0]["total_deaths"] == 3

    @pytest.mark.anyio
    async def test_returns_opponent_deaths_and_result(self):
        data = await _setup_with_active_season()
        war = data["war"]
        war.win = True
        war.opponent_deaths = 35
        await load_objects([war])

        response = await execute_get_request(
            f"{SEASON_WARS_URL}/{data['alliance'].id}", USER_HEADERS
        )
        row = response.json()[0]
        assert row["win"] is True
        assert row["opponent_deaths"] == 35

    @pytest.mark.anyio
    async def test_skips_active_wars(self):
        data = await _setup_with_active_season()
        active = War(
            id=uuid.uuid4(),
            alliance_id=data["alliance"].id,
            opponent_name="Ongoing",
            created_by_id=data["owner"].id,
            season_id=data["season"].id,
            status=WarStatus.ACTIVE,
        )
        await load_objects([active])

        response = await execute_get_request(
            f"{SEASON_WARS_URL}/{data['alliance'].id}", USER_HEADERS
        )
        assert [row["opponent_name"] for row in response.json()] == ["Enemy"]

    @pytest.mark.anyio
    async def test_stranger_gets_403(self):
        data = await _base_setup()
        await push_user2()
        response = await execute_get_request(
            f"{SEASON_WARS_URL}/{data['alliance'].id}", USER2_HEADERS
        )
        assert response.status_code == 403

    @pytest.mark.anyio
    async def test_unknown_alliance_gets_404(self):
        await _base_setup()
        response = await execute_get_request(f"{SEASON_WARS_URL}/{uuid.uuid4()}", USER_HEADERS)
        assert response.status_code == 404
