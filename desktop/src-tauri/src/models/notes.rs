//! What the user taught Claude about engaging with one lead, e.g. "Keep it short, she hates
//! long comments". It is about the lead, never one proposal: every proposal for that lead is
//! written with all of it, oldest first, so a later note can refine an earlier one.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Note {
    pub id: String,
    pub lead_id: String,
    pub text: String,
    pub created_at: i64,
}
