//! Schedules: the parts of an approved proposal, each waiting to be sent through Publora at its
//! due time. Their life is drawn at the top of the desktop's src/models/schedules.rs. What the
//! user chooses to send ([`Engage`]), and what the app sends on its own ([`auto_parts`]), are
//! the same on the desktop and the API.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::engagements::{Content, MAX_COMMENT_CHARS, Part, Reaction};
use crate::proposals::{Action, Kind, Suggestion};
use crate::text_enum;

/// Where a schedule stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    /// Waiting for its due time.
    Scheduled,
    /// Claimed by a sender, which only one holds, so it cannot go out twice.
    Sending,
    /// Sent, as its engagement.
    Done,
    /// Sending it failed; `error` says why.
    Failed,
    /// No longer to be sent: the user took it back, or made it by hand first.
    Cancelled,
}

text_enum!(Status {
    Scheduled => "scheduled",
    Sending => "sending",
    Done => "done",
    Failed => "failed",
    Cancelled => "cancelled",
});

/// The engagement the user chose for a lead's activity, for the app to send through Publora: the
/// reaction to give the post and whether to repost it (a post only), and the comment, or the
/// reply to a comment, as they left it. In JSON:
///
/// ```json
/// { "reaction": "celebrate", "repost": false, "comment": "Congrats, Jane!" }
/// { "reaction": null, "repost": false, "comment": "Thank you!" }
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Engage {
    /// The reaction to give the lead's post; null for none, and always for a reply.
    pub reaction: Option<Reaction>,
    /// Whether to repost the lead's post, with no text of its own; always false for a reply.
    pub repost: bool,
    /// The comment on the post, or the reply to the comment, to write; null for none.
    pub comment: Option<String>,
}

impl Engage {
    /// What it sends, in the order it goes out (the reaction, the repost, then the comment),
    /// the comment trimmed; or why it cannot be sent, in words for the user.
    ///
    /// | answers  | engage                                        | sends                     |
    /// | -------- | --------------------------------------------- | ------------------------- |
    /// | a post   | like, repost, " Nice! "                       | like, repost, "Nice!"     |
    /// | a post   | celebrate, no repost, no comment              | celebrate                 |
    /// | a reply  | no reaction, no repost, "Thanks!"             | "Thanks!"                 |
    /// | a reply  | like                                          | refused: a comment        |
    /// | any      | "   "                                         | refused: empty            |
    /// | any      | 1,251 characters                              | refused: too long         |
    /// | any      | nothing                                       | refused: nothing          |
    pub fn contents(&self, kind: Kind) -> Result<Vec<Content>, &'static str> {
        if kind == Kind::Reply && (self.reaction.is_some() || self.repost) {
            return Err("a lead's comment only gets a reply: it cannot be reacted to or reposted");
        }
        let comment = match self.comment.as_deref().map(str::trim) {
            Some("") => return Err("the comment is empty: write one, or send none"),
            // As LinkedIn takes them, in characters, not bytes.
            Some(text) if text.chars().count() > MAX_COMMENT_CHARS => {
                return Err("the comment is over the 1,250 characters LinkedIn takes: shorten it");
            }
            Some(text) => Some(Content::Comment {
                text: text.to_string(),
            }),
            None => None,
        };
        let reaction = self.reaction.map(|reaction| Content::Reaction { reaction });
        let repost = self.repost.then_some(Content::Repost);
        let contents: Vec<Content> = [reaction, repost, comment].into_iter().flatten().collect();
        if contents.is_empty() {
            return Err("there is nothing to send: pick a reaction, a repost or a comment");
        }
        Ok(contents)
    }

    /// What Claude suggests for an activity of `kind`, as the user would most likely send it,
    /// from its `suggestion` (none for a reply, or a proposal written before Claude suggested)
    /// and the text of its pick (none when it wrote no choices). The same draft the window's
    /// composer starts from (desktop/src/components/feed/engage.ts, `suggested`), for the agent
    /// to schedule many at once as proposed.
    ///
    /// | kind    | suggestion           | pick       | engage                              |
    /// | ------- | -------------------- | ---------- | ----------------------------------- |
    /// | comment | celebrate, `none`    | any        | celebrate, no repost, no comment    |
    /// | comment | like, `repost`       | any        | like, repost, no comment            |
    /// | comment | insightful, `comment`| "Agreed."  | insightful, no repost, "Agreed."    |
    /// | comment | none                 | "Agreed."  | no reaction, no repost, "Agreed."   |
    /// | reply   | none                 | "Thanks!"  | no reaction, no repost, "Thanks!"   |
    pub fn suggested(kind: Kind, suggestion: Option<&Suggestion>, pick: Option<&str>) -> Self {
        let pick = pick.map(str::to_string);
        // A reply, or a post Claude suggested nothing for, gets its pick alone.
        let suggestion = match (kind, suggestion) {
            (Kind::Comment, Some(suggestion)) => suggestion,
            _ => {
                return Self {
                    reaction: None,
                    repost: false,
                    comment: pick,
                };
            }
        };
        // A post gets the suggested reaction, then the repost or the pick its action names.
        Self {
            reaction: Some(suggestion.reaction),
            repost: suggestion.action == Action::Repost,
            comment: pick.filter(|_| suggestion.action == Action::Comment),
        }
    }
}

/// Which of the actions the user lets the app take on its own (Settings).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Auto {
    pub react: bool,
    pub repost: bool,
}

impl Auto {
    /// As the user left them in Settings; both off while scheduling is off, as nothing goes out
    /// through Publora then.
    ///
    /// | scheduling | auto react | auto repost | react | repost |
    /// | ---------- | ---------- | ----------- | ----- | ------ |
    /// | on         | on         | off         | true  | false  |
    /// | off        | on         | on          | false | false  |
    pub fn new(scheduling: bool, auto_react: bool, auto_repost: bool) -> Self {
        Self {
            react: scheduling && auto_react,
            repost: scheduling && auto_repost,
        }
    }
}

