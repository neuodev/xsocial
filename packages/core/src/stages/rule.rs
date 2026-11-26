//! The numbers the stages are decided by (docs/warm.md, §3), an org setting each, which an admin
//! tunes in Settings → Leads → Stages, and the limits they are checked by.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// A day in milliseconds, to turn the rule's days into times.
pub(super) const DAY_MS: i64 = 24 * 60 * 60 * 1000;

/// The org's numbers for the stages, six in all. In JSON, as [`StageRule::DEFAULT`]:
///
/// ```json
/// { "warm": { "windowDays": 30, "signals": 2, "comments": 3 },
///   "cold": { "comments": 5, "silenceDays": 45 },
///   "inviteDays": 30 }
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StageRule {
    pub warm: WarmRule,
    pub cold: ColdRule,
    /// Days an invitation may stay pending before the lead is cold: 30.
    pub invite_days: u32,
}

/// When a lead is warm: within the last `window_days`, either they replied and came back (a
/// reply, and `signals` signals in all), or they noticed sustained effort (a signal, after
/// `comments` comments by the owner).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct WarmRule {
    /// How far back signals and comments count, in days: 30, as most leads post once or twice
    /// a month, so a week holds too few chances to answer.
    pub window_days: u32,
    /// The signals, a reply among them, that make a lead warm: 2, such as a reply and a reaction.
    pub signals: u32,
    /// The owner's comments that, with one signal, make a lead warm: 3.
    pub comments: u32,
}

/// When a lead is cold for its silence: the owner commented `comments` times since its last
/// signal, and `silence_days` have passed since that signal (or, with none ever, since the first
/// of those comments).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ColdRule {
    /// The owner's comments with no signal after them that a lead can go cold after: 5.
    pub comments: u32,
    /// The days of silence, after those comments began, before it is cold: 45.
    pub silence_days: u32,
}

impl StageRule {
    /// The numbers until an admin sets others, from the Xhire org's data (docs/warm.md, §3).
    pub const DEFAULT: StageRule = StageRule {
        warm: WarmRule {
            window_days: 30,
            signals: 2,
            comments: 3,
        },
        cold: ColdRule {
            comments: 5,
            silence_days: 45,
        },
        invite_days: 30,
    };
}

impl Default for StageRule {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// The fewest days any of the rule's days may be: 1.
pub const MIN_DAYS: u32 = 1;

/// The most days any of the rule's days may be: 365, a year.
pub const MAX_DAYS: u32 = 365;

/// The fewest signals or comments any of the rule's counts may be: 1.
pub const MIN_COUNT: u32 = 1;

/// The most signals or comments any of the rule's counts may be: 20, more than any lead in the
/// Xhire org's data ever reached.
pub const MAX_COUNT: u32 = 20;

/// Why `rule` cannot be the org's, or `None` when it can: each of its days must be 1 to 365,
/// each of its counts 1 to 20; the first number out of its limits is named, the days first.
///
/// | change from the default | result                                         |
/// | ----------------------- | ---------------------------------------------- |
/// | none                    | `None`                                         |
/// | `warm.windowDays` 0     | the warm window is 1 to 365 days               |
/// | `inviteDays` 366        | an invitation's wait is 1 to 365 days          |
/// | `warm.signals` 21       | the signals that make a lead warm are 1 to 20  |
pub fn check_stage_rule(rule: &StageRule) -> Option<String> {
    // Each setting in days, and each in counts, with the words that name it before its limits.
    let day_settings = [
        ("the warm window is", rule.warm.window_days),
        (
            "the silence before a lead is cold is",
            rule.cold.silence_days,
        ),
        ("an invitation's wait is", rule.invite_days),
    ];
    let count_settings = [
        ("the signals that make a lead warm are", rule.warm.signals),
        ("the comments that make a lead warm are", rule.warm.comments),
        ("the comments before a lead is cold are", rule.cold.comments),
    ];
    // The first setting out of its limits, the days before the counts.
    let day_problem = day_settings
        .iter()
        .find(|(_, setting_days)| !(MIN_DAYS..=MAX_DAYS).contains(setting_days))
        .map(|(setting_words, _)| format!("{setting_words} {MIN_DAYS} to {MAX_DAYS} days"));
    let count_problem = count_settings
        .iter()
        .find(|(_, setting_count)| !(MIN_COUNT..=MAX_COUNT).contains(setting_count))
        .map(|(setting_words, _)| format!("{setting_words} {MIN_COUNT} to {MAX_COUNT}"));
    day_problem.or(count_problem)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_the_default() {
        assert_eq!(check_stage_rule(&StageRule::DEFAULT), None);
        assert_eq!(StageRule::default(), StageRule::DEFAULT);
    }

    #[test]
    fn accepts_each_number_at_its_edges() {
        let smallest_rule = StageRule {
            warm: WarmRule {
                window_days: 1,
                signals: 1,
                comments: 1,
            },
            cold: ColdRule {
                comments: 1,
                silence_days: 1,
            },
            invite_days: 1,
        };
        let largest_rule = StageRule {
            warm: WarmRule {
                window_days: 365,
                signals: 20,
                comments: 20,
            },
            cold: ColdRule {
                comments: 20,
                silence_days: 365,
            },
            invite_days: 365,
        };

        assert_eq!(check_stage_rule(&smallest_rule), None);
        assert_eq!(check_stage_rule(&largest_rule), None);
    }

    #[test]
    fn refuses_days_outside_a_year() {
        let zero_day_window = StageRule {
            warm: WarmRule {
                window_days: 0,
                ..StageRule::DEFAULT.warm
            },
            ..StageRule::DEFAULT
        };
        let invitation_over_a_year = StageRule {
            invite_days: 366,
            ..StageRule::DEFAULT
        };

        assert_eq!(
            check_stage_rule(&zero_day_window).as_deref(),
            Some("the warm window is 1 to 365 days")
        );
        assert_eq!(
            check_stage_rule(&invitation_over_a_year).as_deref(),
            Some("an invitation's wait is 1 to 365 days")
        );
    }

    #[test]
    fn refuses_counts_outside_1_to_20() {
        let too_many_signals = StageRule {
            warm: WarmRule {
                signals: 21,
                ..StageRule::DEFAULT.warm
            },
            ..StageRule::DEFAULT
        };
        let no_cold_comments = StageRule {
            cold: ColdRule {
                comments: 0,
                ..StageRule::DEFAULT.cold
            },
            ..StageRule::DEFAULT
        };

        assert_eq!(
            check_stage_rule(&too_many_signals).as_deref(),
            Some("the signals that make a lead warm are 1 to 20")
        );
        assert_eq!(
            check_stage_rule(&no_cold_comments).as_deref(),
            Some("the comments before a lead is cold are 1 to 20")
        );
    }

    #[test]
    fn reads_and_writes_its_nested_json() {
        let default_rule_json = serde_json::json!({
            "warm": { "windowDays": 30, "signals": 2, "comments": 3 },
            "cold": { "comments": 5, "silenceDays": 45 },
            "inviteDays": 30
        });

        assert_eq!(
            serde_json::to_value(StageRule::DEFAULT).unwrap(),
            default_rule_json
        );
        assert_eq!(
            serde_json::from_value::<StageRule>(default_rule_json).unwrap(),
            StageRule::DEFAULT
        );
    }
}
