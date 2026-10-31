//! The annotations on the org's pull requests' lines (`annotations`), read into core's
//! `annotations::Annotation`, the shape the desktop reads too: a pull request's all at once,
//! oldest first (at most core's `MAX_ANNOTATIONS`), each with its thread's replies (replies.rs).

use worker::D1Type;
use xsocial_core::annotations::{Annotation, MAX_ANNOTATIONS, Reply, Side};

use crate::models::{Db, changes, ms, number, optional};

pub struct Annotations<'a> {
    pub(in crate::models) db: &'a Db,
}

/// An annotation to make: on which pull request (its repository and number), which file, side and
/// lines, at which commit, by whom, and its comment, trimmed already (`None` to only highlight).
pub struct NewAnnotation<'a> {
    pub id: &'a str,
    pub repository: &'a str,
    pub number: u32,
    pub path: &'a str,
    pub side: Side,
    pub lines: (u32, u32),
    pub commit: &'a str,
    pub member: &'a str,
    pub body: Option<&'a str>,
}

/// An annotation's columns, named as the JSON it is read from; its `replies` are left to
/// [`threaded`]. `commit` is quoted: it is a word of SQL's own.
const ANNOTATION: &str = "id, repository_id AS repositoryId, number, path, side,
    start_line AS startLine, end_line AS endLine, commit_sha AS \"commit\", body,
    created_by AS createdBy, created_at AS createdAt, updated_at AS updatedAt,
    resolved_by AS resolvedBy, resolved_at AS resolvedAt";

/// `annotations` each with its replies from `replies` (oldest first, as read), in their order.
///
///   annotations [a1, a2], replies [p1 → a1, p3 → a2, p2 → a1] → a1 [p1, p2], a2 [p3]
pub fn threaded(annotations: Vec<Annotation>, mut replies: Vec<Reply>) -> Vec<Annotation> {
    annotations
        .into_iter()
        .map(|mut annotation| {
            // Each reply moves into its annotation's thread, keeping its order.
            let (own, rest) = replies
                .drain(..)
                .partition(|reply| reply.annotation_id == annotation.id);
            annotation.replies = own;
            replies = rest;
            annotation
        })
        .collect()
}

