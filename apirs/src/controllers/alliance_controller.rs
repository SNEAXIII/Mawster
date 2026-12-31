//! `/alliances/*`: core, members and ranks, invitations, visitors, roster.

use crate::dto::path_dto::{AlliancePlayerPath, InvitationPath};
use crate::shared::openapi::{ErrorResponse, MessageResponse, Tagged, ValidationErrorResponse};
use axum::Json;
use axum::extract::State;
use axum::response::{IntoResponse, Response};
use http::StatusCode;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;
use uuid::Uuid;

use crate::dto::alliance_dto::RosterFilters;
use crate::dto::alliance_dto::{
    AllianceCreateRequest, AllianceDeleteRequest, AllianceInvitationCreateRequest,
    AllianceInvitationResponse, AllianceListingResponse, AllianceMyRolesResponse, AllianceResponse,
    AllianceRosterEntryResponse, AllianceSetGroupRequest, AllianceUpdateEloRequest,
    AllianceUpdateRequest, AllianceUpdateTierRequest, AllianceVisitorResponse,
    GameAccountIdRequest, InvitableAccountResponse,
};
use crate::dto::game_account_dto::GameAccountResponse;
use crate::extractors::current_user_extractor::CurrentUser;
use crate::services::access_service::{self, ALLIANCE_NOT_FOUND, NOT_ALLIANCE_MEMBER, Rank};
use crate::services::alliance_service;
use crate::services::{alliance_roster_service, invitation_service, visitor_service};
use crate::shared::error::{ApiResult, forbidden, not_found};
use crate::shared::extract::{Body, Path, Query};
use crate::state::AppState;

const TAG: &str = "Alliances";

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(my_invitations))
        .routes(routes!(accept_invitation))
        .routes(routes!(decline_invitation))
        .routes(routes!(invite, alliance_invitations))
        .routes(routes!(cancel_invitation))
        .routes(routes!(eligible_owners))
        .routes(routes!(eligible_members))
        .routes(routes!(eligible_visitors))
        .routes(routes!(create, list_all))
        .routes(routes!(mine))
        .routes(routes!(my_visited))
        .routes(routes!(my_roles))
        .routes(routes!(accessible))
        .routes(routes!(get_one, update, delete_one))
        .routes(routes!(update_elo))
        .routes(routes!(update_tier))
        .routes(routes!(remove_member))
        .routes(routes!(add_officer, remove_officer))
        .routes(routes!(add_strategist, remove_strategist))
        .routes(routes!(transfer_ownership))
        .routes(routes!(set_group))
        .routes(routes!(visitors))
        .routes(routes!(leave_as_visitor))
        .routes(routes!(kick_visitor))
        .routes(routes!(roster))
        .tagged(TAG)
}

type Ok<T> = ApiResult<Json<T>>;

/// Pending invitations addressed to the caller's accounts.
#[utoipa::path(
    get,
    path = "/alliances/my-invitations",
    responses(
        (status = 200, description = "Invitations", body = Vec<AllianceInvitationResponse>),
    ),
)]
async fn my_invitations(
    CurrentUser(user): CurrentUser,
    State(state): State<AppState>,
) -> Ok<Vec<AllianceInvitationResponse>> {
    Ok(Json(
        invitation_service::for_user(&state.pool, user.id).await?,
    ))
}

