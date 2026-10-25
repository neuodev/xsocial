//! A strategy's versions (docs/strategy.md, §9): every save keeps a new one, and the latest is
//! the strategy. The shapes the API answers and the desktop reads, the same for the org's
//! strategy and a member's (`T`: [`super::org::Strategy`] or [`super::member::MemberStrategy`]).

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// A version of a strategy: its number, from 1, and who saved it, when. In JSON:
/// `{ "id": "0d6b0e8e-…", "number": 3, "savedBy": "<user>", "savedAt": 1792000000000 }`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Version {
    pub id: String,
    pub number: u32,
    pub saved_by: String,
    pub saved_at: i64,
}

/// A strategy and the version it is. In JSON, one never saved:
/// `{ "strategy": {}, "version": null }`, the strategy empty; once saved:
/// `{ "strategy": { "positioning": { … }, … }, "version": { "number": 3, … } }`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Versioned<T> {
    pub strategy: T,
    /// `None` until its first save.
    pub version: Option<Version>,
}

/// What is being edited of a strategy, saved as it is typed, until it is published as its next
/// version (or discarded). Never checked against the strategy's limits: a half-written pillar is
/// fine here, and refused only when published. In JSON:
/// `{ "strategy": { … }, "basedOn": "0d6b0e8e-…", "updatedBy": "<user>", "updatedAt": 1792… }`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Draft<T> {
    pub strategy: T,
    /// The version it was started from; `None` for a strategy never published.
    pub based_on: Option<String>,
    /// Who saved it last, and when.
    pub updated_by: String,
    pub updated_at: i64,
}

/// A page of a strategy's versions, each whole, the latest first, and where the next page
/// starts (`None` after the last), as every list is paged (AGENTS.md).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct History<T> {
    pub versions: Vec<Versioned<T>>,
    pub next: Option<String>,
}
