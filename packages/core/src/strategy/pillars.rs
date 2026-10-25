//! Pillars: the themes the org, or a member, posts about (docs/strategy.md, §4.3), each for an
//! audience and a purpose, with its target share of posts.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::text_enum;

/// A theme the org, or a member, posts about. In JSON:
///
/// ```json
/// { "id": "fear", "name": "Payroll without fear",
///   "about": "The rules, deadlines and fines, made plain.", "audienceIds": ["founders"],
///   "goal": "trust", "share": 40, "topics": ["social insurance changes in 2027"],
///   "formats": ["text", "document"] }
/// ```
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default, rename_all = "camelCase", deny_unknown_fields)]
pub struct Pillar {
    /// Unique in its strategy, for examples and members to name it by.
    pub id: String,
    pub name: String,
    pub about: Option<String>,
    /// The org's audiences it is for.
    pub audience_ids: Vec<String>,
    pub goal: Option<Purpose>,
    /// Its target share of posts, in %: the shares given add up to 100 at most, and to exactly
    /// 100 once every pillar has one.
    pub share: Option<u8>,
    /// Up to 10.
    pub topics: Vec<String>,
    pub formats: Vec<Format>,
}

/// What a pillar is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Purpose {
    /// To be known by more of the audience.
    Awareness,
    /// To be believed: expertise, proof, openness.
    Trust,
    /// To be asked for: demos, sign-ups, calls.
    Demand,
    /// To be joined: the people the org hires.
    Hiring,
    /// To be talked with: the people around the org's work.
    Community,
}

text_enum!(Purpose {
    Awareness => "awareness",
    Trust => "trust",
    Demand => "demand",
    Hiring => "hiring",
    Community => "community",
});

/// What a pillar's posts are made of, as publications' media kinds are, with plain text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Text,
    Image,
    Video,
    /// A PDF, shown on LinkedIn as pages to swipe.
    Document,
}

text_enum!(Format {
    Text => "text",
    Image => "image",
    Video => "video",
    Document => "document",
});
