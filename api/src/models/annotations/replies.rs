//! The replies under the org's annotations (`annotation_replies`): each annotation's thread, oldest
//! first, read whole with it (at most core's `MAX_REPLIES`), never paged.

use worker::D1Type;
use xsocial_core::annotations::{MAX_REPLIES, Reply};

use crate::models::{Db, changes, ms, number};

pub struct AnnotationReplies<'a> {
    pub(in crate::models) db: &'a Db,
}

/// A reply's columns, named as the JSON it is read from.
const REPLY: &str = "id, annotation_id AS annotationId, body, created_by AS createdBy,
    created_at AS createdAt, updated_at AS updatedAt";

impl AnnotationReplies<'_> {
    /// Every reply under the annotations of `org`'s repository `repository`'s pull request
    /// `pull`, oldest first, in one read: for the pull request's annotations, each taking its own.
    pub async fn of_pull(
        &self,
        org: &str,
        repository: &str,
        pull: u32,
    ) -> worker::Result<Vec<Reply>> {
        self.db
            .statement(
                &format!(
                    "SELECT {REPLY} FROM annotation_replies
                     WHERE org_id = ?1 AND annotation_id IN (
                         SELECT id FROM annotations
                         WHERE org_id = ?1 AND repository_id = ?2 AND number = ?3)
                     ORDER BY created_at, id"
                ),
                &[
                    D1Type::Text(org),
                    D1Type::Text(repository),
                    number(i64::from(pull)),
                ],
            )?
            .all()
            .await?
            .results()
    }

    /// The replies under `org`'s annotation `annotation`, oldest first.
    pub async fn of_annotation(&self, org: &str, annotation: &str) -> worker::Result<Vec<Reply>> {
        self.db
            .statement(
                &format!(
                    "SELECT {REPLY} FROM annotation_replies
                     WHERE org_id = ?1 AND annotation_id = ?2
                     ORDER BY created_at, id"
                ),
                &[D1Type::Text(org), D1Type::Text(annotation)],
            )?
            .all()
            .await?
            .results()
    }

    /// `org`'s reply `id`, if it has one.
    pub async fn find(&self, org: &str, id: &str) -> worker::Result<Option<Reply>> {
        self.db
            .statement(
                &format!("SELECT {REPLY} FROM annotation_replies WHERE org_id = ?1 AND id = ?2"),
                &[D1Type::Text(org), D1Type::Text(id)],
            )?
            .first(None)
            .await
    }

    /// Writes `body` (trimmed already) under `org`'s annotation `annotation` as `member`'s reply
    /// `id`, at `now`: the reply; `None` when its thread already holds [`MAX_REPLIES`]. The count
    /// and the write are one statement, so two replies at once can't both pass a full thread.
    pub async fn add(
        &self,
        org: &str,
        (id, annotation): (&str, &str),
        member: &str,
        body: &str,
        now: i64,
    ) -> worker::Result<Option<Reply>> {
        // ?1 the reply, ?2 the org, ?3 the annotation, ?4 its writer, ?5 its text, ?6 now, ?7 the
        // most replies a thread holds.
        self.db
            .statement(
                &format!(
                    "INSERT INTO annotation_replies (id, org_id, annotation_id, created_by, body,
                                                     created_at, updated_at)
                     SELECT ?1, ?2, ?3, ?4, ?5, ?6, ?6
                     WHERE (SELECT count(*) FROM annotation_replies
                            WHERE org_id = ?2 AND annotation_id = ?3) < ?7
                     RETURNING {REPLY}"
                ),
                &[
                    D1Type::Text(id),
                    D1Type::Text(org),
                    D1Type::Text(annotation),
                    D1Type::Text(member),
                    D1Type::Text(body),
                    ms(now),
                    number(MAX_REPLIES as i64),
                ],
            )?
            .first(None)
            .await
    }

    /// Puts `body` (trimmed already) in place of `org`'s reply `id`'s at `now`; the reply, or
    /// `None` when there is no such reply.
    pub async fn edit(
        &self,
        org: &str,
        id: &str,
        body: &str,
        now: i64,
    ) -> worker::Result<Option<Reply>> {
        self.db
            .statement(
                &format!(
                    "UPDATE annotation_replies SET body = ?3, updated_at = max(?4, created_at)
                     WHERE org_id = ?1 AND id = ?2
                     RETURNING {REPLY}"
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

    /// Removes `org`'s reply `id`; whether there was one.
    pub async fn remove(&self, org: &str, id: &str) -> worker::Result<bool> {
        let result = self
            .db
            .statement(
                "DELETE FROM annotation_replies WHERE org_id = ?1 AND id = ?2",
                &[D1Type::Text(org), D1Type::Text(id)],
            )?
            .run()
            .await?;
        Ok(changes(&result)? > 0)
    }
}
