//! Engagement proposals: for one activity of a lead, the three ways Claude proposes to engage
//! with it, and what becomes of them, from being written to being published. The life of one
//! is drawn in migrations/0006_proposals.sql.

use rusqlite::{OptionalExtension, Row, Transaction, params};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::db::{Database, new_id, now};
use crate::models::text_enum;

/// How the proposal engages with the activity.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// A comment on the lead's post.
    Comment,
    /// A reply to the lead's comment.
    Reply,
}

text_enum!(Kind {
    Comment => "comment",
    Reply => "reply",
});

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    /// Waiting for Claude to write it, or being written.
    Writing,
    /// Its choices wait for the user.
    Proposed,
    /// The user turned it down.
    Declined,
    /// Approved, waiting for its time to be published.
    Queued,
    Published,
    /// Writing or publishing it failed; `error` says why.
    Failed,
}

text_enum!(Status {
    Writing => "writing",
    Proposed => "proposed",
    Declined => "declined",
    Queued => "queued",
    Published => "published",
    Failed => "failed",
});

/// One of LinkedIn's reactions to a post, by the name LinkedIn shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reaction {
    Like,
    Celebrate,
    Support,
    Love,
    Insightful,
    Funny,
}

text_enum!(Reaction {
    Like => "like",
    Celebrate => "celebrate",
    Support => "support",
    Love => "love",
    Insightful => "insightful",
    Funny => "funny",
});

/// What Claude suggests doing with a lead's post, and why in a line for the user: some posts
/// only deserve a reaction or a repost. A union tagged by `action`, strict both ways, so a
/// reaction comes only with `react` and nothing else rides along:
///
/// ```json
/// { "action": "react", "reaction": "celebrate", "reason": "A milestone to cheer." }
/// { "action": "repost", "reason": "Useful to your audience." }
/// { "action": "comment", "reason": "Asks a question you can answer." }
/// ```
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "action", rename_all = "kebab-case", deny_unknown_fields)]
pub enum Suggestion {
    React { reaction: Reaction, reason: String },
    Repost { reason: String },
    Comment { reason: String },
}

impl Suggestion {
    /// Why Claude suggests it.
    pub fn reason(&self) -> &str {
        match self {
            Self::React { reason, .. } | Self::Repost { reason } | Self::Comment { reason } => {
                reason
            }
        }
    }

    // As its columns store it: the action, the reaction (with `react` only) and the reason.
    fn columns(&self) -> (&'static str, Option<Reaction>, &str) {
        match self {
            Self::React { reaction, reason } => ("react", Some(*reaction), reason),
            Self::Repost { reason } => ("repost", None, reason),
            Self::Comment { reason } => ("comment", None, reason),
        }
    }

    // Back from its columns; `None` when there is none. The table's CHECKs allow no other
    // combination, so one is an error rather than a guess.
    fn from_columns(
        action: Option<String>,
        reaction: Option<Reaction>,
        reason: Option<String>,
    ) -> rusqlite::Result<Option<Self>> {
        let suggestion = match (action.as_deref(), reaction, reason) {
            (None, None, None) => None,
            (Some("react"), Some(reaction), Some(reason)) => Some(Self::React { reaction, reason }),
            (Some("repost"), None, Some(reason)) => Some(Self::Repost { reason }),
            (Some("comment"), None, Some(reason)) => Some(Self::Comment { reason }),
            _ => return Err(rusqlite::Error::InvalidQuery),
        };
        Ok(suggestion)
    }
}

/// One way to engage that Claude proposed.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Choice {
    pub id: String,
    /// 1 to 3, in Claude's order.
    pub position: i64,
    pub text: String,
    /// Claude's one-line reason for it.
    pub reason: String,
    /// Claude's pick, shown as "MY PICK"; exactly one choice of a proposal has it.
    pub pick: bool,
}

impl Choice {
    fn from_row(row: &Row) -> rusqlite::Result<Self> {
        Ok(Self {
            id: row.get("id")?,
            position: row.get("position")?,
            text: row.get("text")?,
            reason: row.get("reason")?,
            pick: row.get("pick")?,
        })
    }
}

/// What the app will do with a lead's post on its own, when the user turned it on in Settings:
/// react to it, or repost it. Goes to JSON tagged by `action`, as [`Suggestion`] does:
/// `{ "action": "react", "reaction": "like" }`, `{ "action": "repost" }`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, JsonSchema)]
#[serde(tag = "action", rename_all = "kebab-case")]
pub enum Plan {
    React { reaction: Reaction },
    Repost,
}

impl Plan {
    // As its columns store it: the action, and the reaction with `react` only.
    fn columns(self) -> (PlanAction, Option<Reaction>) {
        match self {
            Self::React { reaction } => (PlanAction::React, Some(reaction)),
            Self::Repost => (PlanAction::Repost, None),
        }
    }
}

/// The kind of a [`Plan`], as `planned_action` stores it, without its reaction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlanAction {
    React,
    Repost,
}

text_enum!(PlanAction {
    React => "react",
    Repost => "repost",
});

/// A plan and when it is due, as a proposal carries it: `{ "action": "react", "reaction":
/// "like", "at": 1791450000000 }`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, JsonSchema)]
pub struct Planned {
    #[serde(flatten)]
    pub plan: Plan,
    pub at: i64,
}

impl Planned {
    // Back from its columns; `None` when there is none. Any other combination is one the
    // table's CHECKs refuse, so it is an error rather than a guess.
    fn from_columns(
        action: Option<String>,
        reaction: Option<Reaction>,
        at: Option<i64>,
    ) -> rusqlite::Result<Option<Self>> {
        let plan = match (action.as_deref(), reaction) {
            (None, None) => return Ok(None),
            (Some("react"), Some(reaction)) => Plan::React { reaction },
            (Some("repost"), None) => Plan::Repost,
            _ => return Err(rusqlite::Error::InvalidQuery),
        };
        let Some(at) = at else {
            return Err(rusqlite::Error::InvalidQuery);
        };
        Ok(Some(Self { plan, at }))
    }
}

