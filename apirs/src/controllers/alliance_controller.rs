//! `/alliances/*`: core, members and ranks, invitations, visitors, roster.

use crate::shared::openapi::{ErrorResponse, MessageResponse, ValidationErrorResponse, Tagged};
use utoipa_axum::routes;
use utoipa_axum::router::OpenApiRouter;
use axum::Json;
use axum::extract::State;
use axum::response::{IntoResponse, Response};
use http::StatusCode;
use uuid::Uuid;

use crate::dto::alliance_dto::{
    AllianceCreateRequest, AllianceDeleteRequest, AllianceInvitationCreateRequest, AllianceInvitationResponse,
    AllianceListingResponse, AllianceMyRolesResponse, AllianceResponse, AllianceRosterEntryResponse,
    AllianceSetGroupRequest, AllianceUpdateEloRequest, AllianceUpdateRequest, AllianceUpdateTierRequest,
    AllianceVisitorResponse, GameAccountIdRequest, InvitableAccountResponse,
};
use crate::dto::game_account_dto::GameAccountResponse;
use crate::extractors::current_user_extractor::CurrentUser;
use crate::services::access_service::{self, ALLIANCE_NOT_FOUND, NOT_ALLIANCE_MEMBER, Rank};
use crate::services::alliance_social_service::{self as social, RosterFilters};
use crate::services::alliance_service as service;
use crate::shared::error::{ApiResult, forbidden, not_found};
use crate::shared::extract::{Json as Body, Path, Query};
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
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
    ),
)]
async fn my_invitations(CurrentUser(user): CurrentUser, State(s): State<AppState>) -> Ok<Vec<AllianceInvitationResponse>> {
    Ok(Json(social::for_user(&s.pool, user.id).await?))
}

/// Join as member or visitor, as the invitation says.
#[utoipa::path(
    post,
    path = "/alliances/invitations/{invitation_id}/accept",
    params(("invitation_id" = Uuid, Path)),
    responses(
        (status = 200, description = "Accepted invitation", body = AllianceInvitationResponse),
        (status = 400, description = "Invitation no longer pending", body = ErrorResponse),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Invitation not for the caller's account", body = ErrorResponse),
        (status = 404, description = "Unknown invitation", body = ErrorResponse),
        (status = 409, description = "Account already in the alliance or visiting it, or alliance full", body = ErrorResponse),
    ),
)]
async fn accept_invitation(CurrentUser(user): CurrentUser, State(s): State<AppState>, Path(id): Path<Uuid>) -> Ok<AllianceInvitationResponse> {
    Ok(Json(social::accept(&s.pool, id, user.id).await?))
}

#[utoipa::path(
    post,
    path = "/alliances/invitations/{invitation_id}/decline",
    params(("invitation_id" = Uuid, Path)),
    responses(
        (status = 200, description = "Declined invitation", body = AllianceInvitationResponse),
        (status = 400, description = "Invitation no longer pending", body = ErrorResponse),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Invitation not for the caller's account", body = ErrorResponse),
        (status = 404, description = "Unknown invitation", body = ErrorResponse),
    ),
)]
async fn decline_invitation(CurrentUser(user): CurrentUser, State(s): State<AppState>, Path(id): Path<Uuid>) -> Ok<AllianceInvitationResponse> {
    Ok(Json(social::decline(&s.pool, id, user.id).await?))
}

/// Officers invite a game account as member or visitor.
#[utoipa::path(
    post,
    path = "/alliances/{alliance_id}/invitations",
    params(("alliance_id" = Uuid, Path)),
    request_body = AllianceInvitationCreateRequest,
    responses(
        (status = 201, description = "Invitation", body = AllianceInvitationResponse),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Member below officer rank", body = ErrorResponse),
        (status = 404, description = "Unknown alliance, or caller not in it", body = ErrorResponse),
        (status = 409, description = "Already invited, in an alliance or visiting", body = ErrorResponse),
        (status = 422, description = "Invalid body", body = ValidationErrorResponse),
    ),
)]
async fn invite(
    CurrentUser(user): CurrentUser,
    State(s): State<AppState>,
    Path(alliance_id): Path<Uuid>,
    Body(body): Body<AllianceInvitationCreateRequest>,
) -> ApiResult<(StatusCode, Json<AllianceInvitationResponse>)> {
    service::require_live(&s.pool, alliance_id).await?;
    access_service::require_rank(&s.pool, alliance_id, user.id, Rank::Officer).await?;
    let invitation = social::create(&s.pool, alliance_id, body.game_account_id, user.id, body.kind).await?;
    Ok((StatusCode::CREATED, Json(invitation)))
}

