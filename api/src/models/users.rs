//! Accounts: an email address and a password's Argon2id hash (password.rs).

use serde::Deserialize;
use worker::{D1PreparedStatement, D1Type};

use super::{Db, ms};

pub struct Users<'a> {
    pub(super) db: &'a Db,
}

/// An account, as signing in reads it.
#[derive(Debug, Deserialize)]
pub struct User {
    pub id: String,
    pub email: String,
    /// The PHC string, never sent anywhere.
    pub password: String,
}

impl Users<'_> {
    /// The account signed in with `email` (as `email::clean` gives it), if there is one.
    pub async fn by_email(&self, email: &str) -> worker::Result<Option<User>> {
        self.db
            .statement(
                "SELECT id, email, password FROM users WHERE email = ?1",
                &[D1Type::Text(email)],
            )?
            .first(None)
            .await
    }

    /// The account `id`, if there is one.
    pub async fn by_id(&self, id: &str) -> worker::Result<Option<User>> {
        self.db
            .statement(
                "SELECT id, email, password FROM users WHERE id = ?1",
                &[D1Type::Text(id)],
            )?
            .first(None)
            .await
    }

    /// Adds the account `id` as `invitation` accepts it, only while the invitation is open (not
    /// accepted, revoked or expired at `now`): otherwise it adds nothing, and the rest of its
    /// batch, which reference the account, fails with it (accounts.rs, `create`).
    pub fn add_by_invitation(
        &self,
        new: &NewUser<'_>,
        invitation: &str,
        now: i64,
    ) -> worker::Result<D1PreparedStatement> {
        self.db.statement(
            "INSERT INTO users (id, email, password, created_at, updated_at)
             SELECT ?1, ?2, ?3, ?4, ?4 FROM invitations
             WHERE id = ?5 AND accepted_at IS NULL AND revoked_at IS NULL AND expires_at > ?4",
            &[
                D1Type::Text(new.id),
                D1Type::Text(new.email),
                D1Type::Text(new.password),
                ms(now),
                D1Type::Text(invitation),
            ],
        )
    }

    /// Replaces the password hash of the account `id`.
    pub fn set_password(
        &self,
        id: &str,
        password: &str,
        now: i64,
    ) -> worker::Result<D1PreparedStatement> {
        self.db.statement(
            "UPDATE users SET password = ?2, updated_at = ?3 WHERE id = ?1",
            &[D1Type::Text(id), D1Type::Text(password), ms(now)],
        )
    }
}

/// An account about to be created.
pub struct NewUser<'a> {
    pub id: &'a str,
    pub email: &'a str,
    /// The PHC string.
    pub password: &'a str,
}
