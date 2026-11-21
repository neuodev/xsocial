//! What a member did on LinkedIn on a lead's post or comment: a reaction, a repost or a comment,
//! each an [`Engagement`], whoever made it known (`Source`). Each member's own: what they did on
//! their LinkedIn account. See migrations/0006_engagements.sql, and the desktop's
//! models/engagements.rs, whose rules (packages/core, `engagements`) these follow.
//!
//! D1 has no transactions to read and write in, so what is known already is read first, decided
//! in Rust (`known_comment`), and written in one batch. A reaction and a repost are kept once
//! each by the table's unique indexes, whatever comes at once.

use serde::{Deserialize, Serialize};
use worker::{D1PreparedStatement, D1Result, D1Type};
use xsocial_core::engagements::{Content, Part, Reaction, Source};

use super::{Db, changes, ms, optional};

/// The `engagements` table's queries, reached as `db.engagements()`.
pub struct Engagements<'a> {
    /// The database they run on.
    pub(super) db: &'a Db,
}

/// One thing done on LinkedIn, as the desktop's `Engagement`: its content's fields beside the
/// others.
///
/// ```json
/// { "id": "…", "activityId": "…", "part": "reaction", "reaction": "like",
///   "linkedinUrn": null, "source": "extension", "madeAt": 1791000000000, "undoneAt": null,
///   "createdAt": 1791000000500 }
/// ```
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Engagement {
    /// Its UUID.
    pub id: String,
    /// The lead's post or comment it is on.
    pub activity_id: String,
    /// What was done: a reaction (which one), a repost or a comment (its text).
    #[serde(flatten)]
    pub content: Content,
    /// The post or comment it made on LinkedIn, when known (always through Publora).
    pub linkedin_urn: Option<String>,
    /// Where the API learned of it: the publisher made it, or the member did and something told.
    pub source: Source,
    /// When it was done on LinkedIn, in milliseconds.
    pub made_at: i64,
    /// When a reaction was taken back on LinkedIn; `None` while it stands, and for anything else.
    pub undone_at: Option<i64>,
    /// When the API recorded it, in milliseconds.
    pub created_at: i64,
}

/// An engagement as D1 answers it: its content in three columns (`part`, `reaction`, `text`),
/// the rest as [`Engagement`]'s fields.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Row {
    /// As [`Engagement::id`].
    id: String,
    /// As [`Engagement::activity_id`].
    activity_id: String,
    /// What was done: a reaction, a repost or a comment.
    part: Part,
    /// A reaction's kind; `None` for anything else.
    reaction: Option<Reaction>,
    /// A comment's text; `None` for anything else.
    text: Option<String>,
    /// As [`Engagement::linkedin_urn`].
    linkedin_urn: Option<String>,
    /// As [`Engagement::source`].
    source: Source,
    /// As [`Engagement::made_at`].
    made_at: i64,
    /// As [`Engagement::undone_at`].
    undone_at: Option<i64>,
    /// As [`Engagement::created_at`].
    created_at: i64,
}

impl Row {
    /// The engagement this row holds, its three content columns made one [`Content`]; an error
    /// for a row with half its content (a reaction with no kind, a comment with no text).
    fn engagement(self) -> worker::Result<Engagement> {
        let content =
            Content::from_columns(self.part, self.reaction, self.text).ok_or_else(|| {
                worker::Error::RustError(format!("engagement {} has half its content", self.id))
            })?;
        Ok(Engagement {
            id: self.id,
            activity_id: self.activity_id,
            content,
            linkedin_urn: self.linkedin_urn,
            source: self.source,
            made_at: self.made_at,
            undone_at: self.undone_at,
            created_at: self.created_at,
        })
    }
}

/// The columns of a [`Row`], as its fields are named.
const ENGAGEMENT: &str = "id, activity_id AS activityId, part, reaction, text,
    linkedin_urn AS linkedinUrn, source, made_at AS madeAt, undone_at AS undoneAt,
    created_at AS createdAt";

/// A comment of a member's as recorded: what `known_comment` weighs one seen against.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Comment {
    /// The engagement's UUID.
    pub id: String,
    /// The lead's post or comment it is on.
    pub activity_id: String,
    /// What it says.
    pub text: String,
    /// The comment on LinkedIn, when known.
    pub linkedin_urn: Option<String>,
}

