//! Ranking and tagging an activity, in the same answer as its proposal (src/engagement.rs): how
//! much it matters to the user, high, medium or low, and which of their tags it gets, both by
//! what the user said each level and each tag means (Settings, models::settings'
//! `ImportanceLevels` and models::tags).
//!
//! Claude judges them the way it checks its comments: as Attentive Reasoning Queries. Each level
//! the user described and each tag is a field of the answer's schema, the user's description as
//! its question, which Claude fills with its `evidence` from the activity before its verdict.
//! Only then does it pick the level. So it meets every description at the moment it decides,
//! rather than recalling a list, and a field cannot be skipped the way a line in a prompt can.
//! [`read`] then holds Claude to its own verdicts: a level its check says does not fit is
//! refused, and the tags are those it said apply, with no separate list to contradict them.
//!
//! For a user who described high as "A lead's launch or funding" and low as "Job posts", with
//! one tag "Hiring", a job post is answered:
//!
//! ```json
//! "importance": {
//!   "high": { "evidence": "It shares a job opening, no launch or funding.", "fits": false },
//!   "low": { "evidence": "It is a job post: \"We're hiring a DevOps engineer\".", "fits": true },
//!   "level": "low"
//! },
//! "tags": {
//!   "tag1": { "evidence": "The lead's company is hiring.", "applies": true }
//! }
//! ```
//!
//! and stored as low, tagged "Hiring".

use std::collections::BTreeMap;

use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::db::Database;
use crate::models::activities::Importance;
use crate::models::settings::ImportanceLevels;
use crate::models::tags::Tag;

/// What the user said the levels and tags mean, which every activity is judged by.
#[derive(Debug, Clone, Default)]
pub struct Criteria {
    pub levels: ImportanceLevels,
    pub tags: Vec<Tag>,
}

impl Criteria {
    /// As the user left them in Settings.
    pub fn load(db: &Database) -> rusqlite::Result<Self> {
        Ok(Self {
            levels: db.settings().importance_levels()?,
            tags: db.tags().list()?,
        })
    }

    /// The levels the user described, from the most to the least, each with its description.
    ///
    /// | high          | medium | low          | described                     |
    /// | ------------- | ------ | ------------ | ----------------------------- |
    /// | "A launch."   | none   | "Job posts." | high "A launch.", low "Job posts." |
    /// | none          | none   | none         | none: the activity is not ranked |
    fn described(&self) -> Vec<(Importance, &str)> {
        Importance::ALL
            .into_iter()
            .filter_map(|level| self.levels.of(level).map(|text| (level, text)))
            .collect()
    }

    /// The levels Claude may pick: those described, and medium always, as what fits neither high
    /// nor low; none when nothing is described.
    ///
    /// | described     | allowed               |
    /// | ------------- | --------------------- |
    /// | high, low     | high, medium, low     |
    /// | low           | medium, low           |
    /// | medium        | medium                |
    /// | none          | none                  |
    fn allowed(&self) -> Vec<Importance> {
        let described = self.described();
        if described.is_empty() {
            return Vec::new();
        }
        Importance::ALL
            .into_iter()
            .filter(|level| {
                *level == Importance::Medium
                    || described.iter().any(|(described, _)| described == level)
            })
            .collect()
    }
}

/// What Claude reads about the `importance` it judges. In the schema rather than the system
/// prompt, as engagement.rs's `SUMMARY` is, so it costs nothing when the user described no level.
const IMPORTANCE: &str = "Before writing anything, rank the activity you answer by how much it \
                          matters to the user: the lead's post, the post they reposted, or their \
                          comment with the post it is on; never your proposal. Each level the user \
                          described is a check: first its `evidence`, then whether it `fits`, \
                          reading the user's description literally, as a test: the activity fits \
                          when it is what the description says, not when it merely touches the \
                          same subject. Last, the `level`: one whose check fits, the one that fits \
                          best when several do, or medium when neither high nor low fits.";

/// What Claude reads about the `tags` it judges, as for [`IMPORTANCE`].
const TAGS: &str = "Then tag the activity you answer, judged as for its importance. Each of the \
                    user's tags is a check: first its `evidence`, then whether it `applies`, \
                    reading the tag's description literally, as a test: it applies when the \
                    activity is what the description says, not when it merely touches the same \
                    subject. Any number of tags may apply, or none.";