/// Join as member or visitor, as the invitation says.
#[utoipa::path(
    post,
    path = "/alliances/invitations/{invitation_id}/accept",
    responses(
        (status = 200, description = "Accepted invitation", body = AllianceInvitationResponse),
        (status = 400, description = "Invitation no longer pending", body = ErrorResponse),
        (status = 403, description = "Invitation not for the caller's account", body = ErrorResponse),
        (status = 404, description = "Unknown invitation", body = ErrorResponse),
        (status = 409, description = "Account already in the alliance or visiting it, or alliance full", body = ErrorResponse),
    ),
)]
async fn accept_invitation(
    CurrentUser(user): CurrentUser,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> Ok<AllianceInvitationResponse> {
    Ok(Json(
        invitation_service::accept(&state.pool, id, user.id).await?,
    ))
}

#[utoipa::path(
    post,
    path = "/alliances/invitations/{invitation_id}/decline",
    responses(
        (status = 200, description = "Declined invitation", body = AllianceInvitationResponse),
        (status = 400, description = "Invitation no longer pending", body = ErrorResponse),
        (status = 403, description = "Invitation not for the caller's account", body = ErrorResponse),
        (status = 404, description = "Unknown invitation", body = ErrorResponse),
    ),
)]
async fn decline_invitation(
    CurrentUser(user): CurrentUser,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> Ok<AllianceInvitationResponse> {
    Ok(Json(
        invitation_service::decline(&state.pool, id, user.id).await?,
    ))
}

/// Officers invite a game account as member or visitor.
#[utoipa::path(
    post,
    path = "/alliances/{alliance_id}/invitations",
    request_body = AllianceInvitationCreateRequest,
    responses(
        (status = 201, description = "Invitation", body = AllianceInvitationResponse),
        (status = 403, description = "Member below officer rank", body = ErrorResponse),
        (status = 404, description = "Unknown alliance, or caller not in it", body = ErrorResponse),
        (status = 409, description = "Already invited, in an alliance or visiting", body = ErrorResponse),
    ),
)]
async fn invite(
    CurrentUser(user): CurrentUser,
    State(state): State<AppState>,
    Path(alliance_id): Path<Uuid>,
    Body(body): Body<AllianceInvitationCreateRequest>,
) -> ApiResult<(StatusCode, Json<AllianceInvitationResponse>)> {
    alliance_service::get_live(&state.pool, alliance_id).await?;
    access_service::guard_rank(&state.pool, alliance_id, user.id, Rank::Officer).await?;
    let invitation = invitation_service::create(
        &state.pool,
        alliance_id,
        body.game_account_id,
        user.id,
        body.kind,
    )
    .await?;
    Ok((StatusCode::CREATED, Json(invitation)))
}

/// Pending invitations sent by the alliance.
#[utoipa::path(
    get,
    path = "/alliances/{alliance_id}/invitations",
    responses(
        (status = 200, description = "Invitations", body = Vec<AllianceInvitationResponse>),
        (status = 403, description = "Member below officer rank", body = ErrorResponse),
        (status = 404, description = "Unknown alliance, or caller not in it", body = ErrorResponse),
    ),
)]
async fn alliance_invitations(
    CurrentUser(user): CurrentUser,
    State(state): State<AppState>,
    Path(alliance_id): Path<Uuid>,
) -> Ok<Vec<AllianceInvitationResponse>> {
    access_service::guard_rank(&state.pool, alliance_id, user.id, Rank::Officer).await?;
    Ok(Json(
        invitation_service::for_alliance(&state.pool, alliance_id).await?,
    ))
}

#[utoipa::path(
    delete,
    path = "/alliances/{alliance_id}/invitations/{invitation_id}",
    params(InvitationPath),
    responses(
        (status = 200, description = "Invitation cancelled", body = MessageResponse),
        (status = 400, description = "Invitation no longer pending", body = ErrorResponse),
        (status = 403, description = "Member below officer rank, or invitation of another alliance", body = ErrorResponse),
        (status = 404, description = "Unknown alliance or invitation", body = ErrorResponse),
    ),
)]
async fn cancel_invitation(
    CurrentUser(user): CurrentUser,
    State(state): State<AppState>,
    Path(path): Path<InvitationPath>,
) -> Ok<MessageResponse> {
    alliance_service::get_live(&state.pool, path.alliance_id).await?;
    access_service::guard_rank(&state.pool, path.alliance_id, user.id, Rank::Officer).await?;
    invitation_service::cancel(&state.pool, path.invitation_id, path.alliance_id).await?;
    Ok(Json(MessageResponse::new("Invitation cancelled")))
}

/// The caller's accounts that could found an alliance.
#[utoipa::path(
    get,
    path = "/alliances/eligible-owners",
    responses(
        (status = 200, description = "Accounts", body = Vec<GameAccountResponse>),
    ),
)]
async fn eligible_owners(
    CurrentUser(user): CurrentUser,
    State(state): State<AppState>,
) -> Ok<Vec<GameAccountResponse>> {
    Ok(Json(
        alliance_service::eligible_owners(&state.pool, user.id).await?,
    ))
}

