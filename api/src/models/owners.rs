//! Whose each of the org's channels is (migrations/0027_owners.sql): the org's own, or one
//! member's. src/channels.rs reads them into the channels it lists, and sets them.

use serde::Deserialize;
use worker::D1Type;
use xsocial_core::channels::Owner;

use super::{Db, changes, ms, optional};

pub struct Owners<'a> {
    pub(super) db: &'a Db,
}

/// A channel's owner as D1 keeps it: the member's id, or none for the org's own.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Row {
    channel: String,
    member_id: Option<String>,
}

impl Owners<'_> {
    /// Each of `org`'s channels with an owner, by its Publora id, and whose it is.
    ///
    /// | channel               | member_id | owner                          |
    /// | --------------------- | --------- | ------------------------------ |
    /// | `linkedin-acme`       | null      | `Org`                          |
    /// | `linkedin-Tz9W5i6ZYG` | `u1`      | `Member { member_id: "u1" }`   |
    pub async fn list(&self, org: &str) -> worker::Result<Vec<(String, Owner)>> {
        let rows: Vec<Row> = self
            .db
            .statement(
                "SELECT channel, member_id AS memberId FROM channel_owners WHERE org_id = ?1",
                &[D1Type::Text(org)],
            )?
            .all()
            .await?
            .results()?;
        Ok(rows
            .into_iter()
            .map(|row| {
                let owner = match row.member_id {
                    Some(member_id) => Owner::Member { member_id },
                    None => Owner::Org,
                };
                (row.channel, owner)
            })
            .collect())
    }

    /// Makes `owner` whose `org`'s `channel` is, set by `by` at `now`, in place of any before.
    /// A member not of the org is refused by the table's key, as an error.
    pub async fn set(
        &self,
        org: &str,
        channel: &str,
        owner: &Owner,
        by: &str,
        now: i64,
    ) -> worker::Result<()> {
        let member = match owner {
            Owner::Org => None,
            Owner::Member { member_id } => Some(member_id.as_str()),
        };
        self.db
            .statement(
                "INSERT INTO channel_owners (org_id, channel, member_id, set_by, set_at)
                 VALUES (?1, ?2, ?3, ?4, ?5)
                 ON CONFLICT (org_id, channel) DO UPDATE SET member_id = excluded.member_id,
                                                            set_by = excluded.set_by,
                                                            set_at = excluded.set_at",
                &[
                    D1Type::Text(org),
                    D1Type::Text(channel),
                    optional(member),
                    D1Type::Text(by),
                    ms(now),
                ],
            )?
            .run()
            .await?;
        Ok(())
    }

    /// Makes `org`'s `channel` nobody's; false when it was nobody's already.
    pub async fn clear(&self, org: &str, channel: &str) -> worker::Result<bool> {
        let result = self
            .db
            .statement(
                "DELETE FROM channel_owners WHERE org_id = ?1 AND channel = ?2",
                &[D1Type::Text(org), D1Type::Text(channel)],
            )?
            .run()
            .await?;
        Ok(changes(&result)? > 0)
    }
}
