import uuid
from datetime import datetime

import sqlalchemy as sa
from sqlmodel import Field

from src.enums.FeedbackPromptKind import FeedbackPromptKind
from src.models.Base import FK_SEASON, FK_USER, UUIDBase


class FeedbackPrompt(UUIDBase, table=True):
    """One Feedback Prompt of one Account: per Season, or once per onboarding kind."""

    __tablename__ = "feedback_prompt"
    __table_args__ = (
        sa.UniqueConstraint("user_id", "season_id", name="uq_feedback_prompt_user_season"),
        # NULL season_ids never collide in the constraint above, so the onboarding kinds
        # need their own partial index.
        sa.Index(
            "uq_feedback_prompt_user_kind_no_season",
            "user_id",
            "kind",
            unique=True,
            postgresql_where=sa.text("season_id IS NULL"),
            sqlite_where=sa.text("season_id IS NULL"),
        ),
    )

    user_id: uuid.UUID = Field(foreign_key=FK_USER, ondelete="CASCADE")
    kind: FeedbackPromptKind
    season_id: uuid.UUID | None = Field(default=None, foreign_key=FK_SEASON, ondelete="CASCADE")
    shown_count: int = Field(default=0, ge=0)
    last_shown_at: datetime | None = Field(default=None)
    declined_at: datetime | None = Field(default=None)
    answered_at: datetime | None = Field(default=None)
