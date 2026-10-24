//! The style (docs/strategy.md, §4.5): the words and the form of what is written, the part
//! [`super::lint`] checks.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::text_enum;

/// The words and the form of what is written. Every setting is `None` while not set: in a
/// brief, the org's where it set one, else the member's, else the task's default
/// ([`super::brief::defaults`]).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default, rename_all = "camelCase", deny_unknown_fields)]
pub struct Style {
    /// The languages written in, each with how, up to 5.
    pub languages: Vec<Language>,
    /// Terms to use instead of others, up to 30.
    pub prefer: Vec<Preference>,
    /// Words and phrases never written, up to 50: "game-changer", "delve".
    pub avoid: Vec<String>,
    pub emoji: Option<Emoji>,
    /// The most hashtags a post has; a comment never has one ([`super::brief::defaults`]).
    pub hashtags: Option<u8>,
    /// The org's, or the member's, own hashtags, without the `#`, used first: "LedgerlyPayroll".
    pub own_hashtags: Vec<String>,
    pub links: Option<Links>,
    /// Whether a text may @-mention people.
    pub mentions: Option<bool>,
    pub length: Length,
    pub spelling: Option<Spelling>,
    /// How texts are laid out: "Short paragraphs; lists for steps; no Unicode bold."
    pub formatting: Option<String>,
}

/// A language written in, by its code ("en", "ar", "ar-eg"), and how. In JSON:
/// `{ "code": "ar", "notes": "Modern Standard, with the Egyptian names of payroll items." }`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default, rename_all = "camelCase", deny_unknown_fields)]
pub struct Language {
    pub code: String,
    pub notes: Option<String>,
}

/// A term to use, and those it replaces. In JSON:
/// `{ "term": "customers", "insteadOf": ["users", "clients"] }`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default, rename_all = "camelCase", deny_unknown_fields)]
pub struct Preference {
    pub term: String,
    pub instead_of: Vec<String>,
}

/// The most characters a text has, by what it is.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default, rename_all = "camelCase", deny_unknown_fields)]
pub struct Length {
    /// A comment or a reply on a lead's activity.
    pub comment: Option<u32>,
    /// A post on one of the org's or a member's channels.
    pub post: Option<u32>,
}

/// How many emoji a text may have.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Emoji {
    Never,
    /// Only where what it answers has some: today's rule for comments (`emojiOnlyIfTheyUseThem`),
    /// which [`super::lint`] cannot check, as it does not see what is answered.
    Mirror,
    /// Two at most ([`SPARING`]).
    Sparing,
    Free,
}

text_enum!(Emoji {
    Never => "never",
    Mirror => "mirror",
    Sparing => "sparing",
    Free => "free",
});

/// The most emoji a [`Emoji::Sparing`] text has.
pub const SPARING: usize = 2;

/// Where a post's link goes; a comment never has one ([`super::brief::defaults`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Links {
    InPost,
    /// In the post's first comment, so the platform does not show the post to fewer people for
    /// leading them away.
    FirstComment,
    Never,
}

text_enum!(Links {
    InPost => "in-post",
    FirstComment => "first-comment",
    Never => "never",
});

/// Whose spelling English follows: "organize" or "organise".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Spelling {
    Us,
    Uk,
}

text_enum!(Spelling {
    Us => "us",
    Uk => "uk",
});
