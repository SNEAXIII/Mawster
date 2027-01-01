"""Integration tests for /auth endpoints.

Covers:
- GET /auth/session with Authorization header (valid, missing, expired, malformed)
- POST /auth/session with token body (deleted user, disabled user)
- POST /auth/discord
- Strict status code assertions
"""

import re

import httpx
import jwt as pyjwt
import pytest
from sqlmodel import select
from sqlmodel.ext.asyncio.session import AsyncSession

from main import app
from src.enums.LoginEventKind import LoginEventKind
from src.enums.Roles import Roles
from src.models import LoginLog, User
from src.models.Base import utcnow
from src.security.secrets import SECRET
from src.services.auth.DiscordAuthService import DiscordAuthService
from src.services.auth.GoogleAuthService import GoogleAuthService
from src.services.auth.JWTService import JWTService
from src.utils.db import get_session
from src.utils.email_hash import hash_email
from src.utils.session_cookies import ACCESS_COOKIE, REFRESH_COOKIE
from tests.integration.endpoints.setup.user_setup import (
    get_generic_user,
    push_one_user,
)
from tests.utils.utils_client import (
    create_auth_headers,
    execute_get_request,
    execute_post_request,
    get_test_client,
)
from tests.utils.utils_constant import USER_ID, USER_LOGIN
from tests.utils.utils_db import get_test_session, load_objects, sqlite_async_engine

app.dependency_overrides[get_session] = get_test_session

# --- Constants ---
REGEX_BEARER = re.compile(r"(eyJ[\da-zA-Z]+\.){2}[\w-]+")
TOKEN_TYPE = "bearer"
ENDPOINT_SESSION = "/auth/session"
ENDPOINT_DISCORD = "/auth/discord"
ENDPOINT_REFRESH = "/auth/refresh"
ENDPOINT_GOOGLE = "/auth/google"
ENDPOINT_LOGOUT = "/auth/logout"
ENDPOINT_PROVIDERS = "/auth/providers"
ENDPOINT_DEV_SESSION = "/dev/session"
ENDPOINT_DEV_USERS = "/dev/users"
ENDPOINT_DEV_LOGIN = "/dev/login"


# --- Utility functions ---
def _create_jwt(
    user_id=str(USER_ID),
    role=Roles.USER,
) -> str:
    """Create a valid JWT token for testing."""
    return JWTService.create_token({"user_id": user_id, "role": role, "type": "access"})


async def _post(route: str, **kwargs) -> httpx.Response:
    async with get_test_client() as client:
        return await client.post(route, **kwargs)


async def _login_log_kinds() -> list[LoginEventKind]:
    async with AsyncSession(sqlite_async_engine, expire_on_commit=False) as session:
        return [log.kind for log in (await session.exec(select(LoginLog))).all()]


# =========================================================================
# GET /auth/session (Authorization header based)
# =========================================================================


