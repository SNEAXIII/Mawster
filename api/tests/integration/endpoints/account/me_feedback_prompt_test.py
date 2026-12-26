"""Integration tests for /me/feedback-prompt — which Feedback Prompt is due, and when."""

from datetime import timedelta

import pytest

from src.enums.SeasonStatus import SeasonStatus
from src.models.Base import utcnow
from src.models.user.FeedbackPrompt import FeedbackPrompt
from tests.integration.endpoints.setup.feedback_setup import (  # noqa: F401
    ONBOARDING_WEEK_PATH,
    no_onboarding_prompt,
    push_fight_in,
    push_fighter,
    push_season,
)
from tests.integration.endpoints.setup.game_setup import push_game_account
from tests.integration.endpoints.setup.user_setup import push_one_user
from tests.utils.utils_client import (
    create_auth_headers,
    execute_get_request,
    execute_post_request,
)
from tests.utils.utils_constant import USER_ID
from tests.utils.utils_db import load_objects

ENDPOINT = "/me/feedback-prompt"


async def _due() -> dict | None:
    return (await execute_get_request(ENDPOINT, headers=create_auth_headers())).json()


async def _act(action: str, due: dict):
    payload = {"kind": due["kind"], "season_id": due["season_id"]}
    return await execute_post_request(
        f"{ENDPOINT}/{action}", payload, headers=create_auth_headers()
    )


@pytest.fixture
def onboarding_open(monkeypatch):
    monkeypatch.setattr(ONBOARDING_WEEK_PATH, timedelta(days=7))


class TestSeasonEndPrompt:
    @pytest.mark.asyncio
    async def test_due_after_a_season_fought_in(self):
        await push_one_user()
        season = await push_season(1)
        await push_fight_in(season, await push_fighter())

        due = await _due()

        assert due == {
            "kind": "season_end",
            "season_id": str(season.id),
            "season_number": 1,
            "seasons_played": 1,
        }

    @pytest.mark.asyncio
    async def test_not_due_without_a_fight(self):
        await push_one_user()
        await push_fighter()
        await push_season(1)

        assert await _due() is None

    @pytest.mark.asyncio
    async def test_only_the_latest_ended_season_counts(self):
        await push_one_user()
        fighter = await push_fighter()
        await push_fight_in(await push_season(1), fighter)
        await push_season(2)

        assert await _due() is None

    @pytest.mark.asyncio
    async def test_a_reverted_season_no_longer_asks(self):
        await push_one_user()
        season = await push_season(1, SeasonStatus.UPCOMING)
        await push_fight_in(season, await push_fighter())

        assert await _due() is None

    @pytest.mark.asyncio
    async def test_seasons_played_counts_every_ended_season(self):
        await push_one_user()
        fighter = await push_fighter()
        for number in (1, 2, 3):
            await push_fight_in(await push_season(number), fighter)

        assert (await _due())["seasons_played"] == 3

    @pytest.mark.asyncio
    async def test_shows_once_a_day_and_three_times_at_most(self, use_time_machine):
        await push_one_user()
        await push_fight_in(await push_season(1), await push_fighter())

        for _ in range(3):
            due = await _due()
            assert (await _act("shown", due)).status_code == 204
            assert await _due() is None
            use_time_machine.shift(timedelta(hours=25))

        assert await _due() is None

    @pytest.mark.asyncio
    async def test_declined_season_never_asks_again(self, use_time_machine):
        await push_one_user()
        await push_fight_in(await push_season(1), await push_fighter())
        due = await _due()
        await _act("shown", due)

        assert (await _act("decline", due)).status_code == 204
        use_time_machine.shift(timedelta(days=2))
        assert await _due() is None

    @pytest.mark.asyncio
    async def test_shown_for_a_prompt_not_due_is_refused(self):
        await push_one_user()
        season = await push_season(1)

        response = await _act("shown", {"kind": "season_end", "season_id": str(season.id)})

        assert response.status_code == 409

    @pytest.mark.asyncio
    async def test_three_seasons_ignored_running_stops_for_good(self):
        await push_one_user()
        fighter = await push_fighter()
        for number in (1, 2, 3):
            season = await push_season(number)
            await push_fight_in(season, fighter)
            await load_objects(
                [
                    FeedbackPrompt(
                        user_id=USER_ID, kind="season_end", season_id=season.id, shown_count=3
                    )
                ]
            )
        await push_fight_in(await push_season(4), fighter)

        assert await _due() is None

    @pytest.mark.asyncio
    async def test_one_answered_season_resets_the_streak(self):
        await push_one_user()
        fighter = await push_fighter()
        for number in (1, 2, 3):
            season = await push_season(number)
            await push_fight_in(season, fighter)
            answered_at = utcnow() if number == 2 else None
            await load_objects(
                [
                    FeedbackPrompt(
                        user_id=USER_ID,
                        kind="season_end",
                        season_id=season.id,
                        shown_count=3,
                        answered_at=answered_at,
                    )
                ]
            )
        await push_fight_in(await push_season(4), fighter)

        assert (await _due())["season_number"] == 4

    @pytest.mark.asyncio
    async def test_spontaneous_feedback_during_the_season_spares_its_prompt(self, session):
        await push_one_user()
        fighter = await push_fighter()
        season = await push_season(1, SeasonStatus.ACTIVE)
        await push_fight_in(season, fighter)
        await execute_post_request(
            "/me/feedback", {"topic": "other", "body": "hi"}, headers=create_auth_headers()
        )
        season.status = SeasonStatus.ENDED
        session.add(season)
        await session.commit()

        assert await _due() is None


class TestOnboardingPrompt:
    @pytest.mark.asyncio
    async def test_arrived_once_a_player_is_in_an_alliance(self, onboarding_open):
        await push_one_user()
        await push_fighter()

        assert (await _due())["kind"] == "onboarding_arrived"

    @pytest.mark.asyncio
    async def test_arrival_is_not_asked_after_the_first_week(
        self, onboarding_open, use_time_machine
    ):
        await push_one_user()
        await push_fighter()

        use_time_machine.shift(timedelta(days=8))

        assert await _due() is None

    @pytest.mark.asyncio
    async def test_stuck_in_the_second_week_without_alliance(
        self, onboarding_open, use_time_machine
    ):
        await push_one_user()
        await push_game_account()
        assert await _due() is None

        use_time_machine.shift(timedelta(days=8))

        assert (await _due())["kind"] == "onboarding_stuck"

    @pytest.mark.asyncio
    async def test_never_for_an_account_older_than_two_weeks(
        self, onboarding_open, use_time_machine
    ):
        await push_one_user()
        await push_game_account()

        use_time_machine.shift(timedelta(days=15))

        assert await _due() is None

    @pytest.mark.asyncio
    async def test_answering_closes_it(self, onboarding_open):
        await push_one_user()
        await push_fighter()

        response = await execute_post_request(
            "/me/feedback",
            {"topic": "onboarding", "body": "smooth"},
            headers=create_auth_headers(),
        )

        assert response.status_code == 201
        assert await _due() is None

    @pytest.mark.asyncio
    async def test_season_prompt_comes_first(self, onboarding_open, use_time_machine):
        await push_one_user()
        await push_fight_in(await push_season(1), await push_fighter())

        due = await _due()
        assert due["kind"] == "season_end"
        await _act("decline", due)
        use_time_machine.shift(timedelta(hours=1))
        assert (await _due())["kind"] == "onboarding_arrived"


class TestPromptAuth:
    @pytest.mark.asyncio
    async def test_requires_auth(self):
        assert (await execute_get_request(ENDPOINT)).status_code == 401
