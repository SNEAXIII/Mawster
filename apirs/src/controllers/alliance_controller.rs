//! `/alliances/*`: core, members and ranks, invitations, visitors, roster.

use axum::extract::State;
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, patch, post};
use axum::{Json, Router};
use http::StatusCode;
use serde_json::{Value, json};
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

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/alliances/my-invitations", get(my_invitations))
        .route("/alliances/invitations/{invitation_id}/accept", post(accept_invitation))
        .route("/alliances/invitations/{invitation_id}/decline", post(decline_invitation))
        .route("/alliances/{alliance_id}/invitations", post(invite).get(alliance_invitations))
        .route("/alliances/{alliance_id}/invitations/{invitation_id}", delete(cancel_invitation))
        .route("/alliances/eligible-owners", get(eligible_owners))
        .route("/alliances/{alliance_id}/eligible-members", get(eligible_members))
        .route("/alliances/{alliance_id}/eligible-visitors", get(eligible_visitors))
        .route("/alliances", post(create).get(list_all))
        .route("/alliances/mine", get(mine))
        .route("/alliances/my-visited", get(my_visited))
        .route("/alliances/my-roles", get(my_roles))
        .route("/alliances/accessible", get(accessible))
        .route("/alliances/{alliance_id}", get(get_one).put(update).delete(delete_one))
        .route("/alliances/{alliance_id}/elo", patch(update_elo))
        .route("/alliances/{alliance_id}/tier", patch(update_tier))
        .route("/alliances/{alliance_id}/members/{game_account_id}", delete(remove_member))
        .route("/alliances/{alliance_id}/officers", post(add_officer).delete(remove_officer))
        .route("/alliances/{alliance_id}/strategists", post(add_strategist).delete(remove_strategist))
        .route("/alliances/{alliance_id}/owner", patch(transfer_ownership))
        .route("/alliances/{alliance_id}/members/{game_account_id}/group", patch(set_group))
        .route("/alliances/{alliance_id}/visitors", get(visitors))
        .route("/alliances/{alliance_id}/visitors/me", delete(leave_as_visitor))
        .route("/alliances/{alliance_id}/visitors/{game_account_id}", delete(kick_visitor))
        .route("/alliances/{alliance_id}/roster", get(roster))
}

type Ok<T> = ApiResult<Json<T>>;

async fn my_invitations(CurrentUser(user): CurrentUser, State(s): State<AppState>) -> Ok<Vec<AllianceInvitationResponse>> {
    Ok(Json(social::for_user(&s.pool, user.id).await?))
}

async fn accept_invitation(CurrentUser(user): CurrentUser, State(s): State<AppState>, Path(id): Path<Uuid>) -> Ok<AllianceInvitationResponse> {
    Ok(Json(social::accept(&s.pool, id, user.id).await?))
}

async fn decline_invitation(CurrentUser(user): CurrentUser, State(s): State<AppState>, Path(id): Path<Uuid>) -> Ok<AllianceInvitationResponse> {
    Ok(Json(social::decline(&s.pool, id, user.id).await?))
}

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

async fn alliance_invitations(CurrentUser(user): CurrentUser, State(s): State<AppState>, Path(alliance_id): Path<Uuid>) -> Ok<Vec<AllianceInvitationResponse>> {
    access_service::require_rank(&s.pool, alliance_id, user.id, Rank::Officer).await?;
    Ok(Json(social::for_alliance(&s.pool, alliance_id).await?))
}

async fn cancel_invitation(
    CurrentUser(user): CurrentUser,
    State(s): State<AppState>,
    Path((alliance_id, invitation_id)): Path<(Uuid, Uuid)>,
) -> Ok<Value> {
    service::require_live(&s.pool, alliance_id).await?;
    access_service::require_rank(&s.pool, alliance_id, user.id, Rank::Officer).await?;
    social::cancel(&s.pool, invitation_id, alliance_id).await?;
    Ok(Json(json!({ "message": "Invitation cancelled" })))
}

async fn eligible_owners(CurrentUser(user): CurrentUser, State(s): State<AppState>) -> Ok<Vec<GameAccountResponse>> {
    Ok(Json(service::eligible_owners(&s.pool, user.id).await?))
}

