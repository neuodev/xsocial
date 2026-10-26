//! The comments on the org's ideas (`idea_comments`), as an issue's are
//! (models/issues/comments.rs): each idea's threads, oldest first, paged by cursor on the
//! `(created_at, id)` of the comments opening them, so one written while one reads lands after the
//! last page; each with all its replies, oldest first, read with its page.

use worker::D1Type;
pub use xsocial_core::ideas::{IdeaComment, IdeaCommentPage as Page};

use crate::models::{Db, changes, ms, optional};

pub struct IdeaComments<'a> {
    pub(in crate::models) db: &'a Db,
}

/// A comment to write: on which idea, in reply to which comment (one opening a thread on it,
/// checked by the route; `None` to open one), by whom, and its text, trimmed already.
pub struct NewComment<'a> {
    pub idea: &'a str,
    pub reply_to: Option<&'a str>,
    pub member: &'a str,
    pub body: &'a str,
}

/// A comment's columns, named as the JSON it is read from; its `replies` are left to [`page`].
const COMMENT: &str = "id, idea_id AS ideaId, parent_id AS parentId, body,
    created_by AS createdBy, created_at AS createdAt, updated_at AS updatedAt";

/// `openers` each with its replies from `replies` (oldest first, as read), in the openers' order.
///
///   openers [c1, c4], replies [c2 → c1, c5 → c4, c3 → c1] → c1 [c2, c3], c4 [c5]
fn threaded(openers: Vec<IdeaComment>, mut replies: Vec<IdeaComment>) -> Vec<IdeaComment> {
    openers
        .into_iter()
        .map(|mut opener| {
            // Each reply moves into its opener's thread, keeping its order.
            let (own, rest) = replies
                .drain(..)
                .partition(|reply| reply.parent_id.as_deref() == Some(opener.id.as_str()));
            opener.replies = own;
            replies = rest;
            opener
        })
        .collect()
}

impl IdeaComments<'_> {
    /// Up to `limit` of the threads on `org`'s idea `idea`, oldest first, from the one opened by
    /// the comment `from` on (the previous page's `next`; the first page when `None`), each with
    /// its replies. A `from` that isn't one of the idea's comments gives an empty page.
    pub async fn page(
        &self,
        org: &str,
        idea: &str,
        from: Option<&str>,
        limit: usize,
    ) -> worker::Result<Page> {
        let mut page = self.openers(org, idea, from, limit).await?;
        let replies = self.replies(org, &page.comments).await?;
        page.comments = threaded(page.comments, replies);
        Ok(page)
    }

    /// The comments opening a page of threads, as [`page`] asks for them, without their replies.
    async fn openers(
        &self,
        org: &str,
        idea: &str,
        from: Option<&str>,
        limit: usize,
    ) -> worker::Result<Page> {
        // ?1 the org, ?2 the idea, ?3 the cursor, ?4 one more than asked, to know whether a next
        // page starts after it.
        let mut comments: Vec<IdeaComment> = self
            .db
            .statement(
                &format!(
                    "SELECT {COMMENT} FROM idea_comments AS c
                     WHERE c.org_id = ?1 AND c.idea_id = ?2 AND c.parent_id IS NULL
                       AND (?3 IS NULL OR (c.created_at, c.id) >= (
                           SELECT f.created_at, f.id FROM idea_comments AS f
                           WHERE f.org_id = ?1 AND f.idea_id = ?2 AND f.id = ?3))
                     ORDER BY c.created_at, c.id LIMIT ?4"
                ),
                &[
                    D1Type::Text(org),
                    D1Type::Text(idea),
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

    /// Every reply to the comments `openers`, oldest first, in one read: none for none.
    async fn replies(
        &self,
        org: &str,
        openers: &[IdeaComment],
    ) -> worker::Result<Vec<IdeaComment>> {
        if openers.is_empty() {
            return Ok(Vec::new());
        }
        // ?2 the openers' ids as a JSON array, ["c1","c4"], which json_each reads row by row.
        let ids: Vec<&str> = openers.iter().map(|comment| comment.id.as_str()).collect();
        let ids = serde_json::to_string(&ids)?;
        self.db
            .statement(
                &format!(
                    "SELECT {COMMENT} FROM idea_comments
                     WHERE org_id = ?1 AND parent_id IN (SELECT value FROM json_each(?2))
                     ORDER BY created_at, id"
                ),
                &[D1Type::Text(org), D1Type::Text(&ids)],
            )?
            .all()
            .await?
            .results()
    }

    /// `org`'s comment `id`, if it has one.
    pub async fn find(&self, org: &str, id: &str) -> worker::Result<Option<IdeaComment>> {
        self.db
            .statement(
                &format!("SELECT {COMMENT} FROM idea_comments WHERE org_id = ?1 AND id = ?2"),
                &[D1Type::Text(org), D1Type::Text(id)],
            )?
            .first(None)
            .await
    }

    /// Writes `comment` on `org`'s idea as `id`, at `now`: the comment, with no replies yet.
    pub async fn add(
        &self,
        org: &str,
        id: &str,
        comment: &NewComment<'_>,
        now: i64,
    ) -> worker::Result<IdeaComment> {
        let added: Option<IdeaComment> = self
            .db
            .statement(
                &format!(
                    "INSERT INTO idea_comments (id, org_id, idea_id, parent_id, created_by, body,
                                                created_at, updated_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7)
                     RETURNING {COMMENT}"
                ),
                &[
                    D1Type::Text(id),
                    D1Type::Text(org),
                    D1Type::Text(comment.idea),
                    optional(comment.reply_to),
                    D1Type::Text(comment.member),
                    D1Type::Text(comment.body),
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
    ) -> worker::Result<Option<IdeaComment>> {
        self.db
            .statement(
                &format!(
                    "UPDATE idea_comments SET body = ?3, updated_at = max(?4, created_at)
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

    /// Removes `org`'s comment `id`, a thread's opener taking its replies; whether there was one.
    pub async fn remove(&self, org: &str, id: &str) -> worker::Result<bool> {
        let result = self
            .db
            .statement(
                "DELETE FROM idea_comments WHERE org_id = ?1 AND id = ?2",
                &[D1Type::Text(org), D1Type::Text(id)],
            )?
            .run()
            .await?;
        Ok(changes(&result)? > 0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn comment(id: &str, parent: Option<&str>, at: i64) -> IdeaComment {
        IdeaComment {
            id: id.to_string(),
            idea_id: "i1".to_string(),
            parent_id: parent.map(str::to_string),
            body: id.to_string(),
            created_by: "jane".to_string(),
            created_at: at,
            updated_at: at,
            replies: Vec::new(),
        }
    }

    fn ids(comments: &[IdeaComment]) -> Vec<&str> {
        comments.iter().map(|comment| comment.id.as_str()).collect()
    }

    #[test]
    fn puts_each_reply_in_its_openers_thread_in_order() {
        let openers = vec![comment("c1", None, 1), comment("c4", None, 4)];
        let replies = vec![
            comment("c2", Some("c1"), 2),
            comment("c5", Some("c4"), 5),
            comment("c3", Some("c1"), 3),
        ];

        let threads = threaded(openers, replies);

        assert_eq!(ids(&threads), ["c1", "c4"]);
        assert_eq!(ids(&threads[0].replies), ["c2", "c3"]);
        assert_eq!(ids(&threads[1].replies), ["c5"]);
    }
}