class TestGetSession:
    """GET /auth/session — header-based authentication."""

    @pytest.mark.asyncio
    async def test_valid_token_returns_200(self):
        await push_one_user()
        headers = create_auth_headers()
        response = await execute_get_request(ENDPOINT_SESSION, headers=headers)
        assert response.status_code == 200
        body = response.json()
        assert body["login"] == USER_LOGIN

    @pytest.mark.asyncio
    async def test_no_auth_header_returns_401(self):
        response = await execute_get_request(ENDPOINT_SESSION)
        assert response.status_code == 401

    @pytest.mark.asyncio
    async def test_malformed_token_returns_401(self):
        headers = {"Authorization": "Bearer not.a.valid.jwt"}
        response = await execute_get_request(ENDPOINT_SESSION, headers=headers)
        assert response.status_code == 401

    @pytest.mark.asyncio
    async def test_empty_bearer_returns_401(self):
        headers = {"Authorization": "Bearer "}
        response = await execute_get_request(ENDPOINT_SESSION, headers=headers)
        assert response.status_code in (401, 403)

    @pytest.mark.asyncio
    async def test_expired_token_returns_401(self):
        """An expired JWT should yield 401, not 200."""
        payload = {
            "user_id": str(USER_ID),
            "role": Roles.USER,
            "exp": 0,  # expired in 1970
        }
        token = pyjwt.encode(payload, SECRET.SECRET_KEY, algorithm="HS256")
        headers = {"Authorization": f"Bearer {token}"}
        response = await execute_get_request(ENDPOINT_SESSION, headers=headers)
        assert response.status_code == 401

    @pytest.mark.asyncio
    async def test_token_for_deleted_user_returns_error(self):
        """A valid token for a soft-deleted user must not return 200."""
        user = get_generic_user(is_base_id=True, deleted_at=utcnow())
        await load_objects([user])
        headers = create_auth_headers()
        response = await execute_get_request(ENDPOINT_SESSION, headers=headers)
        assert response.status_code == 401

    @pytest.mark.asyncio
    async def test_token_for_disabled_user_returns_error(self):
        """A valid token for a disabled user must not return 200."""
        user = get_generic_user(is_base_id=True, disabled_at=utcnow())
        await load_objects([user])
        headers = create_auth_headers()
        response = await execute_get_request(ENDPOINT_SESSION, headers=headers)
        assert response.status_code == 401

    @pytest.mark.asyncio
    async def test_token_for_nonexistent_user_returns_error(self):
        """Token with a login that doesn't exist in DB."""
        headers = create_auth_headers()
        response = await execute_get_request(ENDPOINT_SESSION, headers=headers)
        assert response.status_code == 401


# =========================================================================
# POST /auth/session (body-based)
# =========================================================================


class TestPostSession:
    """POST /dev/session — token in request body (dev only)."""

    @pytest.mark.asyncio
    async def test_valid_token_returns_200(self):
        await push_one_user()
        token = _create_jwt()
        response = await execute_post_request(ENDPOINT_DEV_SESSION, payload={"token": token})
        assert response.status_code == 200
        body = response.json()
        assert body["login"] == USER_LOGIN

    @pytest.mark.asyncio
    async def test_malformed_token_returns_401(self):
        response = await execute_post_request(ENDPOINT_DEV_SESSION, payload={"token": "garbage"})
        assert response.status_code == 401

    @pytest.mark.asyncio
    async def test_empty_token_returns_error(self):
        response = await execute_post_request(ENDPOINT_DEV_SESSION, payload={"token": ""})
        assert response.status_code == 401

    @pytest.mark.asyncio
    async def test_missing_token_field_returns_422(self):
        response = await execute_post_request(ENDPOINT_DEV_SESSION, payload={})
        assert response.status_code == 422

    @pytest.mark.asyncio
    async def test_deleted_user_token_returns_error(self):
        user = get_generic_user(is_base_id=True, deleted_at=utcnow())
        await load_objects([user])
        token = _create_jwt()
        response = await execute_post_request(ENDPOINT_DEV_SESSION, payload={"token": token})
        assert response.status_code == 401

    @pytest.mark.asyncio
    async def test_disabled_user_token_returns_error(self):
        user = get_generic_user(is_base_id=True, disabled_at=utcnow())
        await load_objects([user])
        token = _create_jwt()
        response = await execute_post_request(ENDPOINT_DEV_SESSION, payload={"token": token})
        assert response.status_code == 401


# =========================================================================
# POST /auth/discord
# =========================================================================


