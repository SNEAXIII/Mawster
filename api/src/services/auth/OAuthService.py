import logging
import secrets
import string
from abc import ABC, abstractmethod
from typing import ClassVar, TypeGuard
from urllib.parse import urlencode

import httpx
from fastapi import HTTPException
from sqlmodel import select
from starlette import status

from src.enums.Roles import Roles
from src.Messages.oauth_messages import (
    ACCOUNT_UNAVAILABLE,
    ACCOUNT_UNAVAILABLE_CODE,
    PROVIDER_ALREADY_LINKED,
    PROVIDER_ALREADY_LINKED_CODE,
    PROVIDER_DISABLED,
)
from src.models import LoginLog, User
from src.models.Base import utcnow
from src.security.secrets import SECRET
from src.utils.db import SessionDep
from src.utils.email_hash import hash_email
from src.utils.logging_config import audit_log

logger = logging.getLogger(__name__)

_ADJECTIVES = [
    "cosmic",
    "mighty",
    "iron",
    "shadow",
    "storm",
    "silver",
    "golden",
    "dark",
    "thunder",
    "mystic",
]
_NOUNS = [
    "hero",
    "blade",
    "hunter",
    "striker",
    "guardian",
    "avenger",
    "champion",
    "seeker",
    "warrior",
    "knight",
]

PLACEHOLDER_EMAIL_SUFFIX = ".placeholder"

PROVIDER_ALREADY_LINKED_EXCEPTION = HTTPException(
    status.HTTP_409_CONFLICT,
    {"code": PROVIDER_ALREADY_LINKED_CODE, "message": PROVIDER_ALREADY_LINKED},
)

ACCOUNT_UNAVAILABLE_EXCEPTION = HTTPException(
    status.HTTP_409_CONFLICT, {"code": ACCOUNT_UNAVAILABLE_CODE, "message": ACCOUNT_UNAVAILABLE}
)

PROVIDER_DISABLED_EXCEPTION = HTTPException(status.HTTP_404_NOT_FOUND, PROVIDER_DISABLED)