/// Accounts that can be invited as members.
#[utoipa::path(
    get,
    path = "/alliances/{alliance_id}/eligible-members",
    responses(
        (status = 200, description = "Accounts", body = Vec<InvitableAccountResponse>),
        (status = 403, description = "Member below officer rank", body = ErrorResponse),
        (status = 404, description = "Unknown alliance, or caller not in it", body = ErrorResponse),
    ),
)]
async fn eligible_members(
    CurrentUser(user): CurrentUser,
    State(state): State<AppState>,
    Path(alliance_id): Path<Uuid>,
) -> Ok<Vec<InvitableAccountResponse>> {
    access_service::guard_rank(&state.pool, alliance_id, user.id, Rank::Officer).await?;
    Ok(Json(alliance_service::eligible_members(&state.pool).await?))
}

/// Accounts that can be invited as visitors.
#[utoipa::path(
    get,
    path = "/alliances/{alliance_id}/eligible-visitors",
    responses(
        (status = 200, description = "Accounts", body = Vec<InvitableAccountResponse>),
        (status = 403, description = "Member below officer rank", body = ErrorResponse),
        (status = 404, description = "Unknown alliance, or caller not in it", body = ErrorResponse),
    ),
)]
async fn eligible_visitors(
    CurrentUser(user): CurrentUser,
    State(state): State<AppState>,
    Path(alliance_id): Path<Uuid>,
) -> Ok<Vec<InvitableAccountResponse>> {
    access_service::guard_rank(&state.pool, alliance_id, user.id, Rank::Officer).await?;
    Ok(Json(
        alliance_service::eligible_visitors(&state.pool, alliance_id).await?,
    ))
}

/// Found an alliance owned by one of the caller's accounts.
#[utoipa::path(
    post,
    path = "/alliances",
    request_body = AllianceCreateRequest,
    responses(
        (status = 201, description = "Alliance", body = AllianceResponse),
        (status = 403, description = "Owner account not the caller's", body = ErrorResponse),
        (status = 404, description = "Unknown owner account", body = ErrorResponse),
        (status = 409, description = "Owner account already in an alliance", body = ErrorResponse),
    ),
)]
async fn create(
    CurrentUser(user): CurrentUser,
    State(state): State<AppState>,
    Body(body): Body<AllianceCreateRequest>,
) -> ApiResult<(StatusCode, Json<AllianceResponse>)> {
    let alliance =
        alliance_service::create(&state.pool, &body.name, &body.tag, body.owner_id, user.id)
            .await?;
    Ok((StatusCode::CREATED, Json(alliance)))
}

/// Every live alliance, facade only.
#[utoipa::path(
    get,
    path = "/alliances",
    responses(
        (status = 200, description = "Alliances", body = Vec<AllianceListingResponse>),
    ),
)]
async fn list_all(
    _user: CurrentUser,
    State(state): State<AppState>,
) -> Ok<Vec<AllianceListingResponse>> {
    Ok(Json(alliance_service::list_all(&state.pool).await?))
}

/// Alliances the caller's accounts are members of.
#[utoipa::path(
    get,
    path = "/alliances/mine",
    responses(
        (status = 200, description = "Alliances", body = Vec<AllianceResponse>),
    ),
)]
async fn mine(
    CurrentUser(user): CurrentUser,
    State(state): State<AppState>,
) -> Ok<Vec<AllianceResponse>> {
    Ok(Json(alliance_service::mine(&state.pool, user.id).await?))
}

/// Alliances the caller's accounts visit.
#[utoipa::path(
    get,
    path = "/alliances/my-visited",
    responses(
        (status = 200, description = "Alliances", body = Vec<AllianceResponse>),
    ),
)]
async fn my_visited(
    CurrentUser(user): CurrentUser,
    State(state): State<AppState>,
) -> Ok<Vec<AllianceResponse>> {
    Ok(Json(
        alliance_service::my_visited(&state.pool, user.id).await?,
    ))
}

