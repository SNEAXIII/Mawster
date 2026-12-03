from sqlalchemy import case, func
from sqlmodel import col, select

from src.enums.WarStatus import WarStatus
from src.models.alliance.Alliance import Alliance
from src.models.war.War import War
from src.services.knowledge.FightRecordService import FightRecordService
from src.utils.db import SessionDep


class FightRecordAdminService:
    @classmethod
    async def force_snapshot_all(cls, session: SessionDep) -> dict:
        stmt = select(War).where(War.status == WarStatus.ENDED)
        result = await session.exec(stmt)
        wars = result.all()

        snapshotted = 0
        skipped = 0
        for war in wars:
            if war.snapshotted_at is not None:
                skipped += 1
            else:
                await FightRecordService.snapshot_war(session, war)
                snapshotted += 1

        return {"snapshotted": snapshotted, "skipped": skipped}

    @classmethod
    async def get_snapshot_stats(cls, session: SessionDep) -> list:
        stmt = (
            select(
                col(Alliance.id).label("alliance_id"),
                col(Alliance.name).label("alliance_name"),
                col(Alliance.created_at).label("created_at"),
                func.count(col(War.snapshotted_at)).label("war_count"),
                func.max(case((col(War.status) == WarStatus.ENDED, col(War.created_at)))).label(
                    "last_war_at"
                ),
            )
            .outerjoin(War, col(War.alliance_id) == Alliance.id)
            .where(col(Alliance.deleted_at).is_(None))
            .group_by(col(Alliance.id), Alliance.name, Alliance.created_at)
        )
        result = await session.exec(stmt)
        return [row._asdict() for row in result.all()]