/// An engagement to record.
pub struct Made<'a> {
    /// Its UUID, made by the caller.
    pub id: &'a str,
    /// The member who made it.
    pub member: &'a str,
    /// The lead's post or comment it is on.
    pub activity: &'a str,
    /// What was done.
    pub content: &'a Content,
    /// The post or comment it made on LinkedIn, when known.
    pub linkedin_urn: Option<&'a str>,
    /// Where the API learned of it.
    pub source: Source,
    /// When it was done on LinkedIn, in milliseconds.
    pub made_at: i64,
    /// When the API recorded it.
    pub now: i64,
}

/// The engagements of `result`, the answer to [`Engagements::on_activities_statement`].
pub fn on_activities_from(result: &D1Result) -> worker::Result<Vec<Engagement>> {
    let rows: Vec<Row> = result.results()?;
    rows.into_iter().map(Row::engagement).collect()
}

impl Engagements<'_> {
    /// `member`'s engagement `id` in `org`.
    pub async fn get(
        &self,
        org: &str,
        member: &str,
        id: &str,
    ) -> worker::Result<Option<Engagement>> {
        let row: Option<Row> = self
            .db
            .statement(
                &format!(
                    "SELECT {ENGAGEMENT} FROM engagements
                     WHERE org_id = ?1 AND member_id = ?2 AND id = ?3"
                ),
                &[D1Type::Text(org), D1Type::Text(member), D1Type::Text(id)],
            )?
            .first(None)
            .await?;
        row.map(Row::engagement).transpose()
    }

    /// What `member` did on `org`'s activity `activity`, the earliest first, undone reactions
    /// included.
    pub async fn on_activity(
        &self,
        org: &str,
        member: &str,
        activity: &str,
    ) -> worker::Result<Vec<Engagement>> {
        let rows: Vec<Row> = self
            .db
            .statement(
                &format!(
                    "SELECT {ENGAGEMENT} FROM engagements
                     WHERE org_id = ?1 AND member_id = ?2 AND activity_id = ?3
                     ORDER BY made_at, created_at, id"
                ),
                &[
                    D1Type::Text(org),
                    D1Type::Text(member),
                    D1Type::Text(activity),
                ],
            )?
            .all()
            .await?
            .results()?;
        rows.into_iter().map(Row::engagement).collect()
    }

    /// The statement reading what `member` did on `org`'s activities `activities` (a JSON array
    /// of ids), each activity's the earliest first, undone reactions included: sent in a batch
    /// with the rest of the cards' (review.rs, `cards_of`), read back by [`on_activities_from`].
    pub fn on_activities_statement(
        &self,
        org: &str,
        member: &str,
        activities: &str,
    ) -> worker::Result<D1PreparedStatement> {
        self.db.statement(
            &format!(
                "SELECT {ENGAGEMENT} FROM engagements
                 WHERE org_id = ?1 AND member_id = ?2
                   AND activity_id IN (SELECT value FROM json_each(?3))
                 ORDER BY made_at, created_at, id"
            ),
            &[
                D1Type::Text(org),
                D1Type::Text(member),
                D1Type::Text(activities),
            ],
        )
    }

    /// The reaction `member` has standing on `org`'s activity `activity`: the one not taken back.
    pub async fn standing_reaction(
        &self,
        org: &str,
        member: &str,
        activity: &str,
    ) -> worker::Result<Option<Reaction>> {
        #[derive(Deserialize)]
        struct Standing {
            reaction: Reaction,
        }
        let standing: Option<Standing> = self
            .db
            .statement(
                "SELECT reaction FROM engagements
                 WHERE org_id = ?1 AND member_id = ?2 AND activity_id = ?3
                   AND part = 'reaction' AND undone_at IS NULL",
                &[
                    D1Type::Text(org),
                    D1Type::Text(member),
                    D1Type::Text(activity),
                ],
            )?
            .first(None)
            .await?;
        Ok(standing.map(|standing| standing.reaction))
    }

    /// `member`'s comments in `org`: on activity `activity` when given, else all of them.
    pub async fn comments(
        &self,
        org: &str,
        member: &str,
        activity: Option<&str>,
    ) -> worker::Result<Vec<Comment>> {
        self.db
            .statement(
                "SELECT id, activity_id AS activityId, text, linkedin_urn AS linkedinUrn
                 FROM engagements
                 WHERE org_id = ?1 AND member_id = ?2 AND part = 'comment'
                   AND (?3 IS NULL OR activity_id = ?3)
                 ORDER BY made_at, created_at, id",
                &[D1Type::Text(org), D1Type::Text(member), optional(activity)],
            )?
            .all()
            .await?
            .results()
    }

    /// `member`'s comments in `org` recorded as the comment `comment_id` on LinkedIn (its URN's
    /// last number, `comment_id_of`), on whichever activities: narrowed by the URN's end, for the
    /// caller to tell by the id itself.
    pub async fn comments_ending(
        &self,
        org: &str,
        member: &str,
        comment_id: &str,
    ) -> worker::Result<Vec<Comment>> {
        self.db
            .statement(
                "SELECT id, activity_id AS activityId, text, linkedin_urn AS linkedinUrn
                 FROM engagements
                 WHERE org_id = ?1 AND member_id = ?2 AND part = 'comment'
                   AND linkedin_urn LIKE '%,' || ?3 || ')'
                 ORDER BY made_at, created_at, id",
                &[
                    D1Type::Text(org),
                    D1Type::Text(member),
                    D1Type::Text(comment_id),
                ],
            )?
            .all()
            .await?
            .results()
    }

    /// Records `made` in `org`, unless the same reaction stands or the post is reposted already
    /// (the table's unique indexes); for the caller's batch, after [`Self::undo_reaction`] for a
    /// new reaction.
    pub fn record(&self, org: &str, made: &Made) -> worker::Result<D1PreparedStatement> {
        let part = made.content.part();
        self.db.statement(
            "INSERT INTO engagements (id, org_id, member_id, activity_id, part, reaction, text,
                                      linkedin_urn, source, made_at, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
             ON CONFLICT DO NOTHING",
            &[
                D1Type::Text(made.id),
                D1Type::Text(org),
                D1Type::Text(made.member),
                D1Type::Text(made.activity),
                D1Type::Text(part.as_str()),
                optional(made.content.reaction().map(Reaction::as_str)),
                optional(made.content.text()),
                optional(made.linkedin_urn),
                D1Type::Text(made.source.as_str()),
                ms(made.made_at),
                ms(made.now),
            ],
        )
    }

    /// Marks the reaction `member` has standing on `org`'s activity `activity` taken back at
    /// `at`; for the caller's batch.
    pub fn undo_reaction(
        &self,
        org: &str,
        member: &str,
        activity: &str,
        at: i64,
    ) -> worker::Result<D1PreparedStatement> {
        self.db.statement(
            "UPDATE engagements SET undone_at = ?4
             WHERE org_id = ?1 AND member_id = ?2 AND activity_id = ?3
               AND part = 'reaction' AND undone_at IS NULL",
            &[
                D1Type::Text(org),
                D1Type::Text(member),
                D1Type::Text(activity),
                ms(at),
            ],
        )
    }

    /// Names `member`'s comment `id`, recorded with no URN, as the comment `urn` on LinkedIn;
    /// for the caller's batch.
    pub fn name(
        &self,
        org: &str,
        member: &str,
        id: &str,
        urn: &str,
    ) -> worker::Result<D1PreparedStatement> {
        self.db.statement(
            "UPDATE engagements SET linkedin_urn = ?4
             WHERE org_id = ?1 AND member_id = ?2 AND id = ?3
               AND part = 'comment' AND linkedin_urn IS NULL",
            &[
                D1Type::Text(org),
                D1Type::Text(member),
                D1Type::Text(id),
                D1Type::Text(urn),
            ],
        )
    }

    /// Gives `member`'s comment `id` the fuller `text` it was recorded cut short; for the caller's
    /// batch.
    pub fn complete(
        &self,
        org: &str,
        member: &str,
        id: &str,
        text: &str,
    ) -> worker::Result<D1PreparedStatement> {
        self.db.statement(
            "UPDATE engagements SET text = ?4
             WHERE org_id = ?1 AND member_id = ?2 AND id = ?3 AND part = 'comment'",
            &[
                D1Type::Text(org),
                D1Type::Text(member),
                D1Type::Text(id),
                D1Type::Text(text),
            ],
        )
    }

    /// Deletes `member`'s engagement `id` in `org`, recorded by mistake; false for one the app
    /// made through Publora, which is on LinkedIn for sure, or an unknown id.
    pub async fn delete(&self, org: &str, member: &str, id: &str) -> worker::Result<bool> {
        let result = self
            .db
            .statement(
                "DELETE FROM engagements
                 WHERE org_id = ?1 AND member_id = ?2 AND id = ?3 AND source <> 'schedule'",
                &[D1Type::Text(org), D1Type::Text(member), D1Type::Text(id)],
            )?
            .run()
            .await?;
        Ok(changes(&result)? == 1)
    }
}