class TestDiscordLogin:
    """POST /auth/discord — Discord OAuth2 flow."""

    @pytest.mark.asyncio
    async def test_missing_access_token_returns_422(self):
        response = await execute_post_request(ENDPOINT_DISCORD, payload={})
        assert response.status_code == 422

    @pytest.mark.asyncio
    async def test_empty_access_token_returns_error(self):
        """An empty access_token should not succeed."""
        response = await execute_post_request(ENDPOINT_DISCORD, payload={"access_token": ""})
        # Discord API call will fail → 401 or 502
        assert response.status_code in (401, 502)

    @pytest.mark.asyncio
    async def test_valid_access_token_returns_tokens(self):
        """A non-empty access_token succeeds via the mocked Discord verifier."""
        response = await execute_post_request(
            ENDPOINT_DISCORD, payload={"access_token": "valid-discord-token"}
        )
        assert response.status_code == 200
        body = response.json()
        assert body["token_type"] == TOKEN_TYPE
        assert REGEX_BEARER.match(body["access_token"])
        assert REGEX_BEARER.match(body["refresh_token"])

    @pytest.mark.asyncio
    async def test_login_records_one_login_event(self):
        response = await execute_post_request(
            ENDPOINT_DISCORD, payload={"access_token": "valid-discord-token"}
        )
        assert response.status_code == 200
        assert await _login_log_kinds() == [LoginEventKind.LOGIN]

    @pytest.mark.asyncio
    async def test_login_rehashes_email_when_pepper_version_outdated(self):
        """Existing user with stale email_hash_version gets rehashed on login."""
        existing = User(
            login="oldpepperuser",
            email_hash=hash_email("test@example.com"),
            email_hash_version=0,
            discord_id="1",
            role=Roles.USER,
        )
        await load_objects([existing])

        response = await execute_post_request(
            ENDPOINT_DISCORD, payload={"access_token": "valid-discord-token"}
        )
        assert response.status_code == 200

    @pytest.mark.asyncio
    async def test_login_does_not_rehash_unverified_email_even_with_stale_pepper(self, monkeypatch):
        """A stale pepper version must never be the reason an unverified address gets hashed."""

        async def _fake_verify_unverified(cls, access_token):
            return {
                "id": 1,
                "username": "testuser",
                "email": "test@example.com",
                "verified": False,
            }

        monkeypatch.setattr(
            DiscordAuthService, "verify_token", classmethod(_fake_verify_unverified)
        )

        stale_hash = hash_email("test@example.com")
        existing = User(
            login="oldpepperuser",
            email_hash=stale_hash,
            email_hash_version=0,
            discord_id="1",
            role=Roles.USER,
        )
        await load_objects([existing])

        response = await execute_post_request(
            ENDPOINT_DISCORD, payload={"access_token": "valid-discord-token"}
        )
        assert response.status_code == 200

        async with AsyncSession(sqlite_async_engine, expire_on_commit=False) as session:
            refreshed = await session.get_one(User, existing.id)
            assert refreshed.email_hash == stale_hash
            assert refreshed.email_hash_version == 0

    @pytest.mark.asyncio
    async def test_links_discord_to_existing_google_account(self):
        """A Discord login on an address already held by a Google account links instead of failing."""
        existing = User(
            login="googleonlyuser",
            email_hash=hash_email("test@example.com"),
            google_id="google_abc",
            role=Roles.USER,
        )
        await load_objects([existing])

        response = await execute_post_request(
            ENDPOINT_DISCORD, payload={"access_token": "valid-discord-token"}
        )
        assert response.status_code == 200
        decoded = pyjwt.decode(
            response.json()["access_token"], SECRET.SECRET_KEY, algorithms=[SECRET.ALGORITHM]
        )
        assert decoded["user_id"] == str(existing.id)

    @pytest.mark.asyncio
    async def test_link_refused_when_account_disabled(self):
        """Linking never writes onto a disabled account."""
        existing = User(
            login="disableduser",
            email_hash=hash_email("test@example.com"),
            google_id="google_disabled",
            disabled_at=utcnow(),
            role=Roles.USER,
        )
        await load_objects([existing])

        response = await execute_post_request(
            ENDPOINT_DISCORD, payload={"access_token": "valid-discord-token"}
        )
        assert response.status_code == 409
        assert response.json()["message"]["code"] == "ACCOUNT_UNAVAILABLE"

    @pytest.mark.asyncio
    async def test_link_refused_when_account_deleted(self):
        """Linking never writes onto a deleted account."""
        existing = User(
            login="deleteduser",
            email_hash=hash_email("test@example.com"),
            google_id="google_deleted",
            deleted_at=utcnow(),
            role=Roles.USER,
        )
        await load_objects([existing])

        response = await execute_post_request(
            ENDPOINT_DISCORD, payload={"access_token": "valid-discord-token"}
        )
        assert response.status_code == 409
        assert response.json()["message"]["code"] == "ACCOUNT_UNAVAILABLE"

    @pytest.mark.asyncio
    @pytest.mark.parametrize("flag", ["disabled_at", "deleted_at"])
    async def test_login_refused_when_account_unavailable(self, flag):
        """A disabled or deleted account gets no token and no login log."""
        existing = User(login="gonebutlinked", discord_id="1", role=Roles.USER)
        setattr(existing, flag, utcnow())
        await load_objects([existing])

        response = await execute_post_request(
            ENDPOINT_DISCORD, payload={"access_token": "valid-discord-token"}
        )
        assert response.status_code == 409
        assert response.json()["message"]["code"] == "ACCOUNT_UNAVAILABLE"
        async with AsyncSession(sqlite_async_engine) as session:
            assert (await session.exec(select(LoginLog))).first() is None

    @pytest.mark.asyncio
    async def test_unverified_email_creates_separate_account_without_hash(self, monkeypatch):
        """An unverified address is never hashed, so it can never be used to reach another account."""

        async def _fake_verify(cls, access_token):
            return {
                "id": 999,
                "username": "unverified",
                "email": "test@example.com",
                "verified": False,
            }

        monkeypatch.setattr(DiscordAuthService, "verify_token", classmethod(_fake_verify))

        victim = User(
            login="victimuser",
            email_hash=hash_email("test@example.com"),
            google_id="google_victim",
            role=Roles.USER,
        )
        await load_objects([victim])

        response = await execute_post_request(
            ENDPOINT_DISCORD, payload={"access_token": "valid-discord-token"}
        )
        assert response.status_code == 200
        decoded = pyjwt.decode(
            response.json()["access_token"], SECRET.SECRET_KEY, algorithms=[SECRET.ALGORITHM]
        )
        assert decoded["user_id"] != str(victim.id)

        # A second unverified login on the same address must also succeed. It can
        # only do so if neither account stored a hash — two equal hashes would
        # collide on the unique constraint.
        async def _fake_verify_other(cls, access_token):
            return {
                "id": 1000,
                "username": "unverified2",
                "email": "test@example.com",
                "verified": False,
            }

        monkeypatch.setattr(DiscordAuthService, "verify_token", classmethod(_fake_verify_other))

        second = await execute_post_request(
            ENDPOINT_DISCORD, payload={"access_token": "valid-discord-token"}
        )
        assert second.status_code == 200
        second_decoded = pyjwt.decode(
            second.json()["access_token"], SECRET.SECRET_KEY, algorithms=[SECRET.ALGORITHM]
        )
        assert second_decoded["user_id"] not in (str(victim.id), decoded["user_id"])

    @pytest.mark.asyncio
    async def test_duplicate_email_hash_returns_409(self):
        """The address is held by an account that already has a different Discord id."""
        existing = User(
            login="otheruser",
            email_hash=hash_email("test@example.com"),
            discord_id="other_discord_999",
            role=Roles.USER,
        )
        await load_objects([existing])

        response = await execute_post_request(
            ENDPOINT_DISCORD, payload={"access_token": "valid-discord-token"}
        )
        assert response.status_code == 409
        assert response.json()["message"]["code"] == "PROVIDER_ALREADY_LINKED"