/// Pending invitations sent by the alliance.
#[utoipa::path(
    get,
    path = "/alliances/{alliance_id}/invitations",
    params(("alliance_id" = Uuid, Path)),
    responses(
        (status = 200, description = "Invitations", body = Vec<AllianceInvitationResponse>),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Member below officer rank", body = ErrorResponse),
        (status = 404, description = "Unknown alliance, or caller not in it", body = ErrorResponse),
    ),
)]
async fn alliance_invitations(CurrentUser(user): CurrentUser, State(s): State<AppState>, Path(alliance_id): Path<Uuid>) -> Ok<Vec<AllianceInvitationResponse>> {
    access_service::require_rank(&s.pool, alliance_id, user.id, Rank::Officer).await?;
    Ok(Json(social::for_alliance(&s.pool, alliance_id).await?))
}

#[utoipa::path(
    delete,
    path = "/alliances/{alliance_id}/invitations/{invitation_id}",
    params(("alliance_id" = Uuid, Path), ("invitation_id" = Uuid, Path)),
    responses(
        (status = 200, description = "Invitation cancelled", body = MessageResponse),
        (status = 400, description = "Invitation no longer pending", body = ErrorResponse),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Member below officer rank, or invitation of another alliance", body = ErrorResponse),
        (status = 404, description = "Unknown alliance or invitation", body = ErrorResponse),
    ),
)]
async fn cancel_invitation(
    CurrentUser(user): CurrentUser,
    State(s): State<AppState>,
    Path((alliance_id, invitation_id)): Path<(Uuid, Uuid)>,
) -> Ok<MessageResponse> {
    service::require_live(&s.pool, alliance_id).await?;
    access_service::require_rank(&s.pool, alliance_id, user.id, Rank::Officer).await?;
    social::cancel(&s.pool, invitation_id, alliance_id).await?;
    Ok(Json(MessageResponse::new("Invitation cancelled")))
}

/// The caller's accounts that could found an alliance.
#[utoipa::path(
    get,
    path = "/alliances/eligible-owners",
    responses(
        (status = 200, description = "Accounts", body = Vec<GameAccountResponse>),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
    ),
)]
async fn eligible_owners(CurrentUser(user): CurrentUser, State(s): State<AppState>) -> Ok<Vec<GameAccountResponse>> {
    Ok(Json(service::eligible_owners(&s.pool, user.id).await?))
}

/// Accounts that can be invited as members.
#[utoipa::path(
    get,
    path = "/alliances/{alliance_id}/eligible-members",
    params(("alliance_id" = Uuid, Path)),
    responses(
        (status = 200, description = "Accounts", body = Vec<InvitableAccountResponse>),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Member below officer rank", body = ErrorResponse),
        (status = 404, description = "Unknown alliance, or caller not in it", body = ErrorResponse),
    ),
)]
async fn eligible_members(CurrentUser(user): CurrentUser, State(s): State<AppState>, Path(alliance_id): Path<Uuid>) -> Ok<Vec<InvitableAccountResponse>> {
    access_service::require_rank(&s.pool, alliance_id, user.id, Rank::Officer).await?;
    Ok(Json(service::eligible_members(&s.pool).await?))
}

