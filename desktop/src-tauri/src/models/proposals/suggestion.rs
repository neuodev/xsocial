//! What Claude suggests doing with a lead's post: written with the proposal (src/engagement.rs),
//! or changed later when the user asks Claude in a chat (`suggest_proposal`).

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::{Action, Reaction};

/// What Claude suggests doing with a lead's post, and why in a line for the user: always a
/// reaction, then at most one thing more. Closed, so nothing else rides along:
///
/// ```json
/// { "reaction": "celebrate", "action": "none", "reason": "A milestone to cheer." }
/// { "reaction": "like", "action": "repost", "reason": "Useful to your audience." }
/// { "reaction": "insightful", "action": "comment", "reason": "Asks a question you can answer." }
/// ```
///
/// A reply has none: it is only ever answered.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Suggestion {
    pub reaction: Reaction,
    pub action: Action,
    pub reason: String,
}

impl Suggestion {
    /// Back from its three columns (`suggested_reaction`, `suggested_action`,
    /// `suggestion_reason`), which are all set or all null. Any other mix is one the table's
    /// CHECKs refuse, so it is an error rather than a guess.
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
    ) -> rusqlite::Result<Option<Self>> {
        match (reaction, action, reason) {
            (None, None, None) => Ok(None),
            (Some(reaction), Some(action), Some(reason)) => Ok(Some(Self {
                reaction,
                action,
                reason,
            })),
            _ => Err(rusqlite::Error::InvalidQuery),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::proposals::fixtures::suggestion;

    #[test]
    fn goes_to_json_closed() {
        let like = suggestion(Reaction::Support, Action::None);

        assert_eq!(
            serde_json::to_value(&like).unwrap(),
            serde_json::json!({ "reaction": "support", "action": "none", "reason": "Because." })
        );
        // Strict: always a reaction, one of the three actions, and nothing unknown rides along.
        let refused = [
            serde_json::json!({ "action": "repost", "reason": "x" }),
            serde_json::json!({ "reaction": "like", "action": "react", "reason": "x" }),
            serde_json::json!({ "reaction": "like", "action": "none", "reason": "x", "keep": true }),
        ];
        for json in refused {
            assert!(serde_json::from_value::<Suggestion>(json).is_err());
        }
    }

    #[test]
    fn comes_back_from_its_columns_all_or_nothing() {
        let reason = || Some("Useful".to_string());

        assert_eq!(Suggestion::from_columns(None, None, None).unwrap(), None);
        assert_eq!(
            Suggestion::from_columns(Some(Reaction::Like), Some(Action::Repost), reason()).unwrap(),
            Some(Suggestion {
                reaction: Reaction::Like,
                action: Action::Repost,
                reason: "Useful".to_string(),
            })
        );
        assert!(Suggestion::from_columns(Some(Reaction::Like), None, reason()).is_err());
    }
}
