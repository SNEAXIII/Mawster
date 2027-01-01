//! The rules of the user domain: a pool plus plain values in, `Result<_, UserError>` out.

use sqlx::PgPool;
use uuid::Uuid;

use crate::enums::game::LoginEventKind;
use crate::enums::role::Role;
use crate::errors::user_error::UserError;
use crate::models::user_model::User;
use crate::repositories::user_repository;
use crate::services::login_generator;

/// Load the account behind a token: "the token decodes" does not prove the row still exists.
pub async fn load_active(pool: &PgPool, user_id: Uuid) -> Result<User, UserError> {
    let user = user_repository::find_by_id(pool, user_id)
        .await?
        .ok_or(UserError::DoesNotExist)?;
    if user.deleted_at.is_some() {
        return Err(UserError::IsDeleted);
    }
    if user.disabled_at.is_some() {
        return Err(UserError::IsDisabled);
    }
    Ok(user)
}

/// Load the account behind a refresh token, and count the refresh in the login statistics.
pub async fn refresh(pool: &PgPool, user_id: Uuid) -> Result<User, UserError> {
    let user = load_active(pool, user_id).await?;
    user_repository::log_login(pool, user.id, LoginEventKind::Refresh).await?;
    Ok(user)
}

/// Find the account for a login, creating it on first sight.
pub async fn login_or_create(
    pool: &PgPool,
    login: Option<&str>,
    role: Option<Role>,
) -> Result<User, UserError> {
    // A named account is looked up first, so a second call signs back into it.
    let user = if let Some(login) = login {
        if let Some(existing) = user_repository::find_by_login(pool, login).await? {
            existing
        } else if let Some(created) =
            user_repository::insert_if_absent(pool, login, role.unwrap_or(Role::User)).await?
        {
            created
        } else {
            user_repository::find_by_login(pool, login)
                .await?
                .ok_or(UserError::DoesNotExist)?
        }
    } else {
        let generated =
            login_generator::unique_login(pool, &login_generator::random_base()).await?;
        user_repository::insert(pool, &generated, role.unwrap_or(Role::User))
            .await
            .map_err(UserError::from_write)?
    };

    // Not atomic with the creation: a failure in between leaves a null `last_login_date`, which no rule reads.
    Ok(user_repository::touch_last_login(pool, user.id).await?)
}

/// The pseudo the caller goes by from now on; its rules are the DTO's, the unique index settles a race.
pub async fn rename(pool: &PgPool, user_id: Uuid, login: &str) -> Result<User, UserError> {
    user_repository::set_login(pool, user_id, login)
        .await
        .map_err(UserError::from_write)?
        .ok_or(UserError::DoesNotExist)
}

/// The caller deletes their own account; `false` from the repository means a concurrent delete won.
pub async fn self_delete(pool: &PgPool, user_id: Uuid) -> Result<(), UserError> {
    if user_repository::soft_delete(pool, user_id).await? {
        Ok(())
    } else {
        Err(UserError::AlreadyDeleted)
    }
}
