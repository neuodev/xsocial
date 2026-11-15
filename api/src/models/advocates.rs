//! The org's advocates (migrations/0058_advocates.sql; docs/advocacy.md, §3): LinkedIn accounts
//! of the org's people, chosen from its accounts (models/socials.rs) to engage on its
//! publications, each with what they commit to. src/advocates.rs decides who may choose and
//! change them, and what a change may be; this module only reads and writes them.

use serde::{Deserialize, Serialize};
use worker::D1Type;

use super::{Db, changes, json, ms, optional};

pub struct Advocates<'a> {
    pub(super) db: &'a Db,
}

/// One of the org's advocates as the routes answer it. In JSON: `{ "id": "…", "accountId":
/// "…", "reacts": true, "comments": true, "reposts": false, "about": "Head of Sales; short,
/// warm", "pausedAt": null, "createdBy": "…", "updatedBy": "…", "createdAt": 1791000000000,
/// "updatedAt": 1791000000000 }`.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Advocate {
    pub id: String,
    /// The account they engage as, one of the org's (`publora_accounts`).
    pub account_id: String,
    /// What they commit to on each of the org's posts: a reaction, a comment, a repost; at
    /// least one.
    pub reacts: bool,
    pub comments: bool,
    pub reposts: bool,
    /// Who they are and how they write, for their comments; none when nobody said.
    pub about: Option<String>,
    /// When they were paused (on leave: left out of new boosts); none while active.
    pub paused_at: Option<i64>,
    /// Who chose them; who last changed what they commit to, and when (`updated_at`).
    pub created_by: String,
    pub updated_by: String,
    pub created_at: i64,
    pub updated_at: i64,
}

/// An account to make an advocate of, its id made by the caller.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NewAdvocate<'a> {
    pub id: &'a str,
    pub account_id: &'a str,
}

/// An advocate as D1 answers it: each part 1 or 0.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Row {
    id: String,
    account_id: String,
    reacts: i64,
    comments: i64,
    reposts: i64,
    about: Option<String>,
    paused_at: Option<i64>,
    created_by: String,
    updated_by: String,
    created_at: i64,
    updated_at: i64,
}

impl Row {
    /// The advocate it is: a part of 1 is committed to.
    fn into_advocate(self) -> Advocate {
        Advocate {
            id: self.id,
            account_id: self.account_id,
            reacts: self.reacts == 1,
            comments: self.comments == 1,
            reposts: self.reposts == 1,
            about: self.about,
            paused_at: self.paused_at,
            created_by: self.created_by,
            updated_by: self.updated_by,
            created_at: self.created_at,
            updated_at: self.updated_at,
        }
    }
}

/// The columns of a [`Row`], from `advocates` (as `advocates`), as its fields are named.
const ADVOCATE: &str = "advocates.id, advocates.account_id AS accountId, advocates.reacts,
    advocates.comments, advocates.reposts, advocates.about, advocates.paused_at AS pausedAt,
    advocates.created_by AS createdBy, advocates.updated_by AS updatedBy,
    advocates.created_at AS createdAt, advocates.updated_at AS updatedAt";

/// What [`ADVOCATE`] reads from: each advocate with its account, to list them by its name.
const ADVOCATE_FROM: &str = "FROM advocates
    JOIN publora_accounts AS accounts ON accounts.id = advocates.account_id";

/// A part as its column holds it: 1 or 0.
fn flag(on: bool) -> D1Type<'static> {
    D1Type::Integer(i32::from(on))
}

impl Advocates<'_> {
    /// Every one of `org`'s advocates, by their account's name (those Publora named none last),
    /// then id: as the accounts are listed.
    pub async fn list(&self, org: &str) -> worker::Result<Vec<Advocate>> {
        let advocate_rows: Vec<Row> = self
            .db
            .statement(
                &format!(
                    "SELECT {ADVOCATE} {ADVOCATE_FROM} WHERE advocates.org_id = ?1
                     ORDER BY accounts.name IS NULL, accounts.name COLLATE NOCASE, advocates.id"
                ),
                &[D1Type::Text(org)],
            )?
            .all()
            .await?
            .results()?;
        Ok(advocate_rows.into_iter().map(Row::into_advocate).collect())
    }

    /// `org`'s advocate `id`; `None` for one not the org's.
    pub async fn find(&self, org: &str, id: &str) -> worker::Result<Option<Advocate>> {
        let advocate_row: Option<Row> = self
            .db
            .statement(
                &format!(
                    "SELECT {ADVOCATE} {ADVOCATE_FROM}
                     WHERE advocates.org_id = ?1 AND advocates.id = ?2"
                ),
                &[D1Type::Text(org), D1Type::Text(id)],
            )?
            .first(None)
            .await?;
        Ok(advocate_row.map(Row::into_advocate))
    }

    /// Makes each of `new_advocates`' accounts an advocate of `org`, chosen by `by` at `now`,
    /// committing to all three parts, in one statement; an account that is one already keeps
    /// its own (and its id), so choosing it again changes nothing.
    pub async fn add(
        &self,
        org: &str,
        new_advocates: &[NewAdvocate<'_>],
        by: &str,
        now: i64,
    ) -> worker::Result<()> {
        // One JSON array for all of them: `[{ "id": "…", "accountId": "…" }]`.
        let new_advocates_json = json(new_advocates)?;
        // `WHERE true` lets SQLite read `ON CONFLICT` as the upsert's, not the select's.
        self.db
            .statement(
                "INSERT INTO advocates
                     (id, org_id, account_id, created_by, updated_by, created_at, updated_at)
                 SELECT json_extract(value, '$.id'), ?1, json_extract(value, '$.accountId'),
                        ?3, ?3, ?4, ?4
                 FROM json_each(?2) WHERE true
                 ON CONFLICT (org_id, account_id) DO NOTHING",
                &[
                    D1Type::Text(org),
                    D1Type::Text(&new_advocates_json),
                    D1Type::Text(by),
                    ms(now),
                ],
            )?
            .run()
            .await?;
        Ok(())
    }

    /// Writes `advocate`'s parts, `about` and pause over `org`'s row of it, as `by` changed them
    /// at `now`.
    pub async fn update(
        &self,
        org: &str,
        advocate: &Advocate,
        by: &str,
        now: i64,
    ) -> worker::Result<()> {
        self.db
            .statement(
                "UPDATE advocates
                 SET reacts = ?3, comments = ?4, reposts = ?5, about = ?6, paused_at = ?7,
                     updated_by = ?8, updated_at = ?9
                 WHERE org_id = ?1 AND id = ?2",
                &[
                    D1Type::Text(org),
                    D1Type::Text(&advocate.id),
                    flag(advocate.reacts),
                    flag(advocate.comments),
                    flag(advocate.reposts),
                    optional(advocate.about.as_deref()),
                    advocate.paused_at.map_or(D1Type::Null, ms),
                    D1Type::Text(by),
                    ms(now),
                ],
            )?
            .run()
            .await?;
        Ok(())
    }

    /// Removes `org`'s advocate `id`; whether there was one.
    pub async fn remove(&self, org: &str, id: &str) -> worker::Result<bool> {
        let result = self
            .db
            .statement(
                "DELETE FROM advocates WHERE org_id = ?1 AND id = ?2",
                &[D1Type::Text(org), D1Type::Text(id)],
            )?
            .run()
            .await?;
        Ok(changes(&result)? > 0)
    }
}
