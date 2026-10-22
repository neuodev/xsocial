//! What Claude suggests doing with a lead's post ([`Suggestion`], shared with the API from
//! packages/core), as stored here: in three columns of the proposal.

use super::{Action, Reaction, Suggestion};

/// A suggestion back from its three columns (`suggested_reaction`, `suggested_action`,
/// `suggestion_reason`), which are all set or all null. Any other mix is one the table's CHECKs
/// refuse, so it is an error rather than a guess.
///
/// | reaction | action   | reason     | result                     |
/// | -------- | -------- | ---------- | -------------------------- |
/// | null     | null     | null       | `None` (a reply)           |
/// | `like`   | `repost` | `"Useful"` | `Some` of the three        |
/// | `like`   | null     | `"Useful"` | `Err`                      |
pub(super) fn from_columns(
    reaction: Option<Reaction>,
    action: Option<Action>,
    reason: Option<String>,
) -> rusqlite::Result<Option<Suggestion>> {
    match (reaction, action, reason) {
        (None, None, None) => Ok(None),
        (Some(reaction), Some(action), Some(reason)) => Ok(Some(Suggestion {
            reaction,
            action,
            reason,
        })),
        _ => Err(rusqlite::Error::InvalidQuery),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn comes_back_from_its_columns_all_or_nothing() {
        let reason = || Some("Useful".to_string());

        assert_eq!(from_columns(None, None, None).unwrap(), None);
        assert_eq!(
            from_columns(Some(Reaction::Like), Some(Action::Repost), reason()).unwrap(),
            Some(Suggestion {
                reaction: Reaction::Like,
                action: Action::Repost,
                reason: "Useful".to_string(),
            })
        );
        assert!(from_columns(Some(Reaction::Like), None, reason()).is_err());
    }
}
