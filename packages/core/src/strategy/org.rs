//! The org's strategy (docs/strategy.md, §4): what it says, how it says it, and what it shows as
//! right and wrong. Its admins write it; every member reads it. The parts members have too live
//! in their own modules (pillars, voice, style, examples); those only the org has are here.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::examples::Example;
use super::pillars::Pillar;
use super::style::Style;
use super::voice::Voice;

/// The org's strategy. Every part may be empty, and every field left out of the JSON: an org
/// fills its strategy a part at a time. In JSON, one with its positioning and tone only:
///
/// ```json
/// { "positioning": { "oneLiner": "Payroll for teams of 5–200 in Egypt and the Gulf.",
///                    "category": "payroll software" },
///   "voice": { "tone": { "serious": 1, "formal": 0 } } }
/// ```
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default, rename_all = "camelCase", deny_unknown_fields)]
pub struct Strategy {
    pub positioning: Positioning,
    /// Who reads the org, up to 4.
    pub audiences: Vec<Audience>,
    pub messaging: Messaging,
    /// What it posts about, up to 5.
    pub pillars: Vec<Pillar>,
    /// How it sounds on its own channels, and on a member's where they left a part empty.
    pub voice: Voice,
    pub style: Style,
    /// Posts that get it right, and wrong, up to 10.
    pub examples: Vec<Example>,
    /// What posting is for, up to 5.
    pub goals: Vec<Goal>,
    /// How often, and how, on each channel, up to 10.
    pub channels: Vec<ChannelNote>,
    /// The library's `design-system` assets (docs/content.md, §4.3) that visuals follow, by id.
    pub design_system: Vec<String>,
}

/// Where the org stands (after April Dunford's positioning). In JSON:
///
/// ```json
/// { "oneLiner": "Payroll for teams of 5–200 in Egypt and the Gulf, run in an afternoon.",
///   "category": "payroll software",
///   "alternatives": [{ "name": "spreadsheets", "why": "free, until the first fine" }],
///   "differentiators": [{ "attribute": "files social insurance itself",
///                         "value": "no month-end trip to the office" }] }
/// ```
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default, rename_all = "camelCase", deny_unknown_fields)]
pub struct Positioning {
    /// What the org does, for whom, in one line.
    pub one_liner: Option<String>,
    /// The market it is in, as its buyers would name it.
    pub category: Option<String>,
    /// What its customers would use without it, up to 8.
    pub alternatives: Vec<Alternative>,
    /// What only it does, and what that gives its customers, up to 6.
    pub differentiators: Vec<Differentiator>,
}

/// What a customer would use instead, and why they do.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default, rename_all = "camelCase", deny_unknown_fields)]
pub struct Alternative {
    pub name: String,
    pub why: Option<String>,
}

/// Something only the org does (`attribute`), and what it gives (`value`).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default, rename_all = "camelCase", deny_unknown_fields)]
pub struct Differentiator {
    pub attribute: String,
    pub value: String,
}

/// One kind of reader. In JSON:
///
/// ```json
/// { "id": "founders", "name": "Founder-CEO of a 20-person startup", "roles": ["CEO", "COO"],
///   "goals": ["payroll off their plate"], "pains": ["fines"],
///   "objections": ["switching mid-year"], "primary": true }
/// ```
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default, rename_all = "camelCase", deny_unknown_fields)]
pub struct Audience {
    /// Unique in its strategy, for pillars to name it by.
    pub id: String,
    pub name: String,
    /// Up to 5 each.
    pub roles: Vec<String>,
    pub goals: Vec<String>,
    pub pains: Vec<String>,
    pub objections: Vec<String>,
    /// Whether it is the audience the org writes for first.
    pub primary: bool,
}

/// What the org says (the messaging house): its value proposition, and its key messages, each
/// with the proof that lets it be said.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default, rename_all = "camelCase", deny_unknown_fields)]
pub struct Messaging {
    pub value_proposition: Option<String>,
    /// Up to 5.
    pub messages: Vec<Message>,
}

/// A key message and its proof points, up to 5.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default, rename_all = "camelCase", deny_unknown_fields)]
pub struct Message {
    pub text: String,
    pub proof: Vec<Proof>,
}

/// A fact about the org a writer may state: the only kind it may (`noInventedFacts`). In JSON:
///
/// ```json
/// { "claim": "1,200 companies run payroll on Ledgerly", "evidence": "billing, October 2026",
///   "source": "https://ledgerly.example/customers", "asOf": "2026-10" }
/// ```
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default, rename_all = "camelCase", deny_unknown_fields)]
pub struct Proof {
    pub claim: String,
    /// What shows it: a number, a customer, a study.
    pub evidence: Option<String>,
    /// Where it is shown: a URL, or a library asset as `asset:<id>`.
    pub source: Option<String>,
    /// The month it was true in, `YYYY-MM`.
    pub as_of: Option<String>,
}

/// What posting is for, and how it is measured. In JSON:
/// `{ "what": "demo requests from LinkedIn", "measure": "40 a quarter" }`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default, rename_all = "camelCase", deny_unknown_fields)]
pub struct Goal {
    pub what: String,
    pub measure: Option<String>,
}

/// How often, and how, to post on a channel, by its Publora id or its platform. In JSON:
/// `{ "channel": "linkedin-Tz9W5i6ZYG", "cadence": "3 a week", "notes": "Documents do best." }`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default, rename_all = "camelCase", deny_unknown_fields)]
pub struct ChannelNote {
    pub channel: String,
    pub cadence: Option<String>,
    pub notes: Option<String>,
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::strategy::ledgerly;

    #[test]
    fn reads_an_empty_strategy_as_every_part_empty() {
        let strategy: Strategy = serde_json::from_value(json!({})).unwrap();

        assert_eq!(strategy, Strategy::default());
    }

    #[test]
    fn reads_a_strategy_part_filled() {
        let strategy: Strategy = serde_json::from_value(json!({
            "voice": { "tone": { "serious": 1 } }
        }))
        .unwrap();

        assert_eq!(strategy.voice.tone.serious, Some(1));
        assert_eq!(strategy.voice.tone.formal, None);
        assert!(strategy.pillars.is_empty());
    }

    #[test]
    fn refuses_a_field_it_does_not_know() {
        let read = serde_json::from_value::<Strategy>(json!({ "guardrails": [] }));

        assert!(read.is_err());
    }

    #[test]
    fn writes_what_it_reads() {
        let org = ledgerly::org();
        let written = serde_json::to_value(&org).unwrap();

        assert_eq!(written["style"]["links"], "first-comment");
        assert_eq!(written["voice"]["tone"]["matterOfFact"], 1);
        assert_eq!(serde_json::from_value::<Strategy>(written).unwrap(), org);
    }
}
