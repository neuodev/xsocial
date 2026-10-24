//! A member's own strategy (docs/strategy.md, §5), on top of the org's: who they are, what they
//! post about, and how they sound. They write it; every member reads it.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::examples::Example;
use super::pillars::Pillar;
use super::style::Style;
use super::voice::Voice;
use crate::text_enum;

/// A member's own strategy. In JSON:
///
/// ```json
/// { "role": "Head of Payroll Compliance", "expertise": ["Egyptian labour law"],
///   "goals": ["thought-leadership"], "orgPillars": [{ "id": "fear", "share": 70 }],
///   "voice": { "tone": { "serious": -1 } }, "instructions": "Write as me, in first person." }
/// ```
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default, rename_all = "camelCase", deny_unknown_fields)]
pub struct MemberStrategy {
    /// "Head of Payroll Compliance".
    pub role: Option<String>,
    /// What they know best, up to 5.
    pub expertise: Vec<String>,
    /// What may be said about them, up to 20: their side of `noInventedFacts`.
    pub facts: Vec<Fact>,
    /// Why they post.
    pub goals: Vec<Aim>,
    /// The org's pillars they speak to, each with their own share if they gave one.
    pub org_pillars: Vec<Pick>,
    /// Their own pillars, up to 3.
    pub pillars: Vec<Pillar>,
    pub voice: Voice,
    pub style: Style,
    /// Up to 10.
    pub examples: Vec<Example>,
    /// Anything else, in free text, as the instructions they kept before (`member_settings`).
    pub instructions: Option<String>,
}

/// A fact about a member, and where it comes from in their knowledge. In JSON:
/// `{ "text": "12 years at PwC Cairo", "source": "files/cv.pdf" }`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default, rename_all = "camelCase", deny_unknown_fields)]
pub struct Fact {
    pub text: String,
    pub source: Option<String>,
}

/// One of the org's pillars a member speaks to, by its id, with their share of it, in %. In
/// JSON: `{ "id": "fear", "share": 50 }`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default, rename_all = "camelCase", deny_unknown_fields)]
pub struct Pick {
    pub id: String,
    pub share: Option<u8>,
}

/// Why a member posts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Aim {
    /// To be known for what they know.
    ThoughtLeadership,
    Hiring,
    Sales,
    Community,
}

text_enum!(Aim {
    ThoughtLeadership => "thought-leadership",
    Hiring => "hiring",
    Sales => "sales",
    Community => "community",
});
