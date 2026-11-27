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
use xsocial_core::ids::Membership;
use xsocial_core::visits::{EngagementCounts, PartCounts};

use super::visits::visit::PeriodStarts;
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
struct EngagementRow {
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

impl EngagementRow {
    /// Turns the row into its engagement, its three content columns made one [`Content`]; an
    /// error for a row with half its content (a reaction with no kind, a comment with no text).
    fn into_engagement(self) -> worker::Result<Engagement> {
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

/// The columns of an [`EngagementRow`], as its fields are named.
const ENGAGEMENT_COLUMNS: &str = "id, activity_id AS activityId, part, reaction, text,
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
pub struct NewEngagement<'a> {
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
    /// When the API recorded it, in milliseconds.
    pub recorded_at: i64,
}

/// A member's standing reaction on one of their org's activities, to mark taken back.
pub struct ReactionUndo<'a> {
    pub org: &'a str,
    pub member: &'a str,
    /// The lead's post or comment the reaction is on.
    pub activity: &'a str,
    /// When it was taken back on LinkedIn, in milliseconds.
    pub undone_at: i64,
}

/// A member's comment, by its engagement's id, and what to change in it: the URN to name it by,
/// or the fuller text to complete it with.
pub struct CommentChange<'a> {
    pub org: &'a str,
    pub member: &'a str,
    /// The comment engagement's UUID.
    pub id: &'a str,
    /// The comment's URN on LinkedIn ([`Engagements::prepare_name_comment`]), or its fuller
    /// text ([`Engagements::prepare_complete_comment`]).
    pub value: &'a str,
}

/// A member's comments and reactions in each period, as D1 answers [`Engagements::count_by_period`].
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PeriodCountsRow {
    day_comments: u32,
    day_reactions: u32,
    week_comments: u32,
    week_reactions: u32,
    month_comments: u32,
    month_reactions: u32,
}

/// Reads the engagements of `result`, the answer to [`Engagements::prepare_list_on_activities`].
pub fn read_listed_engagements(result: &D1Result) -> worker::Result<Vec<Engagement>> {
    let rows: Vec<EngagementRow> = result.results()?;
    rows.into_iter()
        .map(EngagementRow::into_engagement)
        .collect()
}

