import uuid
from datetime import datetime

from pydantic import BaseModel

from src.dto.account.dto_feedback import FeedbackRatings
from src.enums.FeedbackArea import FeedbackArea
from src.enums.FeedbackStatus import FeedbackStatus
from src.enums.FeedbackTopic import FeedbackTopic


class AdminFeedbackResponse(FeedbackRatings):
    id: uuid.UUID
    author_login: str
    topic: FeedbackTopic
    area: FeedbackArea | None
    body: str | None
    status: FeedbackStatus
    season_number: int | None
    vision_import_id: uuid.UUID | None
    created_at: datetime


class FeedbackRatingAverages(BaseModel):
    """Each criterion's mean over the filtered Feedback that rate it; None when none does."""

    ergonomics: float | None
    speed: float | None
    usefulness: float | None


class PaginatedFeedback(BaseModel):
    items: list[AdminFeedbackResponse]
    averages: FeedbackRatingAverages
    total: int
    page: int
    size: int
    pages: int


class FeedbackStatusUpdate(BaseModel):
    status: FeedbackStatus


class FeedbackUnreadCount(BaseModel):
    count: int