/// The caller's rank in each alliance.
#[utoipa::path(
    get,
    path = "/alliances/my-roles",
    responses(
        (status = 200, description = "Roles", body = AllianceMyRolesResponse),
    ),
)]
async fn my_roles(
    CurrentUser(user): CurrentUser,
    State(state): State<AppState>,
) -> Ok<AllianceMyRolesResponse> {
    Ok(Json(
        alliance_service::my_roles(&state.pool, user.id).await?,
    ))
}

/// Alliances the caller is a member or visitor of.
#[utoipa::path(
    get,
    path = "/alliances/accessible",
    responses(
        (status = 200, description = "Alliances", body = Vec<AllianceResponse>),
    ),
)]
async fn accessible(
    CurrentUser(user): CurrentUser,
    State(state): State<AppState>,
) -> Ok<Vec<AllianceResponse>> {
    Ok(Json(
        alliance_service::accessible(&state.pool, user.id).await?,
    ))
}

/// Members and visitors get the whole alliance; anyone else only its facade (`AllianceListingResponse` fields).
#[utoipa::path(
    get,
    path = "/alliances/{alliance_id}",
    responses(
        (status = 200, description = "Alliance", body = AllianceResponse),
        (status = 404, description = "Unknown alliance", body = ErrorResponse),
    ),
)]
async fn get_one(
    CurrentUser(user): CurrentUser,
    State(state): State<AppState>,
    Path(alliance_id): Path<Uuid>,
) -> ApiResult<Response> {
    let alliance = alliance_service::load_or_404(&state.pool, alliance_id).await?;
    if !access_service::is_visitor(&state.pool, user.id, alliance_id).await? {
        return Ok(Json(alliance.public).into_response());
    }
    Ok(Json(alliance).into_response())
}

/// Rename; owner only.
#[utoipa::path(
    put,
    path = "/alliances/{alliance_id}",
    request_body = AllianceUpdateRequest,
    responses(
        (status = 200, description = "Alliance", body = AllianceResponse),
        (status = 403, description = "Member below owner rank", body = ErrorResponse),
        (status = 404, description = "Unknown alliance, or caller not in it", body = ErrorResponse),
    ),
)]
async fn update(
    CurrentUser(user): CurrentUser,
    State(state): State<AppState>,
    Path(alliance_id): Path<Uuid>,
    Body(body): Body<AllianceUpdateRequest>,
) -> Ok<AllianceResponse> {
    alliance_service::get_live(&state.pool, alliance_id).await?;
    access_service::guard_rank(&state.pool, alliance_id, user.id, Rank::Owner).await?;
    Ok(Json(
        alliance_service::update_name_tag(&state.pool, alliance_id, &body.name, &body.tag).await?,
    ))
}

/// `session.get`: a deleted alliance passes this first check, as in Python.
async fn any_alliance(state: &AppState, alliance_id: Uuid) -> ApiResult<()> {
    alliance_service::find_row(&state.pool, alliance_id, true)
        .await?
        .ok_or_else(|| not_found(ALLIANCE_NOT_FOUND))?;
    Ok(())
}

#[utoipa::path(
    patch,
    path = "/alliances/{alliance_id}/elo",
    request_body = AllianceUpdateEloRequest,
    responses(
        (status = 200, description = "Alliance", body = AllianceResponse),
        (status = 403, description = "Member below officer rank", body = ErrorResponse),
        (status = 404, description = "Unknown alliance, or caller not in it", body = ErrorResponse),
    ),
)]
async fn update_elo(
    CurrentUser(user): CurrentUser,
    State(state): State<AppState>,
    Path(alliance_id): Path<Uuid>,
    Body(body): Body<AllianceUpdateEloRequest>,
) -> Ok<AllianceResponse> {
    any_alliance(&state, alliance_id).await?;
    access_service::guard_rank(&state.pool, alliance_id, user.id, Rank::Officer).await?;
    Ok(Json(
        alliance_service::update_elo(&state.pool, alliance_id, body.elo).await?,
    ))
}

