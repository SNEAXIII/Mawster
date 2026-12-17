"""Integration tests for /me/feedback — sending and listing one's own Feedback."""

import uuid

import pytest
from sqlmodel import select

from src.enums.FeedbackPromptKind import FeedbackPromptKind
from src.enums.SeasonStatus import SeasonStatus
from src.enums.VisionImportStatus import VisionImportStatus
from src.models.user.FeedbackPrompt import FeedbackPrompt
from src.models.user.UserMute import UserMute
from src.models.vision.VisionImport import VisionImport
from tests.integration.endpoints.setup.feedback_setup import (  # noqa: F401
    no_onboarding_prompt,
    push_fight_in,
    push_fighter,
    push_season,
)
from tests.integration.endpoints.setup.game_setup import push_game_account
from tests.integration.endpoints.setup.user_setup import push_one_user, push_user2
from tests.utils.utils_client import (
    create_auth_headers,
    execute_get_request,
    execute_post_request,
)
from tests.utils.utils_constant import USER2_ID, USER_ID
from tests.utils.utils_db import load_objects

ENDPOINT = "/me/feedback"
HEADERS = create_auth_headers()
BUG = {"topic": "bug", "area": "roster", "body": "The roster page is broken"}


async def _send(payload: dict, headers: dict = HEADERS):
    return await execute_post_request(ENDPOINT, payload, headers=headers)


class TestSendFeedback:
    @pytest.mark.asyncio
    async def test_send_and_list(self):
        await push_one_user()

        response = await _send(BUG)

        assert response.status_code == 201
        assert response.json()["status"] == "sent"
        listed = (await execute_get_request(ENDPOINT, headers=HEADERS)).json()
        assert [f["body"] for f in listed] == [BUG["body"]]

    @pytest.mark.asyncio
    async def test_body_is_trimmed(self):
        await push_one_user()

        response = await _send({"topic": "other", "body": "  hello  "})

        assert response.json()["body"] == "hello"

    @pytest.mark.asyncio
    @pytest.mark.parametrize(
        "payload",
        [
            {"topic": "bug", "body": "no area"},
            {"topic": "confused", "area": "war", "body": "area on confused"},
            {"topic": "other", "body": "   "},
            {"topic": "other", "body": "x" * 2001},
            {"topic": "other", "body": "rated", "rating_speed": 4},
            {"topic": "other"},
            {"topic": "other", "body": "season on other", "season_id": str(uuid.uuid4())},
            {"topic": "season_end", "body": "no season"},
        ],
        ids=[
            "bug_no_area",
            "area_on_confused",
            "blank",
            "too_long",
            "rating_on_spontaneous",
            "no_body",
            "season_on_other",
            "season_end_no_season",
        ],
    )
    async def test_invalid_payload(self, payload):
        await push_one_user()

        assert (await _send(payload)).status_code == 422

    @pytest.mark.asyncio
    async def test_muted_account_is_refused(self):
        await push_one_user()
        await load_objects([UserMute(user_id=USER_ID, reason="spam", muted_by_id=USER_ID)])

        assert (await _send(BUG)).status_code == 403

    @pytest.mark.asyncio
    async def test_fourth_feedback_of_the_day_is_refused(self):
        await push_one_user()
        for _ in range(3):
            assert (await _send(BUG)).status_code == 201

        assert (await _send(BUG)).status_code == 429

    @pytest.mark.asyncio
    async def test_import_of_another_account_is_refused(self):
        await push_one_user()
        await push_user2()
        other = await push_game_account(user_id=USER2_ID, game_pseudo="Other")
        foreign = VisionImport(game_account_id=other.id, status=VisionImportStatus.FAILED)
        await load_objects([foreign])

        response = await _send(
            {
                "topic": "bug",
                "area": "vision_import",
                "body": "AI",
                "vision_import_id": str(foreign.id),
            }
        )

        assert response.status_code == 404

    @pytest.mark.asyncio
    async def test_own_import_is_kept(self):
        await push_one_user()
        account = await push_game_account()
        own = VisionImport(game_account_id=account.id, status=VisionImportStatus.FAILED)
        await load_objects([own])

        response = await _send(
            {"topic": "bug", "area": "vision_import", "body": "AI", "vision_import_id": str(own.id)}
        )

        assert response.json()["vision_import_id"] == str(own.id)

    @pytest.mark.asyncio
    async def test_season_end_without_a_due_prompt_is_refused(self):
        await push_one_user()
        season = await push_season(1)

        response = await _send({"topic": "season_end", "body": "hi", "season_id": str(season.id)})

        assert response.status_code == 409

    @pytest.mark.asyncio
    @pytest.mark.parametrize(
        ("extra", "expected_status"),
        [
            ({"rating_speed": 4}, 201),
            ({"body": "fine"}, 201),
            ({}, 422),
            ({"rating_speed": 6}, 422),
        ],
        ids=["ratings_alone", "body_alone", "neither", "rating_out_of_range"],
    )
    async def test_prompt_takes_ratings_or_a_message(self, extra, expected_status):
        await push_one_user()
        season = await push_season(1)
        await push_fight_in(season, await push_fighter())

        response = await _send({"topic": "season_end", "season_id": str(season.id), **extra})

        assert response.status_code == expected_status

    @pytest.mark.asyncio
    async def test_season_end_answers_the_prompt(self, session):
        await push_one_user()
        season = await push_season(1)
        await push_fight_in(season, await push_fighter())

        response = await _send({"topic": "season_end", "body": "hi", "season_id": str(season.id)})

        assert response.json()["season_number"] == 1
        row = (await session.exec(select(FeedbackPrompt))).one()
        assert row.season_id == season.id
        assert row.answered_at is not None

    @pytest.mark.asyncio
    async def test_spontaneous_feedback_spares_the_active_season(self, session):
        await push_one_user()
        active = await push_season(2, SeasonStatus.ACTIVE)

        await _send(BUG)

        row = (await session.exec(select(FeedbackPrompt))).one()
        assert (row.kind, row.season_id) == (FeedbackPromptKind.SEASON_END, active.id)
        assert row.answered_at is not None

    @pytest.mark.asyncio
    async def test_spontaneous_feedback_outside_a_season_opens_no_prompt(self, session):
        await push_one_user()

        await _send(BUG)

        assert (await session.exec(select(FeedbackPrompt))).all() == []


class TestListFeedback:
    @pytest.mark.asyncio
    async def test_lists_only_own_feedback(self):
        await push_one_user()
        await push_user2()
        await _send(BUG, headers=create_auth_headers(user_id=str(USER2_ID)))

        assert (await execute_get_request(ENDPOINT, headers=HEADERS)).json() == []

    @pytest.mark.asyncio
    async def test_requires_auth(self):
        assert (await execute_get_request(ENDPOINT)).status_code == 401
