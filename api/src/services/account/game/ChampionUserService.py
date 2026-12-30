import re
import uuid
from collections.abc import Sequence

from fastapi import HTTPException
from sqlalchemy.orm import selectinload
from sqlmodel import col, func, select, union
from starlette import status

from src.enums.AttackPreference import AttackPreference
from src.enums.ChampionRarity import ChampionRarity
from src.enums.DeletionBlocker import DeletionBlocker
from src.game_types import MAX_ASCENSION
from src.Messages.champion_user_messages import (
    CHAMPION_CANNOT_BE_ASCENDED,
    CHAMPION_NOT_FOUND,
    CHAMPION_ON_ACTIVE_DEFENSE,
    CHAMPION_USED_IN_WAR,
    GAME_ACCOUNT_NOT_FOUND,
    champion_already_max_ascension,
    champion_already_max_rank,
    champion_name_not_found,
    invalid_ascension_level,
    invalid_rarity,
    invalid_rarity_format,
)
from src.models.alliance.DefensePlan import DefenseActivePlan, DefensePlanNode
from src.models.champion.Champion import Champion
from src.models.champion.ChampionUser import ChampionUser
from src.models.user.GameAccount import GameAccount
from src.models.war.WarDefensePlacement import WarDefensePlacement
from src.models.war.WarPrefightAttacker import WarPrefightAttacker
from src.models.war.WarSynergyAttacker import WarSynergyAttacker
from src.services.alliance.defense.DefensePlanService import DefensePlanService
from src.services.alliance.UpgradeRequestService import UpgradeRequestService
from src.utils.db import SessionDep

VALID_RARITIES = {r.value for r in ChampionRarity}

# Every war column pointing at a roster entry: a new one must be listed here.
_WAR_REFERENCES = (
    WarDefensePlacement.attacker_champion_user_id,
    WarDefensePlacement.assist_champion_user_id,
    WarPrefightAttacker.champion_user_id,
    WarSynergyAttacker.champion_user_id,
    WarSynergyAttacker.target_champion_user_id,
)

_BLOCKER_MESSAGES = {
    DeletionBlocker.WAR: CHAMPION_USED_IN_WAR,
    DeletionBlocker.ACTIVE_DEFENSE: CHAMPION_ON_ACTIVE_DEFENSE,
}

_RARITY_RE = re.compile(r"^(\d+)r(\d+)$")


