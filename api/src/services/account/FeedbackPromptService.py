import uuid
from dataclasses import dataclass
from datetime import datetime, timedelta

from sqlmodel import col, func, select

from src.enums.FeedbackPromptKind import FeedbackPromptKind
from src.enums.SeasonStatus import SeasonStatus
from src.Messages.feedback_messages import FEEDBACK_PROMPT_NOT_DUE
from src.models.Base import as_utc, utcnow
from src.models.user.FeedbackPrompt import FeedbackPrompt
from src.models.user.GameAccount import GameAccount
from src.models.user.User import User
from src.models.war.Season import Season
from src.services._fought_seasons import fought_season_ids
from src.utils.db import SessionDep

MAX_SHOWS = 3
SHOW_GAP = timedelta(hours=24)
# Arrival is asked about in the Account's first week, being stuck in its second: an older
# Account has nothing left to say about getting started.
ONBOARDING_WEEK = timedelta(days=7)
SEASON_STOP_STREAK = 3


@dataclass(frozen=True)
class DuePrompt:
    kind: FeedbackPromptKind
    season: Season | None = None
    seasons_played: int | None = None


def _is_closed(row: FeedbackPrompt | None) -> bool:
    return row is not None and (row.answered_at is not None or row.declined_at is not None)


class FeedbackPromptService:
    @classmethod
    async def get_due(cls, session: SessionDep, user: User) -> DuePrompt | None:
        """The prompt to display now, if any: at most one a day, Season ones first."""
        now = utcnow()
        rows = await cls._rows(session, user.id)
        if any(r.last_shown_at and as_utc(r.last_shown_at) > now - SHOW_GAP for r in rows):
            return None
        for candidate in (
            await cls._season_candidate(session, user, rows),
            await cls._onboarding_candidate(session, user, rows, now),
        ):
            if candidate is None:
                continue
            row = cls._find(rows, candidate.kind, candidate.season)
            if row is None or row.shown_count < MAX_SHOWS:
                return candidate
        return None

    @classmethod
    async def get_answerable(
        cls,
        session: SessionDep,
        user: User,
        kind: FeedbackPromptKind,
        season_id: uuid.UUID | None,
    ) -> DuePrompt:
        """The open prompt matching `kind` and `season_id`, display limits aside: 409 otherwise."""
        rows = await cls._rows(session, user.id)
        if kind == FeedbackPromptKind.SEASON_END:
            candidate = await cls._season_candidate(session, user, rows)
        else:
            candidate = await cls._onboarding_candidate(session, user, rows, utcnow())
        if candidate is None or candidate.kind != kind or cls._season_id(candidate) != season_id:
            raise FEEDBACK_PROMPT_NOT_DUE
        return candidate

    @classmethod
    async def get_answerable_onboarding(cls, session: SessionDep, user: User) -> FeedbackPromptKind:
        rows = await cls._rows(session, user.id)
        candidate = await cls._onboarding_candidate(session, user, rows, utcnow())
        if candidate is None:
            raise FEEDBACK_PROMPT_NOT_DUE
        return candidate.kind

    @classmethod
    async def record_shown(cls, session: SessionDep, user: User, kind, season_id) -> None:
        due = await cls.get_due(session, user)
        if due is None or due.kind != kind or cls._season_id(due) != season_id:
            raise FEEDBACK_PROMPT_NOT_DUE
        row = await cls._upsert(session, user.id, kind, season_id)
        row.shown_count += 1
        row.last_shown_at = utcnow()
        await session.commit()

    @classmethod
    async def decline(cls, session: SessionDep, user: User, kind, season_id) -> None:
        await cls.get_answerable(session, user, kind, season_id)
        row = await cls._upsert(session, user.id, kind, season_id)
        row.declined_at = utcnow()
        await session.commit()

    @classmethod
    async def mark_answered(
        cls,
        session: SessionDep,
        user_id: uuid.UUID,
        kind: FeedbackPromptKind,
        season_id: uuid.UUID | None,
    ) -> None:
        """Close the prompt as answered. The caller commits."""
        row = await cls._upsert(session, user_id, kind, season_id)
        row.answered_at = row.answered_at or utcnow()

    @classmethod
    async def _season_candidate(
        cls, session: SessionDep, user: User, rows: list[FeedbackPrompt]
    ) -> DuePrompt | None:
        latest = (
            await session.exec(
                select(Season)
                .where(Season.status == SeasonStatus.ENDED)
                .order_by(col(Season.number).desc())
                .limit(1)
            )
        ).first()
        if latest is None:
            return None
        fought = fought_season_ids(select(GameAccount.id).where(GameAccount.user_id == user.id))
        played = (
            await session.exec(
                select(Season.id, Season.number)
                .join(fought, fought.c.id == Season.id)
                .where(Season.status == SeasonStatus.ENDED)
            )
        ).all()
        if latest.id not in {season_id for season_id, _ in played}:
            return None
        if _is_closed(cls._find(rows, FeedbackPromptKind.SEASON_END, latest)):
            return None
        if await cls._declined_streak(session, rows, latest.number):
            return None
        return DuePrompt(FeedbackPromptKind.SEASON_END, latest, len(played))

    @classmethod
    async def _declined_streak(
        cls, session: SessionDep, rows: list[FeedbackPrompt], before_number: int
    ) -> bool:
        season_rows = {r.season_id: r for r in rows if r.season_id is not None}
        if len(season_rows) < SEASON_STOP_STREAK:
            return False
        numbers = (
            await session.exec(
                select(Season.id, Season.number).where(col(Season.id).in_(season_rows.keys()))
            )
        ).all()
        previous = sorted(
            ((number, season_id) for season_id, number in numbers if number < before_number),
            reverse=True,
        )[:SEASON_STOP_STREAK]
        return len(previous) == SEASON_STOP_STREAK and all(
            season_rows[season_id].answered_at is None for _, season_id in previous
        )

    @classmethod
    async def _onboarding_candidate(
        cls, session: SessionDep, user: User, rows: list[FeedbackPrompt], now: datetime
    ) -> DuePrompt | None:
        age = now - as_utc(user.created_at)
        if age >= 2 * ONBOARDING_WEEK:
            return None
        in_alliance = (
            await session.exec(
                select(func.count())
                .select_from(GameAccount)
                .where(
                    GameAccount.user_id == user.id,
                    col(GameAccount.deleted_at).is_(None),
                    col(GameAccount.alliance_id).is_not(None),
                )
            )
        ).one() > 0
        if age < ONBOARDING_WEEK and in_alliance:
            kind = FeedbackPromptKind.ONBOARDING_ARRIVED
        elif age >= ONBOARDING_WEEK and not in_alliance:
            kind = FeedbackPromptKind.ONBOARDING_STUCK
        else:
            return None
        if _is_closed(cls._find(rows, kind, None)):
            return None
        return DuePrompt(kind)

    @staticmethod
    async def _rows(session: SessionDep, user_id: uuid.UUID) -> list[FeedbackPrompt]:
        result = await session.exec(select(FeedbackPrompt).where(FeedbackPrompt.user_id == user_id))
        return list(result.all())

    @staticmethod
    def _find(rows, kind: FeedbackPromptKind, season: Season | None) -> FeedbackPrompt | None:
        season_id = season.id if season is not None else None
        return next((r for r in rows if r.kind == kind and r.season_id == season_id), None)

    @staticmethod
    def _season_id(prompt: DuePrompt) -> uuid.UUID | None:
        return prompt.season.id if prompt.season is not None else None

    @staticmethod
    async def _upsert(
        session: SessionDep,
        user_id: uuid.UUID,
        kind: FeedbackPromptKind,
        season_id: uuid.UUID | None,
    ) -> FeedbackPrompt:
        row = (
            await session.exec(
                select(FeedbackPrompt).where(
                    FeedbackPrompt.user_id == user_id,
                    FeedbackPrompt.kind == kind,
                    col(FeedbackPrompt.season_id).is_(None)
                    if season_id is None
                    else FeedbackPrompt.season_id == season_id,
                )
            )
        ).first()
        if row is None:
            row = FeedbackPrompt(user_id=user_id, kind=kind, season_id=season_id)
            session.add(row)
        return row
