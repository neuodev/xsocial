//! The tags an org puts on its leads and its companies, apart from its activities' (tags.rs):
//! two sets, each tag a name and what it means, so the agent can, in time, tag each lead or
//! company whose description fits ("Decision maker": "Signs off on what their team buys").

use crate::tags::MAX_NAME_CHARS;
use crate::text_enum;

/// What a set of tags is put on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Subject {
    Lead,
    Company,
}

text_enum!(Subject {
    Lead => "lead",
    Company => "company",
});

impl Subject {
    /// What it is called in a sentence: "lead", "company".
    fn noun(self) -> &'static str {
        match self {
            Subject::Lead => "lead",
            Subject::Company => "company",
        }
    }
}

/// Why a tag of `subject` cannot have this name and description, or `None` when it can. Both
/// are trimmed first, as they are stored.
///
/// | subject  | name                 | description                     | result                                       |
/// | -------- | -------------------- | ------------------------------- | -------------------------------------------- |
/// | lead     | `"Decision maker"`   | `"Signs off on what they buy."` | `None`                                       |
/// | lead     | `"  "`               | any                             | `"a tag needs a name"`                       |
/// | company  | `"Hiring"`           | `""`                            | `"a tag needs a description: what a company …"` |
/// | lead     | 41 characters        | any                             | `"a tag's name is at most 40 characters; …"` |
pub fn check(subject: Subject, name: &str, description: &str) -> Option<String> {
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
        let noun = subject.noun();
        return Some(format!(
            "a tag needs a description: what a {noun} must be to get it"
        ));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn takes_a_name_and_a_description() {
        assert_eq!(check(Subject::Lead, " Decision maker ", "Signs off."), None);
        assert_eq!(
            check(Subject::Company, &"é".repeat(40), "x"),
            None,
            "40 characters, not bytes"
        );
    }

    #[test]
    fn refuses_a_tag_without_a_name_or_description_or_with_a_long_name() {
        assert_eq!(
            check(Subject::Lead, "  ", "x").as_deref(),
            Some("a tag needs a name")
        );
        assert_eq!(
            check(Subject::Company, "Hiring", " ").as_deref(),
            Some("a tag needs a description: what a company must be to get it")
        );
        assert!(
            check(Subject::Lead, &"x".repeat(41), "x")
                .unwrap()
                .contains("at most 40")
        );
    }

    #[test]
    fn writes_each_subject_as_its_text() {
        assert_eq!(Subject::Lead.as_str(), "lead");
        assert_eq!(Subject::Company.as_str(), "company");
    }
}
