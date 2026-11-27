//! Why a lead has its stage, kept with it (`stages.reason`, JSON) so the screens and Claude can say
//! so in one line ([`Reason::describe_reason`]): "Replied once and reacted once after 2 comments
//! and 3 reactions in 30 days".

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::rule::DAY_MS;

/// Which part of the rule decided a lead's stage, with the counts and times it decided by. In
/// JSON its `rule` is kebab-case text, beside them: `{ "rule": "invitation-pending", "since":
/// 1793000000000 }`, or `{ "rule": "replied-and-returned", "lead": { "replies": 1, "reactions":
/// 1, "views": 0 }, "owner": { "comments": 2, "reactions": 3 }, "since": 1792540800000 }`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "rule", rename_all = "kebab-case", deny_unknown_fields)]
pub enum Reason {
    /// The lead is archived: abandoned.
    Archived,
    /// A member marked it converted.
    Converted,
    /// Connected, and a member marked the first message sent: messaged.
    Messaged,
    /// Its page says it is connected with the owner, and no message is marked yet: connected.
    Connected,
    /// The owner's invitation has been pending `since` then, not yet the rule's `invite_days`:
    /// invited.
    InvitationPending { since: i64 },
    /// The owner's invitation has been pending `since` then, the rule's `invite_days` or more:
    /// cold.
    InvitationStale { since: i64 },
    /// Warm by the rule's first part: in the window, a reply and enough signals in all.
    RepliedAndReturned(WindowCounts),
    /// Warm by the rule's second part: in the window, a signal after enough comments.
    NoticedEffort(WindowCounts),
    /// Cold for its silence: the owner's `comments` since the lead's last signal, and when that
    /// silence began (the last signal, or the first of those comments when none ever came).
    Unanswered { comments: u32, since: i64 },
    /// Engaged, and warm by neither part: warming.
    Engaged(WindowCounts),
    /// The owner never engaged: new.
    Untouched,
}

/// What the lead and the owner did toward each other, counted within the rule's window
/// (`warm.window_days`) up to when the stage was decided.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WindowCounts {
    /// What the lead did toward the owner: its signals.
    pub lead: LeadCounts,
    /// What the owner did on the lead's activities.
    pub owner: OwnerCounts,
    /// When the window began, in milliseconds: the rule's `window_days` before it was decided.
    pub since: i64,
}

/// The lead's signals toward the owner in the window, by kind.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LeadCounts {
    /// Its replies to the owner's comments.
    pub replies: u32,
    /// Its reactions to the owner's comments.
    pub reactions: u32,
    /// Its views of the owner's profile.
    pub views: u32,
}

/// The owner's engagements on the lead's activities in the window, by part.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct OwnerCounts {
    /// Their comments, replies to the lead's comments included.
    pub comments: u32,
    /// Their reactions.
    pub reactions: u32,
}

impl LeadCounts {
    /// Counts the lead's signals in all: replies, reactions and views.
    pub fn count_signals(&self) -> u32 {
        self.replies + self.reactions + self.views
    }
}

impl Reason {
    /// Describes the reason in one line at `now`, in milliseconds, for the screens and Claude:
    ///
    /// | reason                                                              | line                                                                    |
    /// | ------------------------------------------------------------------- | ----------------------------------------------------------------------- |
    /// | replied-and-returned: lead 1 reply, 1 reaction; owner 2 comments, 3 reactions | Replied once and reacted once after 2 comments and 3 reactions in 30 days |
    /// | noticed-effort: lead 1 reaction; owner 3 comments                   | Reacted once after 3 comments in 30 days                                |
    /// | engaged: owner 2 comments, 1 reaction                               | No answer to 2 comments and 1 reaction in 30 days                       |
    /// | engaged: nothing                                                    | No engagement or answer in 30 days                                      |
    /// | unanswered: 5 comments, 52 days                                     | No answer to 5 comments in 52 days                                      |
    /// | invitation-pending, 12 days ago                                     | Invited 12 days ago                                                     |
    /// | invitation-pending, an hour ago                                     | Invited today                                                           |
    /// | invitation-stale, 34 days ago                                       | Invitation pending for 34 days                                          |
    pub fn describe_reason(&self, now: i64) -> String {
        match self {
            Reason::Archived => "Archived".to_string(),
            Reason::Converted => "Marked converted".to_string(),
            Reason::Messaged => "Connected, and the first message sent".to_string(),
            Reason::Connected => "Connected, and no message sent yet".to_string(),
            Reason::InvitationPending { since } => format!(
                "Invited {}",
                write_days_ago(count_days_between(*since, now))
            ),
            Reason::InvitationStale { since } => format!(
                "Invitation pending for {}",
                write_days(count_days_between(*since, now))
            ),
            Reason::RepliedAndReturned(window_counts)
            | Reason::NoticedEffort(window_counts)
            | Reason::Engaged(window_counts) => describe_window_counts(window_counts, now),
            Reason::Unanswered { comments, since } => format!(
                "No answer to {} in {}",
                write_count(*comments, "comment"),
                write_days(count_days_between(*since, now))
            ),
            Reason::Untouched => "Never engaged".to_string(),
        }
    }
}

