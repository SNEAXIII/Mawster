"""Integration tests for /admin/feedback — the Admins' view of every Feedback."""

import uuid

import pytest

from src.enums.FeedbackArea import FeedbackArea
from src.enums.FeedbackStatus import FeedbackStatus
from src.enums.FeedbackTopic import FeedbackTopic
from src.enums.Roles import Roles
from src.models.user.Feedback import Feedback
from tests.integration.endpoints.setup.feedback_setup import push_season
from tests.integration.endpoints.setup.user_setup import push_one_admin, push_user2
from tests.utils.utils_client import (
    create_auth_headers,
    execute_get_request,
    execute_patch_request,
)
from tests.utils.utils_constant import USER2_ID, USER2_LOGIN, USER_ID
from tests.utils.utils_db import load_objects

ROUTE = "/admin/feedback"
ADMIN_HEADERS = create_auth_headers(user_id=str(USER_ID), role=Roles.ADMIN)
USER_HEADERS = create_auth_headers(user_id=str(USER2_ID), role=Roles.USER)


async def _push_feedback(**fields) -> Feedback:
    feedback = Feedback(
        **{"user_id": USER2_ID, "topic": FeedbackTopic.OTHER, "body": "hello", **fields}
    )
    await load_objects([feedback])
    return feedback


@pytest.fixture
async def accounts():
    await push_one_admin()
    await push_user2()


class TestListFeedback:
    @pytest.mark.asyncio
    async def test_lists_with_author_and_season(self, accounts):
        season = await push_season(7)
        await _push_feedback(topic=FeedbackTopic.SEASON_END, season_id=season.id)

        body = (await execute_get_request(ROUTE, headers=ADMIN_HEADERS)).json()

        assert body["total"] == 1
        item = body["items"][0]
        assert (item["author_login"], item["season_number"]) == (USER2_LOGIN, 7)

    @pytest.mark.asyncio
    @pytest.mark.parametrize(
        ("query", "expected"),
        [
            ("topic=bug", "bug"),
            ("area=war", "bug"),
            ("status=handled", "handled"),
        ],
        ids=["topic", "area", "status"],
    )
    async def test_filters(self, accounts, query, expected):
        await _push_feedback(body="other")
        await _push_feedback(topic=FeedbackTopic.BUG, area=FeedbackArea.WAR, body="bug")
        await _push_feedback(status=FeedbackStatus.HANDLED, body="handled")

        body = (await execute_get_request(f"{ROUTE}?{query}", headers=ADMIN_HEADERS)).json()

        assert [item["body"] for item in body["items"]] == [expected]

    @pytest.mark.asyncio
    async def test_filters_by_season(self, accounts):
        season = await push_season(3)
        await _push_feedback(body="none")
        await _push_feedback(topic=FeedbackTopic.SEASON_END, season_id=season.id, body="s3")

        body = (
            await execute_get_request(f"{ROUTE}?season_id={season.id}", headers=ADMIN_HEADERS)
        ).json()

        assert [item["body"] for item in body["items"]] == ["s3"]

    @pytest.mark.asyncio
    async def test_averages_each_criterion_over_the_filter(self, accounts):
        season = await push_season(71)
        for speed, usefulness in ((2, None), (5, 4)):
            await _push_feedback(
                topic=FeedbackTopic.SEASON_END,
                season_id=season.id,
                rating_speed=speed,
                rating_usefulness=usefulness,
            )
        await _push_feedback(body="not rated")

        body = (
            await execute_get_request(f"{ROUTE}?season_id={season.id}", headers=ADMIN_HEADERS)
        ).json()

        assert body["averages"] == {"ergonomics": None, "speed": 3.5, "usefulness": 4.0}

    @pytest.mark.asyncio
    async def test_paginates(self, accounts):
        for index in range(3):
            await _push_feedback(body=str(index))

        body = (await execute_get_request(f"{ROUTE}?size=2&page=2", headers=ADMIN_HEADERS)).json()

        assert (body["total"], body["pages"], len(body["items"])) == (3, 2, 1)

    @pytest.mark.asyncio
    async def test_plain_account_is_refused(self, accounts):
        assert (await execute_get_request(ROUTE, headers=USER_HEADERS)).status_code == 403


class TestFeedbackStatus:
    @pytest.mark.asyncio
    async def test_sets_status_and_updates_unread_count(self, accounts):
        feedback = await _push_feedback()
        count_route = f"{ROUTE}/unread-count"
        assert (await execute_get_request(count_route, headers=ADMIN_HEADERS)).json() == {
            "count": 1
        }

        response = await execute_patch_request(
            f"{ROUTE}/{feedback.id}", {"status": "read"}, headers=ADMIN_HEADERS
        )

        assert response.status_code == 204
        assert (await execute_get_request(count_route, headers=ADMIN_HEADERS)).json() == {
            "count": 0
        }

    @pytest.mark.asyncio
    async def test_unknown_feedback(self, accounts):
        response = await execute_patch_request(
            f"{ROUTE}/{uuid.uuid4()}", {"status": "read"}, headers=ADMIN_HEADERS
        )

        assert response.status_code == 404

    @pytest.mark.asyncio
    async def test_plain_account_is_refused(self, accounts):
        feedback = await _push_feedback()

        response = await execute_patch_request(
            f"{ROUTE}/{feedback.id}", {"status": "read"}, headers=USER_HEADERS
        )

        assert response.status_code == 403
