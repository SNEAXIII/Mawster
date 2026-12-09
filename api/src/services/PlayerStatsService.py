import uuid

from fastapi import HTTPException
from sqlalchemy import Float, Integer, cast, func, literal_column, union, union_all
from sqlmodel import col, select
from starlette import status

from src.dto.alliance.war.dto_statistic import ChampionUsageResponse
from src.dto.player.dto_player_stats import (
    PlayerSeasonAllianceResponse,
    PlayerSeasonOption,
    PlayerStatsCardResponse,
    PlayerStatsResponse,
    RatioEvolutionPoint,
)
from src.enums.SeasonStatus import SeasonStatus
from src.enums.WarStatus import WarStatus
from src.models.alliance.Alliance import Alliance
from src.models.champion.ChampionUser import ChampionUser
from src.models.user.GameAccount import GameAccount
from src.models.user.User import User
from src.models.war.Season import Season
from src.models.war.War import War
from src.models.war.WarDefensePlacement import WarDefensePlacement
from src.services.alliance.war._champion_usage import champion_usage_statement
from src.services.alliance.war._stat_expressions import (
    fight_weight,
    normal_assist_kos,
    normal_kos,
    not_done_count,
    ratio_percent,
)
from src.services.alliance.war._win_streak import StreakFight, current_win_streak
from src.utils.db import SessionDep


