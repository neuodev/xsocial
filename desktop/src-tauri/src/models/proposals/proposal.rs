//! A proposal as it is read ([`Proposal`], with its [`Choice`]s).

use rusqlite::Row;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::{Kind, Status, Suggestion, suggestion};

/// One comment (or reply) Claude proposed, as stored.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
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

/// What Claude proposed for an activity, with its choices: nothing the user did with it, which is
/// in its schedules and the activity's engagements.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Proposal {
    pub id: String,
    pub activity_id: String,
    pub kind: Kind,
    pub status: Status,
    /// Claude's choices, in its order; empty until it has written them, and for a post Claude
    /// suggests no comment on.
    pub choices: Vec<Choice>,
    /// What Claude suggests doing with the post; `None` for a reply, and for a proposal written
    /// before Claude suggested one.
    pub suggestion: Option<Suggestion>,
    /// Why writing it failed; set when it did.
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
            suggestion: suggestion::from_columns(
                row.get("suggested_reaction")?,
                row.get("suggested_action")?,
                row.get("suggestion_reason")?,
            )?,
            error: row.get("error")?,
            created_at: row.get("created_at")?,
            updated_at: row.get("updated_at")?,
        })
    }
}
