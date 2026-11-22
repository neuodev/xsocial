//! The tags the org puts on its leads and its companies, as the API keeps them
//! (api/src/tagging.rs): two sets, apart from the activities' tags (models/tags.rs), each tag a
//! name and what it means, which the agent can tag by.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

// What a set's tags are put on, the rule on a tag's name and description, and a change to the
// tags of many leads or companies at once, shared with the API (packages/core).
pub use xsocial_core::retagging::{Retagging, retagging};
pub use xsocial_core::tagging::{Subject, check};

/// What changing the tags of many leads or companies at once did (api/src/tagging.rs, `retag`):
/// how many of the ids given were the org's and so retagged, and those that were not (unknown,
/// another org's, or a lead removed).
///
///   3 ids given, 1 of them no lead's → { tagged: 2, missing: ["<that id>"] }
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Retagged {
    pub tagged: u32,
    pub missing: Vec<String>,
}

/// A lead's or a company's tag.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SubjectTag {
    pub id: String,
    /// "Decision maker"; unique in its set whatever its case.
    pub name: String,
    /// What a lead or company must be to get it.
    pub description: String,
    pub created_by: String,
    pub created_at: i64,
    pub updated_at: i64,
}

/// The ids of the tags these names name, in the order given, each matched whatever its case and
/// the spaces around it; or why not, naming every tag of the set, so whoever gave the names can
/// pick again.
///
/// | tags                     | names                         | result                                        |
/// | ------------------------ | ----------------------------- | --------------------------------------------- |
/// | Champion, Decision maker | `["champion"]`                | `Ok([champion's id])`                         |
/// | Champion, Decision maker | `[]`                          | `Ok([])`                                      |
/// | Champion                 | `["Buyer"]`                   | `Err("no lead tag named \"Buyer\"; the lead tags are \"Champion\"")` |
/// | none                     | `["Buyer"]`                   | `Err("no lead tag named \"Buyer\"; the org has no lead tags")` |
pub fn resolve(
    subject: Subject,
    tags: &[SubjectTag],
    names: &[String],
) -> Result<Vec<String>, String> {
    let find = |name: &String| {
        let wanted = name.trim().to_lowercase();
        tags.iter().find(|tag| tag.name.to_lowercase() == wanted)
    };

    // Every name no tag has, quoted: `"Buyer", "Owner"`.
    let unknown: Vec<String> = names
        .iter()
        .filter(|name| find(name).is_none())
        .map(|name| format!("\"{}\"", name.trim()))
        .collect();
    if unknown.is_empty() {
        return Ok(names
            .iter()
            .filter_map(find)
            .map(|tag| tag.id.clone())
            .collect());
    }

    // Why not, naming the set's tags so another pick can be made.
    let set = subject.as_str();
    let known = if tags.is_empty() {
        format!("the org has no {set} tags")
    } else {
        let names: Vec<String> = tags.iter().map(|tag| format!("\"{}\"", tag.name)).collect();
        format!("the {set} tags are {}", names.join(", "))
    };
    Err(format!(
        "no {set} tag named {}; {known}",
        unknown.join(", ")
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tag(id: &str, name: &str) -> SubjectTag {
        SubjectTag {
            id: id.to_string(),
            name: name.to_string(),
            description: "x".to_string(),
            created_by: "jane".to_string(),
            created_at: 1,
            updated_at: 1,
        }
    }

    #[test]
    fn finds_tags_by_name_whatever_their_case() {
        let tags = [tag("c", "Champion"), tag("d", "Decision maker")];

        let ids = resolve(
            Subject::Lead,
            &tags,
            &[" decision MAKER ".to_string(), "Champion".to_string()],
        );

        assert_eq!(ids, Ok(vec!["d".to_string(), "c".to_string()]));
        assert_eq!(resolve(Subject::Lead, &tags, &[]), Ok(vec![]));
    }

    #[test]
    fn names_the_sets_tags_when_one_is_unknown() {
        let tags = [tag("c", "Champion")];

        assert_eq!(
            resolve(Subject::Lead, &tags, &["Buyer".to_string()]),
            Err("no lead tag named \"Buyer\"; the lead tags are \"Champion\"".to_string())
        );
        assert_eq!(
            resolve(Subject::Company, &[], &["Hiring".to_string()]),
            Err("no company tag named \"Hiring\"; the org has no company tags".to_string())
        );
    }
}
