//! The tags the user defines in Settings, each a name and what it means, e.g. "Job post": "A
//! lead's company hiring, or a job they share". Claude reads every one with each proposal and
//! attaches those whose meaning fits the activity (src/engagement.rs), so the user can tell at a
//! glance what an activity is about, and filter by it.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

// What a tag's name and description may be, shared with the API (packages/core).
pub use xsocial_core::tags::check;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Tag {
    pub id: String,
    /// "Job post"; unique whatever its case.
    pub name: String,
    /// What it means, which Claude follows to decide whether an activity gets it.
    pub description: String,
    /// Its place among the tags the user ranked by interest, 0 the highest; `None` when not
    /// ranked. Runs check first the leads whose posts carry the highest-ranked tag
    /// (src/priority.rs).
    pub priority: Option<u32>,
    pub created_at: i64,
}

/// The ids of the tags these names name, in the order given, each name matched whatever its
/// case and the spaces around it, as a name is unique; or why not, naming every tag there is, so
/// whoever gave the names can pick again. A name given twice is harmless: a tag is attached
/// to an activity once.
///
/// | tags              | names                       | result                                          |
/// | ----------------- | --------------------------- | ----------------------------------------------- |
/// | Job post, Funding | `["funding", " Job post "]` | `Ok([funding's id, job post's id])`             |
/// | Job post, Funding | `[]`                        | `Ok([])`: no tags                               |
/// | Job post, Funding | `["Hiring", "Event"]`       | `Err("no tag named \"Hiring\", \"Event\"; the tags are \"Job post\", \"Funding\"")` |
/// | none              | `["Hiring"]`                | `Err("no tag named \"Hiring\"; the user has defined no tags")` |
pub fn resolve(tags: &[Tag], names: &[String]) -> Result<Vec<String>, String> {
    let find = |name: &String| {
        let wanted = name.trim().to_lowercase();
        tags.iter().find(|tag| tag.name.to_lowercase() == wanted)
    };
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
    let known = if tags.is_empty() {
        "the user has defined no tags".to_string()
    } else {
        let names: Vec<String> = tags.iter().map(|tag| format!("\"{}\"", tag.name)).collect();
        format!("the tags are {}", names.join(", "))
    };
    Err(format!("no tag named {}; {known}", unknown.join(", ")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_names_to_ids_whatever_their_case() {
        let tag = |id: &str, name: &str| Tag {
            id: id.to_string(),
            name: name.to_string(),
            description: String::new(),
            priority: None,
            created_at: 1,
        };
        let tags = [tag("job", "Job post"), tag("funding", "Funding")];
        let given = |names: &[&str]| {
            names
                .iter()
                .map(|name| name.to_string())
                .collect::<Vec<_>>()
        };

        assert_eq!(
            resolve(&tags, &given(&["funding", " Job post "])),
            Ok(vec!["funding".to_string(), "job".to_string()])
        );
        assert_eq!(resolve(&tags, &[]), Ok(vec![]));
        assert_eq!(
            resolve(&tags, &given(&["Hiring", "Event", "funding"])),
            Err(
                r#"no tag named "Hiring", "Event"; the tags are "Job post", "Funding""#.to_string()
            )
        );
        assert_eq!(
            resolve(&[], &given(&["Hiring"])),
            Err(r#"no tag named "Hiring"; the user has defined no tags"#.to_string())
        );
    }
}
