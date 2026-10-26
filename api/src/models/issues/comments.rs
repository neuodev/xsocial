//! The comments on the org's issues (`issue_comments`): each issue's thread, oldest first, paged
//! by cursor on `(created_at, id)`, so a comment written while one reads lands after the last page.

use worker::D1Type;
pub use xsocial_core::issues::comment::{IssueComment, IssueCommentPage as Page};

use crate::models::{Db, changes, ms, optional};

pub struct IssueComments<'a> {
    pub(in crate::models) db: &'a Db,
}

/// A comment's columns, named as the JSON it is read from.
const COMMENT: &str = "id, issue_id AS issueId, body, created_by AS createdBy,
    created_at AS createdAt, updated_at AS updatedAt";

impl IssueComments<'_> {
    /// Up to `limit` of the comments on `org`'s issue `issue`, oldest first, from the comment
    /// `from` on (the previous page's `next`; the first page when `None`). A `from` that isn't one
    /// of the issue's comments gives an empty page.
    pub async fn page(
        &self,
        org: &str,
        issue: &str,
        from: Option<&str>,
        limit: usize,
    ) -> worker::Result<Page> {
        // ?1 the org, ?2 the issue, ?3 the cursor, ?4 one more than asked, to know whether a next
        // page starts after it.
        let mut comments: Vec<IssueComment> = self
            .db
            .statement(
                &format!(
                    "SELECT {COMMENT} FROM issue_comments AS c
                     WHERE c.org_id = ?1 AND c.issue_id = ?2
                       AND (?3 IS NULL OR (c.created_at, c.id) >= (
                           SELECT f.created_at, f.id FROM issue_comments AS f
                           WHERE f.org_id = ?1 AND f.issue_id = ?2 AND f.id = ?3))
                     ORDER BY c.created_at, c.id LIMIT ?4"
                ),
                &[
                    D1Type::Text(org),
                    D1Type::Text(issue),
                    optional(from),
                    D1Type::Integer((limit + 1) as i32),
                ],
            )?
            .all()
            .await?
            .results()?;

        // One read past the page's end: its id starts the next page.
        let next = (comments.len() > limit)
            .then(|| comments.pop().map(|comment| comment.id))
            .flatten();
        Ok(Page { comments, next })
    }

    /// `org`'s comment `id`, if it has one.
    pub async fn find(&self, org: &str, id: &str) -> worker::Result<Option<IssueComment>> {
        self.db
            .statement(
                &format!("SELECT {COMMENT} FROM issue_comments WHERE org_id = ?1 AND id = ?2"),
                &[D1Type::Text(org), D1Type::Text(id)],
            )?
            .first(None)
            .await
    }

    /// Writes `body` (trimmed already) on `org`'s issue `issue` as `id`, by `member`, at `now`; the
    /// comment.
    pub async fn add(
        &self,
        org: &str,
        id: &str,
        issue: &str,
        member: &str,
        body: &str,
        now: i64,
    ) -> worker::Result<IssueComment> {
        let added: Option<IssueComment> = self
            .db
            .statement(
                &format!(
                    "INSERT INTO issue_comments (id, org_id, issue_id, created_by, body,
                                                 created_at, updated_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6)
                     RETURNING {COMMENT}"
                ),
                &[
                    D1Type::Text(id),
                    D1Type::Text(org),
                    D1Type::Text(issue),
                    D1Type::Text(member),
                    D1Type::Text(body),
                    ms(now),
                ],
            )?
            .first(None)
            .await?;
        added.ok_or_else(|| worker::Error::RustError(format!("comment {id} was not added")))
    }

    /// Puts `body` (trimmed already) in place of `org`'s comment `id`'s at `now`; the comment, or
    /// `None` when there is no such comment.
    pub async fn edit(
        &self,
        org: &str,
        id: &str,
        body: &str,
        now: i64,
    ) -> worker::Result<Option<IssueComment>> {
        self.db
            .statement(
                &format!(
                    "UPDATE issue_comments SET body = ?3, updated_at = max(?4, created_at)
                     WHERE org_id = ?1 AND id = ?2
                     RETURNING {COMMENT}"
                ),
                &[
                    D1Type::Text(org),
                    D1Type::Text(id),
                    D1Type::Text(body),
                    ms(now),
                ],
            )?
            .first(None)
            .await
    }

    /// Removes `org`'s comment `id`; whether there was one.
    pub async fn remove(&self, org: &str, id: &str) -> worker::Result<bool> {
        let result = self
            .db
            .statement(
                "DELETE FROM issue_comments WHERE org_id = ?1 AND id = ?2",
                &[D1Type::Text(org), D1Type::Text(id)],
            )?
            .run()
            .await?;
        Ok(changes(&result)? > 0)
    }
}
