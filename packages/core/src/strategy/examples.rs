//! Examples (docs/strategy.md, §4.6): posts that get it right, or wrong, each saying why, which
//! teach a writer more than any adjective.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::text_enum;

/// A post that gets it right, or wrong: a ref (docs/content.md, §4.2) or a text, and why. In
/// JSON: `{ "refId": "…", "verdict": "good", "pillarId": "fear", "why": "One fine, one fix." }`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Example {
    #[serde(default)]
    pub ref_id: Option<String>,
    #[serde(default)]
    pub text: Option<String>,
    pub verdict: Verdict,
    /// The pillar it shows; `None` for one about the voice.
    #[serde(default)]
    pub pillar_id: Option<String>,
    pub why: String,
}

/// Whether an example is one to follow or one to avoid.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Good,
    Bad,
}

text_enum!(Verdict {
    Good => "good",
    Bad => "bad",
});
