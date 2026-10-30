//! Annotations on a pull request's lines (docs/pulls.md, §6.5): a member selects lines of a
//! changed file and highlights them, with a comment or without, as Zed and GitHub let one; any
//! member replies under it, in a thread one level deep, and anyone resolves it. Each is kept by the
//! pull request, the file, the side (the lines before the change, or after), the lines, and the
//! commit they were read at, so one made before a push shows as outdated once the file changed.
//! They stay in Xsocial, never posted to GitHub; the whole org sees them.
//!
//! ```json
//! { "id": "a1", "repositoryId": "r1", "number": 118, "path": "api/src/lib.rs", "side": "head",
//!   "startLine": 40, "endLine": 42, "commit": "9f3c1d2", "body": "Why twice?",
//!   "createdBy": "<user>", "createdAt": 1793000000000, "updatedAt": 1793000000000,
//!   "resolvedBy": null, "resolvedAt": null,
//!   "replies": [{ "id": "p1", "annotationId": "a1", "body": "Fixed.", … }] }
//! ```

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::text_enum;

/// The most lines one annotation spans: a selection longer than this is a file, not lines.
pub const MAX_LINES: u32 = 1_000;

/// The most annotations a pull request holds, so its page reads them all at once, placed among
/// its lines, never page by page: past it, one more is refused.
pub const MAX_ANNOTATIONS: usize = 1_000;

/// The most replies one annotation's thread holds, read with it, whole: past it, one more is
/// refused.
pub const MAX_REPLIES: usize = 500;

/// The longest path a file has, in characters, as a diff's files are kept.
pub const MAX_PATH: usize = 1_000;

/// Which side of the change an annotation's lines are on: after it (the pull request's head, the
/// lines kept and put in), or before it (its base, the lines taken out).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Side {
    Head,
    Base,
}

text_enum!(Side {
    Head => "head",
    Base => "base",
});

/// An annotation, with its thread's replies, oldest first.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Annotation {
    pub id: String,
    /// The org's repository the pull request is on, and its number.
    pub repository_id: String,
    pub number: u32,
    /// The file, by its path now (its path on the head, even for lines before a rename).
    pub path: String,
    pub side: Side,
    /// Its lines on that side, from the first to the last, both counted: 40 to 42 is three lines.
    pub start_line: u32,
    pub end_line: u32,
    /// The commit that side was read at when it was made: the pull request's head or base then.
    pub commit: String,
    /// Its comment, Markdown, 1 to 10,000 characters; none for lines only highlighted.
    pub body: Option<String>,
    /// The member who made it, the only one who edits it.
    pub created_by: String,
    pub created_at: i64,
    /// Past `created_at` once its comment was edited.
    pub updated_at: i64,
    /// Who resolved its thread, and when; none while it is open.
    pub resolved_by: Option<String>,
    pub resolved_at: Option<i64>,
    /// Its replies, oldest first. Missing from a database row, which the API fills in.
    #[serde(default)]
    pub replies: Vec<Reply>,
}

/// A reply under an annotation, in its thread.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Reply {
    pub id: String,
    pub annotation_id: String,
    /// Markdown, 1 to 10,000 characters.
    pub body: String,
    /// The member who wrote it, the only one who edits it.
    pub created_by: String,
    pub created_at: i64,
    pub updated_at: i64,
}

/// A pull request's annotations, oldest first, each with its replies: `{ "annotations": [ … ] }`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Annotations {
    pub annotations: Vec<Annotation>,
}

/// Why lines `start` to `end` can't be annotated; none when they can.
///
/// | start | end   | problem                                   |
/// | ----- | ----- | ----------------------------------------- |
/// | 40    | 42    | none                                      |
/// | 7     | 7     | none (one line)                           |
/// | 0     | 3     | "lines count from 1"                      |
/// | 42    | 40    | "an annotation ends where it starts or after" |
/// | 1     | 1,001 | "an annotation spans at most 1000 lines"  |
pub fn lines_problem(start: u32, end: u32) -> Option<String> {
    if start == 0 {
        return Some("lines count from 1".to_string());
    }
    if end < start {
        return Some("an annotation ends where it starts or after".to_string());
    }
    if end - start >= MAX_LINES {
        return Some(format!("an annotation spans at most {MAX_LINES} lines"));
    }
    None
}

/// Why `path` can't be a file's; none when it can: 1 to [`MAX_PATH`] characters.
///
///   "api/src/lib.rs" → none; "" → "a file needs its path"; 1,001 characters → too long
pub fn path_problem(path: &str) -> Option<String> {
    if path.is_empty() {
        return Some("a file needs its path".to_string());
    }
    if path.chars().count() > MAX_PATH {
        return Some(format!("a file's path is at most {MAX_PATH} characters"));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn takes_lines_from_one_up_ending_at_or_after_their_start() {
        assert_eq!(lines_problem(40, 42), None);
        assert_eq!(lines_problem(7, 7), None);
        assert_eq!(lines_problem(1, 1_000), None);
        assert!(lines_problem(0, 3).is_some());
        assert!(lines_problem(42, 40).is_some());
        assert_eq!(
            lines_problem(1, 1_001),
            Some("an annotation spans at most 1000 lines".to_string())
        );
    }

    #[test]
    fn takes_a_path_of_one_to_a_thousand_characters() {
        assert_eq!(path_problem("api/src/lib.rs"), None);
        assert!(path_problem("").is_some());
        assert!(path_problem(&"a".repeat(1_001)).is_some());
    }
}
