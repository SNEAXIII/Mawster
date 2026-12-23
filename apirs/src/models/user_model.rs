//! The `user` row.

use crate::enums::role::Role;
use chrono::{DateTime, Utc};
use serde::Serialize;
use sqlx::FromRow;
use std::fmt;
use uuid::Uuid;

/// `Debug` by hand: it says whether an email hash is set, never what it is.
#[derive(Clone, FromRow, Serialize)]
pub struct User {
    pub id: Uuid,
    pub login: String,
    #[serde(skip)]
    pub email_hash: Option<String>,
    pub email_hash_version: Option<i32>,
    pub last_login_date: Option<DateTime<Utc>>,
    pub role: Role,

    #[serde(skip)]
    pub discord_id: Option<String>,
    #[serde(skip)]
    pub google_id: Option<String>,

    pub created_at: DateTime<Utc>,
    pub disabled_at: Option<DateTime<Utc>>,
    pub deleted_at: Option<DateTime<Utc>>,
}

impl fmt::Debug for User {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("User")
            .field("id", &self.id)
            .field("login", &self.login)
            .field("role", &self.role)
            .field("discord_id", &self.discord_id)
            .field("google_id", &self.google_id)
            .field("has_email_hash", &self.email_hash.is_some())
            .field("email_hash_version", &self.email_hash_version)
            .field("last_login_date", &self.last_login_date)
            .field("created_at", &self.created_at)
            // .field("updated_at", &self.updated_at)
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn debug_never_prints_the_email_hash() {
        let user = User {
            id: Uuid::nil(),
            login: "Sneaxiii".to_owned(),
            role: Role::User,
            discord_id: None,
            google_id: None,
            email_hash: Some("cafe".to_owned()),
            email_hash_version: Some(1),
            last_login_date: None,
            created_at: Utc::now(),
            disabled_at: None,
            deleted_at: None,
        };

        let printed = format!("{user:?}");
        assert!(!printed.contains("cafe"), "{printed}");
        assert!(printed.contains("has_email_hash: true"), "{printed}");
    }
}
