import uuid

from sqlalchemy.orm import selectinload
from sqlalchemy.sql.expression import Select
from sqlmodel import col, select, tuple_

from src.enums.AttackPreference import AttackPreference
from src.models.champion.Champion import Champion
from src.models.champion.ChampionUser import ChampionUser
from src.models.user.GameAccount import GameAccount
from src.utils.db import SessionDep
from src.utils.search import matches_search


class AllianceRosterService:
    @classmethod
    # Refactor candidate: one branch per optional filter (13 complexity). A small
    # filter->clause mapping would flatten it.
    def _apply_filters(
        cls,
        stmt: Select,
        *,
        alliance_id: uuid.UUID,
        name: str | None,
        champion_class: str | None,
        ranks: list[str] | None,
        ascensions: list[int] | None,
        preferred_attacker: bool,
        alliance_group: int | None,
        no_group: bool,
        min_signature: int | None,
        max_signature: int | None,
        saga_attacker_ids: set[uuid.UUID] | None,
        saga_defender_ids: set[uuid.UUID] | None,
    ) -> Select:
        """Apply the champion-search filters at the instance level."""
        stmt = (
            stmt.join(GameAccount, col(ChampionUser.game_account_id) == GameAccount.id)
            .join(Champion, col(ChampionUser.champion_id) == Champion.id)
            .where(col(GameAccount.alliance_id) == alliance_id)
        )

        if (
            name
            and (match := matches_search(name, col(Champion.name), col(Champion.alias))) is not None
        ):
            stmt = stmt.where(match)
        if champion_class:
            stmt = stmt.where(col(Champion.champion_class) == champion_class)
        if ranks:
            pairs = [
                (int(s), int(r))
                for s, _, r in (code.partition("r") for code in ranks)
                if s.isdigit() and r.isdigit()
            ]
            if pairs:
                stmt = stmt.where(tuple_(ChampionUser.stars, ChampionUser.rank).in_(pairs))
        if ascensions:
            stmt = stmt.where(col(ChampionUser.ascension).in_(ascensions))
        if preferred_attacker:
            stmt = stmt.where(col(ChampionUser.attack_preference) == AttackPreference.PREFERRED)
        if no_group:
            stmt = stmt.where(col(GameAccount.alliance_group).is_(None))
        elif alliance_group is not None:
            stmt = stmt.where(col(GameAccount.alliance_group) == alliance_group)
        stmt = cls._apply_signature_range(stmt, min_signature, max_signature)
        if saga_attacker_ids is not None:
            stmt = stmt.where(col(ChampionUser.champion_id).in_(saga_attacker_ids))
        if saga_defender_ids is not None:
            stmt = stmt.where(col(ChampionUser.champion_id).in_(saga_defender_ids))
        return stmt

    @staticmethod
    def _apply_signature_range(
        stmt: Select, min_signature: int | None, max_signature: int | None
    ) -> Select:
        if min_signature is not None:
            stmt = stmt.where(col(ChampionUser.signature) >= min_signature)
        if max_signature is not None:
            stmt = stmt.where(col(ChampionUser.signature) <= max_signature)
        return stmt

    @classmethod
    async def get_alliance_roster(
        cls,
        session: SessionDep,
        alliance_id: uuid.UUID,
        *,
        name: str | None = None,
        champion_class: str | None = None,
        ranks: list[str] | None = None,
        ascensions: list[int] | None = None,
        preferred_attacker: bool = False,
        alliance_group: int | None = None,
        no_group: bool = False,
        min_signature: int | None = None,
        max_signature: int | None = None,
        saga_attacker_ids: set[uuid.UUID] | None = None,
        saga_defender_ids: set[uuid.UUID] | None = None,
        distinct_champion_limit: int | None = None,
    ) -> list[ChampionUser]:
        """Return alliance-wide champion entries, optionally filtered.

        Filters apply at the instance level (only matching instances are returned).
        When `distinct_champion_limit` is set, the result is capped to that many
        distinct champions — the first N alphabetically by name — with every
        matching instance of those champions.
        """
        filter_kwargs = {
            "alliance_id": alliance_id,
            "name": name,
            "champion_class": champion_class,
            "ranks": ranks,
            "ascensions": ascensions,
            "preferred_attacker": preferred_attacker,
            "alliance_group": alliance_group,
            "no_group": no_group,
            "min_signature": min_signature,
            "max_signature": max_signature,
            "saga_attacker_ids": saga_attacker_ids,
            "saga_defender_ids": saga_defender_ids,
        }

        stmt = cls._apply_filters(select(ChampionUser), **filter_kwargs)

        if distinct_champion_limit is not None:
            distinct_ids = cls._apply_filters(select(ChampionUser.champion_id), **filter_kwargs)
            distinct_ids = (
                distinct_ids.group_by(col(ChampionUser.champion_id), Champion.name)
                .order_by(Champion.name)
                .limit(distinct_champion_limit)
            )
            # The capped select sits in a derived table, the portable spelling of a LIMIT
            # inside an IN (...) subquery.
            capped = distinct_ids.subquery()
            stmt = stmt.where(col(ChampionUser.champion_id).in_(select(capped.c.champion_id)))

        stmt = stmt.options(
            selectinload(ChampionUser.champion),  # type: ignore[arg-type]
            selectinload(ChampionUser.game_account),  # type: ignore[arg-type]
        ).order_by(Champion.name)

        result = await session.exec(stmt)
        return result.all()