/// A choice as Claude wrote it, before it is stored.
#[derive(Debug, Clone, PartialEq)]
pub struct Written {
    pub text: String,
    pub reason: String,
    pub pick: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Proposal {
    pub id: String,
    pub activity_id: String,
    pub kind: Kind,
    pub status: Status,
    /// Claude's choices, in its order; empty until it has written them.
    pub choices: Vec<Choice>,
    /// What is published: the approved choice as the user left it; set once approved.
    pub text: Option<String>,
    /// When it is due to be published; set once approved.
    pub scheduled_at: Option<i64>,
    pub published_at: Option<i64>,
    /// The comment's URN on LinkedIn, once published.
    pub linkedin_urn: Option<String>,
    /// Why it failed; set when it did.
    pub error: Option<String>,
    /// What Claude suggests doing with the post; `None` for a reply, and for a proposal written
    /// before Claude suggested one.
    pub suggestion: Option<Suggestion>,
    /// The user's reaction to the post, and when they gave it; done at once, beside the comment.
    pub reaction: Option<Reaction>,
    pub reacted_at: Option<i64>,
    /// When the user reposted the post, at once too.
    pub reposted_at: Option<i64>,
    /// The reaction or repost the app will make on its own, and when. Only made while the
    /// proposal still waits for the user: once they settle it, it is left as it was.
    pub plan: Option<Planned>,
    pub created_at: i64,
    pub updated_at: i64,
}

impl Proposal {
    // The row alone; its choices are read by a second query, see `Proposals::with_choices`.
    fn from_row(row: &Row) -> rusqlite::Result<Self> {
        Ok(Self {
            id: row.get("id")?,
            activity_id: row.get("activity_id")?,
            kind: row.get("kind")?,
            status: row.get("status")?,
            choices: Vec::new(),
            text: row.get("text")?,
            scheduled_at: row.get("scheduled_at")?,
            published_at: row.get("published_at")?,
            linkedin_urn: row.get("linkedin_urn")?,
            error: row.get("error")?,
            suggestion: Suggestion::from_columns(
                row.get("suggested_action")?,
                row.get("suggested_reaction")?,
                row.get("suggestion_reason")?,
            )?,
            reaction: row.get("reaction")?,
            reacted_at: row.get("reacted_at")?,
            reposted_at: row.get("reposted_at")?,
            plan: Planned::from_columns(
                row.get("planned_action")?,
                row.get("planned_reaction")?,
                row.get("planned_at")?,
            )?,
            created_at: row.get("created_at")?,
            updated_at: row.get("updated_at")?,
        })
    }
}

pub struct Proposals<'a> {
    db: &'a Database,
}

impl<'a> Proposals<'a> {
    pub(crate) fn new(db: &'a Database) -> Self {
        Self { db }
    }

    /// Starts a proposal for an activity, waiting to be written. `None` when the activity
    /// already has one: each activity is proposed for once, however many runs find it. The app
    /// opens them a scrape at a time ([`Self::open_for_scrape`]); only the tests open one alone.
    #[cfg(test)]
    pub fn open(&self, activity_id: &str, kind: Kind) -> rusqlite::Result<Option<Proposal>> {
        let time = now();
        self.db
            .connection()
            .query_row(
                "INSERT INTO proposals (id, activity_id, kind, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?4)
                 ON CONFLICT (activity_id) DO NOTHING
                 RETURNING *",
                params![new_id(), activity_id, kind, time],
                Proposal::from_row,
            )
            .optional()
    }

    /// Starts a proposal for each post and comment a scrape stored, and returns how many it
    /// started. An activity belongs to the scrape that first found it, so these are exactly
    /// the new ones: a post found again by a later run is not proposed for twice. Reactions are
    /// left out: there is nothing of the lead's own to answer.
    ///
    /// For example, a scrape that stored 2 posts and found 3 more it already had starts 2.
    pub fn open_for_scrape(&self, scrape_id: &str) -> rusqlite::Result<usize> {
        let mut connection = self.db.connection();
        let transaction = connection.transaction()?;
        let new: Vec<(String, Kind)> = {
            let mut statement = transaction.prepare(
                "SELECT id, CASE kind WHEN 'post' THEN 'comment' ELSE 'reply' END AS answer
                 FROM activities
                 WHERE scrape_id = ?1 AND kind IN ('post', 'comment')
                 ORDER BY created_at, rowid",
            )?;
            let rows = statement.query_map([scrape_id], |row| Ok((row.get(0)?, row.get(1)?)))?;
            rows.collect::<rusqlite::Result<_>>()?
        };
        let time = now();
        let mut opened = 0;
        {
            let mut insert = transaction.prepare(
                "INSERT INTO proposals (id, activity_id, kind, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?4)
                 ON CONFLICT (activity_id) DO NOTHING",
            )?;
            for (activity_id, kind) in &new {
                opened += insert.execute(params![new_id(), activity_id, kind, time])?;
            }
        }
        transaction.commit()?;
        Ok(opened)
    }

    /// What the user approved for a lead before, newest first, at most `limit`: shown to Claude
    /// as examples of what the user likes.
    pub fn approved_for_lead(&self, lead_id: &str, limit: u32) -> rusqlite::Result<Vec<String>> {
        let connection = self.db.connection();
        let mut statement = connection.prepare(
            "SELECT proposals.text FROM proposals
             JOIN activities ON activities.id = proposals.activity_id
             WHERE activities.lead_id = ?1 AND proposals.status IN ('queued', 'published')
             ORDER BY proposals.updated_at DESC, proposals.rowid DESC
             LIMIT ?2",
        )?;
        let rows = statement.query_map(params![lead_id, limit], |row| row.get(0))?;
        rows.collect()
    }

    /// The proposal answering an activity, with its choices; `None` when it has none.
    pub fn for_activity(&self, activity_id: &str) -> rusqlite::Result<Option<Proposal>> {
        let proposal = self
            .db
            .connection()
            .query_row(
                "SELECT * FROM proposals WHERE activity_id = ?1",
                [activity_id],
                Proposal::from_row,
            )
            .optional()?;
        proposal
            .map(|proposal| self.with_choices(proposal))
            .transpose()
    }

    /// The proposal with this id, with its choices; `None` for an unknown id.
    pub fn get(&self, id: &str) -> rusqlite::Result<Option<Proposal>> {
        let proposal = self
            .db
            .connection()
            .query_row(
                "SELECT * FROM proposals WHERE id = ?1",
                [id],
                Proposal::from_row,
            )
            .optional()?;
        proposal
            .map(|proposal| self.with_choices(proposal))
            .transpose()
    }

