//! A proposal as it is read ([`Proposal`], with its [`Choice`]s).

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::{Kind, Status, Suggestion};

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
