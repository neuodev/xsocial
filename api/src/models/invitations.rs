//! Invitations: one-time codes that bring someone in, kept as the code's SHA-256 (secrets.rs). An
//! org's invitation makes its holder a member with its role; an account invitation (no org) only
//! makes the account. See migrations/0001_accounts.sql.

use serde::{Deserialize, Serialize};
use worker::{D1PreparedStatement, D1Type};

use super::members::Role;
use super::{Db, changes, ms};

pub struct Invitations<'a> {
    pub(super) db: &'a Db,
}

/// An invitation, as accepting it reads it.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Invitation {
    pub id: String,
    /// The org it joins; `None` for an account invitation.
    pub org_id: Option<String>,
    pub expires_at: i64,
    pub accepted_at: Option<i64>,
    pub revoked_at: Option<i64>,
}

/// Where an invitation stands at a moment.
#[derive(Debug, PartialEq, Eq)]
pub enum Standing {
    Open,
    Accepted,
    Revoked,
    Expired,
}

impl Invitation {
    /// Where it stands at `now`: once accepted or revoked, that is what it is, even past its
    /// expiry; otherwise open until `expires_at`, expired from then on.
    pub fn standing(&self, now: i64) -> Standing {
        if self.accepted_at.is_some() {
            return Standing::Accepted;
        }
        if self.revoked_at.is_some() {
            return Standing::Revoked;
        }
        if now >= self.expires_at {
            return Standing::Expired;
        }
        Standing::Open
    }
}

impl Invitations<'_> {
    /// The invitation whose code hashes to `code_hash`, if there is one.
    pub async fn by_code(&self, code_hash: &str) -> worker::Result<Option<Invitation>> {
        self.db
            .statement(
                "SELECT id, org_id AS orgId, expires_at AS expiresAt, accepted_at AS acceptedAt,
                        revoked_at AS revokedAt
                 FROM invitations WHERE code_hash = ?1",
                &[D1Type::Text(code_hash)],
            )?
            .first(None)
            .await
    }

    /// Marks the invitation `id` accepted by `user` at `now`, only while it is open (not accepted,
    /// revoked or expired); otherwise it changes nothing, and what follows it in its batch
    /// (`members().add_by_invitation`) adds nothing either.
    pub fn accept(&self, id: &str, user: &str, now: i64) -> worker::Result<D1PreparedStatement> {
        self.db.statement(
            "UPDATE invitations SET accepted_by = ?2, accepted_at = ?3
             WHERE id = ?1 AND accepted_at IS NULL AND revoked_at IS NULL AND expires_at > ?3",
            &[D1Type::Text(id), D1Type::Text(user), ms(now)],
        )
    }

    /// Adds `org`'s invitation `new`, made by its admin `by` at `now`, open for [`LIFETIME_MS`].
    pub async fn add(&self, new: &NewInvitation<'_>, now: i64) -> worker::Result<()> {
        self.db
            .statement(
                "INSERT INTO invitations (id, code_hash, org_id, role, created_by, created_at,
                                          expires_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                &[
                    D1Type::Text(new.id),
                    D1Type::Text(new.code_hash),
                    D1Type::Text(new.org),
                    D1Type::Text(new.role.as_str()),
                    D1Type::Text(new.by),
                    ms(now),
                    ms(now + LIFETIME_MS),
                ],
            )?
            .run()
            .await?;
        Ok(())
    }

    /// `org`'s invitations still open at `now`, the newest first.
    pub async fn open_of_org(&self, org: &str, now: i64) -> worker::Result<Vec<Listed>> {
        self.db
            .statement(
                "SELECT invitations.id, invitations.role, users.email AS createdBy,
                        invitations.created_at AS createdAt, invitations.expires_at AS expiresAt
                 FROM invitations JOIN users ON users.id = invitations.created_by
                 WHERE invitations.org_id = ?1 AND invitations.accepted_at IS NULL
                   AND invitations.revoked_at IS NULL AND invitations.expires_at > ?2
                 ORDER BY invitations.created_at DESC, invitations.id",
                &[D1Type::Text(org), ms(now)],
            )?
            .all()
            .await?
            .results()
    }

    /// Takes back `org`'s invitation `id` at `now`, if it is still open; whether it was.
    pub async fn revoke(&self, id: &str, org: &str, now: i64) -> worker::Result<bool> {
        let result = self
            .db
            .statement(
                "UPDATE invitations SET revoked_at = ?3
                 WHERE id = ?1 AND org_id = ?2 AND accepted_at IS NULL AND revoked_at IS NULL
                   AND expires_at > ?3",
                &[D1Type::Text(id), D1Type::Text(org), ms(now)],
            )?
            .run()
            .await?;
        Ok(changes(&result)? > 0)
    }
}

/// How long an invitation stays open: 7 days.
pub const LIFETIME_MS: i64 = 7 * 24 * 60 * 60 * 1000;

/// An org's invitation about to be made.
pub struct NewInvitation<'a> {
    pub id: &'a str,
    /// The SHA-256 of its code, which is given out once.
    pub code_hash: &'a str,
    pub org: &'a str,
    pub role: Role,
    /// The admin making it.
    pub by: &'a str,
}

/// One of an org's open invitations, as its admins' list shows it. Never its code, which only
/// its maker saw, once.
#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Listed {
    pub id: String,
    pub role: Role,
    /// The email of the admin who made it.
    pub created_by: String,
    pub created_at: i64,
    pub expires_at: i64,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn invitation(accepted_at: Option<i64>, revoked_at: Option<i64>) -> Invitation {
        Invitation {
            id: "a".into(),
            org_id: None,
            expires_at: 100,
            accepted_at,
            revoked_at,
        }
    }

    #[test]
    fn is_open_until_it_expires() {
        assert_eq!(invitation(None, None).standing(99), Standing::Open);
        assert_eq!(invitation(None, None).standing(100), Standing::Expired);
    }

    #[test]
    fn stays_accepted_or_revoked_past_its_expiry() {
        assert_eq!(invitation(Some(5), None).standing(500), Standing::Accepted);
        assert_eq!(invitation(None, Some(5)).standing(500), Standing::Revoked);
    }
}