// Describes the window's counts in one line: the lead's signals, after the owner's engagements,
// in the window's days; "Replied once and reacted once after 2 comments and 3 reactions in 30
// days", "No answer to 2 comments in 30 days", "No engagement or answer in 30 days".
fn describe_window_counts(window_counts: &WindowCounts, now: i64) -> String {
    let window_length = write_days(count_days_between(window_counts.since, now));
    let lead_counts = window_counts.lead;
    let owner_counts = window_counts.owner;
    // Each of the lead's signals with its count, those of none left out: ["replied once",
    // "reacted twice"].
    let signal_phrases: Vec<String> = [
        ("replied", lead_counts.replies),
        ("reacted", lead_counts.reactions),
        ("viewed the owner's profile", lead_counts.views),
    ]
    .into_iter()
    .filter(|(_, signal_count)| *signal_count > 0)
    .map(|(verb, signal_count)| format!("{verb} {}", write_times(signal_count)))
    .collect();
    // Each of the owner's engagements with its count, those of none left out: ["2 comments",
    // "3 reactions"].
    let engagement_phrases: Vec<String> = [
        (owner_counts.comments, "comment"),
        (owner_counts.reactions, "reaction"),
    ]
    .into_iter()
    .filter(|(engagement_count, _)| *engagement_count > 0)
    .map(|(engagement_count, part)| write_count(engagement_count, part))
    .collect();
    let engagements_sentence = engagement_phrases.join(" and ");

    if signal_phrases.is_empty() && engagement_phrases.is_empty() {
        return format!("No engagement or answer in {window_length}");
    }
    if signal_phrases.is_empty() {
        return format!("No answer to {engagements_sentence} in {window_length}");
    }
    let signals_sentence = capitalise_first_letter(&signal_phrases.join(" and "));
    if engagement_phrases.is_empty() {
        return format!("{signals_sentence} in {window_length}");
    }
    format!("{signals_sentence} after {engagements_sentence} in {window_length}")
}

// Counts the whole days from `from` to `to`, both in milliseconds, none when `to` is earlier: 30
// days and 5 hours → 30.
fn count_days_between(from: i64, to: i64) -> i64 {
    ((to - from) / DAY_MS).max(0)
}

// Writes days in words: 0 → "0 days", 1 → "1 day", 30 → "30 days".
fn write_days(day_count: i64) -> String {
    if day_count == 1 {
        return "1 day".to_string();
    }
    format!("{day_count} days")
}

// Writes how long ago, in days, as people say it: 0 → "today", 1 → "yesterday", 12 → "12 days
// ago".
fn write_days_ago(day_count: i64) -> String {
    match day_count {
        0 => "today".to_string(),
        1 => "yesterday".to_string(),
        _ => format!("{} ago", write_days(day_count)),
    }
}

// Writes how many times, in words: 1 → "once", 2 → "twice", 5 → "5 times".
fn write_times(time_count: u32) -> String {
    match time_count {
        1 => "once".to_string(),
        2 => "twice".to_string(),
        _ => format!("{time_count} times"),
    }
}

// Writes a count of a thing, in words: (1, "comment") → "1 comment", (3, "comment") → "3
// comments".
fn write_count(thing_count: u32, thing: &str) -> String {
    if thing_count == 1 {
        return format!("1 {thing}");
    }
    format!("{thing_count} {thing}s")
}

