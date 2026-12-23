use std::time::Duration;

use chrono::Utc;
use jsonwebtoken::errors::ErrorKind;
use jsonwebtoken::{Algorithm, DecodingKey, EncodingKey, Header, Validation};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::auth::error::AuthError;
use crate::enums::role::Role;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccessClaims {
    // ponytailtail CORRIGER CA C'est pas bon
    #[serde(rename = "user_id")]
    pub sub: Uuid,
    pub role: Role,
    pub exp: i64,
}

/// Carries token_payload but no privilege.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct RefreshClaims {
    // ponytailtail CORRIGER CA C'est pas bon
    #[serde(rename = "user_id")]
    pub sub: Uuid,
    pub exp: i64,
}

/// The `type` claim picks the variant, so one token cannot pass for the other.
#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
enum Claims {
    Access(AccessClaims),
    Refresh(RefreshClaims),
}

/// Owns the signing material, built once and shared through `AppState`.
#[derive(Clone)]
pub struct JwtCodec {
    encoding: EncodingKey,
    decoding: DecodingKey,
    validation: Validation,
    access_ttl: Duration,
    refresh_ttl: Duration,
}

impl std::fmt::Debug for JwtCodec {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Never let the key reach a log line.
        formatter
            .debug_struct("JwtCodec")
            .field("access_ttl", &self.access_ttl)
            .field("refresh_ttl", &self.refresh_ttl)
            .finish_non_exhaustive()
    }
}

impl JwtCodec {
    pub fn new(secret: &str, access_ttl: Duration, refresh_ttl: Duration) -> Self {
        Self {
            encoding: EncodingKey::from_secret(secret.as_bytes()),
            decoding: DecodingKey::from_secret(secret.as_bytes()),
            validation: validation(),
            access_ttl,
            refresh_ttl,
        }
    }

    pub const fn access_ttl(&self) -> Duration {
        self.access_ttl
    }

    pub const fn refresh_ttl(&self) -> Duration {
        self.refresh_ttl
    }

    pub fn access_token(&self, sub: Uuid, role: Role) -> Result<String, AuthError> {
        let exp = expires_at(self.access_ttl);
        self.encode_claims(&Claims::Access(AccessClaims { sub, role, exp }))
    }

    pub fn refresh_token(&self, sub: Uuid) -> Result<String, AuthError> {
        let exp = expires_at(self.refresh_ttl);
        self.encode_claims(&Claims::Refresh(RefreshClaims { sub, exp }))
    }

    pub fn decode_access(&self, token: &str) -> Result<AccessClaims, AuthError> {
        match self.decode_claims(token)? {
            Claims::Access(claims) => Ok(claims),
            Claims::Refresh(_) => Err(AuthError::WrongTokenType),
        }
    }

    pub fn decode_refresh(&self, token: &str) -> Result<RefreshClaims, AuthError> {
        match self.decode_claims(token)? {
            Claims::Refresh(claims) => Ok(claims),
            Claims::Access(_) => Err(AuthError::WrongTokenType),
        }
    }

    fn decode_claims(&self, token: &str) -> Result<Claims, AuthError> {
        jsonwebtoken::decode::<Claims>(token, &self.decoding, &self.validation)
            .map(|data| data.claims)
            .map_err(|error| match error.kind() {
                ErrorKind::ExpiredSignature => AuthError::ExpiredToken,
                _ => AuthError::InvalidToken,
            })
    }

    fn encode_claims(&self, claims: &Claims) -> Result<String, AuthError> {
        jsonwebtoken::encode(&Header::new(Algorithm::HS256), claims, &self.encoding)
            .map_err(|_| AuthError::InvalidToken)
    }
}

/// PyJWT's defaults: no leeway, and no `sub`/`aud` required.
fn validation() -> Validation {
    let mut validation = Validation::new(Algorithm::HS256);
    validation.leeway = 0;
    validation
}

/// Saturates instead of overflowing: unreachable anyway, the config bounds the TTL.
fn expires_at(ttl: Duration) -> i64 {
    Utc::now()
        .timestamp()
        .saturating_add_unsigned(ttl.as_secs())
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

    use super::*;

    fn codec() -> JwtCodec {
        JwtCodec::new(
            "test-secret",
            Duration::from_mins(1),
            Duration::from_hours(1),
        )
    }

    #[test]
    fn access_token_round_trips() {
        let sub = Uuid::new_v4();
        let token = codec().access_token(sub, Role::Admin).unwrap();

        let claims = codec().decode_access(&token).unwrap();

        assert_eq!(claims.sub, sub);
        assert_eq!(claims.role, Role::Admin);
    }

    #[test]
    fn refresh_token_is_not_accepted_as_access() {
        let token = codec().refresh_token(Uuid::new_v4()).unwrap();

        assert!(matches!(
            codec().decode_access(&token),
            Err(AuthError::WrongTokenType)
        ));
    }

    #[test]
    fn access_token_is_not_accepted_as_refresh() {
        let token = codec().access_token(Uuid::new_v4(), Role::User).unwrap();

        assert!(matches!(
            codec().decode_refresh(&token),
            Err(AuthError::WrongTokenType)
        ));
    }

    #[test]
    fn another_secret_is_rejected() {
        let token = codec().access_token(Uuid::new_v4(), Role::User).unwrap();
        let other = JwtCodec::new("other", Duration::from_mins(1), Duration::from_mins(1));

        assert!(matches!(
            other.decode_access(&token),
            Err(AuthError::InvalidToken)
        ));
    }

    #[test]
    fn expired_token_is_reported_as_expired() {
        // Past jsonwebtoken's default 60s leeway.
        let exp = Utc::now().timestamp() - 120;
        let claims = Claims::Access(AccessClaims {
            sub: Uuid::new_v4(),
            role: Role::User,
            exp,
        });
        let token = codec().encode_claims(&claims).unwrap();

        assert!(matches!(
            codec().decode_access(&token),
            Err(AuthError::ExpiredToken)
        ));
    }
}