/// What Claude reads about each check's `evidence`, which it writes before its verdict.
const EVIDENCE: &str = "First, in a sentence: what in the activity speaks for or against it, \
                        quoted or pointed to.";

/// The fields this module adds to the answer's schema, in the order Claude writes them, for
/// engagement.rs's `schema` to place after the summary: `importance` when the user described a
/// level, `tags` when they defined one; nothing otherwise.
pub fn properties(criteria: &Criteria) -> Vec<(String, Value)> {
    let importance = importance_schema(criteria).map(|schema| ("importance".to_string(), schema));
    let tags = tags_schema(&criteria.tags).map(|schema| ("tags".to_string(), schema));
    importance.into_iter().chain(tags).collect()
}

/// One check: the question, then the `evidence` and the verdict, `fits` for a level and
/// `applies` for a tag, evidence first so Claude reasons before it decides.
///
/// ```json
/// { "type": "object", "description": "Does the activity fit …?",
///   "properties": { "evidence": { … }, "fits": { "type": "boolean" } },
///   "required": ["evidence", "fits"], "additionalProperties": false }
/// ```
fn check(question: String, verdict: &str) -> Value {
    json!({
        "type": "object",
        "description": question,
        "properties": {
            "evidence": { "type": "string", "minLength": 1, "description": EVIDENCE },
            (verdict): { "type": "boolean" },
        },
        "required": ["evidence", verdict],
        "additionalProperties": false,
    })
}

/// The `importance` field: a check per described level, from the most to the least, then the
/// `level`, one of [`Criteria::allowed`]. `None` when the user described no level.
fn importance_schema(criteria: &Criteria) -> Option<Value> {
    let allowed = criteria.allowed();
    if allowed.is_empty() {
        return None;
    }
    let checks = criteria.described().into_iter().map(|(level, text)| {
        let question = format!(
            "Does the activity fit what the user calls {} importance: {text:?}?",
            level.as_str()
        );
        (level.as_str().to_string(), check(question, "fits"))
    });
    let level = (
        "level".to_string(),
        json!({ "enum": allowed.iter().map(|level| level.as_str()).collect::<Vec<_>>() }),
    );
    let properties: Map<String, Value> = checks.chain([level]).collect();
    let required: Vec<&String> = properties.keys().collect();
    Some(json!({
        "type": "object",
        "description": IMPORTANCE,
        "properties": properties,
        "required": required,
        "additionalProperties": false,
    }))
}

/// The `tags` field: a check per tag, keyed `tag1`, `tag2`, … in the order the user added them,
/// each quoting its name and description; the keys stay plain, whatever language a name is in.
/// `None` when the user defined no tag.
fn tags_schema(tags: &[Tag]) -> Option<Value> {
    if tags.is_empty() {
        return None;
    }
    let properties: Map<String, Value> = (1..)
        .zip(tags)
        .map(|(number, tag)| {
            let question = format!(
                "Does the user's tag {:?} apply: {:?}?",
                tag.name, tag.description
            );
            (format!("tag{number}"), check(question, "applies"))
        })
        .collect();
    let required: Vec<&String> = properties.keys().collect();
    Some(json!({
        "type": "object",
        "description": TAGS,
        "properties": properties,
        "required": required,
        "additionalProperties": false,
    }))
}

/// What Claude judged of the activity, to store with its proposal.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Ranked {
    /// `None` when the user described no level.
    pub importance: Option<Importance>,
    /// The ids of the tags that apply, in the user's order; empty when none does, or there are
    /// none.
    pub tag_ids: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ImportanceAnswer {
    #[serde(default)]
    high: Option<Fits>,
    #[serde(default)]
    medium: Option<Fits>,
    #[serde(default)]
    low: Option<Fits>,
    level: Importance,
}

impl ImportanceAnswer {
    fn check(&self, level: Importance) -> Option<&Fits> {
        match level {
            Importance::High => self.high.as_ref(),
            Importance::Medium => self.medium.as_ref(),
            Importance::Low => self.low.as_ref(),
        }
    }

    // Whether Claude said `level` fits; false for a level it did not check.
    fn fits(&self, level: Importance) -> bool {
        self.check(level).is_some_and(|check| check.fits)
    }
}