/// Accounts that can be invited as visitors.
#[utoipa::path(
    get,
    path = "/alliances/{alliance_id}/eligible-visitors",
    params(("alliance_id" = Uuid, Path)),
    responses(
        (status = 200, description = "Accounts", body = Vec<InvitableAccountResponse>),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Member below officer rank", body = ErrorResponse),
        (status = 404, description = "Unknown alliance, or caller not in it", body = ErrorResponse),
    ),
)]
async fn eligible_visitors(CurrentUser(user): CurrentUser, State(s): State<AppState>, Path(alliance_id): Path<Uuid>) -> Ok<Vec<InvitableAccountResponse>> {
    access_service::require_rank(&s.pool, alliance_id, user.id, Rank::Officer).await?;
    Ok(Json(service::eligible_visitors(&s.pool, alliance_id).await?))
}

/// Found an alliance owned by one of the caller's accounts.
#[utoipa::path(
    post,
    path = "/alliances",
    request_body = AllianceCreateRequest,
    responses(
        (status = 201, description = "Alliance", body = AllianceResponse),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Owner account not the caller's", body = ErrorResponse),
        (status = 404, description = "Unknown owner account", body = ErrorResponse),
        (status = 409, description = "Owner account already in an alliance", body = ErrorResponse),
        (status = 422, description = "Invalid body", body = ValidationErrorResponse),
    ),
)]
async fn create(CurrentUser(user): CurrentUser, State(s): State<AppState>, Body(body): Body<AllianceCreateRequest>) -> ApiResult<(StatusCode, Json<AllianceResponse>)> {
    let alliance = service::create(&s.pool, &body.name, &body.tag, body.owner_id, user.id).await?;
    Ok((StatusCode::CREATED, Json(alliance)))
}

/// Every live alliance, facade only.
#[utoipa::path(
    get,
    path = "/alliances",
    responses(
        (status = 200, description = "Alliances", body = Vec<AllianceListingResponse>),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
    ),
)]
async fn list_all(_user: CurrentUser, State(s): State<AppState>) -> Ok<Vec<AllianceListingResponse>> {
    Ok(Json(service::list_all(&s.pool).await?))
}

/// Alliances the caller's accounts are members of.
#[utoipa::path(
    get,
    path = "/alliances/mine",
    responses(
        (status = 200, description = "Alliances", body = Vec<AllianceResponse>),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
    ),
)]
async fn mine(CurrentUser(user): CurrentUser, State(s): State<AppState>) -> Ok<Vec<AllianceResponse>> {
    Ok(Json(service::mine(&s.pool, user.id).await?))
}

/// Alliances the caller's accounts visit.
#[utoipa::path(
    get,
    path = "/alliances/my-visited",
    responses(
        (status = 200, description = "Alliances", body = Vec<AllianceResponse>),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
    ),
)]
async fn my_visited(CurrentUser(user): CurrentUser, State(s): State<AppState>) -> Ok<Vec<AllianceResponse>> {
    Ok(Json(service::my_visited(&s.pool, user.id).await?))
}

/// The caller's rank in each alliance.
#[utoipa::path(
    get,
    path = "/alliances/my-roles",
    responses(
        (status = 200, description = "Roles", body = AllianceMyRolesResponse),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
    ),
)]
async fn my_roles(CurrentUser(user): CurrentUser, State(s): State<AppState>) -> Ok<AllianceMyRolesResponse> {
    Ok(Json(service::my_roles(&s.pool, user.id).await?))
}

/// Alliances the caller is a member or visitor of.
#[utoipa::path(
    get,
    path = "/alliances/accessible",
    responses(
        (status = 200, description = "Alliances", body = Vec<AllianceResponse>),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
    ),
)]
async fn accessible(CurrentUser(user): CurrentUser, State(s): State<AppState>) -> Ok<Vec<AllianceResponse>> {
    Ok(Json(service::accessible(&s.pool, user.id).await?))
}

