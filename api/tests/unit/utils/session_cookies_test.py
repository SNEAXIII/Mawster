import pytest
from starlette.responses import Response

from src.security.secrets import SECRET
from src.utils import session_cookies


@pytest.mark.parametrize("is_prod", [True, False])
def test_session_cookies_attributes(monkeypatch, is_prod):
    monkeypatch.setattr(session_cookies, "IS_PROD", is_prod)
    monkeypatch.setattr(SECRET, "ACCESS_TOKEN_EXPIRE_MINUTES", 30)
    monkeypatch.setattr(SECRET, "REFRESH_TOKEN_EXPIRE_DAYS", 1)
    response = Response()

    session_cookies.set_session_cookies(response, "a.b.c", "d.e.f")

    access, refresh = response.headers.getlist("set-cookie")
    assert access.startswith("mawster_access=a.b.c;")
    assert refresh.startswith("mawster_refresh=d.e.f;")
    flags = {"HttpOnly", "SameSite=lax", "Path=/"} | ({"Secure"} if is_prod else set())
    assert set(access.split("; ")[1:]) == flags | {"Max-Age=1800"}
    assert set(refresh.split("; ")[1:]) == flags | {"Max-Age=86400"}