class PlayerStatsService:
    @classmethod
    async def assert_can_view_account(
        cls, session: SessionDep, current_user: User, game_account_id: uuid.UUID
    ) -> GameAccount:
        """Today: only the owner may view. Future officer view extends here only."""
        account = await session.get(GameAccount, game_account_id)
        if account is None or account.user_id != current_user.id:
            raise HTTPException(status.HTTP_404_NOT_FOUND, "Game account not found")
        return account

    @classmethod
    async def get_player_seasons(
        cls, session: SessionDep, current_user: User, game_account_id: uuid.UUID
    ) -> list[PlayerSeasonOption]:
        await cls.assert_can_view_account(session, current_user, game_account_id)

        # A season counts if the account was the attacker OR the assister in any
        # ended war of that season. UNION deduplicates seasons reached by both legs.
        _season_ids = union(
            select(Season.id)
            .join(War, col(War.season_id) == Season.id)
            .join(WarDefensePlacement, col(WarDefensePlacement.war_id) == War.id)
            .join(
                ChampionUser,
                col(ChampionUser.id) == WarDefensePlacement.attacker_champion_user_id,
            )
            .where(ChampionUser.game_account_id == game_account_id)
            .where(War.status == WarStatus.ENDED),
            select(Season.id)
            .join(War, col(War.season_id) == Season.id)
            .join(WarDefensePlacement, col(WarDefensePlacement.war_id) == War.id)
            .join(
                ChampionUser,
                col(ChampionUser.id) == WarDefensePlacement.assist_champion_user_id,
            )
            .where(ChampionUser.game_account_id == game_account_id)
            .where(War.status == WarStatus.ENDED),
        ).subquery()

        stmt = (
            select(Season.id, Season.number, Season.status)
            .join(_season_ids, _season_ids.c.id == Season.id)
            .order_by(col(Season.number).desc())
        )
        rows = (await session.exec(stmt)).mappings().all()
        return [
            PlayerSeasonOption(
                season_id=r["id"],
                number=r["number"],
                status=r["status"].value if isinstance(r["status"], SeasonStatus) else r["status"],
            )
            for r in rows
        ]

    @classmethod
    async def get_player_stats(
        cls,
        session: SessionDep,
        current_user: User,
        game_account_id: uuid.UUID,
        season_id: uuid.UUID | None = None,
    ) -> PlayerStatsResponse:
        """Composite personal stats for one game account.

        KOs, fights and ratio include the account's assists (its own KOs, each fight
        at 1), as the alliance service computes them; not-fought is attacker-only.
        Participation (wars_participated, total_assists, alliances) is
        assist-inclusive: a war where the account only assisted still counts.
        Evolution is grouped by war when a season is given, else by season.
        """
        await cls.assert_can_view_account(session, current_user, game_account_id)

        # Joined through the attacker or the assist champion, depending on the query.
        conds = [ChampionUser.game_account_id == game_account_id, War.status == WarStatus.ENDED]
        if season_id is not None:
            conds.append(War.season_id == season_id)
        fights_sq = union_all(
            select(
                col(War.id).label("war_id"),
                normal_kos.label("kos"),
                fight_weight.label("fights"),
                not_done_count.label("not_fought"),
            )
            .select_from(WarDefensePlacement)
            .join(War, col(WarDefensePlacement.war_id) == War.id)
            .join(
                ChampionUser,
                col(ChampionUser.id) == WarDefensePlacement.attacker_champion_user_id,
            )
            .where(*conds),
            select(
                col(War.id).label("war_id"),
                normal_assist_kos.label("kos"),
                fight_weight.label("fights"),
                literal_column("0").label("not_fought"),
            )
            .select_from(WarDefensePlacement)
            .join(War, col(WarDefensePlacement.war_id) == War.id)
            .join(
                ChampionUser,
                col(ChampionUser.id) == WarDefensePlacement.assist_champion_user_id,
            )
            .where(*conds),
        ).subquery()
        kos = func.sum(fights_sq.c.kos)
        fights = func.sum(fights_sq.c.fights)
        ratio_expr = ratio_percent(kos, fights, func.sum(fights_sq.c.not_fought))

        # --- card: attacker and assist aggregates ---
        card_row = (
            (
                await session.exec(
                    select(
                        cast(kos, Integer).label("total_kos"),
                        cast(func.sum(fights_sq.c.not_fought), Integer).label("total_not_fought"),
                        cast(fights, Float).label("total_fights"),
                        ratio_expr.label("ratio"),
                    ).select_from(fights_sq)
                )
            )
            .mappings()
            .first()
        )

        # --- participation: distinct wars attacked OR assisted ---
        war_pairs = union(
            select(col(War.id).label("war_id"))
            .join(WarDefensePlacement, col(WarDefensePlacement.war_id) == War.id)
            .join(
                ChampionUser,
                col(ChampionUser.id) == WarDefensePlacement.attacker_champion_user_id,
            )
            .where(*conds),
            select(col(War.id).label("war_id"))
            .join(WarDefensePlacement, col(WarDefensePlacement.war_id) == War.id)
            .join(
                ChampionUser,
                col(ChampionUser.id) == WarDefensePlacement.assist_champion_user_id,
            )
            .where(*conds),
        ).subquery()

        # Single-column count() selects are auto-scalarized by SQLModel exec,
        # so read them with .one() (returns the scalar), not .mappings().
        wars_participated = (await session.exec(select(func.count()).select_from(war_pairs))).one()

        total_assists = (
            await session.exec(
                select(func.count(col(WarDefensePlacement.id)))
                .select_from(WarDefensePlacement)
                .join(War, col(WarDefensePlacement.war_id) == War.id)
                .join(
                    ChampionUser,
                    col(ChampionUser.id) == WarDefensePlacement.assist_champion_user_id,
                )
                .where(*conds)
            )
        ).one()

        card = PlayerStatsCardResponse(
            ratio=(card_row["ratio"] if card_row and card_row["ratio"] is not None else 100),
            total_kos=(card_row["total_kos"] or 0) if card_row else 0,
            total_not_fought=(card_row["total_not_fought"] or 0) if card_row else 0,
            total_fights=(card_row["total_fights"] or 0.0) if card_row else 0.0,
            total_assists=total_assists or 0,
            wars_participated=wars_participated or 0,
            win_streak=await cls._get_win_streak(session, game_account_id),
        )

        # --- evolution: same rows as the card, by war (season given) or by season (all) ---
        # War mode orders chronologically (min created_at per war) so the timeline
        # reads left-to-right by when each war happened, not alphabetically by
        # opponent. Season mode is already chronological by ascending number.
        if season_id is not None:
            label_col = War.opponent_name
            group_cols = [War.id, War.opponent_name]
            order_col = func.min(War.created_at)
        else:
            label_col = Season.number
            group_cols = [Season.id, Season.number]
            order_col = Season.number

        evo_rows = (
            (
                await session.exec(
                    select(
                        label_col.label("label"),
                        ratio_expr.label("ratio"),
                        cast(fights, Float).label("fights"),
                    )
                    .select_from(fights_sq)
                    .join(War, col(War.id) == fights_sq.c.war_id)
                    .join(Season, col(Season.id) == War.season_id)
                    .group_by(*group_cols)
                    .order_by(order_col.asc())
                )
            )
            .mappings()
            .all()
        )
        evolution = [
            RatioEvolutionPoint(
                label=(str(r["label"]) if season_id is not None else f"S{r['label']}"),
                ratio=r["ratio"] if r["ratio"] is not None else 100,
                fights=r["fights"] or 0.0,
            )
            for r in evo_rows
        ]

        # --- alliances played (assist-inclusive, from participated wars) ---
        alli_rows = (
            (
                await session.exec(
                    select(Alliance.name, Alliance.tag)
                    .select_from(war_pairs)
                    .join(War, col(War.id) == war_pairs.c.war_id)
                    .join(Alliance, col(Alliance.id) == War.alliance_id)
                    .group_by(Alliance.name, Alliance.tag)
                )
            )
            .mappings()
            .all()
        )
        alliances = [PlayerSeasonAllianceResponse(name=r["name"], tag=r["tag"]) for r in alli_rows]

        return PlayerStatsResponse(card=card, evolution=evolution, alliances=alliances)

    @classmethod
    async def _get_win_streak(cls, session: SessionDep, game_account_id: uuid.UUID) -> int:
        """Across all Seasons on purpose: the season filter never resets it.

        An assist joins the sequence only when it took a KO, so it can break it, never extend it.
        """
        scope = [
            ChampionUser.game_account_id == game_account_id,
            War.status == WarStatus.ENDED,
            col(War.season_id).is_not(None),
            col(WarDefensePlacement.is_planning_error).is_(False),
        ]

        def leg(ko_column, fighter_column, *extra):
            return (
                select(
                    ko_column.label("ko_count"),
                    col(WarDefensePlacement.is_fight_not_done).label("is_fight_not_done"),
                    col(War.created_at).label("war_created_at"),
                    col(War.id).label("war_id"),
                    col(WarDefensePlacement.node_number).label("node_number"),
                )
                .join(War, col(WarDefensePlacement.war_id) == War.id)
                .join(ChampionUser, col(ChampionUser.id) == fighter_column)
                .where(*scope, *extra)
            )

        fights = union_all(
            leg(col(WarDefensePlacement.ko_count), WarDefensePlacement.attacker_champion_user_id),
            leg(
                col(WarDefensePlacement.assist_ko_count),
                WarDefensePlacement.assist_champion_user_id,
                col(WarDefensePlacement.assist_ko_count) > 0,
            ),
        ).subquery()
        rows = await session.exec(
            select(fights.c.ko_count, fights.c.is_fight_not_done).order_by(
                fights.c.war_created_at.desc(),
                fights.c.war_id.desc(),
                fights.c.node_number.desc(),
            )
        )
        return current_win_streak(StreakFight(*row) for row in rows)

    @classmethod
    async def get_player_champion_usage(
        cls,
        session: SessionDep,
        current_user: User,
        game_account_id: uuid.UUID,
        season_id: uuid.UUID | None = None,
        deathless: bool | None = None,
        perspective: str = "attacker",
    ) -> list[ChampionUsageResponse]:
        """Champion usage for one game account, from its war fight records.

        Scoped by `game_account_id` (cross-alliance). `perspective='attacker'`
        aggregates the champions the account used; `'defender'` the champions it
        faced. `season_id=None` aggregates across all seasons.

        Planning-error fights are excluded, as in the ratio stats, so the chart
        totals stay consistent with the stats card.
        """
        await cls.assert_can_view_account(session, current_user, game_account_id)

        conditions = [
            ChampionUser.game_account_id == game_account_id,
            col(WarDefensePlacement.is_planning_error).is_(False),
        ]
        if season_id is not None:
            conditions.append(War.season_id == season_id)

        stmt = champion_usage_statement(
            conditions, deathless, perspective, defender_includes_assists=True
        )
        rows = (await session.exec(stmt)).mappings().all()
        return [ChampionUsageResponse.model_validate(dict(r)) for r in rows]