impl Engagements<'_> {
    /// Finds `member`'s engagement `id` in `org`; `None` for one not theirs or not there.
    pub async fn find_engagement(
        &self,
        org: &str,
        member: &str,
        id: &str,
    ) -> worker::Result<Option<Engagement>> {
        let row: Option<EngagementRow> = self
            .db
            .statement(
                &format!(
                    "SELECT {ENGAGEMENT_COLUMNS} FROM engagements
                     WHERE org_id = ?1 AND member_id = ?2 AND id = ?3"
                ),
                &[D1Type::Text(org), D1Type::Text(member), D1Type::Text(id)],
            )?
            .first(None)
            .await?;
        row.map(EngagementRow::into_engagement).transpose()
    }

    /// Lists what `member` did on `org`'s activity `activity`, the earliest first, undone
    /// reactions included.
    pub async fn list_on_activity(
        &self,
        org: &str,
        member: &str,
        activity: &str,
    ) -> worker::Result<Vec<Engagement>> {
        let rows: Vec<EngagementRow> = self
            .db
            .statement(
                &format!(
                    "SELECT {ENGAGEMENT_COLUMNS} FROM engagements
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
        rows.into_iter()
            .map(EngagementRow::into_engagement)
            .collect()
    }

    /// Prepares the statement listing what `member` did on `org`'s activities `activities` (a
    /// JSON array of ids), each activity's the earliest first, undone reactions included: sent
    /// in a batch with the rest of the cards' (review.rs, `cards_of`), read back by
    /// [`read_listed_engagements`].
    pub fn prepare_list_on_activities(
        &self,
        org: &str,
        member: &str,
        activities: &str,
    ) -> worker::Result<D1PreparedStatement> {
        self.db.statement(
            &format!(
                "SELECT {ENGAGEMENT_COLUMNS} FROM engagements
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

    /// Finds the reaction `member` has standing on `org`'s activity `activity`: the one not
    /// taken back; `None` when there is none.
    pub async fn find_standing_reaction(
        &self,
        org: &str,
        member: &str,
        activity: &str,
    ) -> worker::Result<Option<Reaction>> {
        #[derive(Deserialize)]
        struct StandingRow {
            reaction: Reaction,
        }
        let standing_row: Option<StandingRow> = self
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
        Ok(standing_row.map(|standing_row| standing_row.reaction))
    }

    /// Lists `member`'s comments in `org`, the earliest first: on activity `activity` when
    /// given, else all of them.
    pub async fn list_comments(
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

    /// Lists `member`'s comments in `org` whose URN ends with the comment id `comment_id` (its
    /// URN's last number, `comment_id_of`), on whichever activities: narrowed by the URN's end,
    /// for the caller to tell by the id itself.
    pub async fn list_comments_ending_with(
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

    /// Counts the comments and reactions `membership`'s member made in its org from each of
    /// `starts` on, a reaction taken back left out. Every row from the month's start is read
    /// once; `made_at >= ?3` is 1 for one in the day and 0 otherwise, so summing it counts the
    /// day's. With none at all, each count is 0, not null (`coalesce`).
    ///
    /// For example, 2 comments this morning and 3 reactions last week make the day 2 and 0, the
    /// week and the month 2 and 3.
    pub async fn count_by_period(
        &self,
        membership: &Membership,
        starts: &PeriodStarts,
    ) -> worker::Result<EngagementCounts> {
        let counts_row: Option<PeriodCountsRow> = self
            .db
            .statement(
                "SELECT coalesce(sum(part = 'comment' AND made_at >= ?3), 0) AS dayComments,
                        coalesce(sum(part = 'reaction' AND made_at >= ?3), 0) AS dayReactions,
                        coalesce(sum(part = 'comment' AND made_at >= ?4), 0) AS weekComments,
                        coalesce(sum(part = 'reaction' AND made_at >= ?4), 0) AS weekReactions,
                        coalesce(sum(part = 'comment'), 0) AS monthComments,
                        coalesce(sum(part = 'reaction'), 0) AS monthReactions
                 FROM engagements
                 WHERE org_id = ?1 AND member_id = ?2 AND made_at >= ?5 AND undone_at IS NULL",
                &[
                    D1Type::Text(membership.org.as_str()),
                    D1Type::Text(membership.member.as_str()),
                    ms(starts.day),
                    ms(starts.week),
                    ms(starts.month),
                ],
            )?
            .first(None)
            .await?;
        Ok(
            counts_row.map_or_else(EngagementCounts::default, |counts_row| EngagementCounts {
                day: PartCounts {
                    comments: counts_row.day_comments,
                    reactions: counts_row.day_reactions,
                },
                week: PartCounts {
                    comments: counts_row.week_comments,
                    reactions: counts_row.week_reactions,
                },
                month: PartCounts {
                    comments: counts_row.month_comments,
                    reactions: counts_row.month_reactions,
                },
            }),
        )
    }

    /// Prepares recording `new_engagement` in `org`, unless the same reaction stands or the post
    /// is reposted already (the table's unique indexes); for the caller's batch, after
    /// [`Self::prepare_undo_reaction`] for a new reaction.
    pub fn prepare_record(
        &self,
        org: &str,
        new_engagement: &NewEngagement,
    ) -> worker::Result<D1PreparedStatement> {
        let part = new_engagement.content.part();
        self.db.statement(
            "INSERT INTO engagements (id, org_id, member_id, activity_id, part, reaction, text,
                                      linkedin_urn, source, made_at, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
             ON CONFLICT DO NOTHING",
            &[
                D1Type::Text(new_engagement.id),
                D1Type::Text(org),
                D1Type::Text(new_engagement.member),
                D1Type::Text(new_engagement.activity),
                D1Type::Text(part.as_str()),
                optional(new_engagement.content.reaction().map(Reaction::as_str)),
                optional(new_engagement.content.text()),
                optional(new_engagement.linkedin_urn),
                D1Type::Text(new_engagement.source.as_str()),
                ms(new_engagement.made_at),
                ms(new_engagement.recorded_at),
            ],
        )
    }

    /// Prepares marking the reaction the member has standing on the activity taken back, as
    /// `undo` says; for the caller's batch.
    pub fn prepare_undo_reaction(
        &self,
        undo: &ReactionUndo,
    ) -> worker::Result<D1PreparedStatement> {
        self.db.statement(
            "UPDATE engagements SET undone_at = ?4
             WHERE org_id = ?1 AND member_id = ?2 AND activity_id = ?3
               AND part = 'reaction' AND undone_at IS NULL",
            &[
                D1Type::Text(undo.org),
                D1Type::Text(undo.member),
                D1Type::Text(undo.activity),
                ms(undo.undone_at),
            ],
        )
    }

    /// Prepares naming the member's comment, recorded with no URN, by the URN `change.value` on
    /// LinkedIn; for the caller's batch.
    pub fn prepare_name_comment(
        &self,
        change: &CommentChange,
    ) -> worker::Result<D1PreparedStatement> {
        self.db.statement(
            "UPDATE engagements SET linkedin_urn = ?4
             WHERE org_id = ?1 AND member_id = ?2 AND id = ?3
               AND part = 'comment' AND linkedin_urn IS NULL",
            &[
                D1Type::Text(change.org),
                D1Type::Text(change.member),
                D1Type::Text(change.id),
                D1Type::Text(change.value),
            ],
        )
    }

    /// Prepares giving the member's comment the fuller text `change.value` it was recorded cut
    /// short; for the caller's batch.
    pub fn prepare_complete_comment(
        &self,
        change: &CommentChange,
    ) -> worker::Result<D1PreparedStatement> {
        self.db.statement(
            "UPDATE engagements SET text = ?4
             WHERE org_id = ?1 AND member_id = ?2 AND id = ?3 AND part = 'comment'",
            &[
                D1Type::Text(change.org),
                D1Type::Text(change.member),
                D1Type::Text(change.id),
                D1Type::Text(change.value),
            ],
        )
    }

    /// Deletes `member`'s engagement `id` in `org`, recorded by mistake, and says whether it
    /// did: false for one the app made through Publora, which is on LinkedIn for sure, or an
    /// unknown id.
    pub async fn delete_engagement(
        &self,
        org: &str,
        member: &str,
        id: &str,
    ) -> worker::Result<bool> {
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