// The evidence guides Claude, not the user, so only the verdict is read.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Fits {
    #[allow(dead_code)]
    evidence: String,
    fits: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Applies {
    #[allow(dead_code)]
    evidence: String,
    applies: bool,
}

/// Takes what this module asked for out of Claude's answer (`importance`, `tags`) and reads it,
/// returning it with the rest of the answer for engagement.rs's `read`. The deterministic guard
/// behind Claude's own checks: it holds the level to them, and takes the tags from them.
///
/// | answer (high and low described, tags "Hiring", "Funding")    | result                        |
/// | ------------------------------------------------------------ | ----------------------------- |
/// | low fits, `"level": "low"`; tag1 applies, tag2 does not      | low, ["Hiring"'s id]          |
/// | high and low fit, `"level": "high"`                          | high                          |
/// | neither fits, `"level": "medium"`                            | medium (the fallback)         |
/// | low does not fit, `"level": "low"`                           | `Err("importance is low, but its own check says low does not fit")` |
/// | high fits, `"level": "medium"`                               | `Err("importance is medium, but high fits")` |
/// | no `importance`, or no check of `low`                        | `Err`                         |
/// | no `tags`, or `tag2` missing, or a `tag3`                    | `Err`                         |
/// | nothing described or defined, and nothing answered           | `None`, no tags               |
pub fn read(answer: Value, criteria: &Criteria) -> Result<(Ranked, Value), String> {
    let Value::Object(mut fields) = answer else {
        return Err("the answer is not an object".to_string());
    };
    let importance = importance(fields.remove("importance"), criteria)?;
    let tag_ids = tagged(fields.remove("tags"), &criteria.tags)?;
    Ok((
        Ranked {
            importance,
            tag_ids,
        },
        Value::Object(fields),
    ))
}

// The level Claude picked, held to its own checks ([`read`]); `None` when none was asked for.
fn importance(answer: Option<Value>, criteria: &Criteria) -> Result<Option<Importance>, String> {
    let asked = !criteria.allowed().is_empty();
    let answer = match (answer, asked) {
        (None, false) => return Ok(None),
        (Some(_), false) => return Err("importance was not asked for".to_string()),
        (None, true) => return Err("the activity has no importance".to_string()),
        (Some(answer), true) => {
            ImportanceAnswer::deserialize(answer).map_err(|error| format!("importance: {error}"))?
        }
    };
    let described: Vec<Importance> = criteria
        .described()
        .into_iter()
        .map(|(level, _)| level)
        .collect();
    for level in Importance::ALL {
        let checked = answer.check(level).is_some();
        let name = level.as_str();
        match (described.contains(&level), checked) {
            (true, false) => return Err(format!("importance did not check {name}")),
            (false, true) => return Err(format!("importance checked {name}, never described")),
            _ => {}
        }
    }
    let level = answer.level;
    let name = level.as_str();
    match level {
        Importance::Medium if answer.fits(Importance::Medium) => Ok(Some(level)),
        Importance::Medium => match [Importance::High, Importance::Low]
            .into_iter()
            .find(|other| answer.fits(*other))
        {
            None => Ok(Some(level)),
            Some(other) => Err(format!("importance is medium, but {} fits", other.as_str())),
        },
        _ if answer.fits(level) => Ok(Some(level)),
        _ => Err(format!(
            "importance is {name}, but its own check says {name} does not fit"
        )),
    }
}

