//! Invitations: one-time codes that bring someone in, kept as the code's SHA-256 (secrets.rs). An
//! org's invitation makes its holder a member with its role; an account invitation (no org) only
//! makes the account. See migrations/0001_accounts.sql.

use serde::Deserialize;
use worker::{D1PreparedStatement, D1Type};

use super::{Db, ms};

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

    /// Marks the invitation `id` accepted by `user` at `now`, only if it isn't already accepted
    /// or revoked.
    pub fn accept(&self, id: &str, user: &str, now: i64) -> worker::Result<D1PreparedStatement> {
        self.db.statement(
            "UPDATE invitations SET accepted_by = ?2, accepted_at = ?3
             WHERE id = ?1 AND accepted_at IS NULL AND revoked_at IS NULL",
            &[D1Type::Text(id), D1Type::Text(user), ms(now)],
        )
    }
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
