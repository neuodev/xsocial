//! Strategies: the org's and each member's, every save a version (migrations/0023_strategies.sql).
//! A version's document is kept as the JSON text core's types write (`xsocial_core::strategy`);
//! the actions (src/strategy.rs) read and check it, and nothing here looks inside it.

use serde::Deserialize;
use worker::{D1PreparedStatement, D1Type};
use xsocial_core::strategy::versions::Version;

use super::{Db, ms, optional};

pub struct Strategies<'a> {
    pub(super) db: &'a Db,
}

/// Whose strategy: the org's own, or one of its members'.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Whose<'a> {
    Org,
    Member(&'a str),
}

impl<'a> Whose<'a> {
    /// The `member_id` it is kept under: none for the org's. Its draft's too (models/drafts.rs).
    pub(super) fn member(self) -> Option<&'a str> {
        match self {
            Whose::Org => None,
            Whose::Member(member) => Some(member),
        }
    }
}

/// A version as kept: its document, as JSON text, and the version.
#[derive(Debug, Clone)]
pub struct Kept {
    pub body: String,
    pub version: Version,
}

/// A page of a strategy's versions, the latest first, and the next page's first version's id.
pub struct Page {
    pub versions: Vec<Kept>,
    pub next: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Row {
    id: String,
    number: u32,
    body: String,
    saved_by: String,
    saved_at: i64,
}

impl Row {
    fn kept(self) -> Kept {
        Kept {
            body: self.body,
            version: Version {
                id: self.id,
                number: self.number,
                saved_by: self.saved_by,
                saved_at: self.saved_at,
            },
        }
    }
}

/// Whose strategy a version is: its member's id, none for the org's.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Owner {
    member_id: Option<String>,
}

/// The columns a version is read with, as [`Row`] names them.
const VERSION: &str = "id, number, body, created_by AS savedBy, created_at AS savedAt";

impl Strategies<'_> {
    /// `whose` strategy in `org`, as last saved; `None` before its first save.
    pub async fn latest(&self, org: &str, whose: Whose<'_>) -> worker::Result<Option<Kept>> {
        let row: Option<Row> = self
            .db
            .statement(
                &format!(
                    "SELECT {VERSION} FROM strategies
                     WHERE org_id = ?1 AND member_id IS ?2
                     ORDER BY number DESC LIMIT 1"
                ),
                &[D1Type::Text(org), optional(whose.member())],
            )?
            .first(None)
            .await?;
        Ok(row.map(Row::kept))
    }

    /// Whose strategy the version `id` is in `org`: `Some(None)` for the org's, `Some(Some(member))`
    /// for a member's; `None` for no version of the org's.
    pub async fn owner_of(&self, org: &str, id: &str) -> worker::Result<Option<Option<String>>> {
        let row: Option<Owner> = self
            .db
            .statement(
                "SELECT member_id AS memberId FROM strategies WHERE org_id = ?1 AND id = ?2",
                &[D1Type::Text(org), D1Type::Text(id)],
            )?
            .first(None)
            .await?;
        Ok(row.map(|row| row.member_id))
    }

    /// A page of `whose` strategy's versions in `org`, the latest first, from the version `from`
    /// on (the previous page's `next`; the first page when `None`), `limit` at most. A `from`
    /// that is none of its versions gives an empty page.
    pub async fn page(
        &self,
        org: &str,
        whose: Whose<'_>,
        from: Option<&str>,
        limit: usize,
    ) -> worker::Result<Page> {
        let rows: Vec<Row> = self
            .db
            .statement(
                &format!(
                    "SELECT {VERSION} FROM strategies
                     WHERE org_id = ?1 AND member_id IS ?2
                       AND (?3 IS NULL OR number <= (
                             SELECT number FROM strategies
                             WHERE org_id = ?1 AND member_id IS ?2 AND id = ?3))
                     ORDER BY number DESC LIMIT ?4"
                ),
                &[
                    D1Type::Text(org),
                    optional(whose.member()),
                    optional(from),
                    // One more than asked, to know whether a next page starts after it.
                    D1Type::Integer((limit + 1) as i32),
                ],
            )?
            .all()
            .await?
            .results()?;
        let mut versions: Vec<Kept> = rows.into_iter().map(Row::kept).collect();
        let next = (versions.len() > limit)
            .then(|| versions.pop().map(|kept| kept.version.id))
            .flatten();
        Ok(Page { versions, next })
    }

    /// Saves `body` as the next version of `whose` strategy in `org`, as `id`, by `by` at `now`:
    /// version 1 for its first save, one more than its latest after. For the caller's batch.
    pub fn save(
        &self,
        id: &str,
        org: &str,
        whose: Whose<'_>,
        body: &str,
        by: &str,
        now: i64,
    ) -> worker::Result<D1PreparedStatement> {
        // An aggregate without GROUP BY gives one row even over none: 0 + 1 for the first save.
        self.db.statement(
            "INSERT INTO strategies (id, org_id, member_id, number, body, created_by, created_at)
             SELECT ?1, ?2, ?3, coalesce(max(number), 0) + 1, ?4, ?5, ?6
             FROM strategies WHERE org_id = ?2 AND member_id IS ?3",
            &[
                D1Type::Text(id),
                D1Type::Text(org),
                optional(whose.member()),
                D1Type::Text(body),
                D1Type::Text(by),
                ms(now),
            ],
        )
    }
}