# =========================================================================
# POST /auth/google
# =========================================================================


class TestGoogleLogin:
    @pytest.mark.asyncio
    async def test_login_records_one_login_event(self, monkeypatch):
        async def _fake_verify(cls, access_token):
            return {"sub": "google_login_event", "email": "event@example.com"}

        monkeypatch.setattr(GoogleAuthService, "verify_token", classmethod(_fake_verify))

        response = await execute_post_request(
            ENDPOINT_GOOGLE, payload={"access_token": "any-google-token"}
        )
        assert response.status_code == 200
        assert await _login_log_kinds() == [LoginEventKind.LOGIN]

    @pytest.mark.asyncio
    async def test_login_rehashes_email_when_pepper_version_outdated(self, monkeypatch):

        async def _fake_verify(cls, access_token):
            return {"sub": "google_123", "email": "google@example.com"}

        monkeypatch.setattr(GoogleAuthService, "verify_token", classmethod(_fake_verify))

        existing = User(
            login="googlepepperuser",
            email_hash=hash_email("google@example.com"),
            email_hash_version=0,
            google_id="google_123",
            role=Roles.USER,
        )
        await load_objects([existing])

        response = await execute_post_request(
            ENDPOINT_GOOGLE, payload={"access_token": "any-google-token"}
        )
        assert response.status_code == 200

    @pytest.mark.asyncio
    async def test_links_google_to_existing_discord_account(self, monkeypatch):
        """The mirror case: a Google login lands on the account created via Discord."""

        async def _fake_verify(cls, access_token):
            return {
                "sub": "google_new",
                "email": "discorduser@example.com",
                "email_verified": True,
            }

        monkeypatch.setattr(GoogleAuthService, "verify_token", classmethod(_fake_verify))

        existing = User(
            login="discordonlyuser",
            email_hash=hash_email("discorduser@example.com"),
            discord_id="discord_xyz",
            role=Roles.USER,
        )
        await load_objects([existing])

        response = await execute_post_request(
            ENDPOINT_GOOGLE, payload={"access_token": "any-google-token"}
        )
        assert response.status_code == 200
        decoded = pyjwt.decode(
            response.json()["access_token"], SECRET.SECRET_KEY, algorithms=[SECRET.ALGORITHM]
        )
        assert decoded["user_id"] == str(existing.id)

    @pytest.mark.asyncio
    async def test_google_link_refused_when_provider_slot_taken(self, monkeypatch):
        """The matched account already has a different Google id — no link."""

        async def _fake_verify(cls, access_token):
            return {
                "sub": "google_new",
                "email": "taken@example.com",
                "email_verified": True,
            }

        monkeypatch.setattr(GoogleAuthService, "verify_token", classmethod(_fake_verify))

        existing = User(
            login="takenuser",
            email_hash=hash_email("taken@example.com"),
            google_id="google_original",
            role=Roles.USER,
        )
        await load_objects([existing])

        response = await execute_post_request(
            ENDPOINT_GOOGLE, payload={"access_token": "any-google-token"}
        )
        assert response.status_code == 409
        assert response.json()["message"]["code"] == "PROVIDER_ALREADY_LINKED"