async fn eligible_members(CurrentUser(user): CurrentUser, State(s): State<AppState>, Path(alliance_id): Path<Uuid>) -> Ok<Vec<InvitableAccountResponse>> {
    access_service::require_rank(&s.pool, alliance_id, user.id, Rank::Officer).await?;
    Ok(Json(service::eligible_members(&s.pool).await?))
}

async fn eligible_visitors(CurrentUser(user): CurrentUser, State(s): State<AppState>, Path(alliance_id): Path<Uuid>) -> Ok<Vec<InvitableAccountResponse>> {
    access_service::require_rank(&s.pool, alliance_id, user.id, Rank::Officer).await?;
    Ok(Json(service::eligible_visitors(&s.pool, alliance_id).await?))
}

async fn create(CurrentUser(user): CurrentUser, State(s): State<AppState>, Body(body): Body<AllianceCreateRequest>) -> ApiResult<(StatusCode, Json<AllianceResponse>)> {
    let alliance = service::create(&s.pool, &body.name, &body.tag, body.owner_id, user.id).await?;
    Ok((StatusCode::CREATED, Json(alliance)))
}

async fn list_all(CurrentUser(_): CurrentUser, State(s): State<AppState>) -> Ok<Vec<AllianceListingResponse>> {
    Ok(Json(service::list_all(&s.pool).await?))
}

async fn mine(CurrentUser(user): CurrentUser, State(s): State<AppState>) -> Ok<Vec<AllianceResponse>> {
    Ok(Json(service::mine(&s.pool, user.id).await?))
}

async fn my_visited(CurrentUser(user): CurrentUser, State(s): State<AppState>) -> Ok<Vec<AllianceResponse>> {
    Ok(Json(service::my_visited(&s.pool, user.id).await?))
}

async fn my_roles(CurrentUser(user): CurrentUser, State(s): State<AppState>) -> Ok<AllianceMyRolesResponse> {
    Ok(Json(service::my_roles(&s.pool, user.id).await?))
}

async fn accessible(CurrentUser(user): CurrentUser, State(s): State<AppState>) -> Ok<Vec<AllianceResponse>> {
    Ok(Json(service::accessible(&s.pool, user.id).await?))
}

/// Members and visitors get the interior; anyone else the facade.
async fn get_one(CurrentUser(user): CurrentUser, State(s): State<AppState>, Path(alliance_id): Path<Uuid>) -> ApiResult<Response> {
    let alliance = service::load_or_404(&s.pool, alliance_id).await?;
    if !access_service::is_visitor(&s.pool, user.id, alliance_id).await? {
        return Ok(Json(alliance.public).into_response());
    }
    Ok(Json(alliance).into_response())
}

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

async fn update_elo(CurrentUser(user): CurrentUser, State(s): State<AppState>, Path(alliance_id): Path<Uuid>, Body(body): Body<AllianceUpdateEloRequest>) -> Ok<AllianceResponse> {
    any_alliance(&s, alliance_id).await?;
    access_service::require_rank(&s.pool, alliance_id, user.id, Rank::Officer).await?;
    Ok(Json(service::update_elo(&s.pool, alliance_id, body.elo).await?))
}

async fn update_tier(CurrentUser(user): CurrentUser, State(s): State<AppState>, Path(alliance_id): Path<Uuid>, Body(body): Body<AllianceUpdateTierRequest>) -> Ok<AllianceResponse> {
    any_alliance(&s, alliance_id).await?;
    access_service::require_rank(&s.pool, alliance_id, user.id, Rank::Officer).await?;
    Ok(Json(service::update_tier(&s.pool, alliance_id, body.tier).await?))
}

