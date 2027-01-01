//! The session cookies: the only way a token leaves the API, out of reach of the front's scripts.

use std::time::Duration;

use axum::http::header::{COOKIE, SET_COOKIE};
use axum::http::{HeaderMap, HeaderName, HeaderValue};
use axum::response::AppendHeaders;
use uuid::Uuid;

use crate::auth::jwt::JwtCodec;
use crate::enums::role::Role;
use crate::shared::error::ApiError;
use crate::state::AppState;

pub const ACCESS_COOKIE: &str = "mawster_access";
pub const REFRESH_COOKIE: &str = "mawster_refresh";

/// Both `Set-Cookie` headers, ready to go in a response.
pub type SessionCookies = AppendHeaders<[(HeaderName, HeaderValue); 2]>;

/// A fresh token pair.
pub fn issue(state: &AppState, user_id: Uuid, role: Role) -> Result<SessionCookies, ApiError> {
    Ok(headers(token_pair(
        &state.jwt_codec,
        user_id,
        role,
        secure(state),
    )?))
}

/// Makes the browser drop both cookies.
pub fn clear(state: &AppState) -> Result<SessionCookies, ApiError> {
    Ok(headers([
        set_cookie(ACCESS_COOKIE, "", Duration::ZERO, secure(state))?,
        set_cookie(REFRESH_COOKIE, "", Duration::ZERO, secure(state))?,
    ]))
}

/// `Secure` everywhere but plain-HTTP dev.
fn secure(state: &AppState) -> bool {
    !state.config.environment.is_dev()
}

fn headers([access, refresh]: [HeaderValue; 2]) -> SessionCookies {
    AppendHeaders([(SET_COOKIE, access), (SET_COOKIE, refresh)])
}

fn token_pair(
    codec: &JwtCodec,
    user_id: Uuid,
    role: Role,
    secure: bool,
) -> Result<[HeaderValue; 2], ApiError> {
    Ok([
        set_cookie(
            ACCESS_COOKIE,
            &codec.access_token(user_id, role)?,
            codec.access_ttl(),
            secure,
        )?,
        set_cookie(
            REFRESH_COOKIE,
            &codec.refresh_token(user_id)?,
            codec.refresh_ttl(),
            secure,
        )?,
    ])
}

// Lax, not Strict: a Mawster link opened from Discord must arrive signed in.
fn set_cookie(
    name: &str,
    value: &str,
    max_age: Duration,
    secure: bool,
) -> Result<HeaderValue, ApiError> {
    let secure = if secure { "; Secure" } else { "" };
    let cookie = format!(
        "{name}={value}; HttpOnly; SameSite=Lax; Path=/; Max-Age={}{secure}",
        max_age.as_secs()
    );
    HeaderValue::try_from(cookie).map_err(|error| ApiError::Internal(error.into()))
}

/// A cookie's value out of the request's `Cookie` headers.
pub fn read<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    headers
        .get_all(COOKIE)
        .iter()
        .filter_map(|header| header.to_str().ok())
        .flat_map(|header| header.split(';'))
        .filter_map(|pair| pair.trim().split_once('='))
        .find(|(key, value)| *key == name && !value.is_empty())
        .map(|(_, value)| value)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

    use super::*;

    #[test]
    fn a_cookie_is_http_only_lax_and_secure_outside_dev() {
        let codec = JwtCodec::new("secret", Duration::from_mins(30), Duration::from_hours(24));

        let [access, refresh] = token_pair(&codec, Uuid::nil(), Role::User, true).unwrap();
        let access = access.to_str().unwrap();

        assert!(access.starts_with("mawster_access="), "{access}");
        for part in [
            "HttpOnly",
            "SameSite=Lax",
            "Path=/",
            "Max-Age=1800",
            "Secure",
        ] {
            assert!(access.contains(part), "{part} missing from {access}");
        }
        assert!(refresh.to_str().unwrap().contains("Max-Age=86400"));

        let [dev, _] = token_pair(&codec, Uuid::nil(), Role::User, false).unwrap();
        assert!(!dev.to_str().unwrap().contains("Secure"));
    }

    #[test]
    fn a_cookie_is_read_among_others() {
        let mut headers = HeaderMap::new();
        headers.insert(
            COOKIE,
            HeaderValue::from_static("theme=dark; mawster_access=abc.def; other=1"),
        );

        assert_eq!(read(&headers, ACCESS_COOKIE), Some("abc.def"));
        assert_eq!(read(&headers, REFRESH_COOKIE), None);
    }
}
