//! The tags an org defines, each a name and what it means, e.g. "Job post": "A lead's company
//! hiring, or a job they share". Claude attaches those whose meaning fits each activity.

/// The longest tag name, in characters: it shows as a small label on each activity, so a
/// sentence belongs in its description instead.
pub const MAX_NAME_CHARS: usize = 40;

/// Why a tag cannot have this name and description, or `None` when it can. Both are trimmed
/// first, as they are stored.
///
/// | name                 | description               | result                                 |
/// | -------------------- | ------------------------- | -------------------------------------- |
/// | `"Job post"`         | `"A job they share."`     | `None`                                 |
/// | `"  "`               | any                       | `"a tag needs a name"`                 |
/// | `"Job post"`         | `""`                      | `"a tag needs a description …"`        |
/// | 41 characters        | any                       | `"a tag's name is at most 40 characters"` |
pub fn check(name: &str, description: &str) -> Option<String> {
    let name = name.trim();
    if name.is_empty() {
        return Some("a tag needs a name".to_string());
    }
    if name.chars().count() > MAX_NAME_CHARS {
        return Some(format!(
            "a tag's name is at most {MAX_NAME_CHARS} characters; say more in its description"
        ));
    }
    if description.trim().is_empty() {
        return Some(
            "a tag needs a description: what an activity must be about to get it".to_string(),
        );
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn takes_a_name_and_a_description() {
        assert_eq!(check(" Job post ", "A job they share."), None);
        assert_eq!(
            check(&"é".repeat(40), "x"),
            None,
            "40 characters, not bytes"
        );
    }

    #[test]
    fn refuses_a_tag_without_a_name_or_description_or_with_a_long_name() {
        assert_eq!(check("  ", "x").as_deref(), Some("a tag needs a name"));
        assert!(
            check("Job post", " ")
                .unwrap()
                .starts_with("a tag needs a description")
        );
        assert!(check(&"x".repeat(41), "x").unwrap().contains("at most 40"));
    }
}