# =========================================================================
# POST /auth/refresh — refresh token exchange
# =========================================================================


class TestRefreshToken:
    """POST /auth/refresh — exchange a refresh token for new tokens."""

    @pytest.mark.asyncio
    async def test_valid_refresh_returns_new_tokens(self):
        """A valid refresh token yields a fresh access + refresh pair."""
        await push_one_user()
        user = get_generic_user(is_base_id=True)
        refresh_token = JWTService.create_refresh_token(user)

        response = await execute_post_request(
            ENDPOINT_REFRESH, payload={"refresh_token": refresh_token}
        )
        assert response.status_code == 200
        body = response.json()
        assert body["token_type"] == TOKEN_TYPE
        assert REGEX_BEARER.match(body["access_token"])
        assert REGEX_BEARER.match(body["refresh_token"])
        assert await _login_log_kinds() == [LoginEventKind.REFRESH]

    @pytest.mark.asyncio
    async def test_access_token_as_refresh_returns_error(self):
        """An access token must not be accepted as a refresh token."""
        await push_one_user()
        access_token = _create_jwt()

        response = await execute_post_request(
            ENDPOINT_REFRESH, payload={"refresh_token": access_token}
        )
        assert response.status_code == 401
        assert await _login_log_kinds() == []

    @pytest.mark.asyncio
    async def test_garbage_refresh_returns_error(self):
        response = await execute_post_request(
            ENDPOINT_REFRESH, payload={"refresh_token": "not.a.token"}
        )
        assert response.status_code == 401
        assert await _login_log_kinds() == []

    @pytest.mark.asyncio
    async def test_expired_refresh_returns_error(self):
        payload = {"user_id": str(USER_ID), "type": "refresh", "exp": 0}
        token = pyjwt.encode(payload, SECRET.SECRET_KEY, algorithm="HS256")
        response = await execute_post_request(ENDPOINT_REFRESH, payload={"refresh_token": token})
        assert response.status_code == 401

    @pytest.mark.asyncio
    @pytest.mark.parametrize("flag", ["deleted_at", "disabled_at"])
    async def test_refresh_for_unavailable_user_returns_error(self, flag):
        user = get_generic_user(is_base_id=True, **{flag: utcnow()})
        await load_objects([user])
        refresh_token = JWTService.create_refresh_token(user)
        response = await execute_post_request(
            ENDPOINT_REFRESH, payload={"refresh_token": refresh_token}
        )
        assert response.status_code == 401
        assert await _login_log_kinds() == []

    @pytest.mark.asyncio
    async def test_missing_refresh_field_returns_error(self):
        response = await execute_post_request(ENDPOINT_REFRESH, payload={})
        assert response.status_code in (400, 422)


