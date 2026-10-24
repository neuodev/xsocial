//! Strategy drafts: what is being edited of a strategy, one a strategy, saved as it is typed
//! until it is published (migrations/0026_drafts.sql). Its document is kept as the JSON text
//! core's types write, as a version's is (models/strategies.rs); nothing here looks inside it.

use serde::Deserialize;
use worker::{D1PreparedStatement, D1Type};

use super::strategies::Whose;
use super::{Db, ms, optional};

pub struct Drafts<'a> {
    pub(super) db: &'a Db,
}

/// A draft as kept: its document, as JSON text, the version it was started from, and who saved
/// it last, when.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Kept {
    pub body: String,
    pub based_on: Option<String>,
    pub updated_by: String,
    pub updated_at: i64,
}

impl Drafts<'_> {
    /// `whose` strategy's draft in `org`; `None` when nothing is being edited.
    pub async fn get(&self, org: &str, whose: Whose<'_>) -> worker::Result<Option<Kept>> {
        self.db
            .statement(
                "SELECT body, based_on AS basedOn, updated_by AS updatedBy,
                        updated_at AS updatedAt
                 FROM strategy_drafts WHERE org_id = ?1 AND member_id IS ?2",
                &[D1Type::Text(org), optional(whose.member())],
            )?
            .first(None)
            .await
    }

    /// Saves `body` as `whose` strategy's draft in `org`, by `by` at `now`. The first save starts
    /// it from `based_on` (the latest version, none before the first); a later one replaces its
    /// body and keeps where it started.
    pub async fn save(
        &self,
        org: &str,
        whose: Whose<'_>,
        body: &str,
        based_on: Option<&str>,
        by: &str,
        now: i64,
    ) -> worker::Result<()> {
        // The conflict target is the unique index's own expression, so the second save of a
        // strategy's draft updates the one row it has.
        self.db
            .statement(
                "INSERT INTO strategy_drafts (org_id, member_id, body, based_on, updated_by,
                                              updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)
                 ON CONFLICT (org_id, coalesce(member_id, '')) DO UPDATE SET
                     body = excluded.body,
                     updated_by = excluded.updated_by,
                     updated_at = excluded.updated_at",
                &[
                    D1Type::Text(org),
                    optional(whose.member()),
                    D1Type::Text(body),
                    optional(based_on),
                    D1Type::Text(by),
                    ms(now),
                ],
            )?
            .run()
            .await?;
        Ok(())
    }

    /// Drops `whose` strategy's draft in `org`, if it has one: once it is published, or
    /// discarded. For the caller's batch.
    pub fn discard(&self, org: &str, whose: Whose<'_>) -> worker::Result<D1PreparedStatement> {
        self.db.statement(
            "DELETE FROM strategy_drafts WHERE org_id = ?1 AND member_id IS ?2",
            &[D1Type::Text(org), optional(whose.member())],
        )
    }
}
