//! What people did in answer to a member's comments on leads' posts and comments: reacted to one,
//! or replied to it, each a [`Response`] on the comment engagement it answers, as the Chrome
//! extension reads them from LinkedIn's notifications ("Jane Doe liked your comment."). See
//! migrations/0006_engagements.sql, and the desktop's models/responses.rs, whose rules these
//! follow.

use serde::{Deserialize, Serialize};
use worker::{D1PreparedStatement, D1Result, D1Type};
use xsocial_core::engagements::Reaction;

use super::activities::LeadDay;
use super::{Db, ms, optional};

pub struct Responses<'a> {
    pub(super) db: &'a Db,
}

/// What a response is, with what it carries. In JSON, tagged by its part:
///
/// ```json
/// { "part": "reaction", "reaction": "like" }
/// { "part": "reaction", "reaction": null }
/// { "part": "reply", "text": "Thanks, Ahmed!",
///   "urn": "urn:li:comment:(ugcPost:7516386688269733891,7517512688768274432)" }
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "part", rename_all = "kebab-case", deny_unknown_fields)]
pub enum Content {
    /// Reacted to the comment; `None` when LinkedIn does not say how ("Jane Doe and 1 other
    /// reacted to your comment.").
    Reaction { reaction: Option<Reaction> },
    /// Replied to the comment with `text`, perhaps cut short, as the comment `urn` on LinkedIn.
    Reply { text: String, urn: String },
}

/// Who made a response, as the notification names them, with their profile when it links one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Person {
    pub name: String,
    pub url: Option<String>,
}

/// One response, as the desktop's `Response`: its content's fields beside the others, and
/// whether the lead made it.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Response {
    pub id: String,
    /// The member's comment it answers.
    pub engagement_id: String,
    #[serde(flatten)]
    pub content: Content,
    pub by: Person,
    /// Whether the lead made it: their profile is the one `by` links.
    pub by_lead: bool,
    pub made_at: i64,
    pub created_at: i64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Row {
    id: String,
    engagement_id: String,
    /// The activity of the engagement it answers, when the query reads it.
    #[serde(default)]
    activity_id: Option<String>,
    part: String,
    reaction: Option<Reaction>,
    text: Option<String>,
    linkedin_urn: Option<String>,
    by_name: String,
    by_url: Option<String>,
    by_lead: i64,
    made_at: i64,
    created_at: i64,
}

impl Row {
    fn response(self) -> worker::Result<Response> {
        let content = match (self.part.as_str(), self.text, self.linkedin_urn) {
            ("reaction", _, _) => Content::Reaction {
                reaction: self.reaction,
            },
            ("reply", Some(text), Some(urn)) => Content::Reply { text, urn },
            _ => {
                return Err(worker::Error::RustError(format!(
                    "response {} has half its content",
                    self.id
                )));
            }
        };
        Ok(Response {
            id: self.id,
            engagement_id: self.engagement_id,
            content,
            by: Person {
                name: self.by_name,
                url: self.by_url,
            },
            by_lead: self.by_lead == 1,
            made_at: self.made_at,
            created_at: self.created_at,
        })
    }
}

/// A reply recorded, as a fuller text is weighed against it.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Reply {
    pub id: String,
    pub activity_id: String,
    pub text: String,
    pub linkedin_urn: String,
}

/// A reaction recorded by one person on one comment.
#[derive(Debug, Deserialize)]
pub struct Reacted {
    pub id: String,
    pub reaction: Option<Reaction>,
}

/// A response to record.
pub struct Made<'a> {
    pub id: &'a str,
    pub engagement: &'a str,
    pub content: &'a Content,
    pub by_name: &'a str,
    /// Their profile, as a lead's is written; `None` when none is linked, or it is no person's.
    pub by_url: Option<&'a str>,
    pub made_at: i64,
    pub now: i64,
}

/// The responses of `result`, the answer to [`Responses::on_activities_statement`], each with
/// the activity it is on.
pub fn on_activities_from(result: &D1Result) -> worker::Result<Vec<(String, Response)>> {
    let rows: Vec<Row> = result.results()?;
    rows.into_iter()
        .map(|mut row| {
            let activity = row.activity_id.take().unwrap_or_default();
            row.response().map(|response| (activity, response))
        })
        .collect()
}

