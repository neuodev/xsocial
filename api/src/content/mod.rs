//! The org's content that is ours rather than Publora's (docs/content.md, §4.1), its routes:
//! content tags (tags.rs), the Ideas board's groups (groups.rs), the ideas (ideas.rs) and their
//! comments (comments.rs). All of it the org's: any member reads and changes any of it, once in
//! the org (orgs.rs, `enter`; a 404 for anyone outside it). The rules they share are here, pure.

pub mod comments;
pub mod groups;
pub mod ideas;
pub mod tags;

/// The longest name of a content tag or a group, in characters, as the tables' CHECKs allow.
pub const MAX_NAME: usize = 40;

/// Why `name` (trimmed) can't name a `what` ("tag", "group"), or `None` when it can.
///
/// | name             | result                                       |
/// | ---------------- | -------------------------------------------- |
/// | `" Hiring "`     | `None`                                       |
/// | `"  "`           | "a tag needs a name"                         |
/// | 41 characters    | "a tag's name is at most 40 characters"      |
pub fn name_problem(name: &str, what: &str) -> Option<String> {
    let name = name.trim();
    if name.is_empty() {
        return Some(format!("a {what} needs a name"));
    }
    if name.chars().count() > MAX_NAME {
        return Some(format!("a {what}'s name is at most {MAX_NAME} characters"));
    }
    None
}

/// Why `ids` can't be `whose` ("an idea", "a ref") list of `what` ("tags", "refs") of at most
/// `max`, or `None` when they can: none twice, and no more than `max`.
///
/// | ids        | max | whose     | result                              |
/// | ---------- | --- | --------- | ----------------------------------- |
/// | `[a, b]`   | 20  | an idea   | `None`                              |
/// | `[a, a]`   | 20  | an idea   | "a is in the tags twice"            |
/// | 21 ids     | 20  | a ref     | "a ref has at most 20 tags"         |
pub fn ids_problem(ids: &[String], what: &str, max: usize, whose: &str) -> Option<String> {
    if ids.len() > max {
        return Some(format!("{whose} has at most {max} {what}"));
    }
    ids.iter()
        .enumerate()
        .find(|(index, id)| ids[..*index].contains(id))
        .map(|(_, id)| format!("{id} is in the {what} twice"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(names: &str) -> Vec<String> {
        names.split_whitespace().map(str::to_string).collect()
    }

    #[test]
    fn takes_a_trimmed_name_of_1_to_40_characters() {
        assert_eq!(name_problem(" Hiring ", "tag"), None);
        assert_eq!(name_problem(&"x".repeat(40), "group"), None);
        assert_eq!(
            name_problem("  ", "tag"),
            Some("a tag needs a name".to_string())
        );
        assert_eq!(
            name_problem(&"x".repeat(41), "group"),
            Some("a group's name is at most 40 characters".to_string())
        );
    }

    #[test]
    fn takes_each_id_once_and_no_more_than_the_most() {
        assert_eq!(ids_problem(&ids("a b"), "tags", 20, "an idea"), None);
        assert_eq!(ids_problem(&[], "refs", 50, "an idea"), None);
        assert_eq!(
            ids_problem(&ids("a b a"), "tags", 20, "an idea"),
            Some("a is in the tags twice".to_string())
        );
        assert_eq!(
            ids_problem(&ids("a b c"), "refs", 2, "an idea"),
            Some("an idea has at most 2 refs".to_string())
        );
        assert_eq!(
            ids_problem(&ids("a b c"), "tags", 2, "a ref"),
            Some("a ref has at most 2 tags".to_string())
        );
    }
}
