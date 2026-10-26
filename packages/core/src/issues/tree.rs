//! Sub-issues (docs/issues.md, §3.3): an issue under another, a step of the larger one, under one
//! of its own in turn, never in a loop and never more than [`MAX_DEPTH`] deep. The rule a new
//! parent is checked by, pure: the API reads the chain above the parent and the depth below the
//! issue (api/src/models/issues/issue.rs) and asks it here.

/// The most levels a tree of issues has: an issue, its sub-issue, theirs… five in all.
pub const MAX_DEPTH: usize = 5;

/// An issue in the chain above a parent: its id, and its number, to name it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Above {
    pub id: String,
    pub number: i64,
}

/// Why the issue `issue` (numbered `number`) can't go under the parent whose chain is `chain`
/// (the parent first, then its parent, up to the top), when the issue's own sub-issues reach
/// `below` levels under it (0 for none); `None` when it can.
///
/// | issue | chain (parent first) | below | result                                   |
/// | ----- | -------------------- | ----- | ---------------------------------------- |
/// | #7    | #9                   | 0     | `None`                                   |
/// | #7    | #7                   | 0     | "#7 can't be its own sub-issue"          |
/// | #7    | #9, #8, #7           | 0     | "#9 is already under #7"                 |
/// | #7    | #4, #3, #2, #1       | 0     | `None` (#1 › #2 › #3 › #4 › #7: 5)       |
/// | #7    | #5, #4, #3, #2, #1   | 0     | "a tree of issues is at most 5 deep"     |
/// | #7    | #2, #1               | 2     | `None` (#1 › #2 › #7 › … › …: 5)         |
/// | #7    | #2, #1               | 3     | "a tree of issues is at most 5 deep"     |
pub fn nesting_problem(issue: &str, number: i64, chain: &[Above], below: usize) -> Option<String> {
    // The parent itself, the first of the chain, is the issue: under itself.
    let parent = chain.first()?;
    if parent.id == issue {
        return Some(format!("#{number} can't be its own sub-issue"));
    }

    // The issue somewhere above the parent: the parent is one of its own sub-issues.
    if chain.iter().any(|above| above.id == issue) {
        return Some(format!("#{} is already under #{number}", parent.number));
    }

    // The levels the tree would have: the chain above, the issue, and its sub-issues' below it.
    //   chain #2, #1 (2) + the issue (1) + below 2 → 5 levels: as deep as a tree goes
    let depth = chain.len() + 1 + below;
    if depth > MAX_DEPTH {
        return Some(format!("a tree of issues is at most {MAX_DEPTH} deep"));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The chain of the numbers given, each issue's id "i" and its number: [9, 8] → #9, #8.
    fn chain(numbers: &[i64]) -> Vec<Above> {
        numbers
            .iter()
            .map(|number| Above {
                id: format!("i{number}"),
                number: *number,
            })
            .collect()
    }

    #[test]
    fn puts_an_issue_under_another() {
        assert_eq!(nesting_problem("i7", 7, &chain(&[9]), 0), None);
        assert_eq!(nesting_problem("i7", 7, &[], 0), None, "no parent");
    }

    #[test]
    fn refuses_an_issue_under_itself_or_its_own_sub_issue() {
        assert_eq!(
            nesting_problem("i7", 7, &chain(&[7]), 0),
            Some("#7 can't be its own sub-issue".to_string())
        );
        assert_eq!(
            nesting_problem("i7", 7, &chain(&[9, 8, 7]), 0),
            Some("#9 is already under #7".to_string())
        );
    }

    #[test]
    fn keeps_a_tree_to_five_levels() {
        assert!(nesting_problem("i7", 7, &chain(&[5, 4, 3, 2, 1]), 0).is_some());
        assert_eq!(nesting_problem("i7", 7, &chain(&[4, 3, 2, 1]), 0), None);
        assert_eq!(nesting_problem("i7", 7, &chain(&[2, 1]), 2), None);
        assert_eq!(
            nesting_problem("i7", 7, &chain(&[2, 1]), 3),
            Some("a tree of issues is at most 5 deep".to_string())
        );
    }
}