# =========================================================================
# HttpOnly cookie sessions
# =========================================================================

PROFILE_FIELDS = {"login", "role", "last_login_date", "created_at"}
SIGN_IN_ENDPOINTS = pytest.mark.parametrize("endpoint", [ENDPOINT_DISCORD, ENDPOINT_GOOGLE])


@pytest.fixture
def code_flow(monkeypatch):
    """Both providers configured; only the code "good" is accepted, and only its token is known."""
    monkeypatch.setattr(SECRET, "DISCORD_CLIENT_SECRET", "discord-secret")
    monkeypatch.setattr(SECRET, "GOOGLE_CLIENT_SECRET", "google-secret")
    discord_app, google_app = SECRET.DISCORD_CLIENT_ID, SECRET.GOOGLE_CLIENT_ID

    def _provider(request: httpx.Request) -> httpx.Response:
        if request.method == "POST":
            if b"code=good" not in request.content:
                return httpx.Response(400, json={"error": "invalid_grant"})
            return httpx.Response(200, json={"access_token": "provider-token"})
        if "provider-token" not in str(request.url) + request.headers.get("Authorization", ""):
            return httpx.Response(401)
        return httpx.Response(
            200,
            json={
                "application": {"id": discord_app},
                "aud": google_app,
                "id": "42",
                "sub": "42",
            },
        )

    real_client = httpx.AsyncClient
    monkeypatch.setattr(
        "src.services.auth.OAuthService.httpx.AsyncClient",
        lambda **kwargs: real_client(transport=httpx.MockTransport(_provider), **kwargs),
    )


def _assert_cookie_session(response: httpx.Response) -> None:
    assert response.status_code == 200
    assert set(response.json()) == PROFILE_FIELDS
    JWTService.decode_refresh_token(response.cookies[REFRESH_COOKIE])
    assert JWTService.decode_jwt(response.cookies[ACCESS_COOKIE])["type"] == "access"
    for cookie in response.headers.get_list("set-cookie"):
        assert "HttpOnly" in cookie


