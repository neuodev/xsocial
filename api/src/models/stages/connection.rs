//! Records and reads how each lead stands to each member's LinkedIn account (the `connections`
//! table), as the lead's profile showed it to the extension, the member set it, or Claude
//! recorded it when the member said so (docs/warm.md, §5).
//!
//! The page is the truth, so the newest reading always wins, whatever it says: a lead stored
//! `connected` and read `not-connected` is not connected. A reading older than the stored one is
//! dropped, as the extension may send its readings late and out of order.

use serde::{Deserialize, Serialize};
use worker::{D1PreparedStatement, D1Type};
use xsocial_core::ids::{LeadId, Membership, OrgId, UserId};
use xsocial_core::stages::connection::{ConnectionSource, ConnectionState};

use crate::models::{Db, ms};

/// The queries on the `connections` table, reached as `db.connections()`.
pub struct Connections<'a> {
    pub(in crate::models) db: &'a Db,
}

/// A reading of a lead's connection with the member's account.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConnectionReading {
    pub state: ConnectionState,
    pub source: ConnectionSource,
    /// When it was read, in milliseconds.
    pub seen_at: i64,
}

/// A lead's connection with one member's account, as last read.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MemberConnection {
    pub member_id: UserId,
    pub state: ConnectionState,
    pub source: ConnectionSource,
    /// Since when it has been in this state, in milliseconds.
    pub since: i64,
    /// When it was last read, in milliseconds.
    pub seen_at: i64,
}

impl Connections<'_> {
    /// Prepares the statement recording `reading` of lead `lead`'s connection with the account
    /// of `membership`'s member, at `now`:
    ///
    /// - with none stored, it is stored, in its state since it was read;
    /// - read in the stored state, only `seen_at` moves: its `since` and source stay;
    /// - read in another state, the state, source and `since` are the reading's;
    /// - read before the stored reading, nothing changes.
    ///
    /// For example, Sara stored `invited` since Monday and read `invited` on Friday stays invited
    /// since Monday, seen Friday; read `connected` on Friday, she is connected since Friday.
    pub fn prepare_record_reading(
        &self,
        membership: &Membership,
        lead: &LeadId,
        reading: &ConnectionReading,
        now: i64,
    ) -> worker::Result<D1PreparedStatement> {
        // In SQLite's upsert every `connections.…` is the stored row before the update, so each
        // CASE compares the stored state with the reading's.
        self.db.statement(
            "INSERT INTO connections (org_id, lead_id, member_id, state, source, since, seen_at,
                                      updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6, ?7)
             ON CONFLICT (org_id, lead_id, member_id) DO UPDATE SET
                 since = CASE WHEN connections.state = excluded.state THEN connections.since
                              ELSE excluded.since END,
                 source = CASE WHEN connections.state = excluded.state THEN connections.source
                               ELSE excluded.source END,
                 state = excluded.state,
                 seen_at = excluded.seen_at,
                 updated_at = excluded.updated_at
             WHERE excluded.seen_at >= connections.seen_at",
            &[
                D1Type::Text(membership.org.as_str()),
                D1Type::Text(lead.as_str()),
                D1Type::Text(membership.member.as_str()),
                D1Type::Text(reading.state.as_str()),
                D1Type::Text(reading.source.as_str()),
                ms(reading.seen_at),
                ms(now),
            ],
        )
    }

    /// Lists `org`'s lead `lead`'s connections, one per member it was read for, the most
    /// recently read first.
    pub async fn list_lead_connections(
        &self,
        org: &OrgId,
        lead: &LeadId,
    ) -> worker::Result<Vec<MemberConnection>> {
        self.db
            .statement(
                "SELECT member_id AS memberId, state, source, since, seen_at AS seenAt
                 FROM connections
                 WHERE org_id = ?1 AND lead_id = ?2
                 ORDER BY seen_at DESC, member_id",
                &[D1Type::Text(org.as_str()), D1Type::Text(lead.as_str())],
            )?
            .all()
            .await?
            .results()
    }
}
