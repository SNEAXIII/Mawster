"""Seasons an Account fought in, for the Feedback Prompt tests."""

import uuid
from datetime import timedelta

import pytest

from src.enums.SeasonStatus import SeasonStatus
from src.models.user.GameAccount import GameAccount
from src.models.war.Season import Season
from tests.integration.endpoints.setup.fight_record_setup import push_ended_war, push_fight_record
from tests.integration.endpoints.setup.game_setup import (
    push_alliance_with_owner,
    push_champion,
    push_champion_user,
)
from tests.utils.utils_constant import USER_ID
from tests.utils.utils_db import load_objects

ONBOARDING_WEEK_PATH = "src.services.account.FeedbackPromptService.ONBOARDING_WEEK"


@pytest.fixture(autouse=True)
def no_onboarding_prompt(monkeypatch):
    """Onboarding prompts stay out of the way unless a test opens them."""
    monkeypatch.setattr(ONBOARDING_WEEK_PATH, timedelta(0))


async def push_season(number: int, status: SeasonStatus = SeasonStatus.ENDED) -> Season:
    season = Season(id=uuid.uuid4(), number=number, status=status)
    await load_objects([season])
    return season


async def push_fighter(user_id: uuid.UUID = USER_ID) -> tuple[GameAccount, object, object]:
    """A Player of `user_id` in an Alliance, with one attacker and one defender to fight with."""
    _alliance, account = await push_alliance_with_owner(user_id=user_id)
    attacker = await push_champion_user(account, await push_champion(name="Hulk"))
    defender = await push_champion(name="Thor")
    return account, attacker, defender


async def push_fight_in(season: Season, fighter) -> None:
    account, attacker, defender = fighter
    war = await push_ended_war(account.alliance_id, account.id, season_id=season.id)
    await push_fight_record(war, attacker, defender)
