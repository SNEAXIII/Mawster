from fastapi import APIRouter, status

from src.dto.account.dto_feedback import (
    FeedbackCreateRequest,
    FeedbackPromptActionRequest,
    FeedbackPromptResponse,
    FeedbackResponse,
)
from src.services.account.FeedbackPromptService import FeedbackPromptService
from src.services.account.FeedbackService import FeedbackService
from src.utils.auth_deps import CurrentUser
from src.utils.db import SessionDep

me_feedback_controller = APIRouter(tags=["Feedback"])


@me_feedback_controller.post(
    "/me/feedback", response_model=FeedbackResponse, status_code=status.HTTP_201_CREATED
)
async def send_feedback(
    payload: FeedbackCreateRequest, session: SessionDep, current_user: CurrentUser
):
    return await FeedbackService.create(session, current_user, payload)


@me_feedback_controller.get("/me/feedback", response_model=list[FeedbackResponse])
async def my_feedback(session: SessionDep, current_user: CurrentUser):
    return await FeedbackService.list_mine(session, current_user)


@me_feedback_controller.get("/me/feedback-prompt", response_model=FeedbackPromptResponse | None)
async def my_feedback_prompt(session: SessionDep, current_user: CurrentUser):
    """The Feedback Prompt to show now, or null."""
    due = await FeedbackPromptService.get_due(session, current_user)
    if due is None:
        return None
    return FeedbackPromptResponse(
        kind=due.kind,
        season_id=due.season.id if due.season is not None else None,
        season_number=due.season.number if due.season is not None else None,
        seasons_played=due.seasons_played,
    )


@me_feedback_controller.post("/me/feedback-prompt/shown", status_code=status.HTTP_204_NO_CONTENT)
async def feedback_prompt_shown(
    payload: FeedbackPromptActionRequest, session: SessionDep, current_user: CurrentUser
):
    await FeedbackPromptService.record_shown(session, current_user, payload.kind, payload.season_id)


@me_feedback_controller.post("/me/feedback-prompt/decline", status_code=status.HTTP_204_NO_CONTENT)
async def decline_feedback_prompt(
    payload: FeedbackPromptActionRequest, session: SessionDep, current_user: CurrentUser
):
    await FeedbackPromptService.decline(session, current_user, payload.kind, payload.season_id)