#[utoipa::path(
    patch,
    path = "/alliances/{alliance_id}/tier",
    request_body = AllianceUpdateTierRequest,
    responses(
        (status = 200, description = "Alliance", body = AllianceResponse),
        (status = 403, description = "Member below officer rank", body = ErrorResponse),
        (status = 404, description = "Unknown alliance, or caller not in it", body = ErrorResponse),
    ),
)]
async fn update_tier(
    CurrentUser(user): CurrentUser,
    State(state): State<AppState>,
    Path(alliance_id): Path<Uuid>,
    Body(body): Body<AllianceUpdateTierRequest>,
) -> Ok<AllianceResponse> {
    any_alliance(&state, alliance_id).await?;
    access_service::guard_rank(&state.pool, alliance_id, user.id, Rank::Officer).await?;
    Ok(Json(
        alliance_service::update_tier(&state.pool, alliance_id, body.tier).await?,
    ))
}

/// Owner only, once alone, confirming with the alliance name.
#[utoipa::path(
    delete,
    path = "/alliances/{alliance_id}",
    request_body = AllianceDeleteRequest,
    responses(
        (status = 204, description = "Alliance deleted"),
        (status = 400, description = "Confirmation name does not match", body = ErrorResponse),
        (status = 403, description = "Member below owner rank", body = ErrorResponse),
        (status = 404, description = "Unknown alliance, or caller not in it", body = ErrorResponse),
        (status = 409, description = "Other members remain", body = ErrorResponse),
    ),
)]
async fn delete_one(
    CurrentUser(user): CurrentUser,
    State(state): State<AppState>,
    Path(alliance_id): Path<Uuid>,
    Body(body): Body<AllianceDeleteRequest>,
) -> ApiResult<StatusCode> {
    let alliance = alliance_service::get_live(&state.pool, alliance_id).await?;
    access_service::guard_rank(&state.pool, alliance_id, user.id, Rank::Owner).await?;
    alliance_service::delete(&state.pool, &alliance, &body.name).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Kick a member, or leave when it is the caller's own account.
#[utoipa::path(
    delete,
    path = "/alliances/{alliance_id}/members/{game_account_id}",
    params(AlliancePlayerPath),
    responses(
        (status = 200, description = "Alliance", body = AllianceResponse),
        (status = 400, description = "Cannot remove the owner", body = ErrorResponse),
        (status = 403, description = "Not allowed to remove this member", body = ErrorResponse),
        (status = 404, description = "Unknown alliance or not a member", body = ErrorResponse),
    ),
)]
async fn remove_member(
    CurrentUser(user): CurrentUser,
    State(state): State<AppState>,
    Path(path): Path<AlliancePlayerPath>,
) -> Ok<AllianceResponse> {
    let alliance = alliance_service::get_live(&state.pool, path.alliance_id).await?;
    alliance_service::guard_can_remove_member(
        &state.pool,
        &alliance,
        user.id,
        path.game_account_id,
    )
    .await?;
    Ok(Json(
        alliance_service::remove_member(&state.pool, path.alliance_id, path.game_account_id)
            .await?,
    ))
}

#[utoipa::path(
    post,
    path = "/alliances/{alliance_id}/officers",
    request_body = GameAccountIdRequest,
    responses(
        (status = 201, description = "Alliance", body = AllianceResponse),
        (status = 400, description = "Account is not a member", body = ErrorResponse),
        (status = 403, description = "Member below owner rank", body = ErrorResponse),
        (status = 404, description = "Unknown alliance, or caller not in it", body = ErrorResponse),
        (status = 409, description = "Already an officer", body = ErrorResponse),
    ),
)]
async fn add_officer(
    CurrentUser(user): CurrentUser,
    State(state): State<AppState>,
    Path(alliance_id): Path<Uuid>,
    Body(body): Body<GameAccountIdRequest>,
) -> ApiResult<(StatusCode, Json<AllianceResponse>)> {
    alliance_service::get_live(&state.pool, alliance_id).await?;
    access_service::guard_rank(&state.pool, alliance_id, user.id, Rank::Owner).await?;
    Ok((
        StatusCode::CREATED,
        Json(alliance_service::add_officer(&state.pool, alliance_id, body.game_account_id).await?),
    ))
}

