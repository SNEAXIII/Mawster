import uuid
from collections import defaultdict

from fastapi import HTTPException
from sqlmodel import col, select
from starlette import status

from src.dto.alliance.war.dto_attacker_suggestion import (
    MatchupReferenceFightResponse,
    SuggestedAttackerResponse,
    SuggestedAttackersResponse,
    SuggestedPlayerResponse,
)
from src.enums.SeasonFormat import SeasonFormat
from src.Messages.war_messages import NODE_HAS_NO_DEFENDER_PLACE_FIRST
from src.models.champion.Champion import Champion
from src.models.champion.ChampionUser import ChampionUser
from src.models.war.Season import Season
from src.models.war.War import War
from src.models.war.WarDefensePlacement import WarDefensePlacement
from src.models.war.WarFightRecord import WarFightRecord
from src.models.war.WarFightRecordImport import WarFightRecordImport
from src.services.admin.SagaService import SagaService
from src.services.alliance.war._matchup_success import (
    CountedFight,
    MatchupSuccess,
    rank_matchups,
    rank_players,
    scope_fights,
)
from src.services.alliance.war.WarService import NO_SAGA, AttackerAvailability, WarService
from src.services.knowledge._fight_context import join_fight_context
from src.utils.db import SessionDep


class AttackerSuggestionService:
    @classmethod
    async def get_suggested_attackers(
        cls, session: SessionDep, war: War, battlegroup: int, node_number: int, all_nodes: bool
    ) -> SuggestedAttackersResponse:
        """Every Champion the Alliance already sent against the node's defender, best first."""
        await WarService._assert_node_on_map(session, war, node_number)
        placement = await WarService._get_placement_by_node(
            session, war.id, battlegroup, node_number
        )
        if placement is None:
            raise HTTPException(
                status.HTTP_422_UNPROCESSABLE_CONTENT, NODE_HAS_NO_DEFENDER_PLACE_FIRST
            )

        fmt = await WarService._war_format(session, war)
        fights = [
            *await cls._recorded_fights(session, war, placement.champion_id, fmt),
            *await cls._imported_fights(session, war.alliance_id, placement.champion_id, fmt),
        ]
        scope = scope_fights(fights, node_number, all_nodes)
        response = SuggestedAttackersResponse(
            all_nodes=scope.all_nodes, is_fallback=scope.is_fallback, items=[]
        )
        if not scope.fights:
            return response

        copies: dict[uuid.UUID, list[AttackerAvailability]] = defaultdict(list)
        for entry in await WarService.get_attacker_availability(
            session, war.alliance_id, battlegroup, war=war, node_number=node_number
        ):
            copies[entry.champion_user.champion_id].append(entry)
        # A Matchup has no node: having fought it anywhere is enough, whatever the scope.
        fought: dict[uuid.UUID, set[uuid.UUID]] = defaultdict(set)
        for fight in fights:
            if fight.game_account_id is not None:
                fought[fight.champion.id].add(fight.game_account_id)

        saga = await SagaService.resolve_current(session)
        response.items = [
            cls._to_dto(
                matchup,
                copies[matchup.champion.id],
                fought[matchup.champion.id],
                saga.get(matchup.champion.id, NO_SAGA),
            )
            for matchup in rank_matchups(scope.fights, node_number)
        ]
        return response

    @staticmethod
    async def _recorded_fights(
        session: SessionDep, war: War, defender_id: uuid.UUID, fmt: SeasonFormat
    ) -> list[CountedFight]:
        stmt = (
            join_fight_context(
                select(
                    Champion,
                    WarDefensePlacement.node_number,
                    WarDefensePlacement.ko_count,
                    col(Season.number).label("season_number"),
                    WarFightRecord.created_at,
                    ChampionUser.game_account_id,
                    War.tier,
                    col(ChampionUser.stars).label("attacker_stars"),
                    col(WarFightRecord.rank).label("attacker_rank"),
                    col(WarFightRecord.ascension).label("attacker_ascension"),
                    col(WarDefensePlacement.stars).label("defender_stars"),
                    col(WarDefensePlacement.rank).label("defender_rank"),
                    col(WarDefensePlacement.ascension).label("defender_ascension"),
                )
            )
            .join(Champion, col(ChampionUser.champion_id) == Champion.id)
            .join(Season, col(War.season_id) == Season.id)
            .where(
                War.alliance_id == war.alliance_id,
                War.id != war.id,
                WarDefensePlacement.champion_id == defender_id,
                Season.format == fmt,
                # ponytail: not done (dropped by the join), planning errors and assisted fights
                # are left out for now; weigh them in once their KOs can be attributed.
                col(WarDefensePlacement.is_planning_error).is_(False),
                col(WarDefensePlacement.assist_champion_user_id).is_(None),
            )
        )
        rows = (await session.exec(stmt)).all()
        return [
            CountedFight(
                champion=row.Champion,
                node_number=row.node_number,
                ko_count=row.ko_count,
                season_number=row.season_number,
                created_at=row.created_at,
                game_account_id=row.game_account_id,
                tier=row.tier,
                attacker_stars=row.attacker_stars,
                attacker_rank=row.attacker_rank,
                attacker_ascension=row.attacker_ascension,
                defender_stars=row.defender_stars,
                defender_rank=row.defender_rank,
                defender_ascension=row.defender_ascension,
            )
            for row in rows
        ]

    @staticmethod
    async def _imported_fights(
        session: SessionDep, alliance_id: uuid.UUID, defender_id: uuid.UUID, fmt: SeasonFormat
    ) -> list[CountedFight]:
        stmt = (
            select(WarFightRecordImport, Champion, Season.number)
            .join(Champion, col(WarFightRecordImport.champion_id) == Champion.id)
            .join(Season, col(WarFightRecordImport.season_id) == Season.id)
            .where(
                WarFightRecordImport.alliance_id == alliance_id,
                WarFightRecordImport.defender_champion_id == defender_id,
                Season.format == fmt,
            )
        )
        return [
            CountedFight(
                champion=champion,
                node_number=record.node_number,
                ko_count=record.ko_count,
                season_number=season_number,
                created_at=record.created_at,
                is_imported=True,
            )
            for record, champion, season_number in (await session.exec(stmt)).all()
        ]

    @staticmethod
    def _to_dto(
        matchup: MatchupSuccess,
        copies: list[AttackerAvailability],
        fought_account_ids: set[uuid.UUID],
        saga_roles: tuple[bool, bool],
    ) -> SuggestedAttackerResponse:
        champion = matchup.champion
        return SuggestedAttackerResponse(
            champion_id=champion.id,
            champion_name=champion.name,
            champion_class=champion.champion_class,
            image_url=champion.image_url,
            is_saga_attacker=saga_roles[0],
            is_saga_defender=saga_roles[1],
            success_rate=matchup.success_rate,
            fight_count=matchup.fight_count,
            ko_count=matchup.ko_count,
            node_fight_count=matchup.node_fight_count,
            seasons=matchup.seasons,
            tiers=matchup.tiers,
            reference_fight=MatchupReferenceFightResponse.model_validate(matchup.reference_fight),
            players=[
                SuggestedPlayerResponse(
                    game_account_id=entry.game_account.id,
                    game_pseudo=entry.game_account.game_pseudo,
                    champion_user_id=entry.champion_user.id,
                    rarity=entry.champion_user.rarity,
                    ascension=entry.champion_user.ascension,
                    signature=entry.champion_user.signature,
                    attack_preference=entry.champion_user.attack_preference,
                    has_fought=entry.game_account.id in fought_account_ids,
                    unavailable_reason=entry.reason,
                )
                for entry in rank_players(copies, fought_account_ids)
            ],
        )
