import uuid
from typing import Annotated

from fastapi import APIRouter, Depends, Query
from starlette import status as http_status

from src.dto.admin.dto_feedback import FeedbackStatusUpdate, FeedbackUnreadCount, PaginatedFeedback
from src.enums.FeedbackArea import FeedbackArea
from src.enums.FeedbackStatus import FeedbackStatus
from src.enums.FeedbackTopic import FeedbackTopic
from src.services.admin.FeedbackAdminService import FeedbackAdminService
from src.services.auth.AuthService import AuthService
from src.utils.audited_route import AuditedRoute
from src.utils.db import SessionDep

feedback_admin_controller = APIRouter(
    prefix="/admin/feedback",
    tags=["Feedback (Admin)"],
    route_class=AuditedRoute,
    dependencies=[
        Depends(AuthService.require_admin),
        Depends(AuthService.get_current_user_in_jwt),
    ],
)


@feedback_admin_controller.get("", response_model=PaginatedFeedback)
async def list_feedback(
    session: SessionDep,
    topic: FeedbackTopic | None = None,
    area: FeedbackArea | None = None,
    season_id: uuid.UUID | None = None,
    status: FeedbackStatus | None = None,
    page: Annotated[int, Query(ge=1)] = 1,
    size: Annotated[int, Query(ge=1, le=100)] = 20,
):
    return await FeedbackAdminService.list_feedback(
        session, topic=topic, area=area, season_id=season_id, status=status, page=page, size=size
    )


@feedback_admin_controller.get("/unread-count", response_model=FeedbackUnreadCount)
async def count_unread_feedback(session: SessionDep):
    return FeedbackUnreadCount(count=await FeedbackAdminService.count_unread(session))


@feedback_admin_controller.patch("/{feedback_id}", status_code=http_status.HTTP_204_NO_CONTENT)
async def set_feedback_status(
    session: SessionDep, feedback_id: uuid.UUID, payload: FeedbackStatusUpdate
):
    await FeedbackAdminService.set_status(session, feedback_id, payload.status)
