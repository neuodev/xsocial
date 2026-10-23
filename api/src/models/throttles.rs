//! Failed sign-ins in a row, per email address and per IP, and failed invitation codes per IP:
//! the counts the throttle's rule (throttle.rs) reads.

use serde::Deserialize;
use worker::D1Type;

use super::{Db, ms};
use crate::throttle::DAY_MS;

pub struct Throttles<'a> {
    pub(super) db: &'a Db,
}

/// The failures in a row for one key.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Failures {
    pub failures: i64,
    pub failed_at: i64,
}

/// A throttle's key: "email:jane@example.com", "ip:203.0.113.7", "code:203.0.113.7".
pub fn email_key(email: &str) -> String {
    format!("email:{email}")
}

pub fn ip_key(ip: &str) -> String {
    format!("ip:{ip}")
}

/// Codes tried from `ip` that no open invitation has.
pub fn code_key(ip: &str) -> String {
    format!("code:{ip}")
}

impl Throttles<'_> {
    /// The failures in a row for `key`; `None` if there are none.
    pub async fn get(&self, key: &str) -> worker::Result<Option<Failures>> {
        self.db
            .statement(
                "SELECT failures, failed_at AS failedAt FROM throttles WHERE key = ?1",
                &[D1Type::Text(key)],
            )?
            .first(None)
            .await
    }

    /// Counts a failure for `key` at `now`: one more in the row, or the first of a new row when
    /// the last was a day ago or more (the throttle has forgotten it by then).
    pub async fn fail(&self, key: &str, now: i64) -> worker::Result<()> {
        self.db
            .statement(
                "INSERT INTO throttles (key, failures, failed_at) VALUES (?1, 1, ?2)
                 ON CONFLICT (key) DO UPDATE SET
                     failures = CASE WHEN failed_at <= ?2 - ?3 THEN 1 ELSE failures + 1 END,
                     failed_at = ?2",
                &[D1Type::Text(key), ms(now), ms(DAY_MS)],
            )?
            .run()
            .await?;
        Ok(())
    }

    /// Forgets the failures for `key`: after a successful sign-in.
    pub async fn clear(&self, key: &str) -> worker::Result<()> {
        self.db
            .statement("DELETE FROM throttles WHERE key = ?1", &[D1Type::Text(key)])?
            .run()
            .await?;
        Ok(())
    }
}
