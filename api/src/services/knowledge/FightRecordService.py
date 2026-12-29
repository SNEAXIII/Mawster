import math
import uuid
from collections import defaultdict

from fastapi import HTTPException
from sqlalchemy import func, literal, null, union_all
from sqlalchemy.orm import aliased, selectinload
from sqlmodel import col, select
from starlette import status

from src.dto.admin.dto_fight_record import (
    PaginatedFightRecordsResponse,
    WarFightPrefightResponse,
    WarFightRecordResponse,
    WarFightSynergyResponse,
)
from src.enums.FightRecordSortField import FightRecordSortField
from src.enums.FightRecordSource import FightRecordSource
from src.enums.FightStatus import FightStatus
from src.enums.SeasonFormat import SeasonFormat
from src.enums.SeasonSelectorType import SeasonSelectorType
from src.enums.SeasonStatus import SeasonStatus
from src.enums.SortOrder import SortOrder
from src.models.alliance.Alliance import Alliance
from src.models.alliance.AllianceVisitor import AllianceVisitor
from src.models.Base import utcnow
from src.models.champion.Champion import Champion
from src.models.champion.ChampionUser import ChampionUser
from src.models.user.GameAccount import GameAccount
from src.models.war.Season import Season
from src.models.war.War import War
from src.models.war.WarDefensePlacement import WarDefensePlacement
from src.models.war.WarFightNote import WarFightNote
from src.models.war.WarFightRecord import WarFightRecord
from src.models.war.WarFightRecordImport import WarFightRecordImport
from src.models.war.WarPrefightAttacker import WarPrefightAttacker
from src.models.war.WarSynergyAttacker import WarSynergyAttacker
from src.services.admin.ModerationService import AUTO_BLOCK_THRESHOLD, ModerationService
from src.services.admin.SagaService import SagaService
from src.services.knowledge._fight_context import join_fight_context
from src.utils.db import SessionDep

# Aliases for the two champion joins in each sub-query
reg_attacker = aliased(Champion)
reg_defender = aliased(Champion)
imp_attacker = aliased(Champion)
imp_defender = aliased(Champion)
reg_season = aliased(Season)
imp_season = aliased(Season)