/// Members and visitors get the whole alliance; anyone else only its facade (`AllianceListingResponse` fields).
#[utoipa::path(
    get,
    path = "/alliances/{alliance_id}",
    params(("alliance_id" = Uuid, Path)),
    responses(
        (status = 200, description = "Alliance", body = AllianceResponse),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 404, description = "Unknown alliance", body = ErrorResponse),
    ),
)]
async fn get_one(CurrentUser(user): CurrentUser, State(s): State<AppState>, Path(alliance_id): Path<Uuid>) -> ApiResult<Response> {
    let alliance = service::load_or_404(&s.pool, alliance_id).await?;
    if !access_service::is_visitor(&s.pool, user.id, alliance_id).await? {
        return Ok(Json(alliance.public).into_response());
    }
    Ok(Json(alliance).into_response())
}

/// Rename; owner only.
#[utoipa::path(
    put,
    path = "/alliances/{alliance_id}",
    params(("alliance_id" = Uuid, Path)),
    request_body = AllianceUpdateRequest,
    responses(
        (status = 200, description = "Alliance", body = AllianceResponse),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Member below owner rank", body = ErrorResponse),
        (status = 404, description = "Unknown alliance, or caller not in it", body = ErrorResponse),
        (status = 422, description = "Invalid body", body = ValidationErrorResponse),
    ),
)]
async fn update(CurrentUser(user): CurrentUser, State(s): State<AppState>, Path(alliance_id): Path<Uuid>, Body(body): Body<AllianceUpdateRequest>) -> Ok<AllianceResponse> {
    service::require_live(&s.pool, alliance_id).await?;
    access_service::require_rank(&s.pool, alliance_id, user.id, Rank::Owner).await?;
    Ok(Json(service::update_name_tag(&s.pool, alliance_id, &body.name, &body.tag).await?))
}

/// `session.get`: a deleted alliance passes this first check, as in Python.
async fn any_alliance(s: &AppState, alliance_id: Uuid) -> ApiResult<()> {
    service::find_row(&s.pool, alliance_id, true).await?.ok_or_else(|| not_found(ALLIANCE_NOT_FOUND))?;
    Ok(())
}

#[utoipa::path(
    patch,
    path = "/alliances/{alliance_id}/elo",
    params(("alliance_id" = Uuid, Path)),
    request_body = AllianceUpdateEloRequest,
    responses(
        (status = 200, description = "Alliance", body = AllianceResponse),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Member below officer rank", body = ErrorResponse),
        (status = 404, description = "Unknown alliance, or caller not in it", body = ErrorResponse),
        (status = 422, description = "Invalid body", body = ValidationErrorResponse),
    ),
)]
async fn update_elo(CurrentUser(user): CurrentUser, State(s): State<AppState>, Path(alliance_id): Path<Uuid>, Body(body): Body<AllianceUpdateEloRequest>) -> Ok<AllianceResponse> {
    any_alliance(&s, alliance_id).await?;
    access_service::require_rank(&s.pool, alliance_id, user.id, Rank::Officer).await?;
    Ok(Json(service::update_elo(&s.pool, alliance_id, body.elo).await?))
}

#[utoipa::path(
    patch,
    path = "/alliances/{alliance_id}/tier",
    params(("alliance_id" = Uuid, Path)),
    request_body = AllianceUpdateTierRequest,
    responses(
        (status = 200, description = "Alliance", body = AllianceResponse),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Member below officer rank", body = ErrorResponse),
        (status = 404, description = "Unknown alliance, or caller not in it", body = ErrorResponse),
        (status = 422, description = "Invalid body", body = ValidationErrorResponse),
    ),
)]
async fn update_tier(CurrentUser(user): CurrentUser, State(s): State<AppState>, Path(alliance_id): Path<Uuid>, Body(body): Body<AllianceUpdateTierRequest>) -> Ok<AllianceResponse> {
    any_alliance(&s, alliance_id).await?;
    access_service::require_rank(&s.pool, alliance_id, user.id, Rank::Officer).await?;
    Ok(Json(service::update_tier(&s.pool, alliance_id, body.tier).await?))
}

