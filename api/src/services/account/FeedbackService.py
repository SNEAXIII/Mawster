from datetime import timedelta

from sqlalchemy.orm import selectinload
from sqlmodel import col, func, select

from src.dto.account.dto_feedback import FeedbackCreateRequest, FeedbackResponse
from src.enums.FeedbackPromptKind import FeedbackPromptKind
from src.enums.FeedbackTopic import FeedbackTopic
from src.Messages.feedback_messages import (
    FEEDBACK_DAILY_LIMIT,
    FEEDBACK_MUTED,
    VISION_IMPORT_NOT_FOUND,
)
from src.models.Base import utcnow
from src.models.user.Feedback import Feedback
from src.models.user.GameAccount import GameAccount
from src.models.user.User import User
from src.models.vision.VisionImport import VisionImport
from src.services.account.FeedbackPromptService import FeedbackPromptService
from src.services.admin.ModerationService import ModerationService
from src.services.admin.SeasonService import SeasonService
from src.utils.db import SessionDep

DAILY_LIMIT = 3


def to_response(feedback: Feedback) -> FeedbackResponse:
    return FeedbackResponse(
        id=feedback.id,
        topic=feedback.topic,
        area=feedback.area,
        body=feedback.body,
        rating_ergonomics=feedback.rating_ergonomics,
        rating_speed=feedback.rating_speed,
        rating_usefulness=feedback.rating_usefulness,
        status=feedback.status,
        season_number=feedback.season.number if feedback.season is not None else None,
        vision_import_id=feedback.vision_import_id,
        created_at=feedback.created_at,
    )


class FeedbackService:
    @classmethod
    async def create(
        cls, session: SessionDep, user: User, payload: FeedbackCreateRequest
    ) -> FeedbackResponse:
        if await ModerationService.is_user_muted(session, user.id):
            raise FEEDBACK_MUTED
        sent_today = (
            await session.exec(
                select(func.count())
                .select_from(Feedback)
                .where(
                    Feedback.user_id == user.id,
                    Feedback.created_at > utcnow() - timedelta(hours=24),
                )
            )
        ).one()
        if sent_today >= DAILY_LIMIT:
            raise FEEDBACK_DAILY_LIMIT
        if payload.vision_import_id is not None:
            await cls._assert_owns_import(session, user, payload)

        answered = await cls._prompt_answered(session, user, payload)
        feedback = Feedback(user_id=user.id, **payload.model_dump())
        session.add(feedback)
        if answered is not None:
            await FeedbackPromptService.mark_answered(session, user.id, *answered)
        await session.commit()
        return await cls._get(session, feedback)

    @classmethod
    async def list_mine(cls, session: SessionDep, user: User) -> list[FeedbackResponse]:
        result = await session.exec(
            select(Feedback)
            .where(Feedback.user_id == user.id)
            .options(selectinload(Feedback.season))  # type: ignore[arg-type]
            .order_by(col(Feedback.created_at).desc(), col(Feedback.id).desc())
        )
        return [to_response(feedback) for feedback in result.all()]

    @staticmethod
    async def _prompt_answered(session: SessionDep, user: User, payload: FeedbackCreateRequest):
        """The (kind, season_id) of the Feedback Prompt this Feedback closes, if any."""
        if payload.topic == FeedbackTopic.SEASON_END:
            await FeedbackPromptService.get_answerable(
                session, user, FeedbackPromptKind.SEASON_END, payload.season_id
            )
            return FeedbackPromptKind.SEASON_END, payload.season_id
        if payload.topic == FeedbackTopic.ONBOARDING:
            return await FeedbackPromptService.get_answerable_onboarding(session, user), None
        # Spontaneous Feedback during a Season spares the Account that Season's prompt.
        active = await SeasonService.get_active_season(session)
        return (FeedbackPromptKind.SEASON_END, active.id) if active is not None else None

    @staticmethod
    async def _assert_owns_import(
        session: SessionDep, user: User, payload: FeedbackCreateRequest
    ) -> None:
        owned = (
            await session.exec(
                select(VisionImport.id)
                .join(GameAccount, col(GameAccount.id) == VisionImport.game_account_id)
                .where(
                    VisionImport.id == payload.vision_import_id,
                    GameAccount.user_id == user.id,
                )
            )
        ).first()
        if owned is None:
            raise VISION_IMPORT_NOT_FOUND

    @staticmethod
    async def _get(session: SessionDep, feedback: Feedback) -> FeedbackResponse:
        result = await session.exec(
            select(Feedback)
            .where(Feedback.id == feedback.id)
            .options(selectinload(Feedback.season))  # type: ignore[arg-type]
        )
        return to_response(result.one())