    /// The proposals in one status, with their choices: oldest first, so the writer and the
    /// publisher take them in the order they came, and the user reads them in that order too.
    pub fn in_status(&self, status: Status) -> rusqlite::Result<Vec<Proposal>> {
        let proposals = {
            let connection = self.db.connection();
            let mut statement = connection
                .prepare("SELECT * FROM proposals WHERE status = ?1 ORDER BY created_at, rowid")?;
            let rows = statement.query_map([status], Proposal::from_row)?;
            rows.collect::<rusqlite::Result<Vec<_>>>()?
        };
        proposals
            .into_iter()
            .map(|proposal| self.with_choices(proposal))
            .collect()
    }

    /// Stores Claude's choices for a proposal being written, replacing any it had, and puts it
    /// before the user. False when the proposal is not being written (the user declined it
    /// meanwhile). One transaction, so the user never sees half of them.
    pub fn propose(&self, id: &str, choices: &[Written]) -> rusqlite::Result<bool> {
        let mut connection = self.db.connection();
        let transaction = connection.transaction()?;
        let changed = transaction.execute(
            "UPDATE proposals SET status = 'proposed', error = NULL, updated_at = ?2
             WHERE id = ?1 AND status = 'writing'",
            params![id, now()],
        )?;
        if changed == 0 {
            return Ok(false);
        }
        replace_choices(&transaction, id, choices)?;
        transaction.commit()?;
        Ok(true)
    }

    /// Replaces the choices of a proposal waiting for the user with ones Claude rewrote while
    /// revising it with them. False when it is not waiting for the user (approved or declined
    /// meanwhile). One transaction, so the user never sees half of them.
    pub fn revise(&self, id: &str, choices: &[Written]) -> rusqlite::Result<bool> {
        let mut connection = self.db.connection();
        let transaction = connection.transaction()?;
        let changed = transaction.execute(
            "UPDATE proposals SET updated_at = ?2 WHERE id = ?1 AND status = 'proposed'",
            params![id, now()],
        )?;
        if changed == 0 {
            return Ok(false);
        }
        replace_choices(&transaction, id, choices)?;
        transaction.commit()?;
        Ok(true)
    }

    /// Records why a proposal could not be written or published, releasing its claim if it had
    /// one. False when it is not being written or queued.
    pub fn fail(&self, id: &str, error: &str) -> rusqlite::Result<bool> {
        let changed = self.db.connection().execute(
            "UPDATE proposals
             SET status = 'failed', error = ?2, publishing_at = NULL, updated_at = ?3
             WHERE id = ?1 AND status IN ('writing', 'queued')",
            params![id, error, now()],
        )?;
        Ok(changed == 1)
    }

    /// Approves a proposal with the text to publish (a choice, edited or not, trimmed) and
    /// queues it to be published at `scheduled_at`. False when it is not waiting for the user,
    /// or the text is empty once trimmed.
    pub fn approve(&self, id: &str, text: &str, scheduled_at: i64) -> rusqlite::Result<bool> {
        let text = text.trim();
        if text.is_empty() {
            return Ok(false);
        }
        let changed = self.db.connection().execute(
            "UPDATE proposals SET status = 'queued', text = ?2, scheduled_at = ?3, updated_at = ?4
             WHERE id = ?1 AND status = 'proposed'",
            params![id, text, scheduled_at, now()],
        )?;
        Ok(changed == 1)
    }

    /// Records what Claude suggests doing with the post, and why. Stored as it is written,
    /// before its choices are proposed, as the post's summary is.
    pub fn suggest(&self, id: &str, suggestion: &Suggestion) -> rusqlite::Result<bool> {
        let (action, reaction, reason) = suggestion.columns();
        let changed = self.db.connection().execute(
            "UPDATE proposals
             SET suggested_action = ?2, suggested_reaction = ?3, suggestion_reason = ?4,
                 updated_at = ?5
             WHERE id = ?1",
            params![id, action, reaction, reason, now()],
        )?;
        Ok(changed == 1)
    }

    /// Replaces what Claude suggests doing with a post, as the user asked it to in a chat (e.g.
    /// "only like job posts"). False when the proposal is not waiting for the user's review, or
    /// answers a comment (a reply has no suggestion), so it is changed nowhere else.
    ///
    /// | kind      | status before | result                    |
    /// | --------- | ------------- | ------------------------- |
    /// | `comment` | `proposed`    | true, suggestion replaced |
    /// | `comment` | anything else | false, unchanged          |
    /// | `reply`   | any           | false, unchanged          |
    pub fn resuggest(&self, id: &str, suggestion: &Suggestion) -> rusqlite::Result<bool> {
        let (action, reaction, reason) = suggestion.columns();
        let changed = self.db.connection().execute(
            "UPDATE proposals
             SET suggested_action = ?2, suggested_reaction = ?3, suggestion_reason = ?4,
                 updated_at = ?5
             WHERE id = ?1 AND status = 'proposed' AND kind = 'comment'",
            params![id, action, reaction, reason, now()],
        )?;
        Ok(changed == 1)
    }

    /// Records that the user reacted to the post with `reaction` at `at`, in place of any
    /// reaction they gave before. A post still in review is settled by it, without a comment: it
    /// is declined. False for an unknown id.
    ///
    /// | status before | after      |
    /// | ------------- | ---------- |
    /// | `proposed`    | `declined` |
    /// | anything else | unchanged  |
    pub fn react(&self, id: &str, reaction: Reaction, at: i64) -> rusqlite::Result<bool> {
        let changed = self.db.connection().execute(
            "UPDATE proposals
             SET reaction = ?2, reacted_at = ?3, updated_at = ?3,
                 status = CASE WHEN status = 'proposed' THEN 'declined' ELSE status END
             WHERE id = ?1",
            params![id, reaction, at],
        )?;
        Ok(changed == 1)
    }

    /// Records that the user took their reaction back. The proposal's status stays as it is.
    /// False when they had none.
    pub fn unreact(&self, id: &str) -> rusqlite::Result<bool> {
        let changed = self.db.connection().execute(
            "UPDATE proposals SET reaction = NULL, reacted_at = NULL, updated_at = ?2
             WHERE id = ?1 AND reaction IS NOT NULL",
            params![id, now()],
        )?;
        Ok(changed == 1)
    }

    /// Records that the user reposted the post at `at`, as the post `urn` on LinkedIn; settles a
    /// post still in review as [`Self::react`] does. False when it was reposted already.
    pub fn repost(&self, id: &str, urn: &str, at: i64) -> rusqlite::Result<bool> {
        let changed = self.db.connection().execute(
            "UPDATE proposals
             SET reposted_at = ?2, repost_urn = ?3, updated_at = ?2,
                 status = CASE WHEN status = 'proposed' THEN 'declined' ELSE status END
             WHERE id = ?1 AND reposted_at IS NULL",
            params![id, at, urn],
        )?;
        Ok(changed == 1)
    }

