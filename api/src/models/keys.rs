//! The org's Publora keys (migrations/0055_keys.sql; docs/publora.md, §2): every one the org's,
//! sealed, only ever answered with its hint. src/keys.rs decides who may bring, rename, replace
//! and remove them (the org's admins); this module only reads and writes them.
//!
//! The same key may be kept twice: nothing here compares values, which only the API, opening
//! them, can do (src/keys.rs, `find_same_keys`). A name is kept once per org, whatever its case.

use serde::{Deserialize, Serialize};
use worker::{D1PreparedStatement, D1Type};

use super::{Db, changes, ms};

pub struct Keys<'a> {
    pub(super) db: &'a Db,
}

/// One of the org's Publora keys as the routes answer it: never its value, only its hint. In
/// JSON: `{ "id": "…", "name": "Agency", "hint": "sk_pub_4b…5m", "publishes": false,
/// "status": "working", "syncedAt": 1791000000000, "createdBy": "…", "createdAt": 1791000000000,
/// "updatedAt": 1791000000000 }`.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Key {
    pub id: String,
    pub name: String,
    pub hint: String,
    /// Whether the org's publications live in its Publora: one of the org's keys at most.
    pub publishes: bool,
    /// How it stood at its last sync (migrations/0056_accounts.sql).
    pub status: KeyStatus,
    /// When its accounts were last read from Publora; none before its first sync.
    pub synced_at: Option<i64>,
    /// The admin who brought it.
    pub created_by: String,
    pub created_at: i64,
    pub updated_at: i64,
}

/// How a key stood at its last sync: Publora took it, or refused it (401), its value to be
/// saved again. In JSON and in its column: `working`, `refused`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum KeyStatus {
    Working,
    Refused,
}

impl KeyStatus {
    /// Its text, as the column holds it.
    pub fn as_str(self) -> &'static str {
        match self {
            KeyStatus::Working => "working",
            KeyStatus::Refused => "refused",
        }
    }
}

/// A key with its sealed value, for the API alone to open: what it is sealed as, and what it is
/// bound to.
#[derive(Debug, Clone)]
pub struct SealedKey {
    pub key: Key,
    pub sealed: String,
    /// What it is sealed bound to: "<org>:publora-key:<id>", or "<org>:publora-key" for the
    /// org's one key from before 0055.
    pub place: String,
}

/// A key to keep, its id and sealed value made by the caller.
pub struct NewKey<'a> {
    pub id: &'a str,
    pub name: &'a str,
    pub sealed: &'a str,
    pub hint: &'a str,
    pub place: &'a str,
    /// The admin bringing it.
    pub by: &'a str,
    pub now: i64,
}

/// A key as D1 answers it.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Row {
    id: String,
    name: String,
    hint: String,
    sealed: String,
    place: String,
    publishes: i64,
    status: KeyStatus,
    synced_at: Option<i64>,
    created_by: String,
    created_at: i64,
    updated_at: i64,
}

impl Row {
    /// The key it is, with what it is sealed as: `publishes` 1 is true.
    fn into_sealed_key(self) -> SealedKey {
        SealedKey {
            key: Key {
                id: self.id,
                name: self.name,
                hint: self.hint,
                publishes: self.publishes == 1,
                status: self.status,
                synced_at: self.synced_at,
                created_by: self.created_by,
                created_at: self.created_at,
                updated_at: self.updated_at,
            },
            sealed: self.sealed,
            place: self.place,
        }
    }
}

/// The columns of a [`Row`], as its fields are named.
const KEY: &str = "id, name, hint, sealed, place, publishes, status, synced_at AS syncedAt,
                   created_by AS createdBy, created_at AS createdAt, updated_at AS updatedAt";

