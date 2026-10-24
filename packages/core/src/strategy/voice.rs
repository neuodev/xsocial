//! The voice (docs/strategy.md, §4.4): how a strategy sounds, as traits shown on real
//! sentences, a tone on four scales, and how the tone shifts by situation.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// How a strategy sounds: its traits, its tone, and how the tone shifts.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default, rename_all = "camelCase", deny_unknown_fields)]
pub struct Voice {
    /// Up to 4 for the org, 3 for a member.
    pub traits: Vec<Trait>,
    pub tone: Tone,
    /// Up to 6.
    pub situations: Vec<Situation>,
}

/// A trait, as what it is and is not, shown on a real sentence. In JSON:
///
/// ```json
/// { "is": "plain-spoken", "isNot": "blunt",
///   "example": "The fine is EGP 10,000. Here's how to avoid it." }
/// ```
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default, rename_all = "camelCase", deny_unknown_fields)]
pub struct Trait {
    pub is: String,
    pub is_not: Option<String>,
    pub example: Option<String>,
}

/// The tone on Nielsen Norman's four scales, each from −2 to +2, toward the scale's first word
/// when positive: `serious` +2 is most serious, −2 most funny. `None` for a scale not set. In
/// JSON: `{ "serious": 1, "formal": 0, "respectful": 1, "matterOfFact": 1 }`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default, rename_all = "camelCase", deny_unknown_fields)]
pub struct Tone {
    /// Serious (+) or funny (−).
    pub serious: Option<i8>,
    /// Formal (+) or casual (−).
    pub formal: Option<i8>,
    /// Respectful (+) or irreverent (−).
    pub respectful: Option<i8>,
    /// Matter-of-fact (+) or enthusiastic (−).
    pub matter_of_fact: Option<i8>,
}

/// How the tone shifts in a situation. In JSON:
/// `{ "when": "an outage", "how": "Own it first; no jokes." }`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default, rename_all = "camelCase", deny_unknown_fields)]
pub struct Situation {
    pub when: String,
    pub how: String,
}