class TestCodeSignIn:
    @SIGN_IN_ENDPOINTS
    async def test_code_answers_cookies_and_the_profile(self, endpoint, code_flow):
        response = await _post(endpoint, json={"code": "good"})
        _assert_cookie_session(response)
        assert await _login_log_kinds() == [LoginEventKind.LOGIN]

    @SIGN_IN_ENDPOINTS
    async def test_refused_code_is_a_401(self, endpoint, code_flow):
        response = await _post(endpoint, json={"code": "bad"})
        assert response.status_code == 401
        assert "set-cookie" not in response.headers

    async def test_token_issued_to_another_application_is_a_401(self, code_flow, monkeypatch):
        monkeypatch.setattr(SECRET, "GOOGLE_CLIENT_ID", "another-app")
        response = await _post(ENDPOINT_GOOGLE, json={"code": "good"})
        assert response.status_code == 401

    @SIGN_IN_ENDPOINTS
    async def test_provider_without_secret_is_a_404(self, endpoint, monkeypatch):
        monkeypatch.setattr(SECRET, "DISCORD_CLIENT_SECRET", None)
        monkeypatch.setattr(SECRET, "GOOGLE_CLIENT_SECRET", None)
        response = await _post(endpoint, json={"code": "good"})
        assert response.status_code == 404

    @SIGN_IN_ENDPOINTS
    @pytest.mark.parametrize(
        "payload", [{"access_token": "token", "code": "good"}, {"code": ""}, {"code": None}]
    )
    async def test_both_fields_or_an_empty_code_is_a_422(self, endpoint, payload, code_flow):
        response = await _post(endpoint, json=payload)
        assert response.status_code == 422

    @SIGN_IN_ENDPOINTS
    async def test_neither_field_keeps_the_access_token_error(self, endpoint):
        response = await _post(endpoint, json={})
        assert response.status_code == 422
        assert response.json()["errors"] == {
            "access_token": {"type": "missing", "message": "Field required"}
        }

    @SIGN_IN_ENDPOINTS
    async def test_access_token_still_answers_the_tokens_without_cookies(self, endpoint, code_flow):
        response = await _post(endpoint, json={"access_token": "provider-token"})
        assert response.status_code == 200
        assert set(response.json()) == {"token_type", "access_token", "refresh_token"}
        assert "set-cookie" not in response.headers


class TestRefreshByCookie:
    async def test_cookie_answers_new_cookies_and_the_profile(self):
        await push_one_user()
        token = JWTService.create_refresh_token(get_generic_user(is_base_id=True))
        response = await _post(ENDPOINT_REFRESH, headers={"Cookie": f"{REFRESH_COOKIE}={token}"})
        _assert_cookie_session(response)
        assert response.json()["login"] == USER_LOGIN
        assert await _login_log_kinds() == [LoginEventKind.REFRESH]

    async def test_json_body_wins_and_keeps_its_answer(self):
        await push_one_user()
        token = JWTService.create_refresh_token(get_generic_user(is_base_id=True))
        response = await _post(
            ENDPOINT_REFRESH,
            json={"refresh_token": token},
            headers={"Cookie": f"{REFRESH_COOKIE}=garbage"},
        )
        assert response.status_code == 200
        assert set(response.json()) == {"token_type", "access_token", "refresh_token"}
        assert "set-cookie" not in response.headers

    async def test_json_body_without_the_field_keeps_its_422_even_with_a_cookie(self):
        response = await _post(
            ENDPOINT_REFRESH, json={}, headers={"Cookie": f"{REFRESH_COOKIE}=garbage"}
        )
        assert response.status_code == 422
        assert response.json()["errors"] == {
            "refresh_token": {"type": "missing", "message": "Field required"}
        }

    @pytest.mark.parametrize("headers", [{}, {"Cookie": f"{REFRESH_COOKIE}="}])
    async def test_no_body_and_no_cookie_is_a_401(self, headers):
        response = await _post(ENDPOINT_REFRESH, headers=headers)
        assert response.status_code == 401

    async def test_access_token_in_the_cookie_is_a_401(self):
        await push_one_user()
        response = await _post(
            ENDPOINT_REFRESH, headers={"Cookie": f"{REFRESH_COOKIE}={_create_jwt()}"}
        )
        assert response.status_code == 401
        assert "set-cookie" not in response.headers

    @pytest.mark.parametrize("flag", ["deleted_at", "disabled_at"])
    async def test_unavailable_account_is_a_401(self, flag):
        user = get_generic_user(is_base_id=True, **{flag: utcnow()})
        await load_objects([user])
        token = JWTService.create_refresh_token(user)
        response = await _post(ENDPOINT_REFRESH, headers={"Cookie": f"{REFRESH_COOKIE}={token}"})
        assert response.status_code == 401
        assert "set-cookie" not in response.headers
        assert await _login_log_kinds() == []


