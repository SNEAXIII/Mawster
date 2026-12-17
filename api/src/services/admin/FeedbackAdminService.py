import math
import uuid

from sqlalchemy.orm import selectinload
from sqlmodel import col, func, select

from src.dto.admin.dto_feedback import (
    AdminFeedbackResponse,
    FeedbackRatingAverages,
    PaginatedFeedback,
)
from src.enums.FeedbackArea import FeedbackArea
from src.enums.FeedbackStatus import FeedbackStatus
from src.enums.FeedbackTopic import FeedbackTopic
from src.Messages.feedback_messages import FEEDBACK_NOT_FOUND
from src.models.user.Feedback import Feedback
from src.utils.db import SessionDep


def _to_response(feedback: Feedback) -> AdminFeedbackResponse:
    return AdminFeedbackResponse(
        id=feedback.id,
        author_login=feedback.user.login,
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


def _round(average) -> float | None:
    return round(float(average), 1) if average is not None else None


class FeedbackAdminService:
    @classmethod
    async def list_feedback(
        cls,
        session: SessionDep,
        *,
        topic: FeedbackTopic | None,
        area: FeedbackArea | None,
        season_id: uuid.UUID | None,
        status: FeedbackStatus | None,
        page: int,
        size: int,
    ) -> PaginatedFeedback:
        conditions = [
            column == value
            for column, value in (
                (Feedback.topic, topic),
                (Feedback.area, area),
                (Feedback.season_id, season_id),
                (Feedback.status, status),
            )
            if value is not None
        ]
        total, ergonomics, speed, usefulness = (
            await session.exec(
                select(
                    func.count(),
                    func.avg(Feedback.rating_ergonomics),
                    func.avg(Feedback.rating_speed),
                    func.avg(Feedback.rating_usefulness),
                )
                .select_from(Feedback)
                .where(*conditions)
            )
        ).one()
        result = await session.exec(
            select(Feedback)
            .where(*conditions)
            .options(
                selectinload(Feedback.user),  # type: ignore[arg-type]
                selectinload(Feedback.season),  # type: ignore[arg-type]
            )
            .order_by(col(Feedback.created_at).desc(), col(Feedback.id).desc())
            .offset((page - 1) * size)
            .limit(size)
        )
        return PaginatedFeedback(
            items=[_to_response(feedback) for feedback in result.all()],
            averages=FeedbackRatingAverages(
                ergonomics=_round(ergonomics), speed=_round(speed), usefulness=_round(usefulness)
            ),
            total=total,
            page=page,
            size=size,
            pages=max(1, math.ceil(total / size)),
        )

    @classmethod
    async def set_status(
        cls, session: SessionDep, feedback_id: uuid.UUID, status: FeedbackStatus
    ) -> None:
        feedback = await session.get(Feedback, feedback_id)
        if feedback is None:
            raise FEEDBACK_NOT_FOUND
        feedback.status = status
        await session.commit()

    @classmethod
    async def count_unread(cls, session: SessionDep) -> int:
        return (
            await session.exec(
                select(func.count())
                .select_from(Feedback)
                .where(Feedback.status == FeedbackStatus.SENT)
            )
        ).one()