class FightRecordService:
    @classmethod
    async def snapshot_war(cls, session: SessionDep, war: War) -> None:
        if war.snapshotted_at is not None:
            return

        stmt = (
            select(WarDefensePlacement)
            .where(
                WarDefensePlacement.war_id == war.id,
                col(WarDefensePlacement.attacker_champion_user_id).isnot(None),
                col(WarDefensePlacement.fight_status) != FightStatus.NOT_DONE,
            )
            .options(selectinload(WarDefensePlacement.attacker_champion_user))
        )
        for placement in (await session.exec(stmt)).all():
            await cls._create_record(session, placement)
        war.snapshotted_at = utcnow()
        await session.commit()

    @staticmethod
    async def _record_for(session: SessionDep, placement_id: uuid.UUID) -> WarFightRecord | None:
        result = await session.exec(
            select(WarFightRecord).where(WarFightRecord.war_defense_placement_id == placement_id)
        )
        return result.first()

    @staticmethod
    async def _create_record(session: SessionDep, placement: WarDefensePlacement) -> None:
        """Freeze the attacker's rank on a new record, and link the node's note to it."""
        attacker = placement.attacker_champion_user
        record = WarFightRecord(
            war_defense_placement_id=placement.id,
            rank=attacker.rank,
            ascension=attacker.ascension,
        )
        session.add(record)
        await session.flush()
        note = (
            await session.exec(
                select(WarFightNote).where(
                    WarFightNote.war_id == placement.war_id,
                    WarFightNote.battlegroup == placement.battlegroup,
                    WarFightNote.node_number == placement.node_number,
                )
            )
        ).first()
        if note is not None:
            note.war_fight_record_id = record.id

    @classmethod
    async def drop_node_record(cls, session: SessionDep, placement_id: uuid.UUID) -> None:
        """Delete a node's Fight Record, unlinking its Fight Note first — call before deleting a placement."""
        record = await cls._record_for(session, placement_id)
        if record is None:
            return
        notes = await session.exec(
            select(WarFightNote).where(WarFightNote.war_fight_record_id == record.id)
        )
        for note in notes.all():
            note.war_fight_record_id = None
        await session.flush()
        await session.delete(record)
        await session.commit()

    @classmethod
    async def sync_node(
        cls, session: SessionDep, placement_id: uuid.UUID, *, refreeze: bool = False
    ) -> None:
        """Keep a closed War's Fight Record in step with its corrected node — ADR 0017."""
        placement = (
            await session.exec(
                select(WarDefensePlacement)
                .where(WarDefensePlacement.id == placement_id)
                .options(selectinload(WarDefensePlacement.attacker_champion_user))
            )
        ).one()
        war = await session.get(War, placement.war_id)
        if war is None or war.snapshotted_at is None:
            return
        if (
            placement.attacker_champion_user_id is None
            or placement.fight_status == FightStatus.NOT_DONE
        ):
            await cls.drop_node_record(session, placement_id)
            return
        record = await cls._record_for(session, placement_id)
        if record is None:
            await cls._create_record(session, placement)
        elif refreeze:
            record.rank = placement.attacker_champion_user.rank
            record.ascension = placement.attacker_champion_user.ascension
        await session.commit()

    @classmethod
    async def assert_user_in_alliance(cls, session: SessionDep, user_id: uuid.UUID) -> None:
        member_result = await session.exec(
            select(GameAccount).where(
                GameAccount.user_id == user_id, col(GameAccount.alliance_id).isnot(None)
            )
        )
        if member_result.first() is not None:
            return

        visitor_result = await session.exec(
            select(AllianceVisitor)
            .join(GameAccount, col(AllianceVisitor.game_account_id) == GameAccount.id)
            .where(GameAccount.user_id == user_id)
        )
        if visitor_result.first() is None:
            raise HTTPException(
                status.HTTP_403_FORBIDDEN, "User must belong to or visit an alliance"
            )

    @classmethod
    async def get_accessible_alliance_ids(
        cls, session: SessionDep, user_id: uuid.UUID
    ) -> list[uuid.UUID]:
        member_result = await session.exec(
            select(GameAccount.alliance_id).where(
                GameAccount.user_id == user_id, col(GameAccount.alliance_id).isnot(None)
            )
        )
        member_ids: set[uuid.UUID] = set(member_result.all())

        visitor_result = await session.exec(
            select(AllianceVisitor.alliance_id)
            .join(GameAccount, col(AllianceVisitor.game_account_id) == GameAccount.id)
            .where(GameAccount.user_id == user_id)
        )
        visitor_ids: set[uuid.UUID] = set(visitor_result.all())

        return list(member_ids | visitor_ids)

    @classmethod
    def _season_conditions(cls, model, season_selector, season_id, season_format=None):
        """Return season filter conditions for any model with a season_id column."""
        conds = cls._season_selector_conditions(model, season_selector, season_id)
        if season_format:
            conds.append(
                model.season_id.in_(select(Season.id).where(Season.format == season_format))
            )
        return conds

    @classmethod
    def _season_selector_conditions(cls, model, season_selector, season_id):
        if season_selector == SeasonSelectorType.ALL_SEASONS:
            return [model.season_id.isnot(None)]
        if season_selector == SeasonSelectorType.OFF_SEASON:
            return [model.season_id.is_(None)]
        if season_selector == SeasonSelectorType.CURRENT:
            return [
                model.season_id.in_(select(Season.id).where(Season.status == SeasonStatus.ACTIVE))
            ]
        if season_id:
            return [model.season_id == season_id]
        return []

    @classmethod
    # Refactor candidate, the worst in the codebase: filter building and result shaping
    # are two jobs in one function.
    async def get_fight_records(  # noqa: C901, PLR0912
        cls,
        session: SessionDep,
        accessible_alliance_ids: list[uuid.UUID],
        source: FightRecordSource = FightRecordSource.NON_IMPORTED,
        champion_id: uuid.UUID | None = None,
        defender_champion_id: uuid.UUID | None = None,
        node_number: int | None = None,
        tier: int | None = None,
        season_selector: SeasonSelectorType | None = None,
        season_id: uuid.UUID | None = None,
        season_format: SeasonFormat | None = None,
        alliance_id: uuid.UUID | None = None,
        battlegroup: int | None = None,
        game_account_pseudo: str | None = None,
        planning_error_only: bool | None = None,
        assisted: bool | None = None,
        exclude_war_id: uuid.UUID | None = None,
        page: int = 1,
        size: int = 20,
        sort_by: FightRecordSortField = FightRecordSortField.CREATED_AT,
        sort_order: SortOrder = SortOrder.DESC,
    ) -> PaginatedFightRecordsResponse:
        if not accessible_alliance_ids:
            return PaginatedFightRecordsResponse(items=[], total=0, page=page, size=size, pages=1)

        include_reg = source in (FightRecordSource.NON_IMPORTED, FightRecordSource.ALL)
        include_imp = source in (FightRecordSource.IMPORTED, FightRecordSource.ALL)

        sub_queries = []

        if include_reg:
            reg_conds = [col(War.alliance_id).in_(accessible_alliance_ids)]
            if champion_id:
                reg_conds.append(ChampionUser.champion_id == champion_id)
            if defender_champion_id:
                reg_conds.append(WarDefensePlacement.champion_id == defender_champion_id)
            if node_number is not None:
                reg_conds.append(WarDefensePlacement.node_number == node_number)
            if tier is not None:
                reg_conds.append(War.tier == tier)
            if battlegroup is not None:
                reg_conds.append(WarDefensePlacement.battlegroup == battlegroup)
            if planning_error_only is not None:
                reg_conds.append(WarDefensePlacement.is_planning_error == planning_error_only)
            if assisted is not None:
                assistor = col(WarDefensePlacement.assist_champion_user_id)
                reg_conds.append(assistor.isnot(None) if assisted else assistor.is_(None))
            if exclude_war_id:
                reg_conds.append(War.id != exclude_war_id)
            if game_account_pseudo is not None:
                reg_conds.append(col(GameAccount.game_pseudo).ilike(f"%{game_account_pseudo}%"))
            if alliance_id:
                reg_conds.append(War.alliance_id == alliance_id)
            reg_conds.extend(cls._season_conditions(War, season_selector, season_id, season_format))

            reg_sub = (
                join_fight_context(
                    select(
                        col(WarFightRecord.id).label("id"),
                        col(War.alliance_id).label("alliance_id"),
                        col(War.season_id).label("season_id"),
                        col(reg_season.number).label("season_number"),
                        col(reg_season.format).label("season_format"),
                        col(WarDefensePlacement.node_number).label("node_number"),
                        col(ChampionUser.champion_id).label("champion_id"),
                        col(WarDefensePlacement.champion_id).label("defender_champion_id"),
                        col(WarDefensePlacement.ko_count).label("ko_count"),
                        col(WarDefensePlacement.assist_ko_count).label("assist_ko_count"),
                        col(WarFightRecord.created_at).label("created_at"),
                        col(War.id).label("war_id"),
                        col(WarDefensePlacement.battlegroup).label("battlegroup"),
                        col(War.tier).label("tier"),
                        col(ChampionUser.stars).label("stars"),
                        col(WarFightRecord.rank).label("rank"),
                        col(WarFightRecord.ascension).label("ascension"),
                        col(ChampionUser.id).label("attacker_champion_user_id"),
                        col(WarDefensePlacement.stars).label("defender_stars"),
                        col(WarDefensePlacement.rank).label("defender_rank"),
                        col(WarDefensePlacement.ascension).label("defender_ascension"),
                        col(WarDefensePlacement.is_planning_error).label("is_planning_error"),
                        col(WarDefensePlacement.assist_champion_user_id)
                        .isnot(None)
                        .label("assisted"),
                        col(WarDefensePlacement.war_boost).label("war_boost"),
                        col(WarDefensePlacement.has_defense_boost).label("has_defense_boost"),
                        col(WarDefensePlacement.has_power_boost).label("has_power_boost"),
                        col(WarDefensePlacement.has_specials_boost).label("has_specials_boost"),
                        literal(False).label("is_imported"),
                        col(Alliance.name).label("alliance_name"),
                        col(Alliance.tag).label("alliance_tag"),
                        col(reg_attacker.name).label("champion_name"),
                        col(reg_attacker.champion_class).label("champion_class"),
                        col(reg_attacker.image_url).label("image_url"),
                        col(reg_defender.name).label("defender_champion_name"),
                        col(reg_defender.champion_class).label("defender_champion_class"),
                        col(reg_defender.image_url).label("defender_image_url"),
                        col(GameAccount.game_pseudo).label("game_account_pseudo"),
                    )
                )
                .join(Alliance, War.alliance_id == Alliance.id)
                .join(reg_attacker, ChampionUser.champion_id == reg_attacker.id)
                .join(reg_defender, WarDefensePlacement.champion_id == reg_defender.id)
                .join(GameAccount, ChampionUser.game_account_id == GameAccount.id)
                .outerjoin(reg_season, War.season_id == reg_season.id)
                .where(*reg_conds)
            )
            sub_queries.append(reg_sub)

        # Imported records have no game account, tier or assistor: those filters never match them.
        if include_imp and game_account_pseudo is None and tier is None and not assisted:
            imp_conds = [col(WarFightRecordImport.alliance_id).in_(accessible_alliance_ids)]
            if champion_id:
                imp_conds.append(WarFightRecordImport.champion_id == champion_id)
            if defender_champion_id:
                imp_conds.append(WarFightRecordImport.defender_champion_id == defender_champion_id)
            if node_number is not None:
                imp_conds.append(WarFightRecordImport.node_number == node_number)
            if alliance_id:
                imp_conds.append(WarFightRecordImport.alliance_id == alliance_id)
            imp_conds.extend(
                cls._season_conditions(
                    WarFightRecordImport, season_selector, season_id, season_format
                )
            )

            imp_sub = (
                select(
                    col(WarFightRecordImport.id).label("id"),
                    col(WarFightRecordImport.alliance_id).label("alliance_id"),
                    col(WarFightRecordImport.season_id).label("season_id"),
                    col(imp_season.number).label("season_number"),
                    col(imp_season.format).label("season_format"),
                    col(WarFightRecordImport.node_number).label("node_number"),
                    col(WarFightRecordImport.champion_id).label("champion_id"),
                    col(WarFightRecordImport.defender_champion_id).label("defender_champion_id"),
                    col(WarFightRecordImport.ko_count).label("ko_count"),
                    literal(0).label("assist_ko_count"),
                    col(WarFightRecordImport.created_at).label("created_at"),
                    null().label("war_id"),
                    null().label("battlegroup"),
                    null().label("tier"),
                    null().label("stars"),
                    null().label("rank"),
                    null().label("ascension"),
                    null().label("attacker_champion_user_id"),
                    null().label("defender_stars"),
                    null().label("defender_rank"),
                    null().label("defender_ascension"),
                    literal(False).label("is_planning_error"),
                    literal(False).label("assisted"),
                    # Imported fights predate Mawster: nothing recorded which boosts were used.
                    literal(None).label("war_boost"),
                    literal(False).label("has_defense_boost"),
                    literal(False).label("has_power_boost"),
                    literal(False).label("has_specials_boost"),
                    literal(True).label("is_imported"),
                    col(Alliance.name).label("alliance_name"),
                    col(Alliance.tag).label("alliance_tag"),
                    col(imp_attacker.name).label("champion_name"),
                    col(imp_attacker.champion_class).label("champion_class"),
                    col(imp_attacker.image_url).label("image_url"),
                    col(imp_defender.name).label("defender_champion_name"),
                    col(imp_defender.champion_class).label("defender_champion_class"),
                    col(imp_defender.image_url).label("defender_image_url"),
                    null().label("game_account_pseudo"),
                )
                .join(Alliance, WarFightRecordImport.alliance_id == Alliance.id)
                .join(imp_attacker, WarFightRecordImport.champion_id == imp_attacker.id)
                .join(imp_defender, WarFightRecordImport.defender_champion_id == imp_defender.id)
                .outerjoin(imp_season, WarFightRecordImport.season_id == imp_season.id)
                .where(*imp_conds)
            )
            sub_queries.append(imp_sub)

        if not sub_queries:
            return PaginatedFightRecordsResponse(items=[], total=0, page=page, size=size, pages=1)

        base = (union_all(*sub_queries) if len(sub_queries) > 1 else sub_queries[0]).subquery()

        total = (await session.exec(select(func.count()).select_from(base))).one()

        # SORT — all labeled columns are directly accessible on the subquery
        sort_col_map = {
            "ko_count": base.c.ko_count + base.c.assist_ko_count,
            "tier": base.c.tier,
            "node_number": base.c.node_number,
            "battlegroup": base.c.battlegroup,
            "created_at": base.c.created_at,
            "season_number": base.c.season_number,
            "champion_name": base.c.champion_name,
            "defender_champion_name": base.c.defender_champion_name,
            "alliance_name": base.c.alliance_name,
        }
        sort_col = sort_col_map.get(sort_by, base.c.created_at)
        sort_expr = sort_col.desc() if sort_order == SortOrder.DESC else sort_col.asc()

        rows = (
            (
                await session.exec(
                    select(*base.c).order_by(sort_expr).offset((page - 1) * size).limit(size)
                )
            )
            .mappings()
            .all()
        )

        items = [WarFightRecordResponse.model_validate(dict(row)) for row in rows]

        attacker_by_record = {
            row["id"]: row["attacker_champion_user_id"] for row in rows if not row["is_imported"]
        }
        regular = [item for item in items if not item.is_imported]
        await cls._attach_saga_roles(session, regular)
        await cls._attach_team(session, regular, attacker_by_record)

        if regular:
            await cls._attach_notes(session, regular)

        return PaginatedFightRecordsResponse(
            items=items,
            total=total,
            page=page,
            size=size,
            pages=max(1, math.ceil(total / size)),
        )

    @staticmethod
    async def _attach_notes(session: SessionDep, items: list[WarFightRecordResponse]) -> None:
        notes = (
            await session.exec(
                select(WarFightNote).where(
                    col(WarFightNote.war_fight_record_id).in_([it.id for it in items]),
                    col(WarFightNote.deleted_at).is_(None),
                )
            )
        ).all()
        note_by_record = {n.war_fight_record_id: n for n in notes}
        # The author shown is whoever wrote the latest version.
        editors = await session.exec(
            select(GameAccount.id, GameAccount.game_pseudo).where(
                col(GameAccount.id).in_({n.updated_by_game_account_id for n in notes})
            )
        )
        pseudo_by_account = dict(editors.all())
        counts = await ModerationService.pending_report_counts(session, [n.id for n in notes])
        for it in items:
            note = note_by_record.get(it.id)
            if note is None:
                continue
            it.note_id = note.id
            it.note_author = pseudo_by_account.get(note.updated_by_game_account_id)
            it.note_blocked = counts.get(note.id, 0) >= AUTO_BLOCK_THRESHOLD
            it.note = None if it.note_blocked else note.content

    @classmethod
    async def _attach_saga_roles(
        cls, session: SessionDep, items: list[WarFightRecordResponse]
    ) -> None:
        """Saga roles are a Season setting, so an admin correction reaches past fights."""
        roles_by_season = {
            season_id: await SagaService.get_roles_for_season(session, season_id)
            for season_id in {item.season_id for item in items if item.season_id}
        }
        for item in items:
            roles = roles_by_season.get(item.season_id, {})
            item.is_saga_attacker = roles.get(item.champion_id, (False, False))[0]
            item.defender_is_saga_defender = roles.get(item.defender_champion_id, (False, False))[1]

    @classmethod
    async def _attach_team(
        cls,
        session: SessionDep,
        items: list[WarFightRecordResponse],
        attacker_by_record: dict[uuid.UUID, uuid.UUID],
    ) -> None:
        if not items:
            return
        war_ids = {item.war_id for item in items}
        prefights = (
            await session.exec(
                select(WarPrefightAttacker)
                .where(col(WarPrefightAttacker.war_id).in_(war_ids))
                .options(
                    selectinload(WarPrefightAttacker.champion),
                    selectinload(WarPrefightAttacker.champion_user),
                )
            )
        ).all()
        synergies = (
            await session.exec(
                select(WarSynergyAttacker)
                .where(col(WarSynergyAttacker.war_id).in_(war_ids))
                .options(
                    selectinload(WarSynergyAttacker.champion),
                    selectinload(WarSynergyAttacker.champion_user),
                )
            )
        ).all()
        prefights_by_node = defaultdict(list)
        for pf in prefights:
            prefights_by_node[(pf.war_id, pf.battlegroup, pf.target_node_number)].append(pf)
        synergies_by_target = defaultdict(list)
        for syn in synergies:
            synergies_by_target[(syn.war_id, syn.battlegroup, syn.target_champion_user_id)].append(
                syn
            )
        for item in items:
            node = (item.war_id, item.battlegroup, item.node_number)
            target = (item.war_id, item.battlegroup, attacker_by_record[item.id])
            item.prefights = [
                WarFightPrefightResponse.model_validate(pf) for pf in prefights_by_node[node]
            ]
            item.synergies = [
                WarFightSynergyResponse.model_validate(syn) for syn in synergies_by_target[target]
            ]