#[utoipa::path(
    delete,
    path = "/alliances/{alliance_id}/officers",
    request_body = GameAccountIdRequest,
    responses(
        (status = 200, description = "Alliance", body = AllianceResponse),
        (status = 403, description = "Member below owner rank", body = ErrorResponse),
        (status = 404, description = "Unknown alliance, or caller not in it", body = ErrorResponse),
    ),
)]
async fn remove_officer(
    CurrentUser(user): CurrentUser,
    State(state): State<AppState>,
    Path(alliance_id): Path<Uuid>,
    Body(body): Body<GameAccountIdRequest>,
) -> Ok<AllianceResponse> {
    alliance_service::get_live(&state.pool, alliance_id).await?;
    access_service::guard_rank(&state.pool, alliance_id, user.id, Rank::Owner).await?;
    Ok(Json(
        alliance_service::remove_officer(&state.pool, alliance_id, body.game_account_id).await?,
    ))
}

#[utoipa::path(
    post,
    path = "/alliances/{alliance_id}/strategists",
    request_body = GameAccountIdRequest,
    responses(
        (status = 201, description = "Alliance", body = AllianceResponse),
        (status = 400, description = "Account is not a member", body = ErrorResponse),
        (status = 403, description = "Member below officer rank", body = ErrorResponse),
        (status = 404, description = "Unknown alliance, or caller not in it", body = ErrorResponse),
        (status = 409, description = "Already a strategist or an officer", body = ErrorResponse),
    ),
)]
async fn add_strategist(
    CurrentUser(user): CurrentUser,
    State(state): State<AppState>,
    Path(alliance_id): Path<Uuid>,
    Body(body): Body<GameAccountIdRequest>,
) -> ApiResult<(StatusCode, Json<AllianceResponse>)> {
    alliance_service::get_live(&state.pool, alliance_id).await?;
    access_service::guard_rank(&state.pool, alliance_id, user.id, Rank::Officer).await?;
    Ok((
        StatusCode::CREATED,
        Json(
            alliance_service::add_strategist(&state.pool, alliance_id, body.game_account_id)
                .await?,
        ),
    ))
}

#[utoipa::path(
    delete,
    path = "/alliances/{alliance_id}/strategists",
    request_body = GameAccountIdRequest,
    responses(
        (status = 200, description = "Alliance", body = AllianceResponse),
        (status = 403, description = "Member below officer rank", body = ErrorResponse),
        (status = 404, description = "Unknown alliance, or caller not in it", body = ErrorResponse),
    ),
)]
async fn remove_strategist(
    CurrentUser(user): CurrentUser,
    State(state): State<AppState>,
    Path(alliance_id): Path<Uuid>,
    Body(body): Body<GameAccountIdRequest>,
) -> Ok<AllianceResponse> {
    alliance_service::get_live(&state.pool, alliance_id).await?;
    access_service::guard_rank(&state.pool, alliance_id, user.id, Rank::Officer).await?;
    Ok(Json(
        alliance_service::remove_strategist(&state.pool, alliance_id, body.game_account_id).await?,
    ))
}

/// Hand the alliance to one of its officers.
#[utoipa::path(
    patch,
    path = "/alliances/{alliance_id}/owner",
    request_body = GameAccountIdRequest,
    responses(
        (status = 200, description = "Alliance", body = AllianceResponse),
        (status = 403, description = "Caller not the owner, or target not an officer", body = ErrorResponse),
        (status = 404, description = "Unknown alliance, or caller not in it", body = ErrorResponse),
    ),
)]
async fn transfer_ownership(
    CurrentUser(user): CurrentUser,
    State(state): State<AppState>,
    Path(alliance_id): Path<Uuid>,
    Body(body): Body<GameAccountIdRequest>,
) -> Ok<AllianceResponse> {
    alliance_service::get_live(&state.pool, alliance_id).await?;
    access_service::guard_rank(&state.pool, alliance_id, user.id, Rank::Owner).await?;
    Ok(Json(
        alliance_service::transfer_ownership(&state.pool, alliance_id, body.game_account_id)
            .await?,
    ))
}