/// Owner only, once alone, confirming with the alliance name.
#[utoipa::path(
    delete,
    path = "/alliances/{alliance_id}",
    params(("alliance_id" = Uuid, Path)),
    request_body = AllianceDeleteRequest,
    responses(
        (status = 204, description = "Alliance deleted"),
        (status = 400, description = "Confirmation name does not match", body = ErrorResponse),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Member below owner rank", body = ErrorResponse),
        (status = 404, description = "Unknown alliance, or caller not in it", body = ErrorResponse),
        (status = 409, description = "Other members remain", body = ErrorResponse),
        (status = 422, description = "Invalid body", body = ValidationErrorResponse),
    ),
)]
async fn delete_one(CurrentUser(user): CurrentUser, State(s): State<AppState>, Path(alliance_id): Path<Uuid>, Body(body): Body<AllianceDeleteRequest>) -> ApiResult<StatusCode> {
    let alliance = service::require_live(&s.pool, alliance_id).await?;
    access_service::require_rank(&s.pool, alliance_id, user.id, Rank::Owner).await?;
    service::delete(&s.pool, &alliance, &body.name).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Kick a member, or leave when it is the caller's own account.
#[utoipa::path(
    delete,
    path = "/alliances/{alliance_id}/members/{game_account_id}",
    params(("alliance_id" = Uuid, Path), ("game_account_id" = Uuid, Path)),
    responses(
        (status = 200, description = "Alliance", body = AllianceResponse),
        (status = 400, description = "Cannot remove the owner", body = ErrorResponse),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Not allowed to remove this member", body = ErrorResponse),
        (status = 404, description = "Unknown alliance or not a member", body = ErrorResponse),
    ),
)]
async fn remove_member(CurrentUser(user): CurrentUser, State(s): State<AppState>, Path((alliance_id, game_account_id)): Path<(Uuid, Uuid)>) -> Ok<AllianceResponse> {
    let alliance = service::require_live(&s.pool, alliance_id).await?;
    service::assert_can_remove_member(&s.pool, &alliance, user.id, game_account_id).await?;
    Ok(Json(service::remove_member(&s.pool, alliance_id, game_account_id).await?))
}

#[utoipa::path(
    post,
    path = "/alliances/{alliance_id}/officers",
    params(("alliance_id" = Uuid, Path)),
    request_body = GameAccountIdRequest,
    responses(
        (status = 201, description = "Alliance", body = AllianceResponse),
        (status = 400, description = "Account is not a member", body = ErrorResponse),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Member below owner rank", body = ErrorResponse),
        (status = 404, description = "Unknown alliance, or caller not in it", body = ErrorResponse),
        (status = 409, description = "Already an officer", body = ErrorResponse),
        (status = 422, description = "Invalid body", body = ValidationErrorResponse),
    ),
)]
async fn add_officer(CurrentUser(user): CurrentUser, State(s): State<AppState>, Path(alliance_id): Path<Uuid>, Body(body): Body<GameAccountIdRequest>) -> ApiResult<(StatusCode, Json<AllianceResponse>)> {
    service::require_live(&s.pool, alliance_id).await?;
    access_service::require_rank(&s.pool, alliance_id, user.id, Rank::Owner).await?;
    Ok((StatusCode::CREATED, Json(service::add_officer(&s.pool, alliance_id, body.game_account_id).await?)))
}

#[utoipa::path(
    delete,
    path = "/alliances/{alliance_id}/officers",
    params(("alliance_id" = Uuid, Path)),
    request_body = GameAccountIdRequest,
    responses(
        (status = 200, description = "Alliance", body = AllianceResponse),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Member below owner rank", body = ErrorResponse),
        (status = 404, description = "Unknown alliance, or caller not in it", body = ErrorResponse),
        (status = 422, description = "Invalid body", body = ValidationErrorResponse),
    ),
)]
async fn remove_officer(CurrentUser(user): CurrentUser, State(s): State<AppState>, Path(alliance_id): Path<Uuid>, Body(body): Body<GameAccountIdRequest>) -> Ok<AllianceResponse> {
    service::require_live(&s.pool, alliance_id).await?;
    access_service::require_rank(&s.pool, alliance_id, user.id, Rank::Owner).await?;
    Ok(Json(service::remove_officer(&s.pool, alliance_id, body.game_account_id).await?))
}

