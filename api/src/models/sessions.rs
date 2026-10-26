//! Sessions: one per signed-in device, found by its token's SHA-256 (secrets.rs). A session ends
//! [`LIFETIME_MS`] after it was last used, pushed back as it is used, at sign-out, or when its
//! user ends it or changes their password.

use serde::{Deserialize, Serialize};
use worker::{D1PreparedStatement, D1Type};

use super::members::Role;
use super::{Db, changes, ms, optional};

/// How long a session lasts unused: 90 days.
pub const LIFETIME_MS: i64 = 90 * 24 * 60 * 60 * 1000;

/// How often using a session pushes its end back: once an hour at most, so most requests read
/// their session without also writing it.
pub const TOUCH_EVERY_MS: i64 = 60 * 60 * 1000;

pub struct Sessions<'a> {
    pub(super) db: &'a Db,
}

/// The session a request's token opens, with its user, and their role in the org the request is
/// on, if it is on one and they are a member.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Opened {
    pub id: String,
    pub user_id: String,
    pub email: String,
    pub used_at: i64,
    pub expires_at: i64,
    pub role: Option<Role>,
}

/// One of a user's sessions, as their list shows it.
#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Listed {
    pub id: String,
    /// What the device called itself: "Jane's MacBook Pro".
    pub device: String,
    pub created_at: i64,
    pub used_at: i64,
}

impl Sessions<'_> {
    /// Adds a session for `user`, opened by the token whose hash is `token_hash`, at `now`.
    pub fn add(
        &self,
        id: &str,
        user: &str,
        token_hash: &str,
        device: &str,
        now: i64,
    ) -> worker::Result<D1PreparedStatement> {
        self.db.statement(
            "INSERT INTO sessions (id, user_id, token_hash, device, created_at, used_at, expires_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?5, ?6)",
            &[
                D1Type::Text(id),
                D1Type::Text(user),
                D1Type::Text(token_hash),
                D1Type::Text(device),
                ms(now),
                ms(now + LIFETIME_MS),
            ],
        )
    }

    /// The session the token whose hash is `token_hash` opens, ended or not, with its user's role
    /// in `org`: in one query, where a route on an org's data took two (the session, then the
    /// membership), on every request. The role is `None` for no `org`, or one they aren't a
    /// member of (a LEFT JOIN, so the session is still found, and a 401 still comes before a
    /// 404).
    pub async fn by_token(
        &self,
        token_hash: &str,
        org: Option<&str>,
    ) -> worker::Result<Option<Opened>> {
        self.db
            .statement(
                "SELECT sessions.id, sessions.user_id AS userId, users.email,
                        sessions.used_at AS usedAt, sessions.expires_at AS expiresAt,
                        members.role
                 FROM sessions JOIN users ON users.id = sessions.user_id
                 LEFT JOIN members ON members.user_id = sessions.user_id
                                  AND members.org_id = ?2
                 WHERE sessions.token_hash = ?1",
                &[D1Type::Text(token_hash), optional(org)],
            )?
            .first(None)
            .await
    }

    /// Marks the session `id` used at `now`, which pushes its end back to [`LIFETIME_MS`] from
    /// now.
    pub async fn touch(&self, id: &str, now: i64) -> worker::Result<()> {
        self.db
            .statement(
                "UPDATE sessions SET used_at = ?2, expires_at = ?3 WHERE id = ?1",
                &[D1Type::Text(id), ms(now), ms(now + LIFETIME_MS)],
            )?
            .run()
            .await?;
        Ok(())
    }

    /// `user`'s sessions still open at `now`, the most recently used first.
    pub async fn of_user(&self, user: &str, now: i64) -> worker::Result<Vec<Listed>> {
        self.db
            .statement(
                "SELECT id, device, created_at AS createdAt, used_at AS usedAt FROM sessions
                 WHERE user_id = ?1 AND expires_at > ?2
                 ORDER BY used_at DESC, id",
                &[D1Type::Text(user), ms(now)],
            )?
            .all()
            .await?
            .results()
    }

    /// Ends `user`'s session `id`; whether there was one to end. Another user's session is
    /// as if there were none.
    pub async fn end(&self, id: &str, user: &str) -> worker::Result<bool> {
        let result = self
            .db
            .statement(
                "DELETE FROM sessions WHERE id = ?1 AND user_id = ?2",
                &[D1Type::Text(id), D1Type::Text(user)],
            )?
            .run()
            .await?;
        Ok(changes(&result)? > 0)
    }

    /// Ends every session of `user` but `keep`.
    pub fn end_others(&self, user: &str, keep: &str) -> worker::Result<D1PreparedStatement> {
        self.db.statement(
            "DELETE FROM sessions WHERE user_id = ?1 AND id <> ?2",
            &[D1Type::Text(user), D1Type::Text(keep)],
        )
    }

    /// Ends `user`'s sessions that ended at `now` or before: tidying as they sign in.
    pub fn end_expired(&self, user: &str, now: i64) -> worker::Result<D1PreparedStatement> {
        self.db.statement(
            "DELETE FROM sessions WHERE user_id = ?1 AND expires_at <= ?2",
            &[D1Type::Text(user), ms(now)],
        )
    }
}