/// Move a member to battlegroup 1, 2, 3 or none.
#[utoipa::path(
    patch,
    path = "/alliances/{alliance_id}/members/{game_account_id}/group",
    params(AlliancePlayerPath),
    request_body = AllianceSetGroupRequest,
    responses(
        (status = 200, description = "Alliance", body = AllianceResponse),
        (status = 400, description = "Group out of range", body = ErrorResponse),
        (status = 403, description = "Member below officer rank", body = ErrorResponse),
        (status = 404, description = "Unknown alliance, or caller not in it", body = ErrorResponse),
        (status = 409, description = "Battlegroup full", body = ErrorResponse),
    ),
)]
async fn set_group(
    CurrentUser(user): CurrentUser,
    State(state): State<AppState>,
    Path(path): Path<AlliancePlayerPath>,
    Body(body): Body<AllianceSetGroupRequest>,
) -> Ok<AllianceResponse> {
    alliance_service::get_live(&state.pool, path.alliance_id).await?;
    access_service::guard_rank(&state.pool, path.alliance_id, user.id, Rank::Officer).await?;
    Ok(Json(
        alliance_service::set_member_group(
            &state.pool,
            path.alliance_id,
            path.game_account_id,
            body.group,
        )
        .await?,
    ))
}

#[utoipa::path(
    get,
    path = "/alliances/{alliance_id}/visitors",
    responses(
        (status = 200, description = "Visitors", body = Vec<AllianceVisitorResponse>),
        (status = 403, description = "Caller not a member or visitor", body = ErrorResponse),
        (status = 404, description = "Unknown alliance", body = ErrorResponse),
    ),
)]
async fn visitors(
    CurrentUser(user): CurrentUser,
    State(state): State<AppState>,
    Path(alliance_id): Path<Uuid>,
) -> Ok<Vec<AllianceVisitorResponse>> {
    access_service::guard_visitor(&state.pool, alliance_id, user.id).await?;
    Ok(Json(
        visitor_service::visitors(&state.pool, alliance_id).await?,
    ))
}

#[utoipa::path(
    delete,
    path = "/alliances/{alliance_id}/visitors/me",
    responses(
        (status = 204, description = "Left"),
        (status = 403, description = "Caller not visiting", body = ErrorResponse),
        (status = 404, description = "Not visiting this alliance", body = ErrorResponse),
    ),
)]
async fn leave_as_visitor(
    CurrentUser(user): CurrentUser,
    State(state): State<AppState>,
    Path(alliance_id): Path<Uuid>,
) -> ApiResult<StatusCode> {
    let account = access_service::visitor_account(&state.pool, alliance_id, user.id)
        .await?
        .ok_or_else(|| forbidden(NOT_ALLIANCE_MEMBER))?;
    visitor_service::remove_visitor(&state.pool, alliance_id, account).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    delete,
    path = "/alliances/{alliance_id}/visitors/{game_account_id}",
    params(AlliancePlayerPath),
    responses(
        (status = 204, description = "Visitor removed"),
        (status = 403, description = "Member below officer rank", body = ErrorResponse),
        (status = 404, description = "Unknown alliance, or caller not in it", body = ErrorResponse),
    ),
)]
async fn kick_visitor(
    CurrentUser(user): CurrentUser,
    State(state): State<AppState>,
    Path(path): Path<AlliancePlayerPath>,
) -> ApiResult<StatusCode> {
    alliance_service::get_live(&state.pool, path.alliance_id).await?;
    access_service::guard_rank(&state.pool, path.alliance_id, user.id, Rank::Officer).await?;
    visitor_service::remove_visitor(&state.pool, path.alliance_id, path.game_account_id).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Every member's roster, filterable; members and visitors.
#[utoipa::path(
    get,
    path = "/alliances/{alliance_id}/roster",
    params(RosterFilters),
    responses(
        (status = 200, description = "Roster entries", body = Vec<AllianceRosterEntryResponse>),
        (status = 403, description = "Caller not a member or visitor", body = ErrorResponse),
        (status = 404, description = "Unknown alliance", body = ErrorResponse),
        (status = 422, description = "Invalid query", body = ValidationErrorResponse),
    ),
)]
async fn roster(
    CurrentUser(user): CurrentUser,
    State(state): State<AppState>,
    Path(alliance_id): Path<Uuid>,
    Query(filters): Query<RosterFilters>,
) -> Ok<Vec<AllianceRosterEntryResponse>> {
    access_service::guard_visitor(&state.pool, alliance_id, user.id).await?;
    Ok(Json(
        alliance_roster_service::roster(&state.pool, alliance_id, &filters).await?,
    ))
}
