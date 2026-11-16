//! Each advocate's comment on each of a publication's LinkedIn posts (migrations/
//! 0063_boost_comments.sql; docs/advocacy.md, §5): written on the draft by the agent or by hand,
//! approved by a member, made a part of the boost as it is scheduled. src/boosts/comments.rs
//! decides which comments a boost needs and what one may say; this module only reads and writes
//! them.

use serde::{Deserialize, Serialize};
use worker::D1Type;

use crate::models::{Db, changes, json, ms, optional};

pub struct BoostComments<'a> {
    pub(in crate::models) db: &'a Db,
}

/// One advocate's comment on one post of a publication's. In JSON: `{ "id": "…",
/// "publicationId": "…", "channel": "linkedin-acme", "advocateId": "…", "text": "Proud of what
/// the team shipped…", "postText": "We shipped the routing change…", "approvedAt": null,
/// "approvedBy": null, "createdAt": 1791000000000, "updatedAt": 1791000000000 }`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BoostComment {
    pub id: String,
    pub publication_id: String,
    /// The channel whose post it goes on: "linkedin-acme".
    pub channel: String,
    /// The advocate whose account comments.
    pub advocate_id: String,
    pub text: String,
    /// The post's text it was written for.
    pub post_text: String,
    /// When a member approved it, and who; none while it waits to be approved.
    pub approved_at: Option<i64>,
    pub approved_by: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
}

/// A comment written for one advocate on one post, its id made by the caller (kept by one
/// written there before). In JSON, for the statement: `{ "id": "…", "advocateId": "…",
/// "channel": "linkedin-acme", "text": "…" }`.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WrittenComment<'a> {
    pub id: &'a str,
    pub advocate_id: &'a str,
    pub channel: &'a str,
    pub text: &'a str,
}

/// Comments written for a publication's posts at once, for the post's text `post_text`, at
/// `now`.
pub struct CommentsToSave<'a> {
    pub publication: &'a str,
    pub post_text: &'a str,
    pub comments: &'a [WrittenComment<'a>],
    pub now: i64,
}

/// A comment's new text, approved by `approved_by` (a member's edit, approved as it is) or
/// waiting to be (`None`: the agent's revision), at `now`.
pub struct CommentEdit<'a> {
    pub id: &'a str,
    pub text: &'a str,
    pub approved_by: Option<&'a str>,
    pub now: i64,
}

/// Comments a member approves at once, at `now`.
pub struct CommentsToApprove<'a> {
    pub ids: &'a [String],
    pub by: &'a str,
    pub now: i64,
}

/// The columns of a [`BoostComment`], as its fields are named.
const BOOST_COMMENT: &str = "id, publication_id AS publicationId, channel, advocate_id AS advocateId, text, post_text AS postText,
    approved_at AS approvedAt, approved_by AS approvedBy, created_at AS createdAt,
    updated_at AS updatedAt";

impl BoostComments<'_> {
    /// Every comment written for `org`'s publication `publication`, by post, then advocate.
    pub async fn list(&self, org: &str, publication: &str) -> worker::Result<Vec<BoostComment>> {
        self.db
            .statement(
                &format!(
                    "SELECT {BOOST_COMMENT} FROM boost_comments
                     WHERE org_id = ?1 AND publication_id = ?2
                     ORDER BY channel, advocate_id"
                ),
                &[D1Type::Text(org), D1Type::Text(publication)],
            )?
            .all()
            .await?
            .results()
    }

    /// `org`'s comment `id`; `None` for none of the org's.
    pub async fn find(&self, org: &str, id: &str) -> worker::Result<Option<BoostComment>> {
        self.db
            .statement(
                &format!(
                    "SELECT {BOOST_COMMENT} FROM boost_comments WHERE org_id = ?1 AND id = ?2"
                ),
                &[D1Type::Text(org), D1Type::Text(id)],
            )?
            .first(None)
            .await
    }

    /// Writes `comments_to_save` in `org`, in one statement: each new one waiting to be approved,
    /// each over one written before for the same advocate and post, unless that one was approved
    /// (an approved comment is never written over). Each keeps the post's text it was written for.
    pub async fn save_written(
        &self,
        org: &str,
        comments_to_save: &CommentsToSave<'_>,
    ) -> worker::Result<()> {
        // One JSON array for all of them; `WHERE true` lets SQLite read `ON CONFLICT` as the
        // upsert's, not the select's.
        let comments_json = json(comments_to_save.comments)?;
        self.db
            .statement(
                "INSERT INTO boost_comments (id, org_id, publication_id, channel, advocate_id, text,
                                             post_text, created_at, updated_at)
                 SELECT json_extract(value, '$.id'), ?1, ?2, json_extract(value, '$.channel'),
                        json_extract(value, '$.advocateId'), json_extract(value, '$.text'), ?3,
                        ?5, ?5
                 FROM json_each(?4) WHERE true
                 ON CONFLICT (org_id, publication_id, channel, advocate_id) DO UPDATE
                 SET text = excluded.text, post_text = excluded.post_text,
                     updated_at = excluded.updated_at
                 WHERE boost_comments.approved_at IS NULL",
                &[
                    D1Type::Text(org),
                    D1Type::Text(comments_to_save.publication),
                    D1Type::Text(comments_to_save.post_text),
                    D1Type::Text(&comments_json),
                    ms(comments_to_save.now),
                ],
            )?
            .run()
            .await?;
        Ok(())
    }

    /// Writes `comment_edit` over `org`'s comment: its text, approved or waiting as it says;
    /// whether there was one.
    pub async fn edit(&self, org: &str, comment_edit: &CommentEdit<'_>) -> worker::Result<bool> {
        let approved_at = comment_edit
            .approved_by
            .map_or(D1Type::Null, |_| ms(comment_edit.now));
        let result = self
            .db
            .statement(
                "UPDATE boost_comments
                 SET text = ?3, approved_at = ?4, approved_by = ?5, updated_at = ?6
                 WHERE org_id = ?1 AND id = ?2",
                &[
                    D1Type::Text(org),
                    D1Type::Text(comment_edit.id),
                    D1Type::Text(comment_edit.text),
                    approved_at,
                    optional(comment_edit.approved_by),
                    ms(comment_edit.now),
                ],
            )?
            .run()
            .await?;
        Ok(changes(&result)? > 0)
    }

    /// Approves each of `comments_to_approve` in `org` still waiting to be; how many were.
    pub async fn approve(
        &self,
        org: &str,
        comments_to_approve: &CommentsToApprove<'_>,
    ) -> worker::Result<usize> {
        let ids_json = json(comments_to_approve.ids)?;
        let result = self
            .db
            .statement(
                "UPDATE boost_comments SET approved_at = ?3, approved_by = ?4, updated_at = ?3
                 WHERE org_id = ?1 AND approved_at IS NULL
                   AND id IN (SELECT value FROM json_each(?2))",
                &[
                    D1Type::Text(org),
                    D1Type::Text(&ids_json),
                    ms(comments_to_approve.now),
                    D1Type::Text(comments_to_approve.by),
                ],
            )?
            .run()
            .await?;
        changes(&result)
    }

    /// Forgets every comment written for `org`'s publication `publication`: it was deleted.
    pub async fn remove_all(&self, org: &str, publication: &str) -> worker::Result<()> {
        self.db
            .statement(
                "DELETE FROM boost_comments WHERE org_id = ?1 AND publication_id = ?2",
                &[D1Type::Text(org), D1Type::Text(publication)],
            )?
            .run()
            .await?;
        Ok(())
    }
}
