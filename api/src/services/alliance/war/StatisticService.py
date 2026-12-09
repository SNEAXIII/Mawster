import uuid

from fastapi import HTTPException
from sqlalchemy import Float, Integer, and_, case, cast, func, union
from sqlmodel import col, select
from starlette import status

from src.dto.alliance.war.dto_statistic import (
    ChampionUsageResponse,
    PlayerSeasonStatsResponse,
    SeasonWarStatsResponse,
    WarBattlegroupDeaths,
)
from src.enums.WarStatus import WarStatus
from src.Messages.alliance_messages import ALLIANCE_NOT_FOUND
from src.models import ChampionUser, GameAccount, User, War, WarDefensePlacement
from src.models.alliance.Alliance import Alliance
from src.services.alliance.AllianceService import AllianceService
from src.services.alliance.war._champion_usage import champion_usage_statement
from src.services.alliance.war._stat_expressions import (
    boss_case,
    is_assisted,
    is_normal,
    miniboss_case,
    ratio_percent,
    total_assist_kos,
    total_fights,
    total_kos,
    total_not_fought,
    total_weighted_fights,
)
from src.services.SeasonService import SeasonService
from src.utils.db import SessionDep


class StatisticService:
    @staticmethod
    async def _resolve_season_id(
        session: SessionDep, season_id: uuid.UUID | None
    ) -> uuid.UUID | None:
        """Explicit season when the caller picked one, else the display season."""
        if season_id is not None:
            return season_id
        display_season = await SeasonService.get_display_season(session)
        return None if display_season is None else display_season.id

    @classmethod
    async def get_display_season_statistics(
        cls,
        session: SessionDep,
        current_user: User,
        alliance_id: uuid.UUID,
        season_id: uuid.UUID | None = None,
        war_id: uuid.UUID | None = None,
    ) -> list[PlayerSeasonStatsResponse]:
        alliance = await session.get(Alliance, alliance_id)
        if alliance is None:
            raise HTTPException(status.HTTP_404_NOT_FOUND, ALLIANCE_NOT_FOUND)
        if not await AllianceService.is_visitor(session, current_user.id, alliance_id):
            raise HTTPException(status.HTTP_404_NOT_FOUND, ALLIANCE_NOT_FOUND)

        target_season_id = await cls._resolve_season_id(session, season_id)
        if target_season_id is None:
            return []

        # Every subquery below is scoped to the same set of wars. When war_id is
        # given the whole page (table + chart) narrows down to that single war.
        war_scope = [
            War.season_id == target_season_id,
            War.alliance_id == alliance_id,
            War.status == WarStatus.ENDED,
        ]
        if war_id is not None:
            war_scope.append(War.id == war_id)

        assist_sq = (
            select(
                col(ChampionUser.game_account_id).label("game_account_id"),
                func.count(col(WarDefensePlacement.id)).label("total_assists"),
                cast(func.count(col(WarDefensePlacement.id)) * 0.5, Float).label("assist_fights"),
                cast(total_assist_kos, Integer).label("assist_kos"),
                cast(total_fights, Float).label("assist_normal_fights"),
            )
            .join(
                WarDefensePlacement,
                col(WarDefensePlacement.assist_champion_user_id) == ChampionUser.id,
            )
            .join(War, col(WarDefensePlacement.war_id) == War.id)
            .where(*war_scope)
            .group_by(col(ChampionUser.game_account_id))
            .subquery()
        )

        attacker_sq = (
            select(
                col(GameAccount.id).label("game_account_id"),
                cast(total_kos, Integer).label("total_kos"),
                cast(total_fights, Float).label("attack_fights"),
                cast(total_weighted_fights, Float).label("attack_weighted_fights"),
                cast(func.sum(miniboss_case), Integer).label("total_miniboss"),
                cast(func.sum(boss_case), Integer).label("total_boss"),
                cast(total_not_fought, Integer).label("total_not_fought"),
                cast(func.sum(case((and_(is_normal, is_assisted), 1), else_=0)), Integer).label(
                    "total_times_helped"
                ),
            )
            .join(ChampionUser, ChampionUser.game_account_id == GameAccount.id)
            .join(
                WarDefensePlacement,
                WarDefensePlacement.attacker_champion_user_id == ChampionUser.id,
            )
            .join(War, WarDefensePlacement.war_id == War.id)
            .where(*war_scope)
            .group_by(GameAccount.id)
            .subquery()
        )

        # Distinct (game_account_id, war_id) pairs across attackers and assistors.
        # UNION deduplicates shared wars. Used both as participant filter and wars_participated.
        _war_pairs = union(
            select(col(GameAccount.id).label("game_account_id"), col(War.id).label("war_id"))
            .join(ChampionUser, col(ChampionUser.game_account_id) == GameAccount.id)
            .join(
                WarDefensePlacement,
                col(WarDefensePlacement.attacker_champion_user_id) == ChampionUser.id,
            )
            .join(War, col(WarDefensePlacement.war_id) == War.id)
            .where(*war_scope),
            select(
                col(ChampionUser.game_account_id).label("game_account_id"),
                col(War.id).label("war_id"),
            )
            .join(
                WarDefensePlacement,
                col(WarDefensePlacement.assist_champion_user_id) == ChampionUser.id,
            )
            .join(War, col(WarDefensePlacement.war_id) == War.id)
            .where(*war_scope),
        ).subquery()
        wars_sq = (
            select(
                _war_pairs.c.game_account_id,
                func.count(_war_pairs.c.war_id).label("wars_participated"),
            )
            .group_by(_war_pairs.c.game_account_id)
            .subquery()
        )

        _combined_fights = func.coalesce(attacker_sq.c.attack_fights, 0) + func.coalesce(
            assist_sq.c.assist_normal_fights, 0
        )
        _combined_weighted_fights = func.coalesce(
            attacker_sq.c.attack_weighted_fights, 0
        ) + func.coalesce(assist_sq.c.assist_fights, 0)
        _kos = func.coalesce(attacker_sq.c.total_kos, 0) + func.coalesce(assist_sq.c.assist_kos, 0)
        _not_fought = func.coalesce(attacker_sq.c.total_not_fought, 0)
        _wars = wars_sq.c.wars_participated

        sql = (
            select(
                GameAccount.id,
                GameAccount.game_pseudo,
                GameAccount.alliance_group,
                cast(_kos, Integer).label("total_kos"),
                cast(_combined_fights, Float).label("total_fights"),
                cast(_combined_weighted_fights, Float).label("total_fights_weighted"),
                cast(func.coalesce(assist_sq.c.total_assists, 0), Integer).label("total_assists"),
                cast(func.coalesce(attacker_sq.c.total_times_helped, 0), Integer).label(
                    "total_times_helped"
                ),
                cast(func.coalesce(attacker_sq.c.total_miniboss, 0), Integer).label(
                    "total_miniboss"
                ),
                cast(func.coalesce(attacker_sq.c.total_boss, 0), Integer).label("total_boss"),
                cast(func.coalesce(attacker_sq.c.total_not_fought, 0), Integer).label(
                    "total_not_fought"
                ),
                ratio_percent(_kos, _combined_fights, _not_fought).label("ratio"),
                cast(_wars, Integer).label("wars_participated"),
                cast(_combined_fights / func.nullif(_wars, 0), Float).label("avg_fights_per_war"),
                cast(
                    cast(
                        func.coalesce(attacker_sq.c.total_miniboss, 0)
                        + func.coalesce(attacker_sq.c.total_boss, 0),
                        Float,
                    )
                    / func.nullif(_wars, 0),
                    Float,
                ).label("avg_boss_miniboss_per_war"),
                case((col(GameAccount.alliance_id) == alliance_id, True), else_=False).label(
                    "is_current_member"
                ),
            )
            .join(wars_sq, wars_sq.c.game_account_id == GameAccount.id)
            .outerjoin(attacker_sq, attacker_sq.c.game_account_id == GameAccount.id)
            .outerjoin(assist_sq, assist_sq.c.game_account_id == GameAccount.id)
        )
        rows = (await session.exec(sql)).mappings().all()
        return [PlayerSeasonStatsResponse.model_validate(row) for row in rows]

    @staticmethod
    async def _assert_alliance_visible(
        session: SessionDep, current_user: User, alliance_id: uuid.UUID
    ) -> None:
        alliance = await session.get(Alliance, alliance_id)
        if alliance is None:
            raise HTTPException(status.HTTP_404_NOT_FOUND, ALLIANCE_NOT_FOUND)
        if not await AllianceService.is_visitor(session, current_user.id, alliance_id):
            raise HTTPException(status.HTTP_403_FORBIDDEN, "Forbidden")

    @classmethod
    async def get_champion_usage(
        cls,
        session: SessionDep,
        current_user: User,
        alliance_id: uuid.UUID,
        game_account_id: uuid.UUID | None = None,
        war_id: uuid.UUID | None = None,
        alliance_group: int | None = None,
        deathless: bool | None = None,
        perspective: str = "attacker",
        season_id: uuid.UUID | None = None,
    ) -> list[ChampionUsageResponse]:
        await cls._assert_alliance_visible(session, current_user, alliance_id)

        target_season_id = await cls._resolve_season_id(session, season_id)
        if target_season_id is None:
            return []

        conditions = [
            War.alliance_id == alliance_id,
            War.season_id == target_season_id,
        ]
        if game_account_id is not None:
            conditions.append(ChampionUser.game_account_id == game_account_id)
        if war_id is not None:
            conditions.append(War.id == war_id)
        if alliance_group is not None:
            conditions.append(GameAccount.alliance_group == alliance_group)

        stmt = champion_usage_statement(conditions, deathless, perspective).join(
            GameAccount, col(GameAccount.id) == ChampionUser.game_account_id
        )
        rows = (await session.exec(stmt)).mappings().all()
        return [ChampionUsageResponse.model_validate(dict(row)) for row in rows]

    @classmethod
    async def get_season_war_stats(
        cls,
        session: SessionDep,
        current_user: User,
        alliance_id: uuid.UUID,
        season_id: uuid.UUID | None = None,
    ) -> list[SeasonWarStatsResponse]:
        """One row per ended war of the season, deaths split per battlegroup.

        Deaths are the raw sum of both KOs: planning errors are kept in, since
        the point is the alliance's real death count, not anyone's ratio.
        """
        await cls._assert_alliance_visible(session, current_user, alliance_id)

        target_season_id = await cls._resolve_season_id(session, season_id)
        if target_season_id is None:
            return []

        stmt = (
            select(
                col(War.id).label("war_id"),
                War.opponent_name,
                War.win,
                War.opponent_deaths,
                War.created_at,
                WarDefensePlacement.battlegroup,
                cast(
                    func.coalesce(
                        func.sum(
                            WarDefensePlacement.ko_count + WarDefensePlacement.assist_ko_count
                        ),
                        0,
                    ),
                    Integer,
                ).label("deaths"),
            )
            .select_from(War)
            .outerjoin(WarDefensePlacement, WarDefensePlacement.war_id == War.id)
            .where(
                War.alliance_id == alliance_id,
                War.season_id == target_season_id,
                War.status == WarStatus.ENDED,
            )
            .group_by(
                War.id,
                War.opponent_name,
                War.win,
                War.opponent_deaths,
                War.created_at,
                WarDefensePlacement.battlegroup,
            )
            .order_by(col(War.created_at).asc(), col(WarDefensePlacement.battlegroup).asc())
        )
        rows = (await session.exec(stmt)).mappings().all()

        wars: dict[uuid.UUID, SeasonWarStatsResponse] = {}
        for row in rows:
            war = wars.get(row["war_id"])
            if war is None:
                war = SeasonWarStatsResponse(
                    war_id=row["war_id"],
                    # Chronological position in the season, as the alliance played them.
                    war_number=len(wars) + 1,
                    opponent_name=row["opponent_name"],
                    win=row["win"],
                    opponent_deaths=row["opponent_deaths"],
                    total_deaths=0,
                    battlegroups=[],
                )
                wars[row["war_id"]] = war
            if row["battlegroup"] is None:
                continue
            war.battlegroups.append(
                WarBattlegroupDeaths(battlegroup=row["battlegroup"], deaths=row["deaths"])
            )
            war.total_deaths += row["deaths"]

        return list(wars.values())