// The ids of the tags Claude said apply, in the user's order ([`read`]); none when the user
// defined none.
fn tagged(answer: Option<Value>, tags: &[Tag]) -> Result<Vec<String>, String> {
    let answer = match (answer, tags.is_empty()) {
        (None, true) => return Ok(Vec::new()),
        (Some(_), true) => return Err("tags were not asked for".to_string()),
        (None, false) => return Err("the activity's tags were not checked".to_string()),
        (Some(answer), false) => BTreeMap::<String, Applies>::deserialize(answer)
            .map_err(|error| format!("tags: {error}"))?,
    };
    if answer.len() > tags.len() {
        return Err(format!(
            "tags checked {} tags, but there are {}",
            answer.len(),
            tags.len()
        ));
    }
    (1..)
        .zip(tags)
        .filter_map(|(number, tag)| match answer.get(&format!("tag{number}")) {
            None => Some(Err(format!(
                "tags did not check tag{number} ({:?})",
                tag.name
            ))),
            Some(check) => check.applies.then(|| Ok(tag.id.clone())),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tag(id: &str, name: &str) -> Tag {
        Tag {
            id: id.to_string(),
            name: name.to_string(),
            description: format!("About {name}."),
            priority: None,
            created_at: 1,
        }
    }

    // High and low described, medium not; the tags "Hiring" and "Funding".
    fn criteria() -> Criteria {
        Criteria {
            levels: ImportanceLevels {
                high: Some("A lead's launch or funding.".to_string()),
                medium: None,
                low: Some("Job posts.".to_string()),
            },
            tags: vec![tag("t1", "Hiring"), tag("t2", "Funding")],
        }
    }

    fn fits(fits: bool) -> Value {
        json!({ "evidence": "Because.", "fits": fits })
    }

    fn applies(applies: bool) -> Value {
        json!({ "evidence": "Because.", "applies": applies })
    }

    // An answer with the rest of a proposal's fields, which `read` hands back untouched.
    fn answer(high: bool, low: bool, level: &str, tags: [bool; 2]) -> Value {
        json!({
            "summary": "منشور",
            "importance": { "high": fits(high), "low": fits(low), "level": level },
            "tags": { "tag1": applies(tags[0]), "tag2": applies(tags[1]) },
            "pick": 1,
        })
    }

    fn ranked(answer: Value) -> Result<Ranked, String> {
        read(answer, &criteria()).map(|(ranked, _)| ranked)
    }

    #[test]
    fn asks_for_a_check_of_each_described_level_then_the_level() {
        let properties = properties(&criteria());

        let keys: Vec<&str> = properties.iter().map(|(key, _)| key.as_str()).collect();
        assert_eq!(keys, ["importance", "tags"]);
        let importance = &properties[0].1;
        let fields: Vec<&String> = importance["properties"]
            .as_object()
            .unwrap()
            .keys()
            .collect();
        assert_eq!(fields, ["high", "low", "level"]);
        assert_eq!(
            importance["properties"]["level"]["enum"],
            json!(["high", "medium", "low"])
        );
        assert_eq!(
            importance["properties"]["low"]["description"],
            "Does the activity fit what the user calls low importance: \"Job posts.\"?"
        );
        // Evidence before the verdict, so Claude reasons before it decides.
        let check: Vec<&String> = importance["properties"]["high"]["properties"]
            .as_object()
            .unwrap()
            .keys()
            .collect();
        assert_eq!(check, ["evidence", "fits"]);
        assert_eq!(importance["required"], json!(["high", "low", "level"]));
    }

    #[test]
    fn asks_for_a_check_of_each_tag_in_the_users_order() {
        let properties = properties(&criteria());

        let tags = &properties[1].1;
        assert_eq!(tags["required"], json!(["tag1", "tag2"]));
        assert_eq!(
            tags["properties"]["tag2"]["description"],
            "Does the user's tag \"Funding\" apply: \"About Funding.\"?"
        );
        assert_eq!(
            tags["properties"]["tag1"]["required"],
            json!(["evidence", "applies"])
        );
    }

    #[test]
    fn asks_nothing_the_user_did_not_describe() {
        assert!(properties(&Criteria::default()).is_empty());

        let only_tags = Criteria {
            levels: ImportanceLevels::default(),
            ..criteria()
        };
        let keys: Vec<String> = properties(&only_tags)
            .into_iter()
            .map(|(key, _)| key)
            .collect();
        assert_eq!(keys, ["tags"]);

        // Medium alone: every activity is medium, its check still asked.
        let only_medium = Criteria {
            levels: ImportanceLevels {
                medium: Some("Anything.".to_string()),
                ..ImportanceLevels::default()
            },
            tags: Vec::new(),
        };
        let properties = properties(&only_medium);
        assert_eq!(
            properties[0].1["properties"]["level"]["enum"],
            json!(["medium"])
        );
    }

    #[test]
    fn reads_the_level_and_the_tags_that_apply_and_hands_back_the_rest() {
        let (ranked, rest) = read(answer(false, true, "low", [true, false]), &criteria()).unwrap();

        assert_eq!(
            ranked,
            Ranked {
                importance: Some(Importance::Low),
                tag_ids: vec!["t1".to_string()],
            }
        );
        assert_eq!(rest, json!({ "summary": "منشور", "pick": 1 }));
    }

    #[test]
    fn takes_any_level_that_fits_and_medium_when_neither_does() {
        let level = |high, low, level| ranked(answer(high, low, level, [false, false]));

        assert_eq!(
            level(true, true, "high").unwrap().importance,
            Some(Importance::High)
        );
        assert_eq!(
            level(true, true, "low").unwrap().importance,
            Some(Importance::Low)
        );
        assert_eq!(
            level(false, false, "medium").unwrap().importance,
            Some(Importance::Medium)
        );
        assert_eq!(
            level(true, false, "high").unwrap().tag_ids,
            Vec::<String>::new()
        );
    }

    #[test]
    fn refuses_a_level_its_own_checks_contradict() {
        let level = |high, low, level| ranked(answer(high, low, level, [false, false]));

        assert_eq!(
            level(true, false, "low").unwrap_err(),
            "importance is low, but its own check says low does not fit"
        );
        assert_eq!(
            level(false, true, "medium").unwrap_err(),
            "importance is medium, but low fits"
        );
        assert_eq!(
            level(true, true, "medium").unwrap_err(),
            "importance is medium, but high fits"
        );
    }

    // Medium described: picked when its own check fits, even beside another level that does.
    #[test]
    fn takes_a_described_medium_that_fits() {
        let criteria = Criteria {
            levels: ImportanceLevels {
                medium: Some("A post about their work.".to_string()),
                ..criteria().levels
            },
            tags: Vec::new(),
        };
        let answer = |medium: bool| {
            json!({ "importance": {
                "high": fits(true), "medium": fits(medium), "low": fits(false), "level": "medium"
            } })
        };

        let (ranked, _) = read(answer(true), &criteria).unwrap();
        assert_eq!(ranked.importance, Some(Importance::Medium));
        assert_eq!(
            read(answer(false), &criteria).unwrap_err(),
            "importance is medium, but high fits"
        );
    }

    #[test]
    fn refuses_checks_missing_or_never_asked_for() {
        let mut no_low = answer(true, false, "high", [false, false]);
        no_low["importance"].as_object_mut().unwrap().remove("low");
        assert_eq!(ranked(no_low).unwrap_err(), "importance did not check low");

        let mut medium = answer(true, false, "high", [false, false]);
        medium["importance"]["medium"] = fits(false);
        assert_eq!(
            ranked(medium).unwrap_err(),
            "importance checked medium, never described"
        );

        let mut no_tag2 = answer(true, false, "high", [false, false]);
        no_tag2["tags"].as_object_mut().unwrap().remove("tag2");
        assert_eq!(
            ranked(no_tag2).unwrap_err(),
            "tags did not check tag2 (\"Funding\")"
        );

        let mut tag3 = answer(true, false, "high", [false, false]);
        tag3["tags"]["tag3"] = applies(true);
        assert!(ranked(tag3).is_err());

        let mut without = answer(true, false, "high", [false, false]);
        without.as_object_mut().unwrap().remove("importance");
        assert_eq!(
            ranked(without).unwrap_err(),
            "the activity has no importance"
        );

        // A level outside the enum, or a check without its evidence.
        let mut unknown = answer(true, false, "high", [false, false]);
        unknown["importance"]["level"] = json!("urgent");
        assert!(ranked(unknown).is_err());
        let mut bare = answer(true, false, "high", [false, false]);
        bare["tags"]["tag1"] = json!({ "applies": true });
        assert!(ranked(bare).is_err());
    }

    #[test]
    fn reads_nothing_when_nothing_was_asked_for() {
        let nothing = Criteria::default();

        let (ranked, rest) = read(json!({ "pick": 1 }), &nothing).unwrap();
        assert_eq!(ranked, Ranked::default());
        assert_eq!(rest, json!({ "pick": 1 }));

        let answered = answer(true, false, "high", [false, false]);
        assert_eq!(
            read(answered, &nothing).unwrap_err(),
            "importance was not asked for"
        );
    }
}
