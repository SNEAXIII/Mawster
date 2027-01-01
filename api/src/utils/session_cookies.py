from datetime import timedelta

from starlette.responses import Response

from src.security.secrets import IS_PROD, SECRET

ACCESS_COOKIE = "mawster_access"
REFRESH_COOKIE = "mawster_refresh"


def _set_cookie(response: Response, name: str, value: str, max_age: timedelta) -> None:
    # Lax, not Strict: a Mawster link opened from Discord must arrive signed in.
    response.set_cookie(
        name,
        value,
        max_age=int(max_age.total_seconds()),
        path="/",
        secure=IS_PROD,
        httponly=True,
        samesite="lax",
    )


def set_session_cookies(response: Response, access_token: str, refresh_token: str) -> None:
    access_ttl = timedelta(minutes=SECRET.ACCESS_TOKEN_EXPIRE_MINUTES)
    refresh_ttl = timedelta(days=SECRET.REFRESH_TOKEN_EXPIRE_DAYS)
    _set_cookie(response, ACCESS_COOKIE, access_token, access_ttl)
    _set_cookie(response, REFRESH_COOKIE, refresh_token, refresh_ttl)


def clear_session_cookies(response: Response) -> None:
    _set_cookie(response, ACCESS_COOKIE, "", timedelta(0))
    _set_cookie(response, REFRESH_COOKIE, "", timedelta(0))
