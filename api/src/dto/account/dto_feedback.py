import uuid
from datetime import datetime
from typing import Self

from pydantic import BaseModel, Field, field_validator, model_validator

from src.enums.FeedbackArea import FeedbackArea
from src.enums.FeedbackPromptKind import FeedbackPromptKind
from src.enums.FeedbackStatus import FeedbackStatus
from src.enums.FeedbackTopic import FeedbackTopic
from src.Messages.feedback_messages import (
    AREA_FORBIDDEN,
    AREA_REQUIRED,
    SEASON_FORBIDDEN,
    SEASON_REQUIRED,
)
from src.models.user.Feedback import FEEDBACK_BODY_MAX_LENGTH

TOPICS_WITH_AREA = {FeedbackTopic.BUG, FeedbackTopic.IMPROVEMENT}


class FeedbackCreateRequest(BaseModel):
    topic: FeedbackTopic
    area: FeedbackArea | None = None
    body: str = Field(min_length=1, max_length=FEEDBACK_BODY_MAX_LENGTH)
    rating: int | None = Field(default=None, ge=1, le=5)
    season_id: uuid.UUID | None = None
    vision_import_id: uuid.UUID | None = None

    @field_validator("body", mode="before")
    @classmethod
    def _strip(cls, value: object) -> object:
        return value.strip() if isinstance(value, str) else value

    @model_validator(mode="after")
    def _check_topic_fields(self) -> Self:
        if self.topic in TOPICS_WITH_AREA and self.area is None:
            raise ValueError(AREA_REQUIRED)
        if self.topic not in TOPICS_WITH_AREA and self.area is not None:
            raise ValueError(AREA_FORBIDDEN)
        if self.topic == FeedbackTopic.SEASON_END and self.season_id is None:
            raise ValueError(SEASON_REQUIRED)
        if self.topic != FeedbackTopic.SEASON_END and self.season_id is not None:
            raise ValueError(SEASON_FORBIDDEN)
        return self


class FeedbackResponse(BaseModel):
    id: uuid.UUID
    topic: FeedbackTopic
    area: FeedbackArea | None
    body: str
    rating: int | None
    status: FeedbackStatus
    season_number: int | None
    vision_import_id: uuid.UUID | None
    created_at: datetime


class FeedbackPromptResponse(BaseModel):
    kind: FeedbackPromptKind
    season_id: uuid.UUID | None = None
    season_number: int | None = None
    seasons_played: int | None = None


class FeedbackPromptActionRequest(BaseModel):
    kind: FeedbackPromptKind
    season_id: uuid.UUID | None = None