impl Keys<'_> {
    /// Every one of `org`'s keys, in the order they were brought, with what each is sealed as.
    pub async fn list_sealed(&self, org: &str) -> worker::Result<Vec<SealedKey>> {
        let key_rows: Vec<Row> = self
            .db
            .statement(
                &format!(
                    "SELECT {KEY} FROM publora_keys WHERE org_id = ?1 ORDER BY created_at, id"
                ),
                &[D1Type::Text(org)],
            )?
            .all()
            .await?
            .results()?;
        Ok(key_rows.into_iter().map(Row::into_sealed_key).collect())
    }

    /// Every one of `org`'s keys, as the routes answer them: [`Keys::list_sealed`] without what
    /// each is sealed as.
    pub async fn list(&self, org: &str) -> worker::Result<Vec<Key>> {
        let sealed_keys = self.list_sealed(org).await?;
        Ok(sealed_keys
            .into_iter()
            .map(|sealed_key| sealed_key.key)
            .collect())
    }

    /// `org`'s key `id`, with what it is sealed as; `None` for one not the org's.
    pub async fn find(&self, org: &str, id: &str) -> worker::Result<Option<SealedKey>> {
        let key_row: Option<Row> = self
            .db
            .statement(
                &format!("SELECT {KEY} FROM publora_keys WHERE org_id = ?1 AND id = ?2"),
                &[D1Type::Text(org), D1Type::Text(id)],
            )?
            .first(None)
            .await?;
        Ok(key_row.map(Row::into_sealed_key))
    }

    /// `org`'s publishing key, with what it is sealed as; `None` while it has none.
    pub async fn find_publishing(&self, org: &str) -> worker::Result<Option<SealedKey>> {
        let publishing_row: Option<Row> = self
            .db
            .statement(
                &format!("SELECT {KEY} FROM publora_keys WHERE org_id = ?1 AND publishes = 1"),
                &[D1Type::Text(org)],
            )?
            .first(None)
            .await?;
        Ok(publishing_row.map(Row::into_sealed_key))
    }

    /// `org`'s working keys reaching its account `platform_id` ("linkedin-jane"), as their last
    /// syncs saw it, in the order a part tries them: the publishing key first, then the oldest.
    /// None for an account no working key reaches, or the org has not seen yet.
    pub async fn list_working_keys_reaching_account(
        &self,
        org: &str,
        platform_id: &str,
    ) -> worker::Result<Vec<SealedKey>> {
        let reaching_rows: Vec<Row> = self
            .db
            .statement(
                &format!(
                    "SELECT {KEY} FROM publora_keys
                     WHERE org_id = ?1 AND status = 'working'
                       AND id IN (SELECT key_accounts.key_id FROM key_accounts
                                  JOIN publora_accounts
                                      ON publora_accounts.id = key_accounts.account_id
                                  WHERE publora_accounts.org_id = ?1
                                    AND publora_accounts.platform_id = ?2)
                     ORDER BY publishes DESC, created_at, id"
                ),
                &[D1Type::Text(org), D1Type::Text(platform_id)],
            )?
            .all()
            .await?
            .results()?;
        Ok(reaching_rows
            .into_iter()
            .map(Row::into_sealed_key)
            .collect())
    }

    /// Marks `org`'s key `id` refused at `now`: Publora answered it 401 as it sent, so parts try
    /// the next key reaching their account, and the key shows to be saved again.
    pub async fn mark_refused(&self, org: &str, id: &str, now: i64) -> worker::Result<()> {
        self.db
            .statement(
                "UPDATE publora_keys SET status = 'refused', updated_at = ?3
                 WHERE org_id = ?1 AND id = ?2",
                &[D1Type::Text(org), D1Type::Text(id), ms(now)],
            )?
            .run()
            .await?;
        Ok(())
    }

    /// Keeps `key` in `org`; false when the org has a key of that name already ("Agency" and
    /// "agency" alike), nothing kept. A key brought while the org publishes through none becomes
    /// the publishing one, so the first one publishes.
    ///
    /// | the org publishes through | the key brought publishes |
    /// | ------------------------- | ------------------------- |
    /// | no key yet                | yes                       |
    /// | another key               | no                        |
    pub async fn add(&self, org: &str, key: &NewKey<'_>) -> worker::Result<bool> {
        // `OR IGNORE` skips only what a UNIQUE index refuses, here the name taken (the
        // publishing one cannot be: `publishes` is 1 only while no other is).
        let inserted = self
            .db
            .statement(
                "INSERT OR IGNORE INTO publora_keys
                     (id, org_id, name, sealed, hint, place, publishes, created_by, created_at,
                      updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6,
                         NOT EXISTS (SELECT 1 FROM publora_keys
                                     WHERE org_id = ?2 AND publishes = 1),
                         ?7, ?8, ?8)",
                &[
                    D1Type::Text(key.id),
                    D1Type::Text(org),
                    D1Type::Text(key.name),
                    D1Type::Text(key.sealed),
                    D1Type::Text(key.hint),
                    D1Type::Text(key.place),
                    D1Type::Text(key.by),
                    ms(key.now),
                ],
            )?
            .run()
            .await?;
        Ok(changes(&inserted)? > 0)
    }

    /// Renames `org`'s key `id` to `name` at `now`; false when the org has another of that name,
    /// nothing changed. The caller found the key first.
    pub async fn rename(&self, org: &str, id: &str, name: &str, now: i64) -> worker::Result<bool> {
        // Its own name in another case ("agency" → "Agency") is no conflict: the index sees
        // the same row.
        let renamed = self
            .db
            .statement(
                "UPDATE OR IGNORE publora_keys SET name = ?3, updated_at = ?4
                 WHERE org_id = ?1 AND id = ?2",
                &[
                    D1Type::Text(org),
                    D1Type::Text(id),
                    D1Type::Text(name),
                    ms(now),
                ],
            )?
            .run()
            .await?;
        Ok(changes(&renamed)? > 0)
    }

    /// Replaces the value of `org`'s key `id` at `now`, sealed as `sealed` (under the key's own
    /// place) with its `hint`.
    pub async fn replace_value(
        &self,
        org: &str,
        id: &str,
        sealed: &str,
        hint: &str,
        now: i64,
    ) -> worker::Result<()> {
        self.db
            .statement(
                "UPDATE publora_keys SET sealed = ?3, hint = ?4, updated_at = ?5
                 WHERE org_id = ?1 AND id = ?2",
                &[
                    D1Type::Text(org),
                    D1Type::Text(id),
                    D1Type::Text(sealed),
                    D1Type::Text(hint),
                    ms(now),
                ],
            )?
            .run()
            .await?;
        Ok(())
    }

    /// Makes key `id` the one `org` publishes through at `now`, in place of any other, in one
    /// batch: the other let go first, as the index allows one at a time.
    pub async fn set_publishing(&self, org: &str, id: &str, now: i64) -> worker::Result<()> {
        let bound = [D1Type::Text(org), D1Type::Text(id), ms(now)];
        self.db
            .batch(vec![
                self.db.statement(
                    "UPDATE publora_keys SET publishes = 0, updated_at = ?3
                     WHERE org_id = ?1 AND publishes = 1 AND id <> ?2",
                    &bound,
                )?,
                self.db.statement(
                    "UPDATE publora_keys SET publishes = 1, updated_at = ?3
                     WHERE org_id = ?1 AND id = ?2",
                    &bound,
                )?,
            ])
            .await
    }

    /// The statement recording that `org`'s key `id` was synced at `now` and stood as `status`,
    /// for one batch with what the sync saw (models/socials.rs, `save_seen`), or alone for a
    /// key Publora refused.
    pub fn record_sync(
        &self,
        org: &str,
        id: &str,
        status: KeyStatus,
        now: i64,
    ) -> worker::Result<D1PreparedStatement> {
        self.db.statement(
            "UPDATE publora_keys SET status = ?3, synced_at = ?4 WHERE org_id = ?1 AND id = ?2",
            &[
                D1Type::Text(org),
                D1Type::Text(id),
                D1Type::Text(status.as_str()),
                ms(now),
            ],
        )
    }

    /// Removes `org`'s key `id`; false when it was not the org's.
    pub async fn remove(&self, org: &str, id: &str) -> worker::Result<bool> {
        let deleted = self
            .db
            .statement(
                "DELETE FROM publora_keys WHERE org_id = ?1 AND id = ?2",
                &[D1Type::Text(org), D1Type::Text(id)],
            )?
            .run()
            .await?;
        Ok(changes(&deleted)? > 0)
    }
}