impl Annotations<'_> {
    /// The annotations on `org`'s repository `repository`'s pull request `pull`, oldest first,
    /// without their replies.
    pub async fn of_pull(
        &self,
        org: &str,
        repository: &str,
        pull: u32,
    ) -> worker::Result<Vec<Annotation>> {
        self.db
            .statement(
                &format!(
                    "SELECT {ANNOTATION} FROM annotations
                     WHERE org_id = ?1 AND repository_id = ?2 AND number = ?3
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

    /// `org`'s annotation `id`, without its replies, if it has one.
    pub async fn find(&self, org: &str, id: &str) -> worker::Result<Option<Annotation>> {
        self.db
            .statement(
                &format!("SELECT {ANNOTATION} FROM annotations WHERE org_id = ?1 AND id = ?2"),
                &[D1Type::Text(org), D1Type::Text(id)],
            )?
            .first(None)
            .await
    }

    /// Makes `new` on `org`'s pull request at `now`: the annotation, with no replies yet; `None`
    /// when the pull request already holds [`MAX_ANNOTATIONS`]. The count and the write are one
    /// statement, so two at once can't both pass a full pull request.
    pub async fn add(
        &self,
        org: &str,
        new: &NewAnnotation<'_>,
        now: i64,
    ) -> worker::Result<Option<Annotation>> {
        // ?1 the annotation, ?2 the org, ?3 the repository, ?4 the number, ?5 the path, ?6 the
        // side, ?7 and ?8 its lines, ?9 the commit, ?10 its maker, ?11 its comment, ?12 now, ?13
        // the most a pull request holds.
        self.db
            .statement(
                &format!(
                    "INSERT INTO annotations (id, org_id, repository_id, number, path, side,
                                              start_line, end_line, commit_sha, created_by, body,
                                              created_at, updated_at)
                     SELECT ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?12
                     WHERE (SELECT count(*) FROM annotations
                            WHERE org_id = ?2 AND repository_id = ?3 AND number = ?4) < ?13
                     RETURNING {ANNOTATION}"
                ),
                &[
                    D1Type::Text(new.id),
                    D1Type::Text(org),
                    D1Type::Text(new.repository),
                    number(i64::from(new.number)),
                    D1Type::Text(new.path),
                    D1Type::Text(new.side.as_str()),
                    number(i64::from(new.lines.0)),
                    number(i64::from(new.lines.1)),
                    D1Type::Text(new.commit),
                    D1Type::Text(new.member),
                    optional(new.body),
                    ms(now),
                    number(MAX_ANNOTATIONS as i64),
                ],
            )?
            .first(None)
            .await
    }

    /// Puts `body` (trimmed already; `None` to only highlight) in place of `org`'s annotation
    /// `id`'s comment at `now`; the annotation, without its replies, or `None` when there is no
    /// such annotation.
    pub async fn edit(
        &self,
        org: &str,
        id: &str,
        body: Option<&str>,
        now: i64,
    ) -> worker::Result<Option<Annotation>> {
        self.db
            .statement(
                &format!(
                    "UPDATE annotations SET body = ?3, updated_at = max(?4, created_at)
                     WHERE org_id = ?1 AND id = ?2
                     RETURNING {ANNOTATION}"
                ),
                &[D1Type::Text(org), D1Type::Text(id), optional(body), ms(now)],
            )?
            .first(None)
            .await
    }

    /// Resolves `org`'s annotation `id` as `member` at `now` (`Some(member)`), or opens it again
    /// (`None`); the annotation, without its replies, or `None` when there is no such annotation.
    /// One resolved already keeps who resolved it first, and when.
    pub async fn resolve(
        &self,
        org: &str,
        id: &str,
        member: Option<&str>,
        now: i64,
    ) -> worker::Result<Option<Annotation>> {
        // ?3 the member, or null to open it: both columns follow it, set together or cleared
        // together, as the table's CHECK asks. Each CASE reads the row as it was before.
        self.db
            .statement(
                &format!(
                    "UPDATE annotations SET
                         resolved_by = CASE WHEN ?3 IS NULL THEN NULL
                                            ELSE coalesce(resolved_by, ?3) END,
                         resolved_at = CASE WHEN ?3 IS NULL THEN NULL
                                            ELSE coalesce(resolved_at, ?4) END
                     WHERE org_id = ?1 AND id = ?2
                     RETURNING {ANNOTATION}"
                ),
                &[
                    D1Type::Text(org),
                    D1Type::Text(id),
                    optional(member),
                    ms(now),
                ],
            )?
            .first(None)
            .await
    }

    /// Removes `org`'s annotation `id`, its replies going with it; whether there was one.
    pub async fn remove(&self, org: &str, id: &str) -> worker::Result<bool> {
        let result = self
            .db
            .statement(
                "DELETE FROM annotations WHERE org_id = ?1 AND id = ?2",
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

    fn annotation(id: &str) -> Annotation {
        Annotation {
            id: id.to_string(),
            repository_id: "r1".to_string(),
            number: 118,
            path: "api/src/lib.rs".to_string(),
            side: Side::Head,
            start_line: 40,
            end_line: 42,
            commit: "9f3c1d2".to_string(),
            body: None,
            created_by: "jane".to_string(),
            created_at: 1,
            updated_at: 1,
            resolved_by: None,
            resolved_at: None,
            replies: Vec::new(),
        }
    }

    fn reply(id: &str, annotation: &str) -> Reply {
        Reply {
            id: id.to_string(),
            annotation_id: annotation.to_string(),
            body: id.to_string(),
            created_by: "jane".to_string(),
            created_at: 1,
            updated_at: 1,
        }
    }

    fn ids(replies: &[Reply]) -> Vec<&str> {
        replies.iter().map(|reply| reply.id.as_str()).collect()
    }

    #[test]
    fn puts_each_reply_under_its_annotation_in_order() {
        let replies = vec![reply("p1", "a1"), reply("p3", "a2"), reply("p2", "a1")];

        let threads = threaded(vec![annotation("a1"), annotation("a2")], replies);

        assert_eq!(ids(&threads[0].replies), ["p1", "p2"]);
        assert_eq!(ids(&threads[1].replies), ["p3"]);
    }

    #[test]
    fn leaves_an_annotation_with_no_reply_empty() {
        let threads = threaded(vec![annotation("a1")], Vec::new());

        assert!(threads[0].replies.is_empty());
    }
}