class TestLogout:
    async def test_logout_clears_both_cookies(self):
        response = await _post(ENDPOINT_LOGOUT)
        assert response.status_code == 204
        assert response.content == b""
        cookies = response.headers.get_list("set-cookie")
        assert [cookie.split("=")[0] for cookie in cookies] == [ACCESS_COOKIE, REFRESH_COOKIE]
        assert all("Max-Age=0" in cookie and "Path=/" in cookie for cookie in cookies)


class TestProviders:
    async def test_only_the_configured_providers_are_listed(self, monkeypatch):
        monkeypatch.setattr(SECRET, "DISCORD_CLIENT_SECRET", "discord-secret")
        monkeypatch.setattr(SECRET, "GOOGLE_CLIENT_SECRET", None)
        response = await execute_get_request(ENDPOINT_PROVIDERS)
        assert response.status_code == 200
        body = response.json()
        assert body["dev_login"] is True
        assert [provider["name"] for provider in body["providers"]] == ["discord"]
        assert "discord-secret" not in response.text

    async def test_no_secret_means_no_provider(self, monkeypatch):
        monkeypatch.setattr(SECRET, "DISCORD_CLIENT_SECRET", None)
        monkeypatch.setattr(SECRET, "GOOGLE_CLIENT_SECRET", None)
        response = await execute_get_request(ENDPOINT_PROVIDERS)
        assert response.json() == {"dev_login": True, "providers": []}


# =========================================================================
# Dev-only endpoints
# =========================================================================


class TestDevEndpoints:
    """GET /dev/users and POST /dev/login — available only in non-prod."""

    @pytest.mark.asyncio
    async def test_dev_list_users_returns_all(self):
        """List all users via the dev endpoint."""
        await push_one_user()
        response = await execute_get_request(ENDPOINT_DEV_USERS)
        assert response.status_code == 200
        body = response.json()
        assert len(body) >= 1
        user_entry = body[0]
        assert "id" in user_entry
        assert "login" in user_entry
        assert "email_hash" in user_entry
        assert "role" in user_entry

    @pytest.mark.asyncio
    async def test_dev_list_users_empty_db(self):
        """No users in the DB → empty list."""
        response = await execute_get_request(ENDPOINT_DEV_USERS)
        assert response.status_code == 200
        assert response.json() == []

    @pytest.mark.asyncio
    async def test_dev_login_valid_user(self):
        """Dev login with a valid user_id returns token pair."""
        await push_one_user()
        response = await execute_post_request(ENDPOINT_DEV_LOGIN, payload={"user_id": str(USER_ID)})
        assert response.status_code == 200
        body = response.json()
        assert body["token_type"] == TOKEN_TYPE
        assert REGEX_BEARER.match(body["access_token"])
        assert REGEX_BEARER.match(body["refresh_token"])
        assert response.cookies[ACCESS_COOKIE] == body["access_token"]
        assert response.cookies[REFRESH_COOKIE] == body["refresh_token"]

    @pytest.mark.asyncio
    async def test_dev_login_nonexistent_user(self):
        """Dev login with a non-existent user_id should fail."""
        response = await execute_post_request(ENDPOINT_DEV_LOGIN, payload={"user_id": str(USER_ID)})
        assert response.status_code == 401

    @pytest.mark.asyncio
    async def test_dev_login_deleted_user(self):
        """Dev login with a deleted user should fail."""
        user = get_generic_user(is_base_id=True, deleted_at=utcnow())
        await load_objects([user])
        response = await execute_post_request(ENDPOINT_DEV_LOGIN, payload={"user_id": str(USER_ID)})
        assert response.status_code == 401
