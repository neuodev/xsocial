//! Sets, clears and reads what only a member can say of a lead (the `marks` table): that they
//! sent it the first message, or that it became a customer (docs/warm.md, §1). One of each a
//! lead, whoever set it; clearing it takes it back.

use serde::{Deserialize, Serialize};
use worker::{D1PreparedStatement, D1Type};
use xsocial_core::ids::{LeadId, OrgId, UserId};
use xsocial_core::stages::mark::Mark;

use crate::models::{Db, ms};

/// The queries on the `marks` table, reached as `db.marks()`.
pub struct Marks<'a> {
    pub(in crate::models) db: &'a Db,
}

/// A mark on a lead, and who set it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LeadMark {
    pub mark: Mark,
    pub member_id: UserId,
    /// When it was set, in milliseconds.
    pub created_at: i64,
}

/// A mark to set on a lead.
pub struct MarkToSet<'a> {
    pub lead: &'a LeadId,
    pub mark: Mark,
    /// The member saying so.
    pub member: &'a UserId,
}

impl Marks<'_> {
    /// Prepares the statement setting `mark_to_set` on its lead of `org` at `now`. A mark set
    /// already stays as it was, by whoever set it first.
    pub fn prepare_set_mark(
        &self,
        org: &OrgId,
        mark_to_set: &MarkToSet,
        now: i64,
    ) -> worker::Result<D1PreparedStatement> {
        self.db.statement(
            "INSERT INTO marks (org_id, lead_id, mark, member_id, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT (org_id, lead_id, mark) DO NOTHING",
            &[
                D1Type::Text(org.as_str()),
                D1Type::Text(mark_to_set.lead.as_str()),
                D1Type::Text(mark_to_set.mark.as_str()),
                D1Type::Text(mark_to_set.member.as_str()),
                ms(now),
            ],
        )
    }

    /// Prepares the statement clearing `mark` from `org`'s lead `lead`, whoever set it; nothing
    /// when it is not set.
    pub fn prepare_clear_mark(
        &self,
        org: &OrgId,
        lead: &LeadId,
        mark: Mark,
    ) -> worker::Result<D1PreparedStatement> {
        self.db.statement(
            "DELETE FROM marks WHERE org_id = ?1 AND lead_id = ?2 AND mark = ?3",
            &[
                D1Type::Text(org.as_str()),
                D1Type::Text(lead.as_str()),
                D1Type::Text(mark.as_str()),
            ],
        )
    }

    /// Lists the marks on `org`'s lead `lead`, the oldest first.
    pub async fn list_lead_marks(
        &self,
        org: &OrgId,
        lead: &LeadId,
    ) -> worker::Result<Vec<LeadMark>> {
        self.db
            .statement(
                "SELECT mark, member_id AS memberId, created_at AS createdAt
                 FROM marks WHERE org_id = ?1 AND lead_id = ?2
                 ORDER BY created_at, mark",
                &[D1Type::Text(org.as_str()), D1Type::Text(lead.as_str())],
            )?
            .all()
            .await?
            .results()
    }
}