    /// Takes a queued proposal out of the queue, back to the user's review with its choices, as
    /// if it had never been approved: its text and time are cleared. False when it is not
    /// queued, or a sender has already claimed it (it is on its way to LinkedIn).
    pub fn unqueue(&self, id: &str) -> rusqlite::Result<bool> {
        let changed = self.db.connection().execute(
            "UPDATE proposals
             SET status = 'proposed', text = NULL, scheduled_at = NULL, updated_at = ?2
             WHERE id = ?1 AND status = 'queued' AND publishing_at IS NULL",
            params![id, now()],
        )?;
        Ok(changed == 1)
    }

    /// Tries a failed proposal again, from the step that failed: writing, when it has no text
    /// yet; publishing, when it was approved. False when it has not failed.
    ///
    /// | failed while   | has text | back to   |
    /// | -------------- | -------- | --------- |
    /// | being written  | no       | `writing` |
    /// | being published| yes      | `queued`  |
    pub fn retry(&self, id: &str) -> rusqlite::Result<bool> {
        let changed = self.db.connection().execute(
            "UPDATE proposals
             SET status = CASE WHEN text IS NULL THEN 'writing' ELSE 'queued' END,
                 error = NULL, updated_at = ?2
             WHERE id = ?1 AND status = 'failed'",
            params![id, now()],
        )?;
        Ok(changed == 1)
    }

    /// How many proposals are in one status, e.g. how many wait for the user's review.
    pub fn count(&self, status: Status) -> rusqlite::Result<i64> {
        self.db.connection().query_row(
            "SELECT count(*) FROM proposals WHERE status = ?1",
            [status],
            |row| row.get(0),
        )
    }

    /// Whether a comment is being sent to LinkedIn now (claimed by a sender, not yet published
    /// or failed), so an update waits rather than cutting it off: one cut off is marked failed
    /// when the app starts again (`fail_interrupted`).
    pub fn sending(&self) -> rusqlite::Result<bool> {
        self.db.connection().query_row(
            "SELECT EXISTS (SELECT 1 FROM proposals WHERE publishing_at IS NOT NULL)",
            [],
            |row| row.get(0),
        )
    }

    /// The queued proposal to publish next: the one due earliest, if it is due by `now`; `None`
    /// when nothing is due yet. Its choices are not read: the publisher only needs its text.
    ///
    /// For example, with comments queued for 12:20 and 12:55, at 12:30 it is the 12:20 one, and
    /// at 12:10, none.
    pub fn next_due(&self, now: i64) -> rusqlite::Result<Option<Proposal>> {
        self.db
            .connection()
            .query_row(
                "SELECT * FROM proposals
                 WHERE status = 'queued' AND scheduled_at <= ?1 AND publishing_at IS NULL
                 ORDER BY scheduled_at, rowid
                 LIMIT 1",
                [now],
                Proposal::from_row,
            )
            .optional()
    }

    /// Claims a queued proposal to send it to Publora, at `at`. True for the one caller that got
    /// it; false when it is not queued, or another sender (the background publisher, or "Post
    /// now") already holds it. One UPDATE, so two senders cannot both get it.
    pub fn claim(&self, id: &str, at: i64) -> rusqlite::Result<bool> {
        let changed = self.db.connection().execute(
            "UPDATE proposals SET publishing_at = ?2, updated_at = ?2
             WHERE id = ?1 AND status = 'queued' AND publishing_at IS NULL",
            params![id, at],
        )?;
        Ok(changed == 1)
    }

    /// Records that a queued proposal was published on LinkedIn, as the comment `linkedin_urn`,
    /// at `at`, releasing its claim. False when it is not queued.
    pub fn publish(&self, id: &str, linkedin_urn: &str, at: i64) -> rusqlite::Result<bool> {
        let changed = self.db.connection().execute(
            "UPDATE proposals
             SET status = 'published', linkedin_urn = ?2, published_at = ?3,
                 publishing_at = NULL, updated_at = ?3
             WHERE id = ?1 AND status = 'queued'",
            params![id, linkedin_urn, at],
        )?;
        Ok(changed == 1)
    }

    /// Marks failed the comments still claimed when the app starts: it quit while sending them,
    /// so they may or may not be on LinkedIn. Sending them again could post them twice, so the
    /// user checks and retries. Returns how many there were.
    pub fn fail_interrupted(&self) -> rusqlite::Result<usize> {
        self.db.connection().execute(
            "UPDATE proposals
             SET status = 'failed', publishing_at = NULL, updated_at = ?1,
                 error = 'the app quit while publishing it: check LinkedIn before you retry, it may be there already'
             WHERE publishing_at IS NOT NULL",
            [now()],
        )
    }