#[utoipa::path(
    post,
    path = "/alliances/{alliance_id}/strategists",
    params(("alliance_id" = Uuid, Path)),
    request_body = GameAccountIdRequest,
    responses(
        (status = 201, description = "Alliance", body = AllianceResponse),
        (status = 400, description = "Account is not a member", body = ErrorResponse),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Member below officer rank", body = ErrorResponse),
        (status = 404, description = "Unknown alliance, or caller not in it", body = ErrorResponse),
        (status = 409, description = "Already a strategist or an officer", body = ErrorResponse),
        (status = 422, description = "Invalid body", body = ValidationErrorResponse),
    ),
)]
async fn add_strategist(CurrentUser(user): CurrentUser, State(s): State<AppState>, Path(alliance_id): Path<Uuid>, Body(body): Body<GameAccountIdRequest>) -> ApiResult<(StatusCode, Json<AllianceResponse>)> {
    service::require_live(&s.pool, alliance_id).await?;
    access_service::require_rank(&s.pool, alliance_id, user.id, Rank::Officer).await?;
    Ok((StatusCode::CREATED, Json(service::add_strategist(&s.pool, alliance_id, body.game_account_id).await?)))
}

#[utoipa::path(
    delete,
    path = "/alliances/{alliance_id}/strategists",
    params(("alliance_id" = Uuid, Path)),
    request_body = GameAccountIdRequest,
    responses(
        (status = 200, description = "Alliance", body = AllianceResponse),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Member below officer rank", body = ErrorResponse),
        (status = 404, description = "Unknown alliance, or caller not in it", body = ErrorResponse),
        (status = 422, description = "Invalid body", body = ValidationErrorResponse),
    ),
)]
async fn remove_strategist(CurrentUser(user): CurrentUser, State(s): State<AppState>, Path(alliance_id): Path<Uuid>, Body(body): Body<GameAccountIdRequest>) -> Ok<AllianceResponse> {
    service::require_live(&s.pool, alliance_id).await?;
    access_service::require_rank(&s.pool, alliance_id, user.id, Rank::Officer).await?;
    Ok(Json(service::remove_strategist(&s.pool, alliance_id, body.game_account_id).await?))
}

/// Hand the alliance to one of its officers.
#[utoipa::path(
    patch,
    path = "/alliances/{alliance_id}/owner",
    params(("alliance_id" = Uuid, Path)),
    request_body = GameAccountIdRequest,
    responses(
        (status = 200, description = "Alliance", body = AllianceResponse),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Caller not the owner, or target not an officer", body = ErrorResponse),
        (status = 404, description = "Unknown alliance, or caller not in it", body = ErrorResponse),
        (status = 422, description = "Invalid body", body = ValidationErrorResponse),
    ),
)]
async fn transfer_ownership(CurrentUser(user): CurrentUser, State(s): State<AppState>, Path(alliance_id): Path<Uuid>, Body(body): Body<GameAccountIdRequest>) -> Ok<AllianceResponse> {
    service::require_live(&s.pool, alliance_id).await?;
    access_service::require_rank(&s.pool, alliance_id, user.id, Rank::Owner).await?;
    Ok(Json(service::transfer_ownership(&s.pool, alliance_id, body.game_account_id).await?))
}

/// Move a member to battlegroup 1, 2, 3 or none.
#[utoipa::path(
    patch,
    path = "/alliances/{alliance_id}/members/{game_account_id}/group",
    params(("alliance_id" = Uuid, Path), ("game_account_id" = Uuid, Path)),
    request_body = AllianceSetGroupRequest,
    responses(
        (status = 200, description = "Alliance", body = AllianceResponse),
        (status = 400, description = "Group out of range", body = ErrorResponse),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Member below officer rank", body = ErrorResponse),
        (status = 404, description = "Unknown alliance, or caller not in it", body = ErrorResponse),
        (status = 409, description = "Battlegroup full", body = ErrorResponse),
        (status = 422, description = "Invalid body", body = ValidationErrorResponse),
    ),
)]
async fn set_group(
    CurrentUser(user): CurrentUser,
    State(s): State<AppState>,
    Path((alliance_id, game_account_id)): Path<(Uuid, Uuid)>,
    Body(body): Body<AllianceSetGroupRequest>,
) -> Ok<AllianceResponse> {
    service::require_live(&s.pool, alliance_id).await?;
    access_service::require_rank(&s.pool, alliance_id, user.id, Rank::Officer).await?;
    Ok(Json(service::set_member_group(&s.pool, alliance_id, game_account_id, body.group).await?))
}

