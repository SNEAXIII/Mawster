import logging
from typing import Annotated

from fastapi import APIRouter, Cookie, Response

from src.dto.auth.dto_token import LoginResponse, RefreshTokenRequest
from src.dto.auth.dto_utilisateurs import (
    DiscordLoginRequest,
    DiscordSignInRequest,
    GoogleLoginRequest,
    GoogleSignInRequest,
    ProviderCodeRequest,
    ProviderLink,
    ProvidersResponse,
    UserProfile,
)
from src.Messages.jwt_messages import MISSING_TOKEN_EXCEPTION
from src.models import User
from src.security.secrets import IS_PROD
from src.services.account.UserService import UserService
from src.services.auth.DiscordAuthService import DiscordAuthService
from src.services.auth.GoogleAuthService import GoogleAuthService
from src.services.auth.JWTService import JWTService
from src.services.auth.OAuthService import OAuthService
from src.utils.auth_deps import CurrentUser
from src.utils.db import SessionDep
from src.utils.logging_config import audit_log
from src.utils.session_cookies import REFRESH_COOKIE, clear_session_cookies, set_session_cookies

logger = logging.getLogger(__name__)

auth_controller = APIRouter(
    prefix="/auth",
    tags=["Auth"],
)


def _session_answer(
    user: User, response: Response, *, in_cookies: bool
) -> LoginResponse | UserProfile:
    """The token pair, in the body or in HttpOnly cookies, never both: a script reads the body."""
    access_token = JWTService.create_access_token(user)
    refresh_token = JWTService.create_refresh_token(user)
    if not in_cookies:
        return LoginResponse(access_token=access_token, refresh_token=refresh_token)
    set_session_cookies(response, access_token, refresh_token)
    return UserProfile.model_validate(user, from_attributes=True)


async def _sign_in(
    service: type[OAuthService],
    data: DiscordLoginRequest | GoogleLoginRequest | ProviderCodeRequest,
    session: SessionDep,
    response: Response,
) -> LoginResponse | UserProfile:
    by_code = isinstance(data, ProviderCodeRequest)
    provider_token = await service.exchange_code(data.code) if by_code else data.access_token
    profile = await service.verify_token(provider_token)
    user = await service.get_or_create_user(session, profile)
    audit_log("auth.login", user_id=str(user.id), detail=f"method={service.PROVIDER}")
    return _session_answer(user, response, in_cookies=by_code)


@auth_controller.get("/session", response_model=UserProfile)
async def read_users_me(
    current_user: CurrentUser,
):
    return current_user


@auth_controller.get("/providers")
async def list_providers() -> ProvidersResponse:
    """What the sign-in page may offer; the front appends its own `state` to each URL."""
    return ProvidersResponse(
        dev_login=not IS_PROD,
        providers=[
            ProviderLink(name=service.PROVIDER, authorize_url=url)
            for service in (DiscordAuthService, GoogleAuthService)
            if (url := service.authorize_url())
        ],
    )


@auth_controller.post("/discord", status_code=200)
async def discord_login(
    discord_data: DiscordSignInRequest, session: SessionDep, response: Response
) -> LoginResponse | UserProfile:
    """Authentification via Discord OAuth2.

    `access_token` (serveur NextAuth) : les JWT sont dans la reponse.
    `code` (callback du navigateur) : les JWT sont dans des cookies, la reponse est le profil.
    Dans les deux cas le token Discord est verifie aupres de l'API Discord : aucune
    donnee profil n'est acceptee directement du client.
    """
    return await _sign_in(DiscordAuthService, discord_data, session, response)


@auth_controller.post("/google", status_code=200)
async def google_login(
    google_data: GoogleSignInRequest, session: SessionDep, response: Response
) -> LoginResponse | UserProfile:
    """Authentification via Google OAuth2, avec les deux memes formes que Discord."""
    return await _sign_in(GoogleAuthService, google_data, session, response)


@auth_controller.post("/refresh", status_code=200)
async def refresh_access_token(
    session: SessionDep,
    response: Response,
    body: RefreshTokenRequest | None = None,
    refresh_cookie: Annotated[str | None, Cookie(alias=REFRESH_COOKIE)] = None,
) -> LoginResponse | UserProfile:
    """Trade a refresh token for a new pair, answered the way it came: JSON body or cookie."""
    refresh_token = body.refresh_token if body else refresh_cookie or None
    if refresh_token is None:
        raise MISSING_TOKEN_EXCEPTION
    data = JWTService.decode_refresh_token(refresh_token)
    user_id = data.get("user_id")
    user = await UserService.get_user_by_id_with_validity_check(session, user_id)
    await UserService.record_refresh(session, user)
    audit_log("auth.refresh", user_id=str(user.id), detail="method=refresh_token")
    return _session_answer(user, response, in_cookies=body is None)


@auth_controller.post("/logout", status_code=204)
async def logout(response: Response) -> None:
    """Drop both cookies; a token copied elsewhere stays valid until it expires."""
    clear_session_cookies(response)
