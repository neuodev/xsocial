//! The org's accounts (migrations/0056_accounts.sql; docs/publora.md, §3): every social account
//! its Publora keys reach, once per org by Publora's id, which keys reach each, and whose each
//! is (`channel_owners`, by the same id). src/socials.rs syncs them from Publora and decides who
//! may set an owner; this module only reads and writes them.

use serde::{Deserialize, Serialize};
use worker::{D1PreparedStatement, D1Type};
use xsocial_core::channels::{Owner, Platform};
use xsocial_core::publora::Connection;

use super::{Db, json, ms, text_list};

pub struct Socials<'a> {
    pub(super) db: &'a Db,
}

/// One of the org's accounts as the routes answer it. In JSON: `{ "id": "…", "platformId":
/// "linkedin-Tz9W5i6ZYG", "platform": "linkedin", "name": "Jane Doe", "username": "jane",
/// "pictureUrl": null, "profileUrl": "https://linkedin.com/in/jane", "connectionStatus":
/// "active", "owner": { "kind": "member", "memberId": "…" }, "keyIds": ["…"], "seenAt": … }`.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Account {
    pub id: String,
    /// Publora's id: "linkedin-Tz9W5i6ZYG".
    pub platform_id: String,
    pub platform: Platform,
    pub name: Option<String>,
    pub username: Option<String>,
    pub picture_url: Option<String>,
    pub profile_url: Option<String>,
    /// Publora's word for how it stands: "active", "reconnect_required"…
    pub connection_status: Option<String>,
    /// Whose it is; none until someone in the org says.
    pub owner: Option<Owner>,
    /// The keys reaching it, oldest first; none once no key does (it is shown unreached).
    pub key_ids: Vec<String>,
    /// When a key's sync last saw it.
    pub seen_at: i64,
    pub created_at: i64,
    pub updated_at: i64,
}

/// An account a key's sync saw, to keep: the id it takes if it is new (made by the caller),
/// and what Publora said of it.
pub struct SeenAccount<'a> {
    pub id: &'a str,
    pub platform: Platform,
    pub connection: &'a Connection,
}

/// An account as D1 answers it: its owner in two columns, its keys as a JSON list.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Row {
    id: String,
    platform_id: String,
    platform: Platform,
    name: Option<String>,
    username: Option<String>,
    picture_url: Option<String>,
    profile_url: Option<String>,
    connection_status: Option<String>,
    /// 1 when `channel_owners` has a row for it, the org's or a member's.
    owned: i64,
    owner_member_id: Option<String>,
    #[serde(default, deserialize_with = "text_list")]
    key_ids: Vec<String>,
    seen_at: i64,
    created_at: i64,
    updated_at: i64,
}

impl Row {
    /// The account it is: owned with no member is the org's.
    ///
    /// | owned | owner_member_id | owner              |
    /// | ----- | --------------- | ------------------ |
    /// | 0     | null            | none               |
    /// | 1     | null            | the org's          |
    /// | 1     | `u1`            | member `u1`'s      |
    fn into_account(self) -> Account {
        let owner = match (self.owned == 1, self.owner_member_id) {
            (false, _) => None,
            (true, None) => Some(Owner::Org),
            (true, Some(member_id)) => Some(Owner::Member { member_id }),
        };
        Account {
            id: self.id,
            platform_id: self.platform_id,
            platform: self.platform,
            name: self.name,
            username: self.username,
            picture_url: self.picture_url,
            profile_url: self.profile_url,
            connection_status: self.connection_status,
            owner,
            key_ids: self.key_ids,
            seen_at: self.seen_at,
            created_at: self.created_at,
            updated_at: self.updated_at,
        }
    }
}

/// The columns of a [`Row`], from `publora_accounts` (as `accounts`) and its owner's row
/// (`owners`, left joined), its keys oldest first.
const ACCOUNT: &str = "accounts.id, accounts.platform_id AS platformId, accounts.platform,
    accounts.name, accounts.username, accounts.picture_url AS pictureUrl,
    accounts.profile_url AS profileUrl, accounts.connection_status AS connectionStatus,
    owners.channel IS NOT NULL AS owned, owners.member_id AS ownerMemberId,
    (SELECT json_group_array(key_id) FROM
        (SELECT key_accounts.key_id FROM key_accounts
         JOIN publora_keys ON publora_keys.id = key_accounts.key_id
         WHERE key_accounts.account_id = accounts.id
         ORDER BY publora_keys.created_at, publora_keys.id)) AS keyIds,
    accounts.seen_at AS seenAt, accounts.created_at AS createdAt,
    accounts.updated_at AS updatedAt";

