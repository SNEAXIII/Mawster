import uuid
from typing import TYPE_CHECKING

import sqlalchemy as sa
from sqlmodel import Field, Relationship

from src.enums.FeedbackArea import FeedbackArea
from src.enums.FeedbackStatus import FeedbackStatus
from src.enums.FeedbackTopic import FeedbackTopic
from src.models.Base import FK_SEASON, FK_USER, FK_VISION_IMPORT, TimestampMixin, UUIDBase

if TYPE_CHECKING:
    from src.models.user.User import User
    from src.models.war.Season import Season

FEEDBACK_BODY_MAX_LENGTH = 2000


class Feedback(UUIDBase, TimestampMixin, table=True):
    __tablename__ = "feedback"
    __table_args__ = (sa.Index("ix_feedback_user_id_created_at", "user_id", "created_at"),)

    user_id: uuid.UUID = Field(foreign_key=FK_USER, ondelete="CASCADE")
    topic: FeedbackTopic
    area: FeedbackArea | None = Field(default=None)
    # Optional only on a Feedback Prompt, where the criteria ratings can stand alone.
    body: str | None = Field(default=None, sa_column=sa.Column(sa.Text, nullable=True))
    rating_ergonomics: int | None = Field(default=None, ge=1, le=5)
    rating_speed: int | None = Field(default=None, ge=1, le=5)
    rating_usefulness: int | None = Field(default=None, ge=1, le=5)
    status: FeedbackStatus = Field(default=FeedbackStatus.SENT)
    season_id: uuid.UUID | None = Field(default=None, foreign_key=FK_SEASON, ondelete="SET NULL")
    vision_import_id: uuid.UUID | None = Field(
        default=None, foreign_key=FK_VISION_IMPORT, ondelete="SET NULL"
    )

    # Relations
    user: "User" = Relationship()
    season: "Season" = Relationship()