#[utoipa::path(
    get,
    path = "/alliances/{alliance_id}/visitors",
    params(("alliance_id" = Uuid, Path)),
    responses(
        (status = 200, description = "Visitors", body = Vec<AllianceVisitorResponse>),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Caller not a member or visitor", body = ErrorResponse),
        (status = 404, description = "Unknown alliance", body = ErrorResponse),
    ),
)]
async fn visitors(CurrentUser(user): CurrentUser, State(s): State<AppState>, Path(alliance_id): Path<Uuid>) -> Ok<Vec<AllianceVisitorResponse>> {
    access_service::require_visitor(&s.pool, alliance_id, user.id).await?;
    Ok(Json(social::visitors(&s.pool, alliance_id).await?))
}

#[utoipa::path(
    delete,
    path = "/alliances/{alliance_id}/visitors/me",
    params(("alliance_id" = Uuid, Path)),
    responses(
        (status = 204, description = "Left"),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Caller not visiting", body = ErrorResponse),
        (status = 404, description = "Not visiting this alliance", body = ErrorResponse),
    ),
)]
async fn leave_as_visitor(CurrentUser(user): CurrentUser, State(s): State<AppState>, Path(alliance_id): Path<Uuid>) -> ApiResult<StatusCode> {
    let account = access_service::visitor_account(&s.pool, alliance_id, user.id)
        .await?
        .ok_or_else(|| forbidden(NOT_ALLIANCE_MEMBER))?;
    social::remove_visitor(&s.pool, alliance_id, account).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    delete,
    path = "/alliances/{alliance_id}/visitors/{game_account_id}",
    params(("alliance_id" = Uuid, Path), ("game_account_id" = Uuid, Path)),
    responses(
        (status = 204, description = "Visitor removed"),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Member below officer rank", body = ErrorResponse),
        (status = 404, description = "Unknown alliance, or caller not in it", body = ErrorResponse),
    ),
)]
async fn kick_visitor(CurrentUser(user): CurrentUser, State(s): State<AppState>, Path((alliance_id, game_account_id)): Path<(Uuid, Uuid)>) -> ApiResult<StatusCode> {
    service::require_live(&s.pool, alliance_id).await?;
    access_service::require_rank(&s.pool, alliance_id, user.id, Rank::Officer).await?;
    social::remove_visitor(&s.pool, alliance_id, game_account_id).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Every member's roster, filterable; members and visitors.
#[utoipa::path(
    get,
    path = "/alliances/{alliance_id}/roster",
    params(("alliance_id" = Uuid, Path), RosterFilters),
    responses(
        (status = 200, description = "Roster entries", body = Vec<AllianceRosterEntryResponse>),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorResponse),
        (status = 403, description = "Caller not a member or visitor", body = ErrorResponse),
        (status = 404, description = "Unknown alliance", body = ErrorResponse),
        (status = 422, description = "Invalid query", body = ValidationErrorResponse),
    ),
)]
async fn roster(
    CurrentUser(user): CurrentUser,
    State(s): State<AppState>,
    Path(alliance_id): Path<Uuid>,
    Query(filters): Query<RosterFilters>,
) -> Ok<Vec<AllianceRosterEntryResponse>> {
    access_service::require_visitor(&s.pool, alliance_id, user.id).await?;
    Ok(Json(social::roster(&s.pool, alliance_id, &filters).await?))
}