async fn delete_one(CurrentUser(user): CurrentUser, State(s): State<AppState>, Path(alliance_id): Path<Uuid>, Body(body): Body<AllianceDeleteRequest>) -> ApiResult<StatusCode> {
    let alliance = service::require_live(&s.pool, alliance_id).await?;
    access_service::require_rank(&s.pool, alliance_id, user.id, Rank::Owner).await?;
    service::delete(&s.pool, &alliance, &body.name).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn remove_member(CurrentUser(user): CurrentUser, State(s): State<AppState>, Path((alliance_id, game_account_id)): Path<(Uuid, Uuid)>) -> Ok<AllianceResponse> {
    let alliance = service::require_live(&s.pool, alliance_id).await?;
    service::assert_can_remove_member(&s.pool, &alliance, user.id, game_account_id).await?;
    Ok(Json(service::remove_member(&s.pool, alliance_id, game_account_id).await?))
}

async fn add_officer(CurrentUser(user): CurrentUser, State(s): State<AppState>, Path(alliance_id): Path<Uuid>, Body(body): Body<GameAccountIdRequest>) -> ApiResult<(StatusCode, Json<AllianceResponse>)> {
    service::require_live(&s.pool, alliance_id).await?;
    access_service::require_rank(&s.pool, alliance_id, user.id, Rank::Owner).await?;
    Ok((StatusCode::CREATED, Json(service::add_officer(&s.pool, alliance_id, body.game_account_id).await?)))
}

async fn remove_officer(CurrentUser(user): CurrentUser, State(s): State<AppState>, Path(alliance_id): Path<Uuid>, Body(body): Body<GameAccountIdRequest>) -> Ok<AllianceResponse> {
    service::require_live(&s.pool, alliance_id).await?;
    access_service::require_rank(&s.pool, alliance_id, user.id, Rank::Owner).await?;
    Ok(Json(service::remove_officer(&s.pool, alliance_id, body.game_account_id).await?))
}

async fn add_strategist(CurrentUser(user): CurrentUser, State(s): State<AppState>, Path(alliance_id): Path<Uuid>, Body(body): Body<GameAccountIdRequest>) -> ApiResult<(StatusCode, Json<AllianceResponse>)> {
    service::require_live(&s.pool, alliance_id).await?;
    access_service::require_rank(&s.pool, alliance_id, user.id, Rank::Officer).await?;
    Ok((StatusCode::CREATED, Json(service::add_strategist(&s.pool, alliance_id, body.game_account_id).await?)))
}

async fn remove_strategist(CurrentUser(user): CurrentUser, State(s): State<AppState>, Path(alliance_id): Path<Uuid>, Body(body): Body<GameAccountIdRequest>) -> Ok<AllianceResponse> {
    service::require_live(&s.pool, alliance_id).await?;
    access_service::require_rank(&s.pool, alliance_id, user.id, Rank::Officer).await?;
    Ok(Json(service::remove_strategist(&s.pool, alliance_id, body.game_account_id).await?))
}

async fn transfer_ownership(CurrentUser(user): CurrentUser, State(s): State<AppState>, Path(alliance_id): Path<Uuid>, Body(body): Body<GameAccountIdRequest>) -> Ok<AllianceResponse> {
    service::require_live(&s.pool, alliance_id).await?;
    access_service::require_rank(&s.pool, alliance_id, user.id, Rank::Owner).await?;
    Ok(Json(service::transfer_ownership(&s.pool, alliance_id, body.game_account_id).await?))
}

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

async fn visitors(CurrentUser(user): CurrentUser, State(s): State<AppState>, Path(alliance_id): Path<Uuid>) -> Ok<Vec<AllianceVisitorResponse>> {
    access_service::require_visitor(&s.pool, alliance_id, user.id).await?;
    Ok(Json(social::visitors(&s.pool, alliance_id).await?))
}

async fn leave_as_visitor(CurrentUser(user): CurrentUser, State(s): State<AppState>, Path(alliance_id): Path<Uuid>) -> ApiResult<StatusCode> {
    let account = access_service::visitor_account(&s.pool, alliance_id, user.id)
        .await?
        .ok_or_else(|| forbidden(NOT_ALLIANCE_MEMBER))?;
    social::remove_visitor(&s.pool, alliance_id, account).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn kick_visitor(CurrentUser(user): CurrentUser, State(s): State<AppState>, Path((alliance_id, game_account_id)): Path<(Uuid, Uuid)>) -> ApiResult<StatusCode> {
    service::require_live(&s.pool, alliance_id).await?;
    access_service::require_rank(&s.pool, alliance_id, user.id, Rank::Officer).await?;
    social::remove_visitor(&s.pool, alliance_id, game_account_id).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn roster(
    CurrentUser(user): CurrentUser,
    State(s): State<AppState>,
    Path(alliance_id): Path<Uuid>,
    Query(filters): Query<RosterFilters>,
) -> Ok<Vec<AllianceRosterEntryResponse>> {
    access_service::require_visitor(&s.pool, alliance_id, user.id).await?;
    Ok(Json(social::roster(&s.pool, alliance_id, &filters).await?))
}
