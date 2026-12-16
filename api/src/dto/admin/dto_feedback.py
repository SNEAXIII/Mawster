import uuid
from datetime import datetime

from pydantic import BaseModel

from src.enums.FeedbackArea import FeedbackArea
from src.enums.FeedbackStatus import FeedbackStatus
from src.enums.FeedbackTopic import FeedbackTopic


class AdminFeedbackResponse(BaseModel):
    id: uuid.UUID
    author_login: str
    topic: FeedbackTopic
    area: FeedbackArea | None
    body: str
    rating: int | None
    status: FeedbackStatus
    season_number: int | None
    vision_import_id: uuid.UUID | None
    created_at: datetime


class PaginatedFeedback(BaseModel):
    items: list[AdminFeedbackResponse]
    total: int
    page: int
    size: int
    pages: int


class FeedbackStatusUpdate(BaseModel):
    status: FeedbackStatus


class FeedbackUnreadCount(BaseModel):
    count: int
