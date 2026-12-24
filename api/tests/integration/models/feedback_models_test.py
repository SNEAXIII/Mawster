import uuid

import pytest
from sqlalchemy.exc import IntegrityError

from src.enums.FeedbackPromptKind import FeedbackPromptKind
from src.enums.FeedbackStatus import FeedbackStatus
from src.enums.FeedbackTopic import FeedbackTopic
from src.models.user.Feedback import Feedback
from src.models.user.FeedbackPrompt import FeedbackPrompt
from src.models.war.Season import Season
from tests.integration.endpoints.setup.user_setup import push_one_user
from tests.utils.utils_constant import USER_ID
from tests.utils.utils_db import load_objects


def test_feedback_defaults():
    feedback = Feedback(user_id=uuid.uuid4(), topic=FeedbackTopic.OTHER, body="hello")
    assert feedback.status == FeedbackStatus.SENT
    assert feedback.area is None
    assert feedback.rating_ergonomics is None


def test_feedback_prompt_defaults():
    prompt = FeedbackPrompt(user_id=uuid.uuid4(), kind=FeedbackPromptKind.ONBOARDING_STUCK)
    assert prompt.shown_count == 0
    assert prompt.answered_at is None


@pytest.mark.asyncio
async def test_feedback_round_trips(session):
    await push_one_user()
    feedback = Feedback(user_id=USER_ID, topic=FeedbackTopic.SEASON_END, body=None, rating_speed=2)
    await load_objects([feedback])

    stored = await session.get(Feedback, feedback.id)
    assert stored.body is None
    assert stored.rating_speed == 2


@pytest.mark.asyncio
async def test_one_season_prompt_per_account_and_season():
    await push_one_user()
    season = Season(number=1)
    await load_objects([season])
    await load_objects(
        [FeedbackPrompt(user_id=USER_ID, kind=FeedbackPromptKind.SEASON_END, season_id=season.id)]
    )
    duplicate = FeedbackPrompt(
        user_id=USER_ID, kind=FeedbackPromptKind.SEASON_END, season_id=season.id
    )

    with pytest.raises(IntegrityError):
        await load_objects([duplicate])


@pytest.mark.asyncio
async def test_one_onboarding_prompt_per_account_and_kind():
    await push_one_user()
    await load_objects(
        [
            FeedbackPrompt(user_id=USER_ID, kind=FeedbackPromptKind.ONBOARDING_STUCK),
            FeedbackPrompt(user_id=USER_ID, kind=FeedbackPromptKind.ONBOARDING_ARRIVED),
        ]
    )
    duplicate = FeedbackPrompt(user_id=USER_ID, kind=FeedbackPromptKind.ONBOARDING_STUCK)

    with pytest.raises(IntegrityError):
        await load_objects([duplicate])