/// What the app does on its own with a post it has just written for, before the user reviews
/// it: what Claude suggests, of the kinds the user turned on. A comment always waits for the
/// user's approval.
///
/// | suggestion            | auto react | auto repost | made on its own     |
/// | --------------------- | ---------- | ----------- | ------------------- |
/// | like, `none`          | on         | any         | the reaction        |
/// | like, `repost`        | on         | on          | the reaction, repost |
/// | like, `repost`        | off        | on          | the repost          |
/// | like, `comment`       | on         | on          | the reaction        |
/// | like, any             | off        | off         | nothing             |
/// | none (a reply)        | on         | on          | nothing             |
pub fn auto_parts(suggestion: Option<&Suggestion>, auto: Auto) -> Vec<Part> {
    let Some(suggestion) = suggestion else {
        return Vec::new();
    };
    [
        (Part::Reaction, auto.react),
        (
            Part::Repost,
            auto.repost && suggestion.action == Action::Repost,
        ),
    ]
    .into_iter()
    .filter_map(|(part, on)| on.then_some(part))
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn engage(reaction: Option<Reaction>, repost: bool, comment: Option<&str>) -> Engage {
        Engage {
            reaction,
            repost,
            comment: comment.map(str::to_string),
        }
    }

    #[test]
    fn sends_what_the_user_chose_in_the_order_it_goes_out() {
        let like = Content::Reaction {
            reaction: Reaction::Like,
        };
        let nice = Content::Comment {
            text: "Nice!".to_string(),
        };
        let all = engage(Some(Reaction::Like), true, Some(" Nice! "));

        assert_eq!(
            all.contents(Kind::Comment).unwrap(),
            [like, Content::Repost, nice]
        );
        let reply = engage(None, false, Some("Thanks!"));
        assert_eq!(reply.contents(Kind::Reply).unwrap().len(), 1);
        assert!(all.contents(Kind::Reply).is_err());
        assert!(
            engage(None, false, Some("  "))
                .contents(Kind::Comment)
                .is_err()
        );
        assert!(engage(None, false, None).contents(Kind::Comment).is_err());
    }

    // A comment as LinkedIn takes it: 1,250 characters (two-byte letters too), never 1,251.
    #[test]
    fn refuses_a_comment_longer_than_linkedin_takes() {
        let comment_of = |text: String| Engage {
            reaction: None,
            repost: false,
            comment: Some(text),
        };
        assert!(
            comment_of("é".repeat(MAX_COMMENT_CHARS))
                .contents(Kind::Comment)
                .is_ok()
        );
        assert!(
            comment_of("é".repeat(MAX_COMMENT_CHARS + 1))
                .contents(Kind::Comment)
                .is_err()
        );
    }

    #[test]
    fn sends_as_suggested_what_claude_proposed() {
        let suggest = |reaction, action| Suggestion {
            reaction,
            action,
            reason: "Because.".to_string(),
        };
        let as_suggested = |kind, suggestion: Option<Suggestion>, pick| {
            Engage::suggested(kind, suggestion.as_ref(), pick)
        };

        assert_eq!(
            as_suggested(
                Kind::Comment,
                Some(suggest(Reaction::Celebrate, Action::None)),
                Some("Agreed.")
            ),
            engage(Some(Reaction::Celebrate), false, None)
        );
        assert_eq!(
            as_suggested(
                Kind::Comment,
                Some(suggest(Reaction::Like, Action::Repost)),
                None
            ),
            engage(Some(Reaction::Like), true, None)
        );
        assert_eq!(
            as_suggested(
                Kind::Comment,
                Some(suggest(Reaction::Insightful, Action::Comment)),
                Some("Agreed.")
            ),
            engage(Some(Reaction::Insightful), false, Some("Agreed."))
        );
        assert_eq!(
            as_suggested(Kind::Comment, None, Some("Agreed.")),
            engage(None, false, Some("Agreed."))
        );
        assert_eq!(
            as_suggested(Kind::Reply, None, Some("Thanks!")),
            engage(None, false, Some("Thanks!"))
        );
    }

    #[test]
    fn makes_nothing_on_its_own_while_scheduling_is_off() {
        assert_eq!(
            Auto::new(true, true, false),
            Auto {
                react: true,
                repost: false
            }
        );
        assert_eq!(
            Auto::new(false, true, true),
            Auto {
                react: false,
                repost: false
            }
        );
    }

    #[test]
    fn plans_only_the_actions_the_user_turned_on() {
        let suggest = |action| Suggestion {
            reaction: Reaction::Like,
            action,
            reason: "Because.".to_string(),
        };
        let like = suggest(Action::None);
        let repost = suggest(Action::Repost);
        let comment = suggest(Action::Comment);
        let off = Auto::new(true, false, false);
        let both = Auto::new(true, true, true);
        let react_only = Auto::new(true, true, false);
        let repost_only = Auto::new(true, false, true);

        let nothing: Vec<Part> = Vec::new();
        assert_eq!(auto_parts(Some(&like), react_only), [Part::Reaction]);
        assert_eq!(auto_parts(Some(&like), repost_only), nothing);
        assert_eq!(
            auto_parts(Some(&repost), both),
            [Part::Reaction, Part::Repost]
        );
        assert_eq!(auto_parts(Some(&repost), repost_only), [Part::Repost]);
        assert_eq!(auto_parts(Some(&comment), both), [Part::Reaction]);
        assert_eq!(auto_parts(Some(&repost), off), nothing);
        assert_eq!(auto_parts(None, both), nothing);
    }
}
