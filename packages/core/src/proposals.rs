//! The enums a proposal is made of, each stored as its lower kebab-case text
//! ([`text_enum!`](crate::text_enum)): `Kind::Reply` is `"reply"` in the database, in JSON and
//! for MCP. And the shape every written proposal has, whoever writes it ([`proposed`]): the
//! desktop's writer reads Claude's answer with it, and the API checks again what the writer
//! sends, so neither stores a proposal the other would refuse.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::text_enum;

/// What the proposal answers, and so how it engages with it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// The lead's post, which gets a reaction, then maybe a repost or a comment on it.
    Comment,
    /// The lead's comment, which gets a reply, and nothing else.
    Reply,
}

text_enum!(Kind {
    Comment => "comment",
    Reply => "reply",
});

/// Where writing a proposal stands. Nothing the user does changes it: what they send is a
/// schedule, what was done an engagement.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    /// Waiting for Claude to write it, or being written.
    Writing,
    /// Claude wrote it.
    Written,
    /// Writing it failed; `error` says why, and retrying writes it again.
    Failed,
}

text_enum!(Status {
    Writing => "writing",
    Written => "written",
    Failed => "failed",
});

/// One of LinkedIn's reactions to a post, by the name LinkedIn shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reaction {
    Like,
    Celebrate,
    Support,
    Love,
    Insightful,
    Funny,
}

text_enum!(Reaction {
    Like => "like",
    Celebrate => "celebrate",
    Support => "support",
    Love => "love",
    Insightful => "insightful",
    Funny => "funny",
});

/// What Claude suggests doing with a lead's post beyond reacting to it, which every post gets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// The reaction alone: the post deserves no more.
    None,
    /// Repost it too, to show it to the user's own network.
    Repost,
    /// Comment on it too, with one of Claude's choices.
    Comment,
}

text_enum!(Action {
    None => "none",
    Repost => "repost",
    Comment => "comment",
});

/// One thing a proposal does on LinkedIn, scheduled and made on its own: reacting to the post,
/// reposting it, or commenting (a reply is a comment too). Declared in the order they go out
/// when approved together: the reaction, the repost, then the comment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    Reaction,
    Repost,
    Comment,
}

text_enum!(Part {
    Reaction => "reaction",
    Repost => "repost",
    Comment => "comment",
});

/// The longest comment LinkedIn takes (Publora's limit too), in characters. The writer's rules
/// ask for far less (under 400); this is the line held without trusting Claude's own check.
pub const MAX_CHARS: usize = 1_250;

/// The longest summary of a post, in characters: two short Arabic sentences take about 150, so
/// this only stops one that is not a summary any more.
pub const MAX_SUMMARY_CHARS: usize = 300;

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

/// A choice as Claude wrote it, before it is stored (its id and position come then).
#[derive(Debug, Clone, PartialEq)]
pub struct Written {
    pub text: String,
    pub reason: String,
    pub pick: bool,
}

/// A written proposal, ready to store: what [`proposed`] makes of what Claude wrote.
#[derive(Debug, PartialEq)]
pub struct Proposed {
    /// What the post is about, in Arabic; `None` for a reply.
    pub summary: Option<String>,
    /// What Claude suggests doing with the post, and why; `None` for a reply.
    pub suggestion: Option<Suggestion>,
    /// The three choices, the pick marked; none for a post Claude suggests no comment on.
    pub choices: Vec<Written>,
}

/// Checks what Claude wrote for a proposal of this kind against the shape every proposal has,
/// and trims it as it is stored: a post (`Kind::Comment`) has a summary and a suggestion, a
/// reply neither; both have three (text, reason) choices and a pick among them, 1 to 3. The
/// choices of a post Claude suggests only reacting to or reposting are dropped
/// ([`kept`]). The first rule broken is the error, in this order: summary, choices, suggestion.
///
/// | kind      | summary   | suggestion         | choices, pick | result                         |
/// | --------- | --------- | ------------------ | ------------- | ------------------------------ |
/// | `comment` | `" عن "`  | like, `comment`    | three, 2      | `"عن"`, the suggestion, three  |
/// | `comment` | `"عن"`    | like, `repost`     | three, 2      | `"عن"`, the suggestion, none   |
/// | `reply`   | none      | none               | three, 1      | none, none, three              |
/// | `comment` | none      | any                | any           | `Err("the post has no summary")` |
/// | `reply`   | none      | like, `none`       | three, 1      | `Err("a reply has no suggestion")` |
pub fn proposed(
    kind: Kind,
    summary: Option<&str>,
    suggestion: Option<Suggestion>,
    texts: Vec<(String, String)>,
    pick: usize,
) -> Result<Proposed, String> {
    let post = kind == Kind::Comment;
    let summary = self::summary(summary, post)?;
    let choices = self::choices(texts, pick)?;
    let suggestion = self::suggestion(suggestion, post)?;
    Ok(Proposed {
        summary,
        choices: kept(choices, suggestion.as_ref()),
        suggestion,
    })
}