/// What [`ACCOUNT`] reads from.
const ACCOUNT_FROM: &str = "FROM publora_accounts AS accounts
    LEFT JOIN channel_owners AS owners
        ON owners.org_id = accounts.org_id AND owners.channel = accounts.platform_id";

impl Socials<'_> {
    /// Every one of `org`'s accounts, by name (those Publora named none last), then id.
    pub async fn list(&self, org: &str) -> worker::Result<Vec<Account>> {
        let account_rows: Vec<Row> = self
            .db
            .statement(
                &format!(
                    "SELECT {ACCOUNT} {ACCOUNT_FROM} WHERE accounts.org_id = ?1
                     ORDER BY accounts.name IS NULL, accounts.name COLLATE NOCASE, accounts.id"
                ),
                &[D1Type::Text(org)],
            )?
            .all()
            .await?
            .results()?;
        Ok(account_rows.into_iter().map(Row::into_account).collect())
    }

    /// `org`'s account `id`; `None` for one not the org's.
    pub async fn find(&self, org: &str, id: &str) -> worker::Result<Option<Account>> {
        let account_row: Option<Row> = self
            .db
            .statement(
                &format!("SELECT {ACCOUNT} {ACCOUNT_FROM} WHERE accounts.org_id = ?1 AND accounts.id = ?2"),
                &[D1Type::Text(org), D1Type::Text(id)],
            )?
            .first(None)
            .await?;
        Ok(account_row.map(Row::into_account))
    }

    /// The statements keeping what key `key`'s sync of `org` saw at `now`, for one batch with
    /// the key's own: each account in `seen` added, or its name, picture and status updated when
    /// the org has it already (its id kept); then the key's reach replaced by exactly these.
    pub fn save_seen(
        &self,
        org: &str,
        key: &str,
        seen: &[SeenAccount<'_>],
        now: i64,
    ) -> worker::Result<Vec<D1PreparedStatement>> {
        // One JSON array for all of them: `[{ "id": "…", "platformId": "linkedin-jane", … }]`.
        let seen_json = json(
            &seen
                .iter()
                .map(|account| {
                    serde_json::json!({
                        "id": account.id,
                        "platformId": account.connection.platform_id,
                        "platform": account.platform,
                        "name": account.connection.display_name,
                        "username": account.connection.username,
                        "pictureUrl": account.connection.profile_image_url,
                        "profileUrl": account.connection.profile_url,
                        "connectionStatus": account.connection.connection_status,
                    })
                })
                .collect::<Vec<_>>(),
        )?;
        let platform_ids: Vec<&str> = seen
            .iter()
            .map(|account| account.connection.platform_id.as_str())
            .collect();
        let platform_ids_json = json(&platform_ids)?;
        Ok(vec![
            // `WHERE true` lets SQLite read `ON CONFLICT` as the upsert's, not the join's.
            self.db.statement(
                "INSERT INTO publora_accounts
                     (id, org_id, platform_id, platform, name, username, picture_url,
                      profile_url, connection_status, seen_at, created_at, updated_at)
                 SELECT json_extract(value, '$.id'), ?1, json_extract(value, '$.platformId'),
                        json_extract(value, '$.platform'), json_extract(value, '$.name'),
                        json_extract(value, '$.username'), json_extract(value, '$.pictureUrl'),
                        json_extract(value, '$.profileUrl'),
                        json_extract(value, '$.connectionStatus'), ?3, ?3, ?3
                 FROM json_each(?2) WHERE true
                 ON CONFLICT (org_id, platform_id) DO UPDATE SET
                     name = excluded.name, username = excluded.username,
                     picture_url = excluded.picture_url, profile_url = excluded.profile_url,
                     connection_status = excluded.connection_status,
                     seen_at = excluded.seen_at, updated_at = excluded.updated_at",
                &[D1Type::Text(org), D1Type::Text(&seen_json), ms(now)],
            )?,
            self.db.statement(
                "DELETE FROM key_accounts WHERE key_id = ?1",
                &[D1Type::Text(key)],
            )?,
            self.db.statement(
                "INSERT INTO key_accounts (key_id, account_id)
                 SELECT ?2, id FROM publora_accounts
                 WHERE org_id = ?1 AND platform_id IN (SELECT value FROM json_each(?3))",
                &[
                    D1Type::Text(org),
                    D1Type::Text(key),
                    D1Type::Text(&platform_ids_json),
                ],
            )?,
        ])
    }
}