    /// When the app last acted on LinkedIn for the user: published a comment, reacted to a post
    /// or reposted one, so the next action, whichever kind, keeps its gap after it (src/pacing.rs);
    /// `None` before the first. E.g. a comment published at 11:00 and a like at 11:15 → 11:15.
    pub fn last_acted(&self) -> rusqlite::Result<Option<i64>> {
        self.db.connection().query_row(
            "SELECT max(at) FROM (
                 SELECT published_at AS at FROM proposals WHERE status = 'published'
                 UNION ALL SELECT reacted_at FROM proposals
                 UNION ALL SELECT reposted_at FROM proposals
             )",
            [],
            |row| row.get(0),
        )
    }

    /// When the latest action in the queue is due, a queued comment or a planned reaction or
    /// repost, to space the next one after it; `None` when the queue is empty.
    pub fn last_scheduled(&self) -> rusqlite::Result<Option<i64>> {
        self.db.connection().query_row(
            "SELECT max(at) FROM (
                 SELECT scheduled_at AS at FROM proposals WHERE status = 'queued'
                 UNION ALL SELECT planned_at FROM proposals WHERE status = 'proposed'
             )",
            [],
            |row| row.get(0),
        )
    }

    /// Plans a reaction or repost for `at`, which the publisher will make on its own. False,
    /// planning nothing, unless the proposal answers a post and waits for the user.
    pub fn plan(&self, id: &str, plan: Plan, at: i64) -> rusqlite::Result<bool> {
        let (action, reaction) = plan.columns();
        let changed = self.db.connection().execute(
            "UPDATE proposals
             SET planned_action = ?2, planned_reaction = ?3, planned_at = ?4, updated_at = ?5
             WHERE id = ?1 AND kind = 'comment' AND status = 'proposed'",
            params![id, action, reaction, at, now()],
        )?;
        Ok(changed == 1)
    }

    /// Drops a proposal's plan, e.g. after it could not be made; the proposal still waits for
    /// the user. False when it had none.
    pub fn unplan(&self, id: &str) -> rusqlite::Result<bool> {
        let changed = self.db.connection().execute(
            "UPDATE proposals
             SET planned_action = NULL, planned_reaction = NULL, planned_at = NULL, updated_at = ?2
             WHERE id = ?1 AND planned_action IS NOT NULL",
            params![id, now()],
        )?;
        Ok(changed == 1)
    }

    /// Drops every plan of one kind not made yet, when the user turns that kind off. Returns
    /// how many were dropped.
    pub fn unplan_all(&self, action: PlanAction) -> rusqlite::Result<usize> {
        self.db.connection().execute(
            "UPDATE proposals
             SET planned_action = NULL, planned_reaction = NULL, planned_at = NULL, updated_at = ?2
             WHERE planned_action = ?1",
            params![action, now()],
        )
    }

    /// The planned reaction or repost due earliest by `now`, of a proposal still waiting for
    /// the user; `None` when none is due. A proposal the user settled meanwhile (approved,
    /// declined, reacted to or reposted) is left out: their choice wins over the plan.
    pub fn next_planned(&self, now: i64) -> rusqlite::Result<Option<Proposal>> {
        self.db
            .connection()
            .query_row(
                "SELECT * FROM proposals
                 WHERE status = 'proposed' AND planned_at <= ?1
                 ORDER BY planned_at, rowid
                 LIMIT 1",
                [now],
                Proposal::from_row,
            )
            .optional()
    }

    /// Turns a proposal down: one whose choices wait for the user, or one that failed and is
    /// not worth retrying (its error is cleared, as it no longer applies). False otherwise.
    pub fn decline(&self, id: &str) -> rusqlite::Result<bool> {
        let changed = self.db.connection().execute(
            "UPDATE proposals SET status = 'declined', error = NULL, updated_at = ?2
             WHERE id = ?1 AND status IN ('proposed', 'failed')",
            params![id, now()],
        )?;
        Ok(changed == 1)
    }

    // Reads a proposal's choices into it.
    fn with_choices(&self, mut proposal: Proposal) -> rusqlite::Result<Proposal> {
        let connection = self.db.connection();
        let mut statement =
            connection.prepare("SELECT * FROM choices WHERE proposal_id = ?1 ORDER BY position")?;
        let rows = statement.query_map([&proposal.id], Choice::from_row)?;
        proposal.choices = rows.collect::<rusqlite::Result<_>>()?;
        Ok(proposal)
    }
}