/// Three (text, reason) choices as stored, trimmed, the `pick`-th marked: the shape rules every
/// proposal follows, however it was written (by the writer, or revised in a chat). Counts the
/// length itself rather than trusting Claude.
///
/// | choices, pick                          | result                          |
/// | -------------------------------------- | ------------------------------- |
/// | three, 2                               | the three, the second picked    |
/// | `"  Congrats!  "` as a text            | `"Congrats!"`                   |
/// | two, or four                           | `Err("2 choices instead of 3")` |
/// | three, 0 or 4                          | `Err("pick 4 is not 1, 2 or 3")`|
/// | a text that is only spaces             | `Err("choice 2 has no text")`   |
/// | a text over 1,250 characters           | `Err("choice 3 is 1251 characters, over 1250")` |
pub fn choices(texts: Vec<(String, String)>, pick: usize) -> Result<Vec<Written>, String> {
    if texts.len() != 3 {
        return Err(format!("{} choices instead of 3", texts.len()));
    }
    if !(1..=3).contains(&pick) {
        return Err(format!("pick {pick} is not 1, 2 or 3"));
    }
    (1..)
        .zip(texts)
        .map(|(position, (text, reason))| {
            let text = text.trim();
            let length = text.chars().count();
            if text.is_empty() {
                return Err(format!("choice {position} has no text"));
            }
            if length > MAX_CHARS {
                return Err(format!(
                    "choice {position} is {length} characters, over {MAX_CHARS}"
                ));
            }
            Ok(Written {
                text: text.to_string(),
                reason: reason.trim().to_string(),
                pick: position == pick,
            })
        })
        .collect()
}

/// The suggestion to store, its reason trimmed, when the proposal answers a post (`post`);
/// `None` for a reply. Its shape was checked when it was read: a missing reaction, an unknown
/// action or reaction, or an extra field fails [`Suggestion`]'s own deserializing.
///
/// | suggestion, post                                       | result                          |
/// | ------------------------------------------------------ | ------------------------------- |
/// | `celebrate` `none`, reason `" A milestone. "`, true    | the same, reason `"A milestone."` |
/// | none, false                                            | `None`                          |
/// | none, or a blank reason, true                          | `Err("the post has no suggestion")` |
/// | any, false                                             | `Err("a reply has no suggestion")` |
pub fn suggestion(
    suggestion: Option<Suggestion>,
    post: bool,
) -> Result<Option<Suggestion>, String> {
    let trimmed = suggestion
        .map(|suggestion| Suggestion {
            reason: suggestion.reason.trim().to_string(),
            ..suggestion
        })
        .filter(|suggestion| !suggestion.reason.is_empty());
    match (trimmed, post) {
        (None, false) => Ok(None),
        (Some(_), false) => Err("a reply has no suggestion".to_string()),
        (None, true) => Err("the post has no suggestion".to_string()),
        (Some(suggestion), true) => Ok(Some(suggestion)),
    }
}

/// The summary to store, trimmed, when the proposal answers a post (`post`); `None` for a
/// reply. Counts the length itself rather than trusting Claude.
///
/// | summary, post                | result                                     |
/// | ---------------------------- | ------------------------------------------ |
/// | `" عن التوظيف "`, true        | `Some("عن التوظيف")`                       |
/// | `None`, false                | `None`                                     |
/// | `None` or `"  "`, true       | `Err("the post has no summary")`           |
/// | 301 characters, true         | `Err("the summary is 301 characters, over 300")` |
/// | `"عن التوظيف"`, false         | `Err("a reply has no summary")`            |
fn summary(summary: Option<&str>, post: bool) -> Result<Option<String>, String> {
    let summary = summary.map(str::trim).filter(|summary| !summary.is_empty());
    match (summary, post) {
        (None, false) => Ok(None),
        (None, true) => Err("the post has no summary".to_string()),
        (Some(_), false) => Err("a reply has no summary".to_string()),
        (Some(summary), true) => {
            let length = summary.chars().count();
            if length > MAX_SUMMARY_CHARS {
                return Err(format!(
                    "the summary is {length} characters, over {MAX_SUMMARY_CHARS}"
                ));
            }
            Ok(Some(summary.to_string()))
        }
    }
}