// Capitalises the text's first letter: "replied once" → "Replied once".
fn capitalise_first_letter(text: &str) -> String {
    let mut remaining_letters = text.chars();
    let Some(first_letter) = remaining_letters.next() else {
        return String::new();
    };
    first_letter
        .to_uppercase()
        .chain(remaining_letters)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    // Nov 26, 2026 at 00:00 UTC, in milliseconds.
    const NOW: i64 = 1_795_651_200_000;

    // Subtracts `days` from `NOW`: the time that many days ago.
    fn subtract_days(days: i64) -> i64 {
        NOW - days * DAY_MS
    }

    // Makes the counts of a 30-day window.
    fn make_window_counts(lead: LeadCounts, owner: OwnerCounts) -> WindowCounts {
        WindowCounts {
            lead,
            owner,
            since: subtract_days(30),
        }
    }

    #[test]
    fn says_what_the_lead_did_after_the_owner_s_engagements() {
        let replied_and_reacted = Reason::RepliedAndReturned(make_window_counts(
            LeadCounts {
                replies: 1,
                reactions: 1,
                views: 0,
            },
            OwnerCounts {
                comments: 2,
                reactions: 3,
            },
        ));
        let reacted_after_three_comments = Reason::NoticedEffort(make_window_counts(
            LeadCounts {
                reactions: 1,
                ..LeadCounts::default()
            },
            OwnerCounts {
                comments: 3,
                reactions: 0,
            },
        ));
        let replied_and_viewed = Reason::RepliedAndReturned(make_window_counts(
            LeadCounts {
                replies: 2,
                reactions: 0,
                views: 1,
            },
            OwnerCounts::default(),
        ));

        assert_eq!(
            replied_and_reacted.describe_reason(NOW),
            "Replied once and reacted once after 2 comments and 3 reactions in 30 days"
        );
        assert_eq!(
            reacted_after_three_comments.describe_reason(NOW),
            "Reacted once after 3 comments in 30 days"
        );
        assert_eq!(
            replied_and_viewed.describe_reason(NOW),
            "Replied twice and viewed the owner's profile once in 30 days"
        );
    }

    #[test]
    fn says_when_nothing_answered() {
        let commented_and_reacted = OwnerCounts {
            comments: 2,
            reactions: 1,
        };
        let reacted_only = OwnerCounts {
            comments: 0,
            reactions: 4,
        };

        assert_eq!(
            Reason::Engaged(make_window_counts(
                LeadCounts::default(),
                commented_and_reacted
            ))
            .describe_reason(NOW),
            "No answer to 2 comments and 1 reaction in 30 days"
        );
        assert_eq!(
            Reason::Engaged(make_window_counts(LeadCounts::default(), reacted_only))
                .describe_reason(NOW),
            "No answer to 4 reactions in 30 days"
        );
        assert_eq!(
            Reason::Engaged(make_window_counts(
                LeadCounts::default(),
                OwnerCounts::default()
            ))
            .describe_reason(NOW),
            "No engagement or answer in 30 days"
        );
        assert_eq!(
            Reason::Unanswered {
                comments: 5,
                since: subtract_days(52)
            }
            .describe_reason(NOW),
            "No answer to 5 comments in 52 days"
        );
    }

    #[test]
    fn says_how_long_an_invitation_has_waited() {
        // An hour ago, a day ago, 12 days ago.
        let invited_at = |since: i64| Reason::InvitationPending { since }.describe_reason(NOW);
        assert_eq!(invited_at(NOW - DAY_MS / 24), "Invited today");
        assert_eq!(invited_at(subtract_days(1)), "Invited yesterday");
        assert_eq!(invited_at(subtract_days(12)), "Invited 12 days ago");
        assert_eq!(
            Reason::InvitationStale {
                since: subtract_days(34)
            }
            .describe_reason(NOW),
            "Invitation pending for 34 days"
        );
    }

    #[test]
    fn writes_its_rule_as_kebab_case_text_beside_its_counts() {
        let replied_and_reacted = Reason::RepliedAndReturned(make_window_counts(
            LeadCounts {
                replies: 1,
                reactions: 1,
                views: 0,
            },
            OwnerCounts {
                comments: 2,
                reactions: 3,
            },
        ));
        let expected_json = serde_json::json!({
            "rule": "replied-and-returned",
            "lead": { "replies": 1, "reactions": 1, "views": 0 },
            "owner": { "comments": 2, "reactions": 3 },
            "since": subtract_days(30)
        });

        assert_eq!(
            serde_json::to_value(replied_and_reacted).unwrap(),
            expected_json
        );
        assert_eq!(
            serde_json::from_value::<Reason>(expected_json).unwrap(),
            replied_and_reacted
        );
        assert_eq!(
            serde_json::to_value(Reason::Untouched).unwrap(),
            serde_json::json!({ "rule": "untouched" })
        );
    }

    #[test]
    fn refuses_a_rule_it_does_not_know() {
        let unknown_rule = serde_json::json!({ "rule": "lukewarm" });

        assert!(serde_json::from_value::<Reason>(unknown_rule).is_err());
    }
}