class ChampionUserService:
    @classmethod
    def _validate_rarity(cls, rarity: str) -> None:
        """Validate that the rarity value is one of the allowed values."""
        if rarity not in VALID_RARITIES:
            raise HTTPException(
                status.HTTP_400_BAD_REQUEST,
                invalid_rarity(rarity, ", ".join(sorted(VALID_RARITIES))),
            )

    @classmethod
    def _parse_rarity(cls, rarity: str) -> tuple[int, int]:
        """Parse a rarity code like '7r5' into (stars=7, rank=5).

        Also validates that the code is allowed.
        """
        cls._validate_rarity(rarity)
        m = _RARITY_RE.match(rarity)
        # regex always matches for valid rarities, but guard anyway
        if m is None:
            raise HTTPException(status.HTTP_400_BAD_REQUEST, invalid_rarity_format(rarity))
        return int(m.group(1)), int(m.group(2))

    @classmethod
    def _validate_ascension(cls, ascension: int, champion: Champion) -> int:
        """Validate and potentially coerce ascension level.

        - If the champion is not ascendable, force ascension to 0.
        - If ascension is outside 0..MAX_ASCENSION, raise 400.
        """
        if not 0 <= ascension <= MAX_ASCENSION:
            raise HTTPException(status.HTTP_400_BAD_REQUEST, invalid_ascension_level(ascension))
        if not champion.is_ascendable:
            return 0
        return ascension

    @classmethod
    async def _upsert(
        cls,
        session: SessionDep,
        game_account_id: uuid.UUID,
        champion_id: uuid.UUID,
        stars: int,
        **fields: int | bool | AttackPreference,
    ) -> ChampionUser:
        """One entry per champion and star level: update it if present, else add it. No commit."""
        existing = await session.exec(
            select(ChampionUser).where(
                ChampionUser.game_account_id == game_account_id,
                ChampionUser.champion_id == champion_id,
                ChampionUser.stars == stars,
            )
        )
        return cls._merge(session, existing.first(), game_account_id, champion_id, stars, **fields)

    @staticmethod
    def _merge(
        session: SessionDep,
        entry: ChampionUser | None,
        game_account_id: uuid.UUID,
        champion_id: uuid.UUID,
        stars: int,
        **fields: int | bool | AttackPreference,
    ) -> ChampionUser:
        if entry is None:
            entry = ChampionUser(
                game_account_id=game_account_id, champion_id=champion_id, stars=stars, **fields
            )
        else:
            for name, value in fields.items():
                setattr(entry, name, value)
        session.add(entry)
        return entry

    @classmethod
    async def create_champion_user(
        cls,
        session: SessionDep,
        game_account_id: uuid.UUID,
        champion_id: uuid.UUID,
        rarity: str,
        signature: int = 0,
        attack_preference: AttackPreference = AttackPreference.NEUTRAL,
        ascension: int = 0,
    ) -> ChampionUser:
        stars, rank = cls._parse_rarity(rarity)
        if await session.get(GameAccount, game_account_id) is None:
            raise HTTPException(status.HTTP_404_NOT_FOUND, GAME_ACCOUNT_NOT_FOUND)
        champion = await session.get(Champion, champion_id)
        if champion is None:
            raise HTTPException(status.HTTP_404_NOT_FOUND, CHAMPION_NOT_FOUND)

        champion_user = await cls._upsert(
            session,
            game_account_id,
            champion_id,
            stars,
            rank=rank,
            signature=signature,
            attack_preference=attack_preference,
            ascension=cls._validate_ascension(ascension, champion),
        )
        await session.commit()
        await session.refresh(champion_user)
        await UpgradeRequestService.auto_complete_for_champion_user(session, champion_user)
        return champion_user

    @classmethod
    async def bulk_add_champions(
        cls,
        session: SessionDep,
        game_account_id: uuid.UUID,
        champions: list[dict],
    ) -> list[ChampionUser]:
        """Add multiple champions to a roster with dedup logic.

        - If a champion+rarity appears multiple times in the request, only the first occurrence is used.
        - If a champion+rarity already exists in DB, update the signature.
        """
        if await session.get(GameAccount, game_account_id) is None:
            raise HTTPException(status.HTTP_404_NOT_FOUND, GAME_ACCOUNT_NOT_FOUND)

        names = {entry["champion_name"].lower() for entry in champions}
        by_name = {
            c.name.lower(): c
            for c in (
                await session.exec(select(Champion).where(func.lower(Champion.name).in_(names)))
            ).all()
        }
        roster: dict[tuple[uuid.UUID, int], ChampionUser] = {}
        for row in (
            await session.exec(
                select(ChampionUser).where(ChampionUser.game_account_id == game_account_id)
            )
        ).all():
            roster.setdefault((row.champion_id, row.stars), row)

        results = []
        seen = set()  # (champion_name_lower, stars) tuples already processed

        for entry in champions:
            champion_name = entry["champion_name"]
            rarity = entry["rarity"]
            signature = entry.get("signature", 0)

            stars, rank = cls._parse_rarity(rarity)

            # Dedup within same request: skip duplicates (unique per champion+stars)
            key = (champion_name.lower(), stars)
            if key in seen:
                continue
            seen.add(key)

            champion = by_name.get(champion_name.lower())
            if champion is None:
                raise HTTPException(
                    status.HTTP_404_NOT_FOUND, champion_name_not_found(champion_name)
                )

            key = (champion.id, stars)
            roster[key] = cls._merge(
                session,
                roster.get(key),
                game_account_id,
                champion.id,
                stars,
                rank=rank,
                signature=signature,
                attack_preference=entry.get("attack_preference", AttackPreference.NEUTRAL),
                ascension=cls._validate_ascension(entry.get("ascension", 0), champion),
            )
            results.append(roster[key])

        await session.commit()
        ids = [r.id for r in results]
        await UpgradeRequestService.auto_complete_for_champion_users(session, ids)

        loaded = await session.exec(
            select(ChampionUser)
            .where(col(ChampionUser.id).in_(ids))
            .options(selectinload(ChampionUser.champion))  # type: ignore[arg-type]
        )
        by_id = {cu.id: cu for cu in loaded.all()}
        return [by_id[i] for i in ids]

    @classmethod
    async def get_roster_by_game_account(
        cls, session: SessionDep, game_account_id: uuid.UUID
    ) -> list[ChampionUser]:
        sql = (
            select(ChampionUser)
            .where(ChampionUser.game_account_id == game_account_id)
            .options(selectinload(ChampionUser.champion))  # type: ignore[arg-type]
        )
        result = await session.exec(sql)
        return list(result.all())

    @classmethod
    async def get_champion_user(
        cls, session: SessionDep, champion_user_id: uuid.UUID
    ) -> ChampionUser | None:
        return await session.get(ChampionUser, champion_user_id)

    @classmethod
    async def update_champion_user(
        cls,
        session: SessionDep,
        champion_user: ChampionUser,
        rarity: str,
        signature: int = 0,
    ) -> ChampionUser:
        stars, rank = cls._parse_rarity(rarity)
        champion_user.stars = stars
        champion_user.rank = rank
        champion_user.signature = signature
        session.add(champion_user)
        await session.commit()
        await session.refresh(champion_user)
        await UpgradeRequestService.auto_complete_for_champion_user(session, champion_user)
        return champion_user

    @staticmethod
    async def deletion_blockers(
        session: SessionDep, champion_user_ids: Sequence[uuid.UUID]
    ) -> dict[uuid.UUID, DeletionBlocker]:
        """What locks each of these roster entries; a deletable one is absent.

        A war, running or ended, outranks the active defense: its lock never lifts.
        """
        if not champion_user_ids:
            return {}
        in_war = union(
            *(select(ref).where(col(ref).in_(champion_user_ids)) for ref in _WAR_REFERENCES)
        )
        on_defense = (
            select(DefensePlanNode.champion_user_id)
            .join(DefenseActivePlan, col(DefenseActivePlan.plan_id) == DefensePlanNode.plan_id)
            .where(col(DefensePlanNode.champion_user_id).in_(champion_user_ids))
        )
        blockers: dict[uuid.UUID, DeletionBlocker] = {}
        for blocker, used in (
            (DeletionBlocker.ACTIVE_DEFENSE, on_defense),
            (DeletionBlocker.WAR, in_war),
        ):
            rows = await session.exec(select(ChampionUser.id).where(col(ChampionUser.id).in_(used)))
            blockers.update(dict.fromkeys(rows.all(), blocker))
        return blockers

    @classmethod
    async def delete_champion_user(cls, session: SessionDep, champion_user: ChampionUser) -> None:
        """Delete a roster entry. Raises 409 while a war or an active defense uses it."""
        blocker = (await cls.deletion_blockers(session, [champion_user.id])).get(champion_user.id)
        if blocker is not None:
            raise HTTPException(status.HTTP_409_CONFLICT, _BLOCKER_MESSAGES[blocker])
        await DefensePlanService.release_champion_users(session, [champion_user.id])
        await session.delete(champion_user)
        await session.commit()

    @classmethod
    async def upgrade_champion_rank(
        cls, session: SessionDep, champion_user: ChampionUser
    ) -> ChampionUser:
        """Promote a champion to the next rank (e.g. 7r2 → 7r3).

        Raises 400 if the champion is already at the maximum rank for its star level.
        """
        current_rarity = champion_user.rarity  # e.g. "7r2"
        stars, rank = cls._parse_rarity(current_rarity)

        # Build the next rarity string
        next_rank = rank + 1
        next_rarity = f"{stars}r{next_rank}"

        if next_rarity not in VALID_RARITIES:
            raise HTTPException(
                status.HTTP_400_BAD_REQUEST, champion_already_max_rank(current_rarity)
            )

        champion_user.rank = next_rank
        session.add(champion_user)
        await session.commit()
        await session.refresh(champion_user)
        await UpgradeRequestService.auto_complete_for_champion_user(session, champion_user)
        return champion_user

    @classmethod
    async def ascend_champion(
        cls, session: SessionDep, champion_user: ChampionUser
    ) -> ChampionUser:
        """Ascend a champion to the next ascension level, up to MAX_ASCENSION.

        Raises 400 if the champion is not ascendable or already at max ascension.
        """
        # Eagerly load champion if not already loaded
        champion = await session.get(Champion, champion_user.champion_id)
        if champion is None:
            raise HTTPException(status.HTTP_404_NOT_FOUND, CHAMPION_NOT_FOUND)

        if not champion.is_ascendable:
            raise HTTPException(status.HTTP_400_BAD_REQUEST, CHAMPION_CANNOT_BE_ASCENDED)

        if champion_user.ascension >= MAX_ASCENSION:
            raise HTTPException(
                status.HTTP_400_BAD_REQUEST, champion_already_max_ascension(champion_user.ascension)
            )

        champion_user.ascension += 1
        session.add(champion_user)
        await session.commit()
        await session.refresh(champion_user)
        return champion_user