/// The choices kept for the user: all of them for a reply, and for a post Claude suggests
/// commenting on; none for a post it suggests only reacting to or reposting, so approving it
/// sends no comment. Still written and checked either way: Claude judges whether a post deserves
/// a comment by writing one.
///
/// | suggestion            | kept        |
/// | --------------------- | ----------- |
/// | none (a reply)        | all three   |
/// | like, `comment`       | all three   |
/// | like, `repost`        | none        |
/// | celebrate, `none`     | none        |
fn kept(choices: Vec<Written>, suggestion: Option<&Suggestion>) -> Vec<Written> {
    match suggestion {
        Some(suggestion) if suggestion.action != Action::Comment => Vec::new(),
        _ => choices,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts(texts: &[&str]) -> Vec<(String, String)> {
        texts
            .iter()
            .map(|text| (text.to_string(), " Asks. ".to_string()))
            .collect()
    }

    fn like(action: Action) -> Suggestion {
        Suggestion {
            reaction: Reaction::Like,
            action,
            reason: " Worth it. ".to_string(),
        }
    }

    #[test]
    fn a_suggestion_goes_to_json_closed() {
        let support = Suggestion {
            reaction: Reaction::Support,
            action: Action::None,
            reason: "Because.".to_string(),
        };

        assert_eq!(
            serde_json::to_value(&support).unwrap(),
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
    fn marks_the_pick_among_three_trimmed_choices() {
        let written = choices(texts(&["  Which roles?  ", "Congrats!", "Remote?"]), 2).unwrap();

        let summary: Vec<(&str, &str, bool)> = written
            .iter()
            .map(|choice| (choice.text.as_str(), choice.reason.as_str(), choice.pick))
            .collect();
        assert_eq!(
            summary,
            [
                ("Which roles?", "Asks.", false),
                ("Congrats!", "Asks.", true),
                ("Remote?", "Asks.", false)
            ]
        );
    }

    #[test]
    fn refuses_choices_of_the_wrong_shape() {
        let long = "é".repeat(MAX_CHARS + 1);
        let cases = [
            (texts(&["a", "b"]), 1, "2 choices instead of 3"),
            (texts(&["a", "b", "c", "d"]), 1, "4 choices instead of 3"),
            (texts(&["a", "b", "c"]), 0, "pick 0 is not 1, 2 or 3"),
            (texts(&["a", "b", "c"]), 4, "pick 4 is not 1, 2 or 3"),
            (texts(&["a", "  ", "c"]), 1, "choice 2 has no text"),
            (
                texts(&["a", "b", &long]),
                1,
                "choice 3 is 1251 characters, over 1250",
            ),
        ];
        for (texts, pick, error) in cases {
            assert_eq!(choices(texts, pick).unwrap_err(), error);
        }
        // Characters, not bytes: 1,250 two-byte letters fit.
        let fits = "é".repeat(MAX_CHARS);
        assert!(choices(texts(&["a", "b", &fits]), 1).is_ok());
    }

    #[test]
    fn a_post_has_a_summary_and_a_suggestion_and_a_reply_neither() {
        let three = || texts(&["a", "b", "c"]);

        let post = proposed(
            Kind::Comment,
            Some(" منشور عن التوظيف. "),
            Some(like(Action::Comment)),
            three(),
            1,
        )
        .unwrap();
        assert_eq!(post.summary.as_deref(), Some("منشور عن التوظيف."));
        assert_eq!(post.suggestion.unwrap().reason, "Worth it.");
        assert_eq!(post.choices.len(), 3);

        let reply = proposed(Kind::Reply, None, None, three(), 1).unwrap();
        assert_eq!((reply.summary, reply.suggestion), (None, None));
        assert_eq!(reply.choices.len(), 3);

        let refused = [
            (
                Kind::Comment,
                None,
                Some(like(Action::None)),
                "the post has no summary",
            ),
            (
                Kind::Comment,
                Some("  "),
                Some(like(Action::None)),
                "the post has no summary",
            ),
            (
                Kind::Comment,
                Some("منشور"),
                None,
                "the post has no suggestion",
            ),
            (Kind::Reply, Some("منشور"), None, "a reply has no summary"),
            (
                Kind::Reply,
                None,
                Some(like(Action::None)),
                "a reply has no suggestion",
            ),
        ];
        for (kind, summary, suggestion, error) in refused {
            assert_eq!(
                proposed(kind, summary, suggestion, three(), 1).unwrap_err(),
                error
            );
        }
        let blank = Suggestion {
            reason: "  ".to_string(),
            ..like(Action::Repost)
        };
        assert_eq!(
            proposed(Kind::Comment, Some("منشور"), Some(blank), three(), 1).unwrap_err(),
            "the post has no suggestion"
        );
        let long = "ا".repeat(MAX_SUMMARY_CHARS + 1);
        assert_eq!(
            proposed(
                Kind::Comment,
                Some(&long),
                Some(like(Action::None)),
                three(),
                1
            )
            .unwrap_err(),
            "the summary is 301 characters, over 300"
        );
    }

    #[test]
    fn keeps_the_comments_only_of_a_post_claude_suggests_commenting_on() {
        let kept = |action| {
            proposed(
                Kind::Comment,
                Some("منشور"),
                Some(like(action)),
                texts(&["a", "b", "c"]),
                1,
            )
            .unwrap()
            .choices
            .len()
        };

        assert_eq!(kept(Action::Comment), 3);
        assert_eq!(kept(Action::Repost), 0);
        assert_eq!(kept(Action::None), 0);
    }
}