// Replaces a proposal's choices with these, in their order, inside the caller's transaction.
fn replace_choices(
    transaction: &Transaction,
    proposal_id: &str,
    choices: &[Written],
) -> rusqlite::Result<()> {
    transaction.execute("DELETE FROM choices WHERE proposal_id = ?1", [proposal_id])?;
    let mut insert = transaction.prepare(
        "INSERT INTO choices (id, proposal_id, position, text, reason, pick)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
    )?;
    for (position, choice) in (1..).zip(choices) {
        insert.execute(params![
            new_id(),
            proposal_id,
            position,
            choice.text,
            choice.reason,
            choice.pick
        ])?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::activities::{Found, Kind as ActivityKind};

    // A database with one lead and one post of theirs; returns the post's activity id.
    fn with_post(db: &Database) -> String {
        let lead = db.leads().add("linkedin.com/in/jane-doe").unwrap().unwrap();
        let run = db.runs().start(None).unwrap();
        let scrape = db
            .scrapes()
            .start(&run.id, &lead.id, crate::models::scrapes::Source::Posts)
            .unwrap();
        let post = Found {
            kind: ActivityKind::Post,
            external_id: "1".to_string(),
            url: "https://www.linkedin.com/posts/1".to_string(),
            text: Some("We're hiring!".to_string()),
            occurred_at: Some(1),
            target: None,
            engagement: None,
            raw: "{}".to_string(),
        };
        db.activities()
            .record(&lead.id, &scrape.id, &[post])
            .unwrap();
        db.connection()
            .query_row("SELECT id FROM activities", [], |row| row.get(0))
            .unwrap()
    }

    fn written(text: &str, pick: bool) -> Written {
        Written {
            text: text.to_string(),
            reason: format!("because {text}"),
            pick,
        }
    }

    #[test]
    fn opens_one_proposal_per_activity() {
        let db = Database::open_in_memory().unwrap();
        let activity = with_post(&db);

        let first = db.proposals().open(&activity, Kind::Comment).unwrap();
        let again = db.proposals().open(&activity, Kind::Comment).unwrap();

        let first = first.unwrap();
        assert_eq!(first.status, Status::Writing);
        assert!(first.choices.is_empty());
        assert_eq!(again, None);
        assert_eq!(db.proposals().in_status(Status::Writing).unwrap().len(), 1);
    }

    #[test]
    fn stores_the_choices_in_order_and_puts_them_before_the_user() {
        let db = Database::open_in_memory().unwrap();
        let activity = with_post(&db);
        let proposal = db
            .proposals()
            .open(&activity, Kind::Comment)
            .unwrap()
            .unwrap();

        let stored = db
            .proposals()
            .propose(
                &proposal.id,
                &[written("a", false), written("b", true), written("c", false)],
            )
            .unwrap();

        assert!(stored);
        let proposal = db.proposals().get(&proposal.id).unwrap().unwrap();
        assert_eq!(proposal.status, Status::Proposed);
        let summary: Vec<(i64, &str, bool)> = proposal
            .choices
            .iter()
            .map(|c| (c.position, c.text.as_str(), c.pick))
            .collect();
        assert_eq!(summary, [(1, "a", false), (2, "b", true), (3, "c", false)]);
        assert_eq!(proposal.choices[1].reason, "because b");
    }

    #[test]
    fn refuses_two_picks() {
        let db = Database::open_in_memory().unwrap();
        let activity = with_post(&db);
        let proposal = db
            .proposals()
            .open(&activity, Kind::Comment)
            .unwrap()
            .unwrap();

        let result = db
            .proposals()
            .propose(&proposal.id, &[written("a", true), written("b", true)]);

        assert!(result.is_err());
        // The transaction rolled back: still being written, with no choices.
        let proposal = db.proposals().get(&proposal.id).unwrap().unwrap();
        assert_eq!(proposal.status, Status::Writing);
        assert!(proposal.choices.is_empty());
    }

    #[test]
    fn does_not_propose_what_the_user_already_declined() {
        let db = Database::open_in_memory().unwrap();
        let activity = with_post(&db);
        let proposal = db
            .proposals()
            .open(&activity, Kind::Comment)
            .unwrap()
            .unwrap();
        db.proposals()
            .fail(&proposal.id, "Claude Code is not installed")
            .unwrap();
        assert!(db.proposals().decline(&proposal.id).unwrap());

        let stored = db.proposals().propose(&proposal.id, &[written("a", true)]);

        assert!(!stored.unwrap());
        let proposal = db.proposals().get(&proposal.id).unwrap().unwrap();
        assert_eq!(proposal.status, Status::Declined);
    }

    #[test]
    fn records_why_writing_failed() {
        let db = Database::open_in_memory().unwrap();
        let activity = with_post(&db);
        let proposal = db
            .proposals()
            .open(&activity, Kind::Comment)
            .unwrap()
            .unwrap();

        assert!(db.proposals().fail(&proposal.id, "timed out").unwrap());
        assert!(!db.proposals().fail(&proposal.id, "again").unwrap());

        let proposal = db.proposals().get(&proposal.id).unwrap().unwrap();
        assert_eq!(proposal.status, Status::Failed);
        assert_eq!(proposal.error.as_deref(), Some("timed out"));
    }

    #[test]
    fn declines_only_what_waits_for_the_user() {
        let db = Database::open_in_memory().unwrap();
        let activity = with_post(&db);
        let proposal = db
            .proposals()
            .open(&activity, Kind::Comment)
            .unwrap()
            .unwrap();

        assert!(!db.proposals().decline(&proposal.id).unwrap());
        db.proposals()
            .propose(&proposal.id, &[written("a", true)])
            .unwrap();
        assert!(db.proposals().decline(&proposal.id).unwrap());
        assert!(!db.proposals().decline(&proposal.id).unwrap());
    }

    #[test]
    fn opens_proposals_for_the_new_posts_and_comments_of_a_scrape() {
        let db = Database::open_in_memory().unwrap();
        let lead = db.leads().add("linkedin.com/in/jane-doe").unwrap().unwrap();
        let run = db.runs().start(None).unwrap();
        let scrape = db
            .scrapes()
            .start(&run.id, &lead.id, crate::models::scrapes::Source::Posts)
            .unwrap();
        let found = |kind, id: &str| Found {
            kind,
            external_id: id.to_string(),
            url: format!("https://www.linkedin.com/feed/{id}"),
            text: None,
            occurred_at: None,
            target: (kind != ActivityKind::Post).then(|| crate::models::activities::Target {
                url: "https://www.linkedin.com/posts/x".to_string(),
                text: None,
                author: None,
                author_picture: None,
                author_url: None,
            }),
            engagement: None,
            raw: "{}".to_string(),
        };
        db.activities()
            .record(
                &lead.id,
                &scrape.id,
                &[
                    found(ActivityKind::Post, "p"),
                    found(ActivityKind::Comment, "c"),
                    found(ActivityKind::Reaction, "r"),
                ],
            )
            .unwrap();

        assert_eq!(db.proposals().open_for_scrape(&scrape.id).unwrap(), 2);
        assert_eq!(db.proposals().open_for_scrape(&scrape.id).unwrap(), 0);
        let kinds: Vec<Kind> = db
            .proposals()
            .in_status(Status::Writing)
            .unwrap()
            .into_iter()
            .map(|proposal| proposal.kind)
            .collect();
        assert_eq!(kinds, [Kind::Comment, Kind::Reply]);
    }

    #[test]
    fn approves_with_the_text_to_publish_and_remembers_it_for_the_lead() {
        let db = Database::open_in_memory().unwrap();
        let activity = with_post(&db);
        let lead_id: String = db
            .connection()
            .query_row("SELECT lead_id FROM activities", [], |row| row.get(0))
            .unwrap();
        let proposal = db
            .proposals()
            .open(&activity, Kind::Comment)
            .unwrap()
            .unwrap();

        assert!(
            !db.proposals()
                .approve(&proposal.id, "Too early", 5)
                .unwrap()
        );
        db.proposals()
            .propose(&proposal.id, &[written("a", true)])
            .unwrap();
        assert!(!db.proposals().approve(&proposal.id, "   ", 5).unwrap());
        assert!(
            db.proposals()
                .approve(&proposal.id, " Congrats! ", 5)
                .unwrap()
        );

        let proposal = db.proposals().get(&proposal.id).unwrap().unwrap();
        assert_eq!(proposal.status, Status::Queued);
        assert_eq!(proposal.text.as_deref(), Some("Congrats!"));
        assert_eq!(proposal.scheduled_at, Some(5));
        assert_eq!(
            db.proposals().approved_for_lead(&lead_id, 10).unwrap(),
            ["Congrats!"]
        );
    }

    #[test]
    fn retries_from_the_step_that_failed() {
        let db = Database::open_in_memory().unwrap();
        let activity = with_post(&db);
        let proposal = db
            .proposals()
            .open(&activity, Kind::Comment)
            .unwrap()
            .unwrap();

        assert!(!db.proposals().retry(&proposal.id).unwrap());
        db.proposals().fail(&proposal.id, "timed out").unwrap();
        assert!(db.proposals().retry(&proposal.id).unwrap());
        let retried = db.proposals().get(&proposal.id).unwrap().unwrap();
        assert_eq!((retried.status, retried.error), (Status::Writing, None));

        db.proposals()
            .propose(&proposal.id, &[written("a", true)])
            .unwrap();
        db.proposals().approve(&proposal.id, "a", 5).unwrap();
        db.proposals()
            .fail(&proposal.id, "Publora is down")
            .unwrap();
        assert!(db.proposals().retry(&proposal.id).unwrap());
        let retried = db.proposals().get(&proposal.id).unwrap().unwrap();
        assert_eq!(retried.status, Status::Queued);
    }

    #[test]
    fn plans_a_reaction_and_drops_it_once_the_user_settles_the_post() {
        let db = Database::open_in_memory().unwrap();
        let activity = with_post(&db);
        let proposal = db
            .proposals()
            .open(&activity, Kind::Comment)
            .unwrap()
            .unwrap();
        let like = Plan::React {
            reaction: Reaction::Like,
        };

        // Still being written: nothing to plan yet.
        assert!(!db.proposals().plan(&proposal.id, like, 5_000).unwrap());
        db.proposals()
            .propose(&proposal.id, &[written("a", true)])
            .unwrap();
        assert!(db.proposals().plan(&proposal.id, like, 5_000).unwrap());
        let planned = db.proposals().get(&proposal.id).unwrap().unwrap();
        assert_eq!(
            planned.plan,
            Some(Planned {
                plan: like,
                at: 5_000
            })
        );
        // Paced with the queue, and due only once its time comes.
        assert_eq!(db.proposals().last_scheduled().unwrap(), Some(5_000));
        assert_eq!(db.proposals().next_planned(4_999).unwrap(), None);
        let due = db.proposals().next_planned(5_000).unwrap().unwrap();
        assert_eq!(due.id, proposal.id);

        // The user reacts first: the post is settled, and the plan is no longer made.
        db.proposals()
            .react(&proposal.id, Reaction::Celebrate, 4_000)
            .unwrap();
        assert_eq!(db.proposals().next_planned(9_000).unwrap(), None);
        assert_eq!(db.proposals().last_acted().unwrap(), Some(4_000));
    }

    #[test]
    fn revises_only_what_waits_for_the_user() {
        let db = Database::open_in_memory().unwrap();
        let activity = with_post(&db);
        let proposal = db
            .proposals()
            .open(&activity, Kind::Comment)
            .unwrap()
            .unwrap();
        assert!(
            !db.proposals()
                .revise(&proposal.id, &[written("x", true)])
                .unwrap()
        );
        db.proposals()
            .propose(&proposal.id, &[written("a", true), written("b", false)])
            .unwrap();

        assert!(
            db.proposals()
                .revise(&proposal.id, &[written("c", false), written("d", true)])
                .unwrap()
        );

        let revised = db.proposals().get(&proposal.id).unwrap().unwrap();
        let texts: Vec<(&str, bool)> = revised
            .choices
            .iter()
            .map(|choice| (choice.text.as_str(), choice.pick))
            .collect();
        assert_eq!(texts, [("c", false), ("d", true)]);
        assert_eq!(revised.status, Status::Proposed);
        db.proposals().decline(&proposal.id).unwrap();
        assert!(
            !db.proposals()
                .revise(&proposal.id, &[written("e", true)])
                .unwrap()
        );
    }

    #[test]
    fn knows_when_the_queue_ends() {
        let db = Database::open_in_memory().unwrap();
        assert_eq!(db.proposals().last_scheduled().unwrap(), None);
        let activity = with_post(&db);
        let proposal = db
            .proposals()
            .open(&activity, Kind::Comment)
            .unwrap()
            .unwrap();
        db.proposals()
            .propose(&proposal.id, &[written("a", true)])
            .unwrap();

        db.proposals().approve(&proposal.id, "a", 7_000).unwrap();

        assert_eq!(db.proposals().last_scheduled().unwrap(), Some(7_000));
    }

    #[test]
    fn publishes_a_queued_proposal_once_it_is_due() {
        let db = Database::open_in_memory().unwrap();
        let activity = with_post(&db);
        let proposal = db
            .proposals()
            .open(&activity, Kind::Comment)
            .unwrap()
            .unwrap();
        db.proposals()
            .propose(&proposal.id, &[written("a", true)])
            .unwrap();
        db.proposals().approve(&proposal.id, "a", 7_000).unwrap();

        assert_eq!(db.proposals().next_due(6_999).unwrap(), None);
        let due = db.proposals().next_due(7_000).unwrap().unwrap();
        assert_eq!(due.id, proposal.id);
        assert_eq!(db.proposals().last_acted().unwrap(), None);

        // Claimed by one sender: the other cannot claim it, and it is no longer next.
        assert!(!db.proposals().sending().unwrap());
        assert!(db.proposals().claim(&proposal.id, 7_500).unwrap());
        assert!(db.proposals().sending().unwrap());
        assert!(!db.proposals().claim(&proposal.id, 7_600).unwrap());
        assert_eq!(db.proposals().next_due(7_600).unwrap(), None);

        let urn = "urn:li:comment:(urn:li:activity:1,2)";
        assert!(db.proposals().publish(&proposal.id, urn, 8_000).unwrap());

        let published = db.proposals().get(&proposal.id).unwrap().unwrap();
        assert_eq!(published.status, Status::Published);
        assert!(!db.proposals().sending().unwrap());
        assert_eq!(published.linkedin_urn.as_deref(), Some(urn));
        assert_eq!(db.proposals().next_due(9_000).unwrap(), None);
        assert_eq!(db.proposals().last_acted().unwrap(), Some(8_000));
        assert!(!db.proposals().publish(&proposal.id, urn, 9_000).unwrap());
    }

    #[test]
    fn stores_what_claude_suggests_doing_with_the_post() {
        let db = Database::open_in_memory().unwrap();
        let activity = with_post(&db);
        let proposal = db
            .proposals()
            .open(&activity, Kind::Comment)
            .unwrap()
            .unwrap();
        assert_eq!(proposal.suggestion, None);

        // Each shape of the union goes in and comes back as it was.
        for suggestion in [
            Suggestion::React {
                reaction: Reaction::Celebrate,
                reason: "A milestone to cheer.".to_string(),
            },
            Suggestion::Repost {
                reason: "Useful to your audience.".to_string(),
            },
            Suggestion::Comment {
                reason: "Asks a question.".to_string(),
            },
        ] {
            assert!(db.proposals().suggest(&proposal.id, &suggestion).unwrap());
            let suggested = db.proposals().get(&proposal.id).unwrap().unwrap();
            assert_eq!(suggested.suggestion, Some(suggestion));
        }
    }

    #[test]
    fn resuggests_only_a_post_waiting_for_the_user() {
        let db = Database::open_in_memory().unwrap();
        let activity = with_post(&db);
        let proposal = db
            .proposals()
            .open(&activity, Kind::Comment)
            .unwrap()
            .unwrap();
        let like = Suggestion::React {
            reaction: Reaction::Like,
            reason: "A job post: a like is enough.".to_string(),
        };

        // Still being written: not the user's to review yet.
        assert!(!db.proposals().resuggest(&proposal.id, &like).unwrap());
        db.proposals()
            .propose(&proposal.id, &[written("a", true)])
            .unwrap();
        assert!(db.proposals().resuggest(&proposal.id, &like).unwrap());
        let resuggested = db.proposals().get(&proposal.id).unwrap().unwrap();
        assert_eq!(resuggested.suggestion, Some(like.clone()));
        // Settled by the user: left as it was.
        db.proposals().decline(&proposal.id).unwrap();
        assert!(!db.proposals().resuggest(&proposal.id, &like).unwrap());
    }

    #[test]
    fn a_suggestion_goes_to_json_as_a_union_tagged_by_its_action() {
        let react = Suggestion::React {
            reaction: Reaction::Support,
            reason: "Hard news.".to_string(),
        };

        assert_eq!(
            serde_json::to_value(&react).unwrap(),
            serde_json::json!({ "action": "react", "reaction": "support", "reason": "Hard news." })
        );
        // Strict: a reaction rides only with `react`, and nothing unknown rides along.
        let repost_with_reaction =
            serde_json::json!({ "action": "repost", "reaction": "like", "reason": "x" });
        assert!(serde_json::from_value::<Suggestion>(repost_with_reaction).is_err());
        let react_without_reaction = serde_json::json!({ "action": "react", "reason": "x" });
        assert!(serde_json::from_value::<Suggestion>(react_without_reaction).is_err());
    }

    #[test]
    fn a_reaction_or_repost_settles_a_post_in_review() {
        let db = Database::open_in_memory().unwrap();
        let activity = with_post(&db);
        let proposal = db
            .proposals()
            .open(&activity, Kind::Comment)
            .unwrap()
            .unwrap();
        db.proposals()
            .propose(&proposal.id, &[written("a", true)])
            .unwrap();

        assert!(
            db.proposals()
                .react(&proposal.id, Reaction::Like, 5_000)
                .unwrap()
        );
        let liked = db.proposals().get(&proposal.id).unwrap().unwrap();
        assert_eq!(liked.status, Status::Declined);
        assert_eq!(liked.reaction, Some(Reaction::Like));
        assert_eq!(liked.reacted_at, Some(5_000));

        // Changed, then taken back; the post stays settled.
        db.proposals()
            .react(&proposal.id, Reaction::Insightful, 6_000)
            .unwrap();
        let changed = db.proposals().get(&proposal.id).unwrap().unwrap();
        assert_eq!(changed.reaction, Some(Reaction::Insightful));
        assert!(db.proposals().unreact(&proposal.id).unwrap());
        assert!(!db.proposals().unreact(&proposal.id).unwrap());
        let taken_back = db.proposals().get(&proposal.id).unwrap().unwrap();
        assert_eq!(taken_back.reaction, None);
        assert_eq!(taken_back.status, Status::Declined);

        // Reposting it too leaves it declined, and records the repost once.
        assert!(
            db.proposals()
                .repost(&proposal.id, "urn:li:share:9", 7_000)
                .unwrap()
        );
        assert!(
            !db.proposals()
                .repost(&proposal.id, "urn:li:share:9", 8_000)
                .unwrap()
        );
        let reposted = db.proposals().get(&proposal.id).unwrap().unwrap();
        assert_eq!(reposted.status, Status::Declined);
        assert_eq!(reposted.reposted_at, Some(7_000));
    }

    #[test]
    fn a_reaction_leaves_a_queued_comment_queued() {
        let db = Database::open_in_memory().unwrap();
        let activity = with_post(&db);
        let proposal = db
            .proposals()
            .open(&activity, Kind::Comment)
            .unwrap()
            .unwrap();
        db.proposals()
            .propose(&proposal.id, &[written("a", true)])
            .unwrap();
        db.proposals().approve(&proposal.id, "a", 7_000).unwrap();

        assert!(
            db.proposals()
                .react(&proposal.id, Reaction::Love, 5_000)
                .unwrap()
        );

        let loved = db.proposals().get(&proposal.id).unwrap().unwrap();
        assert_eq!(loved.status, Status::Queued);
        assert_eq!(loved.reaction, Some(Reaction::Love));
    }

    #[test]
    fn unqueues_a_proposal_back_to_review_unless_it_is_on_its_way() {
        let db = Database::open_in_memory().unwrap();
        let activity = with_post(&db);
        let proposal = db
            .proposals()
            .open(&activity, Kind::Comment)
            .unwrap()
            .unwrap();
        db.proposals()
            .propose(&proposal.id, &[written("a", true)])
            .unwrap();
        // Not queued yet: nothing to take back.
        assert!(!db.proposals().unqueue(&proposal.id).unwrap());

        db.proposals().approve(&proposal.id, "a", 7_000).unwrap();
        assert!(db.proposals().unqueue(&proposal.id).unwrap());

        let back = db.proposals().get(&proposal.id).unwrap().unwrap();
        assert_eq!(back.status, Status::Proposed);
        assert_eq!(back.text, None);
        assert_eq!(back.scheduled_at, None);
        assert_eq!(back.choices.len(), 1);
        assert_eq!(db.proposals().next_due(9_000).unwrap(), None);

        // Approved again and claimed by a sender, it can no longer be taken back.
        db.proposals().approve(&proposal.id, "a", 7_000).unwrap();
        db.proposals().claim(&proposal.id, 7_000).unwrap();
        assert!(!db.proposals().unqueue(&proposal.id).unwrap());
    }

    #[test]
    fn fails_a_comment_cut_short_mid_send_rather_than_sending_it_again() {
        let db = Database::open_in_memory().unwrap();
        let activity = with_post(&db);
        let proposal = db
            .proposals()
            .open(&activity, Kind::Comment)
            .unwrap()
            .unwrap();
        db.proposals()
            .propose(&proposal.id, &[written("a", true)])
            .unwrap();
        db.proposals().approve(&proposal.id, "a", 7_000).unwrap();
        db.proposals().claim(&proposal.id, 7_000).unwrap();

        assert_eq!(db.proposals().fail_interrupted().unwrap(), 1);

        let failed = db.proposals().get(&proposal.id).unwrap().unwrap();
        assert_eq!(failed.status, Status::Failed);
        assert!(failed.error.unwrap().contains("check LinkedIn"));
        // Retried by the user, it is queued again and can be claimed afresh.
        assert!(db.proposals().retry(&proposal.id).unwrap());
        assert!(db.proposals().claim(&proposal.id, 9_000).unwrap());
    }

    #[test]
    fn get_returns_none_for_an_unknown_id() {
        let db = Database::open_in_memory().unwrap();

        assert_eq!(db.proposals().get("nope").unwrap(), None);
    }
}
