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

pub struct Engagements<'a> {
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
    pub id: String,
    pub activity_id: String,
    #[serde(flatten)]
    pub content: Content,
    pub linkedin_urn: Option<String>,
    pub source: Source,
    pub made_at: i64,
    pub undone_at: Option<i64>,
    pub created_at: i64,
}

/// An engagement as D1 answers it: its content in three columns.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Row {
    id: String,
    activity_id: String,
    part: Part,
    reaction: Option<Reaction>,
    text: Option<String>,
    linkedin_urn: Option<String>,
    source: Source,
    made_at: i64,
    undone_at: Option<i64>,
    created_at: i64,
}

impl Row {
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

const ENGAGEMENT: &str = "id, activity_id AS activityId, part, reaction, text,
    linkedin_urn AS linkedinUrn, source, made_at AS madeAt, undone_at AS undoneAt,
    created_at AS createdAt";

/// A comment of a member's as recorded: what `known_comment` weighs one seen against.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Comment {
    pub id: String,
    pub activity_id: String,
    pub text: String,
    pub linkedin_urn: Option<String>,
}

/// An engagement to record.
pub struct Made<'a> {
    pub id: &'a str,
    pub member: &'a str,
    pub activity: &'a str,
    pub content: &'a Content,
    pub linkedin_urn: Option<&'a str>,
    pub source: Source,
    pub made_at: i64,
    /// When the API recorded it.
    pub now: i64,
}

/// An engagement the publisher made as an advocate on a channel's post of a publication
/// (migrations/0061_boosted_engagements.sql), to record: its id, whose, on which post, what, as
/// which post or comment on LinkedIn (none for a reaction), and when.
pub struct MadeOnPost<'a> {
    pub id: &'a str,
    pub advocate: &'a str,
    pub publication: &'a str,
    pub channel: &'a str,
    pub content: &'a Content,
    pub linkedin_urn: Option<&'a str>,
    pub made_at: i64,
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

    /// Records `made_on_post` in `org`, made by the publisher: an advocate's engagement on a
    /// channel's post of a publication, unless their reaction stands there or they reposted it
    /// already (the table's unique indexes). For the caller's batch, before the schedule's
    /// `finish`, which tells which.
    pub fn record_on_post(
        &self,
        org: &str,
        made_on_post: &MadeOnPost<'_>,
    ) -> worker::Result<D1PreparedStatement> {
        let part = made_on_post.content.part();
        self.db.statement(
            "INSERT INTO engagements (id, org_id, advocate_id, publication_id, channel, part,
                                      reaction, text, linkedin_urn, source, made_at, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, 'schedule', ?10, ?10)
             ON CONFLICT DO NOTHING",
            &[
                D1Type::Text(made_on_post.id),
                D1Type::Text(org),
                D1Type::Text(made_on_post.advocate),
                D1Type::Text(made_on_post.publication),
                D1Type::Text(made_on_post.channel),
                D1Type::Text(part.as_str()),
                optional(made_on_post.content.reaction().map(Reaction::as_str)),
                optional(made_on_post.content.text()),
                optional(made_on_post.linkedin_urn),
                ms(made_on_post.made_at),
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