impl Responses<'_> {
    /// The reaction recorded on `org`'s engagement `engagement` by `who`: their profile, or
    /// their name when none is linked.
    pub async fn reacted(
        &self,
        org: &str,
        engagement: &str,
        who: &str,
    ) -> worker::Result<Option<Reacted>> {
        self.db
            .statement(
                "SELECT id, reaction FROM responses
                 WHERE org_id = ?1 AND engagement_id = ?2 AND part = 'reaction'
                   AND coalesce(by_url, by_name) = ?3",
                &[
                    D1Type::Text(org),
                    D1Type::Text(engagement),
                    D1Type::Text(who),
                ],
            )?
            .first(None)
            .await
    }

    /// The replies recorded to `member`'s comments in `org`: to engagement `engagement` when
    /// given, else to whichever comment, narrowed to those whose URN ends with the comment id
    /// `ending` when given.
    pub async fn replies(
        &self,
        org: &str,
        member: &str,
        engagement: Option<&str>,
        ending: Option<&str>,
    ) -> worker::Result<Vec<Reply>> {
        self.db
            .statement(
                "SELECT responses.id, engagements.activity_id AS activityId, responses.text,
                        responses.linkedin_urn AS linkedinUrn
                 FROM responses JOIN engagements ON engagements.id = responses.engagement_id
                 WHERE responses.org_id = ?1 AND engagements.member_id = ?2
                   AND responses.part = 'reply'
                   AND (?3 IS NULL OR responses.engagement_id = ?3)
                   AND (?4 IS NULL OR responses.linkedin_urn LIKE '%,' || ?4 || ')')
                 ORDER BY responses.made_at, responses.id",
                &[
                    D1Type::Text(org),
                    D1Type::Text(member),
                    optional(engagement),
                    optional(ending),
                ],
            )?
            .all()
            .await?
            .results()
    }

    /// Records `made` in `org` as a new response; for the caller's batch. One the table's unique
    /// indexes hold already (the same reply, the same person's reaction) is left as it is.
    pub fn record(&self, org: &str, made: &Made) -> worker::Result<D1PreparedStatement> {
        let (part, reaction, text, urn) = match made.content {
            Content::Reaction { reaction } => ("reaction", *reaction, None, None),
            Content::Reply { text, urn } => {
                ("reply", None, Some(text.as_str()), Some(urn.as_str()))
            }
        };
        self.db.statement(
            "INSERT INTO responses (id, org_id, engagement_id, part, reaction, text, linkedin_urn,
                                    by_name, by_url, made_at, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
             ON CONFLICT DO NOTHING",
            &[
                D1Type::Text(made.id),
                D1Type::Text(org),
                D1Type::Text(made.engagement),
                D1Type::Text(part),
                optional(reaction.map(Reaction::as_str)),
                optional(text),
                optional(urn),
                D1Type::Text(made.by_name),
                optional(made.by_url),
                ms(made.made_at),
                ms(made.now),
            ],
        )
    }

    /// Sets the reaction of `org`'s response `id` to `reaction`, made at `made_at`: the person's
    /// new one, in the place of theirs. For the caller's batch.
    pub fn react(
        &self,
        org: &str,
        id: &str,
        reaction: Reaction,
        made_at: i64,
    ) -> worker::Result<D1PreparedStatement> {
        self.db.statement(
            "UPDATE responses SET reaction = ?3, made_at = ?4 WHERE org_id = ?1 AND id = ?2",
            &[
                D1Type::Text(org),
                D1Type::Text(id),
                D1Type::Text(reaction.as_str()),
                ms(made_at),
            ],
        )
    }

    /// Gives `org`'s reply `id` the better `text`; for the caller's batch.
    pub fn complete(&self, org: &str, id: &str, text: &str) -> worker::Result<D1PreparedStatement> {
        self.db.statement(
            "UPDATE responses SET text = ?3 WHERE org_id = ?1 AND id = ?2 AND part = 'reply'",
            &[D1Type::Text(org), D1Type::Text(id), D1Type::Text(text)],
        )
    }

    /// How many times each of `org`'s leads answered a member's comment on one of its activities,
    /// each day since `since`, the day taken `offset` milliseconds from UTC: what checking a lead
    /// brought, for the costs. Only the lead's own responses: by its profile, or by its name when
    /// the notification links none.
    pub async fn by_leads_by_day(
        &self,
        org: &str,
        since: i64,
        offset: i64,
    ) -> worker::Result<Vec<LeadDay>> {
        self.db
            .statement(
                "SELECT leads.id AS leadId,
                        date((responses.made_at + ?3) / 1000, 'unixepoch') AS day,
                        count(*) AS count
                 FROM responses
                 JOIN engagements ON engagements.id = responses.engagement_id
                 JOIN activities ON activities.id = engagements.activity_id
                 JOIN leads ON leads.id = activities.lead_id
                 WHERE responses.org_id = ?1 AND engagements.part = 'comment'
                   AND responses.made_at >= ?2
                   AND (responses.by_url = leads.linkedin_url
                        OR (responses.by_url IS NULL AND responses.by_name = leads.name))
                 GROUP BY leads.id, day ORDER BY day, leads.id",
                &[D1Type::Text(org), ms(since), ms(offset)],
            )?
            .all()
            .await?
            .results()
    }

    /// The responses to what `member` did on `org`'s activity `activity`, the earliest first.
    pub async fn on_activity(
        &self,
        org: &str,
        member: &str,
        activity: &str,
    ) -> worker::Result<Vec<Response>> {
        // A lead's profile is never null, so `IS` is false for a response with none linked.
        let rows: Vec<Row> = self
            .db
            .statement(
                "SELECT responses.id, responses.engagement_id AS engagementId, responses.part,
                        responses.reaction, responses.text, responses.linkedin_urn AS linkedinUrn,
                        responses.by_name AS byName, responses.by_url AS byUrl,
                        responses.by_url IS leads.linkedin_url AS byLead,
                        responses.made_at AS madeAt, responses.created_at AS createdAt
                 FROM responses
                 JOIN engagements ON engagements.id = responses.engagement_id
                 JOIN activities ON activities.id = engagements.activity_id
                 JOIN leads ON leads.id = activities.lead_id
                 WHERE responses.org_id = ?1 AND engagements.member_id = ?2
                   AND engagements.activity_id = ?3
                 ORDER BY responses.made_at, responses.id",
                &[
                    D1Type::Text(org),
                    D1Type::Text(member),
                    D1Type::Text(activity),
                ],
            )?
            .all()
            .await?
            .results()?;
        rows.into_iter().map(Row::response).collect()
    }

    /// The statement reading the responses to what `member` did on `org`'s activities
    /// `activities` (a JSON array of ids), the earliest first: sent in a batch with the rest of
    /// the cards' (review.rs, `cards_of`), read back by [`on_activities_from`].
    pub fn on_activities_statement(
        &self,
        org: &str,
        member: &str,
        activities: &str,
    ) -> worker::Result<D1PreparedStatement> {
        self.db.statement(
            "SELECT responses.id, responses.engagement_id AS engagementId,
                    engagements.activity_id AS activityId, responses.part,
                    responses.reaction, responses.text, responses.linkedin_urn AS linkedinUrn,
                    responses.by_name AS byName, responses.by_url AS byUrl,
                    responses.by_url IS leads.linkedin_url AS byLead,
                    responses.made_at AS madeAt, responses.created_at AS createdAt
             FROM responses
             JOIN engagements ON engagements.id = responses.engagement_id
             JOIN activities ON activities.id = engagements.activity_id
             JOIN leads ON leads.id = activities.lead_id
             WHERE responses.org_id = ?1 AND engagements.member_id = ?2
               AND engagements.activity_id IN (SELECT value FROM json_each(?3))
             ORDER BY responses.made_at, responses.id",
            &[
                D1Type::Text(org),
                D1Type::Text(member),
                D1Type::Text(activities),
            ],
        )
    }
}
