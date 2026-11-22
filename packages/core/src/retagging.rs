//! A change to the tags of many things at once, as a batch tagging tool takes it (leads and
//! companies first): their tags given whole (`set`), in place of those each had, or some added
//! and some taken off (`add`, `remove`), each one's others kept. Tagging 300 leads Champion is
//! then one call, `add: ["Champion"]`, not 300, each naming the tags that lead already has.
//!
//! The tags are named however the caller names them: the agent's tools by name, the API by id.

/// How the tags of each thing in a batch change.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Retagging {
    /// Exactly these, in place of those each had; none takes them all off.
    Set(Vec<String>),
    /// These added and those taken off, the others each had kept.
    Edit {
        add: Vec<String>,
        remove: Vec<String>,
    },
}

impl Retagging {
    /// Every tag the change names, set, added or removed, each as often as named: what the
    /// caller checks are tags of the org's.
    ///
    ///   Edit { add: [a], remove: [b] } → [a, b]; Set([]) → []
    pub fn named(&self) -> Vec<&String> {
        match self {
            Retagging::Set(tags) => tags.iter().collect(),
            Retagging::Edit { add, remove } => add.iter().chain(remove).collect(),
        }
    }
}

/// The change a batch tool's `set`, `add` and `remove` ask for, or why it won't do:
///
/// - `set` given: the tags set, `[]` taking them all off; never with `add` or `remove`, as the
///   two kinds of change would contradict each other.
/// - otherwise: what `add` and `remove` say, at least one tag between them, none in both.
///
/// | set           | add          | remove     | result                                         |
/// | ------------- | ------------ | ---------- | ---------------------------------------------- |
/// | `[a]`         | `[]`         | `[]`       | `Set([a])`                                     |
/// | `[]`          | `[]`         | `[]`       | `Set([])`: every tag taken off                 |
/// | none          | `[a]`        | `[b]`      | `Edit { add: [a], remove: [b] }`               |
/// | `[a]`         | `[b]`        | `[]`       | "give either the tags to set, or those to …"   |
/// | none          | `[]`         | `[]`       | "name the tags to add or remove, or those …"   |
/// | none          | `[a]`        | `[a]`      | "\"a\" is both added and removed"              |
pub fn retagging(
    set: Option<Vec<String>>,
    add: Vec<String>,
    remove: Vec<String>,
) -> Result<Retagging, String> {
    if let Some(tags) = set {
        if !add.is_empty() || !remove.is_empty() {
            return Err(
                "give either the tags to set, or those to add and remove, not both".to_string(),
            );
        }
        return Ok(Retagging::Set(tags));
    }
    if add.is_empty() && remove.is_empty() {
        return Err("name the tags to add or remove, or those to set".to_string());
    }
    if let Some(both) = add.iter().find(|tag| remove.contains(tag)) {
        return Err(format!("\"{both}\" is both added and removed"));
    }
    Ok(Retagging::Edit { add, remove })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tags(names: &[&str]) -> Vec<String> {
        names.iter().map(|name| name.to_string()).collect()
    }

    #[test]
    fn sets_the_tags_given_whole_none_taking_them_all_off() {
        assert_eq!(
            retagging(Some(tags(&["a"])), Vec::new(), Vec::new()),
            Ok(Retagging::Set(tags(&["a"])))
        );
        assert_eq!(
            retagging(Some(Vec::new()), Vec::new(), Vec::new()),
            Ok(Retagging::Set(Vec::new()))
        );
    }

    #[test]
    fn adds_and_removes_the_tags_named() {
        assert_eq!(
            retagging(None, tags(&["a"]), tags(&["b"])),
            Ok(Retagging::Edit {
                add: tags(&["a"]),
                remove: tags(&["b"]),
            })
        );
        assert_eq!(
            retagging(None, Vec::new(), tags(&["b"])),
            Ok(Retagging::Edit {
                add: Vec::new(),
                remove: tags(&["b"]),
            })
        );
    }

    #[test]
    fn refuses_a_change_that_is_both_kinds_or_none_or_contradicts_itself() {
        let both = retagging(Some(tags(&["a"])), tags(&["b"]), Vec::new()).unwrap_err();
        assert!(both.contains("not both"), "{both}");
        let none = retagging(None, Vec::new(), Vec::new()).unwrap_err();
        assert!(none.starts_with("name the tags"), "{none}");
        assert_eq!(
            retagging(None, tags(&["a"]), tags(&["a"])),
            Err("\"a\" is both added and removed".to_string())
        );
    }

    #[test]
    fn names_every_tag_the_change_names() {
        let edit = Retagging::Edit {
            add: tags(&["a"]),
            remove: tags(&["b"]),
        };
        assert_eq!(edit.named(), [&"a".to_string(), &"b".to_string()]);
        assert!(Retagging::Set(Vec::new()).named().is_empty());
    }
}
