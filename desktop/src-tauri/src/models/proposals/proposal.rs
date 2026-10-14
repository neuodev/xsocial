//! A proposal as it is read ([`Proposal`], with its [`Choice`]s), and what goes into one: the
//! choices Claude wrote ([`Written`]) and what approving it schedules ([`Approval`]).

use rusqlite::Row;
use schemars::JsonSchema;
use serde::Serialize;

use super::{Kind, Maker, Part, Reaction, Status, Suggestion};

/// One comment (or reply) Claude proposed, as stored.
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
    pub(super) fn from_row(row: &Row) -> rusqlite::Result<Self> {
        Ok(Self {
            id: row.get("id")?,
            position: row.get("position")?,
            text: row.get("text")?,
            reason: row.get("reason")?,
            pick: row.get("pick")?,
        })
    }
}

/// A choice as Claude wrote it, before it is stored (its id and position come then).
#[derive(Debug, Clone, PartialEq)]
pub struct Written {
    pub text: String,
    pub reason: String,
    pub pick: bool,
}

/// What approving a proposal schedules: the comment's text and when it is due, and when the
/// reaction and the repost are; `None` for a part it does not schedule. src/approval.rs decides
/// it, e.g. for a post that will get a like and a comment, approved at 10:00:
///
/// ```text
/// Approval { reaction_at: Some(10:14), repost_at: None, comment: Some(("Nice!", 10:31)) }
/// ```
#[derive(Debug, Clone, PartialEq)]
pub struct Approval {
    pub comment: Option<(String, i64)>,
    pub reaction_at: Option<i64>,
    pub repost_at: Option<i64>,
}

/// A proposal, with its choices. The columns of each part (what it will do, when it is due, when
/// it was done) are drawn in the module's overview (mod.rs).
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Proposal {
    pub id: String,
    pub activity_id: String,
    pub kind: Kind,
    pub status: Status,
    /// Claude's choices, in its order; empty until it has written them, and for a post the user
    /// or Claude chose not to comment on.
    pub choices: Vec<Choice>,
    /// What Claude suggests doing with the post; `None` for a reply, and for a proposal written
    /// before Claude suggested one.
    pub suggestion: Option<Suggestion>,
    /// The reaction it will give the post, and whether it will repost it: the suggestion's, as
    /// the user left them in review. `None` and false for a reply.
    pub planned_reaction: Option<Reaction>,
    pub planned_repost: bool,
    /// When the reaction and the repost are due: set once approved, or before that when the user
    /// lets the app make them on its own (Settings); cleared once made.
    pub reaction_due_at: Option<i64>,
    pub repost_due_at: Option<i64>,
    /// The comment: the approved choice as the user left it, and when it is due; set once
    /// approved.
    pub text: Option<String>,
    pub scheduled_at: Option<i64>,
    /// When the comment was published, as which comment on LinkedIn (its URN), and who made it.
    /// A comment made by hand has the text the user wrote, and no URN when the user marked it
    /// done themselves.
    pub published_at: Option<i64>,
    pub linkedin_urn: Option<String>,
    pub commented_by: Option<Maker>,
    /// The reaction given to the post, when, and who gave it.
    pub reaction: Option<Reaction>,
    pub reacted_at: Option<i64>,
    pub reacted_by: Option<Maker>,
    /// When the post was reposted, and who reposted it.
    pub reposted_at: Option<i64>,
    pub reposted_by: Option<Maker>,
    /// Why it failed; set when it did.
    pub error: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
}

impl Proposal {
    /// The row alone; its choices are read by a second query (`Proposals::with_choices`).
    pub(super) fn from_row(row: &Row) -> rusqlite::Result<Self> {
        Ok(Self {
            id: row.get("id")?,
            activity_id: row.get("activity_id")?,
            kind: row.get("kind")?,
            status: row.get("status")?,
            choices: Vec::new(),
            suggestion: Suggestion::from_columns(
                row.get("suggested_reaction")?,
                row.get("suggested_action")?,
                row.get("suggestion_reason")?,
            )?,
            planned_reaction: row.get("planned_reaction")?,
            planned_repost: row.get("planned_repost")?,
            reaction_due_at: row.get("reaction_due_at")?,
            repost_due_at: row.get("repost_due_at")?,
            text: row.get("text")?,
            scheduled_at: row.get("scheduled_at")?,
            published_at: row.get("published_at")?,
            linkedin_urn: row.get("linkedin_urn")?,
            commented_by: row.get("commented_by")?,
            reaction: row.get("reaction")?,
            reacted_at: row.get("reacted_at")?,
            reacted_by: row.get("reacted_by")?,
            reposted_at: row.get("reposted_at")?,
            reposted_by: row.get("reposted_by")?,
            error: row.get("error")?,
            created_at: row.get("created_at")?,
            updated_at: row.get("updated_at")?,
        })
    }

    /// The parts scheduled and not made yet, in the order they go out: "Post now" sends them in
    /// this order. The comment counts once approved (it has its text) until it is published.
    ///
    /// | due                                        | pending                     |
    /// | ------------------------------------------ | --------------------------- |
    /// | reaction, repost, comment approved         | reaction, repost, comment   |
    /// | comment published, repost due              | repost                      |
    /// | reaction due on its own, in review         | reaction                    |
    /// | nothing (in review, nothing planned)       | none                        |
    pub fn pending(&self) -> Vec<Part> {
        let comment = self.text.is_some() && self.published_at.is_none();
        [
            (Part::Reaction, self.reaction_due_at.is_some()),
            (Part::Repost, self.repost_due_at.is_some()),
            (Part::Comment, comment),
        ]
        .into_iter()
        .filter_map(|(part, due)| due.then_some(part))
        .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::proposals::fixtures::reviewed;

    #[test]
    fn has_nothing_pending_in_review_until_something_is_due() {
        assert!(reviewed().pending().is_empty());
    }

    #[test]
    fn lists_what_is_pending_in_the_order_it_goes_out() {
        let approved = Proposal {
            status: Status::Queued,
            text: Some("Nice!".to_string()),
            scheduled_at: Some(30),
            reaction_due_at: Some(10),
            repost_due_at: Some(20),
            ..reviewed()
        };

        assert_eq!(
            approved.pending(),
            [Part::Reaction, Part::Repost, Part::Comment]
        );
    }

    #[test]
    fn drops_the_comment_once_published_and_a_part_once_made() {
        // The reaction made (its due time cleared), the comment out, the repost still due.
        let half_done = Proposal {
            status: Status::Queued,
            text: Some("Nice!".to_string()),
            scheduled_at: Some(30),
            published_at: Some(31),
            linkedin_urn: Some("urn:li:comment:1".to_string()),
            reaction: Some(Reaction::Like),
            reacted_at: Some(11),
            repost_due_at: Some(40),
            ..reviewed()
        };

        assert_eq!(half_done.pending(), [Part::Repost]);
    }
}
