//! Accounts: an email address, a password's Argon2id hash (password.rs), and the name the org
//! sees them by (names.rs), which starts as the email's local part:
//!
//! | email            | name     | password            |
//! | ---------------- | -------- | ------------------- |
//! | jane@example.com | Jane Doe | $argon2id$v=19$m=…  |

use serde::Deserialize;
use worker::{D1PreparedStatement, D1Type};

use super::{Db, ms, optional};

pub struct Users<'a> {
    pub(super) db: &'a Db,
}

/// An account, as signing in reads it.
#[derive(Debug, Deserialize)]
pub struct User {
    pub id: String,
    pub email: String,
    pub name: String,
    /// When their picture was last set; `None` when they have none (pictures.rs).
    pub picture_at: Option<i64>,
    /// The PHC string, never sent anywhere.
    pub password: String,
}

impl Users<'_> {
    /// The account signed in with `email` (as `email::clean` gives it), if there is one.
    pub async fn by_email(&self, email: &str) -> worker::Result<Option<User>> {
        self.db
            .statement(
                "SELECT id, email, name, picture_at, password FROM users WHERE email = ?1",
                &[D1Type::Text(email)],
            )?
            .first(None)
            .await
    }

    /// The account `id`, if there is one.
    pub async fn by_id(&self, id: &str) -> worker::Result<Option<User>> {
        self.db
            .statement(
                "SELECT id, email, name, picture_at, password FROM users WHERE id = ?1",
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
            "INSERT INTO users (id, email, name, password, created_at, updated_at)
             SELECT ?1, ?2, ?3, ?4, ?5, ?5 FROM invitations
             WHERE id = ?6 AND accepted_at IS NULL AND revoked_at IS NULL AND expires_at > ?5",
            &[
                D1Type::Text(new.id),
                D1Type::Text(new.email),
                D1Type::Text(new.name),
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

    /// Changes what `change` gives of the account `id` at `now`, each field left out kept
    /// (`coalesce(null, name)` is the name it had): `{ name: Some("Jane Doe") }` renames it.
    /// A field joins `UserChange` and this statement together, as `?2` does for the name.
    pub async fn update(&self, id: &str, change: &UserChange<'_>, now: i64) -> worker::Result<()> {
        self.db
            .statement(
                "UPDATE users SET name = coalesce(?2, name), updated_at = ?3 WHERE id = ?1",
                &[D1Type::Text(id), optional(change.name), ms(now)],
            )?
            .run()
            .await?;
        Ok(())
    }

    /// Records that the account `id` has a picture set at `at` (its bytes now in R2), or, for
    /// `None`, none: `Some(1767225600000)` → its address ends `?v=1767225600000`.
    pub async fn set_picture(&self, id: &str, at: Option<i64>, now: i64) -> worker::Result<()> {
        let at = at.map_or(D1Type::Null, ms);
        self.db
            .statement(
                "UPDATE users SET picture_at = ?2, updated_at = ?3 WHERE id = ?1",
                &[D1Type::Text(id), at, ms(now)],
            )?
            .run()
            .await?;
        Ok(())
    }
}

/// What changes of an account (accounts.rs, `update`), checked by the caller; `None` keeps it.
pub struct UserChange<'a> {
    /// As `names::check` gives it: "Jane Doe".
    pub name: Option<&'a str>,
}

/// An account about to be created.
pub struct NewUser<'a> {
    pub id: &'a str,
    pub email: &'a str,
    /// Its email's local part (`names::from_email`), until its user changes it.
    pub name: &'a str,
    /// The PHC string.
    pub password: &'a str,
}
