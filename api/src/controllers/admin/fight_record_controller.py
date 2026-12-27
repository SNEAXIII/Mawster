import uuid
from typing import Annotated

from fastapi import APIRouter, Depends, HTTPException, Query
from starlette import status as http_status

from src.dto.admin.dto_fight_record import PaginatedFightRecordsResponse
from src.enums.FightRecordSortField import FightRecordSortField
from src.enums.FightRecordSource import FightRecordSource
from src.enums.SeasonFormat import SeasonFormat
from src.enums.SeasonSelectorType import SeasonSelectorType
from src.enums.SortOrder import SortOrder
from src.services.auth.AuthService import AuthService
from src.services.knowledge.FightRecordService import FightRecordService
from src.utils.auth_deps import CurrentUser
from src.utils.db import SessionDep

fight_record_controller = APIRouter(
    prefix="/fight-records",
    tags=["Fight Records"],
    dependencies=[
        Depends(AuthService.get_current_user_in_jwt),
    ],
)


@fight_record_controller.get("", response_model=PaginatedFightRecordsResponse)
async def list_fight_records(
    session: SessionDep,
    current_user: CurrentUser,
    champion_id: Annotated[uuid.UUID | None, Query()] = None,
    defender_champion_id: Annotated[uuid.UUID | None, Query()] = None,
    node_number: Annotated[int | None, Query(ge=1, le=50)] = None,
    tier: Annotated[int | None, Query()] = None,
    season_selector: Annotated[SeasonSelectorType | None, Query()] = None,
    season_id: Annotated[uuid.UUID | None, Query()] = None,
    season_format: Annotated[SeasonFormat | None, Query()] = None,
    alliance_id: Annotated[uuid.UUID | None, Query()] = None,
    battlegroup: Annotated[int | None, Query(ge=1, le=3)] = None,
    game_account_pseudo: Annotated[str | None, Query()] = None,
    planning_error_only: Annotated[bool | None, Query()] = None,
    assisted: Annotated[bool | None, Query()] = None,
    exclude_war_id: Annotated[uuid.UUID | None, Query()] = None,
    page: Annotated[int, Query(ge=1)] = 1,
    size: Annotated[int, Query(ge=1, le=100)] = 20,
    source: Annotated[FightRecordSource, Query()] = FightRecordSource.ALL,
    sort_by: Annotated[FightRecordSortField, Query()] = FightRecordSortField.CREATED_AT,
    sort_order: Annotated[SortOrder, Query()] = SortOrder.DESC,
):
    accessible_ids = await FightRecordService.get_accessible_alliance_ids(session, current_user.id)
    if not accessible_ids:
        raise HTTPException(
            status_code=http_status.HTTP_403_FORBIDDEN,
            detail="User must belong to or visit an alliance",
        )
    return await FightRecordService.get_fight_records(
        session,
        accessible_alliance_ids=accessible_ids,
        source=source,
        champion_id=champion_id,
        defender_champion_id=defender_champion_id,
        node_number=node_number,
        tier=tier,
        season_selector=season_selector,
        season_id=season_id,
        season_format=season_format,
        alliance_id=alliance_id,
        battlegroup=battlegroup,
        game_account_pseudo=game_account_pseudo,
        planning_error_only=planning_error_only,
        assisted=assisted,
        exclude_war_id=exclude_war_id,
        page=page,
        size=size,
        sort_by=sort_by,
        sort_order=sort_order,
    )