class OAuthService(ABC):
    PROVIDER: ClassVar[str]
    AUTHORIZE_URL: ClassVar[str]
    TOKEN_URL: ClassVar[str]
    SCOPE: ClassVar[str]
    CODE_REFUSED_EXCEPTION: ClassVar[HTTPException]
    API_ERROR_EXCEPTION: ClassVar[HTTPException]

    @classmethod
    def _credentials(cls) -> tuple[str, str | None]:
        prefix = cls.PROVIDER.upper()
        return getattr(SECRET, f"{prefix}_CLIENT_ID"), getattr(SECRET, f"{prefix}_CLIENT_SECRET")

    @classmethod
    def _redirect_uri(cls) -> str:
        """Built from the configured front origin, never from the request."""
        origin = SECRET.ALLOWED_ORIGINS.split(",")[0].strip().rstrip("/")
        return f"{origin}/login/callback/{cls.PROVIDER}"

    @classmethod
    def authorize_url(cls) -> str | None:
        """Where the front sends the browser, None when the code flow is not configured."""
        client_id, client_secret = cls._credentials()
        if not client_secret:
            return None
        params = {
            "client_id": client_id,
            "redirect_uri": cls._redirect_uri(),
            "response_type": "code",
            "scope": cls.SCOPE,
        }
        return f"{cls.AUTHORIZE_URL}?{urlencode(params)}"

    @classmethod
    async def exchange_code(cls, code: str) -> str:
        """Trade the code of the provider's callback for its access token."""
        client_id, client_secret = cls._credentials()
        if not client_secret:
            raise PROVIDER_DISABLED_EXCEPTION
        async with httpx.AsyncClient(timeout=10.0) as client:
            try:
                response = await client.post(
                    cls.TOKEN_URL,
                    data={
                        "client_id": client_id,
                        "client_secret": client_secret,
                        "grant_type": "authorization_code",
                        "code": code,
                        "redirect_uri": cls._redirect_uri(),
                    },
                )
            except httpx.RequestError as exc:
                raise cls.API_ERROR_EXCEPTION from exc

        if response.status_code != 200:
            # The provider's own words: a wrong secret or redirect URI is only visible here.
            logger.warning(
                "%s refused a code: %s %r", cls.PROVIDER, response.status_code, response.text
            )
            if response.status_code in (400, 401):
                raise cls.CODE_REFUSED_EXCEPTION
            raise cls.API_ERROR_EXCEPTION
        return response.json()["access_token"]

    @classmethod
    @abstractmethod
    async def verify_token(cls, access_token: str) -> dict: ...

    @classmethod
    @abstractmethod
    async def get_or_create_user(cls, session: SessionDep, profile: dict) -> User: ...

    # S311 ignored throughout the login helpers below: what they draw is a public
    # identifier, not a credential. Guessing someone's login grants nothing — the
    # JWT signing key is what gates access, and that comes from `secrets`.
    @classmethod
    def _random_base_login(cls) -> str:
        adj = secrets.choice(_ADJECTIVES)
        noun = secrets.choice(_NOUNS)
        digits = "".join(secrets.choice(string.digits) for _ in range(2))
        return f"{adj}{noun}{digits}"

    @classmethod
    def _normalize_login(cls, username: str) -> str:
        normalized = "".join(c for c in username if c.isalnum())
        if len(normalized) < 4:
            suffix = "".join(secrets.choice(string.digits) for _ in range(4))
            normalized = f"{normalized}{suffix}"
        return normalized[:15]

    @classmethod
    async def _generate_unique_login(cls, session: SessionDep, username: str) -> str:
        base_login = cls._normalize_login(username)
        login = base_login
        for _ in range(10):
            sql = select(User).where(User.login == login)
            result = await session.exec(sql)
            if result.first() is None:
                return login
            suffix = "".join(secrets.choice(string.digits) for _ in range(3))
            login = f"{base_login[:12]}{suffix}"
        return f"user{''.join(secrets.choice(string.ascii_lowercase + string.digits) for _ in range(10))}"

    @classmethod
    async def resolve_user(
        cls,
        session: SessionDep,
        *,
        provider_field: str,
        provider_id: str,
        email: str | None,
        email_verified: bool,
    ) -> User:
        """Log in, create, or link an account for a verified OAuth profile.

        Only verified addresses are hashed into `email_hash`: an unverified one
        would let an attacker register a victim's address and capture the
        victim's account when they later sign in with their real provider.
        """
        existing = await cls._get_user_by_provider_id(session, provider_field, provider_id)
        if existing is not None:
            return await cls._login_existing(session, existing, email, email_verified)

        if not cls._is_linkable_email(email, email_verified):
            return await cls._create_user(session, provider_field, provider_id, email_hash=None)

        email_hash = hash_email(email)
        match = await cls._get_user_by_email_hash(session, email_hash)
        if match is None:
            return await cls._create_user(
                session, provider_field, provider_id, email_hash=email_hash
            )

        return await cls._link_provider(session, match, provider_field, provider_id)

    @staticmethod
    def _is_linkable_email(email: str | None, email_verified: bool) -> TypeGuard[str]:
        return bool(email) and email_verified and not email.endswith(PLACEHOLDER_EMAIL_SUFFIX)

    @staticmethod
    async def _get_user_by_provider_id(
        session: SessionDep, provider_field: str, provider_id: str
    ) -> User | None:
        result = await session.exec(
            select(User).where(getattr(User, provider_field) == provider_id)
        )
        return result.first()

    @staticmethod
    async def _get_user_by_email_hash(session: SessionDep, email_hash: str) -> User | None:
        result = await session.exec(select(User).where(User.email_hash == email_hash))
        return result.first()

    @classmethod
    async def _login_existing(
        cls, session: SessionDep, user: User, email: str | None, email_verified: bool
    ) -> User:
        if user.deleted_at is not None or user.disabled_at is not None:
            raise ACCOUNT_UNAVAILABLE_EXCEPTION
        user.set_last_login_date(utcnow())
        # Two guards, both load-bearing: only refresh a hash that already exists
        # (writing a new one here would index an address that never went through
        # the linkable check), and only from an address the provider still
        # reports as verified (a provider that flips to unverified must not get
        # its address indexed just because the pepper version happens to be stale).
        if (
            email
            and email_verified
            and user.email_hash
            and user.email_hash_version != SECRET.EMAIL_PEPPER_VERSION
        ):
            user.email_hash = hash_email(email)
            user.email_hash_version = SECRET.EMAIL_PEPPER_VERSION
        session.add(LoginLog(user_id=user.id))
        session.add(user)
        await session.commit()
        await session.refresh(user)
        return user

    @classmethod
    async def _create_user(
        cls,
        session: SessionDep,
        provider_field: str,
        provider_id: str,
        *,
        email_hash: str | None,
    ) -> User:
        login = await cls._generate_unique_login(session, cls._random_base_login())
        user = User(login=login, email_hash=email_hash, role=Roles.USER)
        setattr(user, provider_field, provider_id)
        user.set_last_login_date(utcnow())
        session.add(user)
        session.add(LoginLog(user_id=user.id))
        await session.commit()
        await session.refresh(user)
        return user

    @classmethod
    async def _link_provider(
        cls, session: SessionDep, user: User, provider_field: str, provider_id: str
    ) -> User:
        if user.deleted_at is not None or user.disabled_at is not None:
            raise ACCOUNT_UNAVAILABLE_EXCEPTION
        if getattr(user, provider_field) is not None:
            raise PROVIDER_ALREADY_LINKED_EXCEPTION

        setattr(user, provider_field, provider_id)
        user.set_last_login_date(utcnow())
        session.add(LoginLog(user_id=user.id))
        session.add(user)
        await session.commit()
        await session.refresh(user)
        audit_log("auth.link", user_id=str(user.id), detail=f"provider={provider_field}")
        return user
