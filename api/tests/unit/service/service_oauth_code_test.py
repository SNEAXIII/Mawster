"""Unit tests for the authorization code flow shared by the OAuth providers."""

from unittest.mock import AsyncMock, MagicMock
from urllib.parse import parse_qs, urlsplit

import httpx
import pytest
from fastapi import HTTPException

from src.security.secrets import SECRET
from src.services.auth.DiscordAuthService import DiscordAuthService
from src.services.auth.GoogleAuthService import GoogleAuthService

SERVICES = pytest.mark.parametrize("service", [DiscordAuthService, GoogleAuthService])


@pytest.fixture(autouse=True)
def _configured(monkeypatch):
    monkeypatch.setattr(SECRET, "DISCORD_CLIENT_SECRET", "discord-secret")
    monkeypatch.setattr(SECRET, "GOOGLE_CLIENT_SECRET", "google-secret")
    monkeypatch.setattr(SECRET, "ALLOWED_ORIGINS", "https://front.test/ , https://other.test")


def _patch_token_endpoint(mocker, status_code=200, error=None):
    response = MagicMock(status_code=status_code, text="invalid_grant")
    response.json.return_value = {"access_token": "provider-token"}
    client = AsyncMock()
    client.post = AsyncMock(return_value=response, side_effect=error)
    client.__aenter__ = AsyncMock(return_value=client)
    client.__aexit__ = AsyncMock(return_value=False)
    mocker.patch("src.services.auth.OAuthService.httpx.AsyncClient", return_value=client)
    return client


@SERVICES
async def test_the_code_is_traded_for_the_access_token(mocker, service):
    client = _patch_token_endpoint(mocker)

    assert await service.exchange_code("the-code") == "provider-token"

    client.post.assert_awaited_once_with(
        service.TOKEN_URL,
        data={
            "client_id": getattr(SECRET, f"{service.PROVIDER.upper()}_CLIENT_ID"),
            "client_secret": f"{service.PROVIDER}-secret",
            "grant_type": "authorization_code",
            "code": "the-code",
            "redirect_uri": f"https://front.test/login/callback/{service.PROVIDER}",
        },
    )


@SERVICES
@pytest.mark.parametrize(
    ("status_code", "error", "expected"),
    [
        (400, None, 401),
        (401, None, 401),
        (429, None, 502),
        (500, None, 502),
        (200, httpx.ConnectError("refused"), 502),
        (200, httpx.ReadTimeout("slow"), 502),
    ],
)
async def test_a_failed_exchange(mocker, service, status_code, error, expected):
    _patch_token_endpoint(mocker, status_code, error)

    with pytest.raises(HTTPException) as exc:
        await service.exchange_code("the-code")
    assert exc.value.status_code == expected


@SERVICES
@pytest.mark.parametrize("secret", [None, ""])
async def test_without_its_secret_a_provider_is_off(mocker, monkeypatch, service, secret):
    monkeypatch.setattr(SECRET, f"{service.PROVIDER.upper()}_CLIENT_SECRET", secret)
    client = _patch_token_endpoint(mocker)

    with pytest.raises(HTTPException) as exc:
        await service.exchange_code("the-code")
    assert exc.value.status_code == 404
    client.post.assert_not_awaited()
    assert service.authorize_url() is None


@pytest.mark.parametrize(
    ("service", "endpoint", "scope"),
    [
        (DiscordAuthService, "https://discord.com/oauth2/authorize", "identify email"),
        (GoogleAuthService, "https://accounts.google.com/o/oauth2/v2/auth", "openid email"),
    ],
)
def test_authorize_url(service, endpoint, scope):
    url = service.authorize_url()

    assert url.split("?")[0] == endpoint
    assert parse_qs(urlsplit(url).query) == {
        "client_id": [getattr(SECRET, f"{service.PROVIDER.upper()}_CLIENT_ID")],
        "redirect_uri": [f"https://front.test/login/callback/{service.PROVIDER}"],
        "response_type": ["code"],
        "scope": [scope],
    }
