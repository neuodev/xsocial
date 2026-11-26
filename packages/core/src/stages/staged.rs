//! The rule deciding a lead's stage from how it and its owner stand (docs/warm.md, §2 and §3):
//! what the members said first, then the connection its page showed, then what the lead did
//! toward the owner.

use super::connection::ConnectionState;
use super::mark::Mark;
use super::reason::{LeadCounts, OwnerCounts, Reason, WindowCounts};
use super::relationship::{Connection, Relationship, SignalKind};
use super::rule::{ColdRule, DAY_MS, StageRule};
use super::stage::Stage;
use crate::engagements::Part;

/// A lead's stage, and why.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Staged {
    pub stage: Stage,
    pub reason: Reason,
}

/// Decides the stage of a lead standing with its owner as `relationship` says, by the org's
/// `rule`, at `now` in milliseconds. The first match wins:
///
/// 1. archived → **abandoned**;
/// 2. marked converted → **converted**;
/// 3. connected with the owner → **messaged** if marked so, else **connected**;
/// 4. the owner's invitation pending → **invited**, or **cold** once it has waited the rule's
///    `invite_days`;
/// 5. otherwise, what the lead did toward the owner decides ([`decide_stage_by_signals`]):
///    **warm**, **cold**, **warming**, or **new**.
///
/// A messaged mark on a lead not connected counts for nothing: the connection decides first.
///
/// For example, with the default rule, a lead not connected who replied 3 days ago and
/// reacted 10 days ago is warm, "Replied once and reacted once in 30 days"; the same lead,
/// invited 31 days ago and still pending, is cold.
pub fn decide_stage(relationship: &Relationship, rule: &StageRule, now: i64) -> Staged {
    if relationship.archived {
        return make_staged(Stage::Abandoned, Reason::Archived);
    }
    if relationship.marks.contains(&Mark::Converted) {
        return make_staged(Stage::Converted, Reason::Converted);
    }
    match relationship.connection {
        Some(Connection {
            state: ConnectionState::Connected,
            ..
        }) => return decide_connected_stage(relationship),
        Some(Connection {
            state: ConnectionState::Invited,
            since,
        }) => return decide_invited_stage(since, rule.invite_days, now),
        Some(Connection {
            state: ConnectionState::NotConnected,
            ..
        })
        | None => {}
    }
    decide_stage_by_signals(relationship, rule, now)
}

// Decides a connected lead's stage: messaged if a member marked the first message sent, else
// connected.
fn decide_connected_stage(relationship: &Relationship) -> Staged {
    if relationship.marks.contains(&Mark::Messaged) {
        return make_staged(Stage::Messaged, Reason::Messaged);
    }
    make_staged(Stage::Connected, Reason::Connected)
}

// Decides an invited lead's stage, its invitation pending since `invited_at`: invited, or cold
// once it has waited `invite_days` or more. With 30 days: pending 29 days → invited, 30 → cold.
fn decide_invited_stage(invited_at: i64, invite_days: u32, now: i64) -> Staged {
    if now - invited_at >= i64::from(invite_days) * DAY_MS {
        return make_staged(Stage::Cold, Reason::InvitationStale { since: invited_at });
    }
    make_staged(
        Stage::Invited,
        Reason::InvitationPending { since: invited_at },
    )
}

/// Decides the stage of a lead neither connected nor invited, by what it did toward the owner.
/// The first match wins:
///
/// 1. in the window, a reply and the rule's `warm.signals` in all → **warm** (replied and came
///    back);
/// 2. in the window, a signal and the rule's `warm.comments` by the owner → **warm** (noticed
///    the effort);
/// 3. the rule's `cold.comments` since the lead's last signal, and its `cold.silence_days` since
///    that signal → **cold** ([`detect_silence`]);
/// 4. engaged in any way, ever → **warming**, which is also where warm falls back once its
///    signals leave the window;
/// 5. otherwise → **new**, even with a view of the owner's profile.
///
/// With the default rule: a reply and a reaction → warm; a reaction after 3 comments → warm; a
/// reaction after 2 comments → warming; 5 comments and nothing back for 45 days → cold.
fn decide_stage_by_signals(relationship: &Relationship, rule: &StageRule, now: i64) -> Staged {
    let window_counts = count_within_window(relationship, rule.warm.window_days, now);
    let signal_count = window_counts.lead.count_signals();
    if window_counts.lead.replies >= 1 && signal_count >= rule.warm.signals {
        return make_staged(Stage::Warm, Reason::RepliedAndReturned(window_counts));
    }
    if signal_count >= 1 && window_counts.owner.comments >= rule.warm.comments {
        return make_staged(Stage::Warm, Reason::NoticedEffort(window_counts));
    }
    if let Some(silence_reason) = detect_silence(relationship, &rule.cold, now) {
        return make_staged(Stage::Cold, silence_reason);
    }
    if !relationship.engagements.is_empty() {
        return make_staged(Stage::Warming, Reason::Engaged(window_counts));
    }
    make_staged(Stage::New, Reason::Untouched)
}

/// Counts what the lead and the owner did in the `window_days` up to `now`, its first moment
/// included: with 30 days, a reply exactly 30 days ago counts, one a minute older does not.
fn count_within_window(relationship: &Relationship, window_days: u32, now: i64) -> WindowCounts {
    let window_start = now - i64::from(window_days) * DAY_MS;
    // Counts the lead's signals of `kind` in the window.
    let count_signals_of_kind = |kind: SignalKind| {
        count_items(
            relationship
                .signals
                .iter()
                .filter(|signal| signal.kind == kind && signal.at >= window_start),
        )
    };
    // Counts the owner's engagements of `part` in the window.
    let count_engagements_of_part = |part: Part| {
        count_items(
            relationship
                .engagements
                .iter()
                .filter(|engagement| engagement.part == part && engagement.at >= window_start),
        )
    };
    WindowCounts {
        lead: LeadCounts {
            replies: count_signals_of_kind(SignalKind::Reply),
            reactions: count_signals_of_kind(SignalKind::Reaction),
            views: count_signals_of_kind(SignalKind::View),
        },
        owner: OwnerCounts {
            comments: count_engagements_of_part(Part::Comment),
            reactions: count_engagements_of_part(Part::Reaction),
        },
        since: window_start,
    }
}

/// Detects a lead cold for its silence, returning why, or `None` when it is not: the owner
/// commented at least `rule.comments` times since the lead's last signal (all their comments,
/// when none ever came), and at least `rule.silence_days` have passed since that signal (or, with
/// none ever, since the first of those comments).
///
/// With the default 5 comments and 45 days:
///
/// | last signal  | comments since           | cold |
/// | ------------ | ------------------------ | ---- |
/// | 50 days ago  | 5                        | yes  |
/// | 50 days ago  | 4                        | no   |
/// | 40 days ago  | 5                        | no   |
/// | none         | 5, the first 45 days ago | yes  |
/// | none         | 5, the first 20 days ago | no   |
fn detect_silence(relationship: &Relationship, rule: &ColdRule, now: i64) -> Option<Reason> {
    let last_signal_at = relationship.signals.iter().map(|signal| signal.at).max();
    // When the owner commented after the lead's last signal; every comment, with none ever.
    let unanswered_comments: Vec<i64> = relationship
        .engagements
        .iter()
        .filter(|engagement| engagement.part == Part::Comment)
        .map(|comment| comment.at)
        .filter(|commented_at| last_signal_at.is_none_or(|signal_at| *commented_at > signal_at))
        .collect();
    let unanswered_count = count_items(unanswered_comments.iter());
    if unanswered_count < rule.comments {
        return None;
    }
    let silence_start = last_signal_at.or_else(|| unanswered_comments.iter().copied().min())?;
    if now - silence_start < i64::from(rule.silence_days) * DAY_MS {
        return None;
    }
    Some(Reason::Unanswered {
        comments: unanswered_count,
        since: silence_start,
    })
}

// Makes a stage with its reason.
fn make_staged(stage: Stage, reason: Reason) -> Staged {
    Staged { stage, reason }
}

// Counts the items, as a `u32` like the window's counts; a count past `u32::MAX`, which no lead
// ever reaches, stays at it.
fn count_items<T>(items: impl Iterator<Item = T>) -> u32 {
    u32::try_from(items.count()).unwrap_or(u32::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stages::relationship::{Engagement, Signal};
    use crate::stages::rule::WarmRule;

    // Nov 26, 2026 at 00:00 UTC, in milliseconds.
    const NOW: i64 = 1_795_651_200_000;

    const DEFAULT_RULE: StageRule = StageRule::DEFAULT;

    // Subtracts `days` from `NOW`: the time that many days ago.
    fn subtract_days(days: i64) -> i64 {
        NOW - days * DAY_MS
    }

    fn make_signal(kind: SignalKind, days_ago: i64) -> Signal {
        Signal {
            kind,
            at: subtract_days(days_ago),
        }
    }

    fn make_engagement(part: Part, days_ago: i64) -> Engagement {
        Engagement {
            part,
            at: subtract_days(days_ago),
        }
    }

    // Makes a lead the owner commented on, the days ago of each comment given.
    fn make_commented_lead(comment_days_ago: &[i64]) -> Relationship {
        Relationship {
            engagements: comment_days_ago
                .iter()
                .map(|days_ago| make_engagement(Part::Comment, *days_ago))
                .collect(),
            ..Relationship::default()
        }
    }

    fn make_connection(state: ConnectionState, days_ago: i64) -> Option<Connection> {
        Some(Connection {
            state,
            since: subtract_days(days_ago),
        })
    }

    // Decides the lead's stage by the default rule, leaving its reason out.
    fn decide_default_stage(relationship: &Relationship) -> Stage {
        decide_stage(relationship, &DEFAULT_RULE, NOW).stage
    }

    #[test]
    fn a_lead_never_engaged_is_new() {
        let viewed_only = Relationship {
            signals: vec![make_signal(SignalKind::View, 2)],
            ..Relationship::default()
        };

        assert_eq!(
            decide_stage(&Relationship::default(), &DEFAULT_RULE, NOW),
            make_staged(Stage::New, Reason::Untouched)
        );
        // A view with no engagement says the lead looked, not that they know the owner.
        assert_eq!(decide_default_stage(&viewed_only), Stage::New);
    }

    #[test]
    fn a_reaction_alone_is_engagement_enough_to_warm() {
        let reacted_only = Relationship {
            engagements: vec![make_engagement(Part::Reaction, 40)],
            ..Relationship::default()
        };

        assert_eq!(decide_default_stage(&reacted_only), Stage::Warming);
    }

    #[test]
    fn the_owner_s_reactions_are_counted_but_never_warm_a_lead() {
        // A reaction back after 3 reactions and 1 comment by the owner: rule 2 counts comments.
        let reacted_after_three_reactions = Relationship {
            signals: vec![make_signal(SignalKind::Reaction, 2)],
            engagements: vec![
                make_engagement(Part::Reaction, 20),
                make_engagement(Part::Reaction, 12),
                make_engagement(Part::Reaction, 3),
                make_engagement(Part::Comment, 3),
                // Outside the window: not counted.
                make_engagement(Part::Reaction, 40),
            ],
            ..Relationship::default()
        };

        assert_eq!(
            decide_stage(&reacted_after_three_reactions, &DEFAULT_RULE, NOW),
            make_staged(
                Stage::Warming,
                Reason::Engaged(WindowCounts {
                    lead: LeadCounts {
                        replies: 0,
                        reactions: 1,
                        views: 0,
                    },
                    owner: OwnerCounts {
                        comments: 1,
                        reactions: 3,
                    },
                    since: subtract_days(30),
                })
            )
        );
    }

    #[test]
    fn a_reply_and_a_second_signal_make_a_lead_warm() {
        let replied_and_reacted = Relationship {
            signals: vec![
                make_signal(SignalKind::Reply, 3),
                make_signal(SignalKind::Reaction, 10),
            ],
            ..make_commented_lead(&[12, 4])
        };
        let replied_and_viewed = Relationship {
            signals: vec![
                make_signal(SignalKind::Reply, 3),
                make_signal(SignalKind::View, 1),
            ],
            ..make_commented_lead(&[4])
        };
        let replied_once = Relationship {
            signals: vec![make_signal(SignalKind::Reply, 3)],
            ..make_commented_lead(&[4])
        };
        let reacted_twice = Relationship {
            signals: vec![
                make_signal(SignalKind::Reaction, 3),
                make_signal(SignalKind::Reaction, 9),
            ],
            ..make_commented_lead(&[4, 10])
        };

        assert_eq!(
            decide_stage(&replied_and_reacted, &DEFAULT_RULE, NOW),
            make_staged(
                Stage::Warm,
                Reason::RepliedAndReturned(WindowCounts {
                    lead: LeadCounts {
                        replies: 1,
                        reactions: 1,
                        views: 0,
                    },
                    owner: OwnerCounts {
                        comments: 2,
                        reactions: 0,
                    },
                    since: subtract_days(30),
                })
            )
        );
        assert_eq!(decide_default_stage(&replied_and_viewed), Stage::Warm);
        // A reply alone, or two signals with no reply, is not yet warm.
        assert_eq!(decide_default_stage(&replied_once), Stage::Warming);
        assert_eq!(decide_default_stage(&reacted_twice), Stage::Warming);
    }

    #[test]
    fn a_signal_after_three_comments_makes_a_lead_warm() {
        let reacted_after_three_comments = Relationship {
            signals: vec![make_signal(SignalKind::Reaction, 2)],
            ..make_commented_lead(&[20, 12, 3])
        };
        let reacted_after_two_comments = Relationship {
            signals: vec![make_signal(SignalKind::Reaction, 2)],
            ..make_commented_lead(&[12, 3])
        };

        assert_eq!(
            decide_stage(&reacted_after_three_comments, &DEFAULT_RULE, NOW).reason,
            Reason::NoticedEffort(WindowCounts {
                lead: LeadCounts {
                    replies: 0,
                    reactions: 1,
                    views: 0,
                },
                owner: OwnerCounts {
                    comments: 3,
                    reactions: 0,
                },
                since: subtract_days(30),
            })
        );
        assert_eq!(
            decide_default_stage(&reacted_after_two_comments),
            Stage::Warming
        );
    }

    #[test]
    fn counts_the_window_s_first_moment_and_nothing_before() {
        let replied_at_the_window_start = Relationship {
            signals: vec![
                make_signal(SignalKind::Reply, 30),
                make_signal(SignalKind::Reaction, 5),
            ],
            ..make_commented_lead(&[31])
        };
        let replied_a_minute_before_it = Relationship {
            signals: vec![
                Signal {
                    kind: SignalKind::Reply,
                    at: subtract_days(30) - 60_000,
                },
                make_signal(SignalKind::Reaction, 5),
            ],
            ..make_commented_lead(&[31])
        };

        assert_eq!(
            decide_default_stage(&replied_at_the_window_start),
            Stage::Warm
        );
        assert_eq!(
            decide_default_stage(&replied_a_minute_before_it),
            Stage::Warming
        );
    }

    #[test]
    fn warm_falls_back_to_warming_once_its_signals_leave_the_window() {
        let warm_last_month = Relationship {
            signals: vec![
                make_signal(SignalKind::Reply, 33),
                make_signal(SignalKind::Reaction, 35),
            ],
            ..make_commented_lead(&[36])
        };

        assert_eq!(
            decide_stage(&warm_last_month, &DEFAULT_RULE, NOW),
            make_staged(
                Stage::Warming,
                Reason::Engaged(WindowCounts {
                    lead: LeadCounts::default(),
                    owner: OwnerCounts::default(),
                    since: subtract_days(30),
                })
            )
        );
    }

    #[test]
    fn five_comments_unanswered_for_45_days_make_a_lead_cold() {
        let never_answered = make_commented_lead(&[45, 30, 20, 10, 2]);
        let first_comment_20_days_ago = make_commented_lead(&[20, 15, 10, 5, 2]);
        let four_comments_unanswered = make_commented_lead(&[60, 30, 20, 10]);

        assert_eq!(
            decide_stage(&never_answered, &DEFAULT_RULE, NOW),
            make_staged(
                Stage::Cold,
                Reason::Unanswered {
                    comments: 5,
                    since: subtract_days(45),
                }
            )
        );
        assert_eq!(
            decide_default_stage(&first_comment_20_days_ago),
            Stage::Warming
        );
        assert_eq!(
            decide_default_stage(&four_comments_unanswered),
            Stage::Warming
        );
    }

    #[test]
    fn counts_the_silence_from_the_lead_s_last_signal() {
        // Answered 50 days ago, then 5 comments with no answer: cold.
        let silent_since_50_days = Relationship {
            signals: vec![make_signal(SignalKind::Reply, 50)],
            ..make_commented_lead(&[60, 40, 30, 20, 10, 5])
        };
        // Answered 40 days ago: not yet 45 days of silence.
        let silent_since_40_days = Relationship {
            signals: vec![make_signal(SignalKind::Reply, 40)],
            ..make_commented_lead(&[38, 30, 20, 10, 5])
        };
        // Answered 50 days ago, but only 4 comments since.
        let four_comments_since_the_answer = Relationship {
            signals: vec![make_signal(SignalKind::Reply, 50)],
            ..make_commented_lead(&[60, 55, 40, 30, 20, 10])
        };

        assert_eq!(
            decide_stage(&silent_since_50_days, &DEFAULT_RULE, NOW).reason,
            Reason::Unanswered {
                comments: 5,
                since: subtract_days(50),
            }
        );
        assert_eq!(decide_default_stage(&silent_since_40_days), Stage::Warming);
        assert_eq!(
            decide_default_stage(&four_comments_since_the_answer),
            Stage::Warming
        );
    }

    #[test]
    fn a_new_signal_warms_a_cold_lead_again() {
        let cold_lead = make_commented_lead(&[60, 50, 40, 30, 20]);
        let answered_yesterday = Relationship {
            signals: vec![make_signal(SignalKind::Reaction, 1)],
            ..cold_lead.clone()
        };

        assert_eq!(decide_default_stage(&cold_lead), Stage::Cold);
        // One reaction after 2 comments in the window, and the 5 unanswered ones answered.
        assert_eq!(decide_default_stage(&answered_yesterday), Stage::Warming);
    }

    #[test]
    fn an_invitation_is_cold_once_it_has_waited_30_days() {
        let invited_29_days_ago = Relationship {
            connection: make_connection(ConnectionState::Invited, 29),
            ..make_commented_lead(&[40])
        };
        let invited_30_days_ago = Relationship {
            connection: make_connection(ConnectionState::Invited, 30),
            ..make_commented_lead(&[40])
        };

        assert_eq!(
            decide_stage(&invited_29_days_ago, &DEFAULT_RULE, NOW),
            make_staged(
                Stage::Invited,
                Reason::InvitationPending {
                    since: subtract_days(29)
                }
            )
        );
        assert_eq!(
            decide_stage(&invited_30_days_ago, &DEFAULT_RULE, NOW),
            make_staged(
                Stage::Cold,
                Reason::InvitationStale {
                    since: subtract_days(30)
                }
            )
        );
    }

    #[test]
    fn a_connection_overrules_the_signals() {
        let warm_and_connected = Relationship {
            connection: make_connection(ConnectionState::Connected, 2),
            signals: vec![
                make_signal(SignalKind::Reply, 3),
                make_signal(SignalKind::View, 1),
            ],
            ..make_commented_lead(&[4])
        };
        let warm_and_not_connected = Relationship {
            connection: make_connection(ConnectionState::NotConnected, 2),
            ..warm_and_connected.clone()
        };

        assert_eq!(decide_default_stage(&warm_and_connected), Stage::Connected);
        // The page says not connected: the signals decide again.
        assert_eq!(decide_default_stage(&warm_and_not_connected), Stage::Warm);
    }

    #[test]
    fn a_first_message_counts_only_once_connected() {
        let messaged_lead = Relationship {
            marks: vec![Mark::Messaged],
            connection: make_connection(ConnectionState::Connected, 5),
            ..make_commented_lead(&[10])
        };
        let messaged_but_invited = Relationship {
            connection: make_connection(ConnectionState::Invited, 5),
            ..messaged_lead.clone()
        };

        assert_eq!(
            decide_stage(&messaged_lead, &DEFAULT_RULE, NOW),
            make_staged(Stage::Messaged, Reason::Messaged)
        );
        assert_eq!(decide_default_stage(&messaged_but_invited), Stage::Invited);
    }

    #[test]
    fn converted_wins_over_the_connection_and_archived_over_all() {
        let converted_lead = Relationship {
            marks: vec![Mark::Messaged, Mark::Converted],
            connection: make_connection(ConnectionState::Connected, 5),
            ..make_commented_lead(&[10])
        };
        let archived_customer = Relationship {
            archived: true,
            ..converted_lead.clone()
        };

        assert_eq!(
            decide_stage(&converted_lead, &DEFAULT_RULE, NOW),
            make_staged(Stage::Converted, Reason::Converted)
        );
        assert_eq!(
            decide_stage(&archived_customer, &DEFAULT_RULE, NOW),
            make_staged(Stage::Abandoned, Reason::Archived)
        );
    }

    #[test]
    fn follows_the_org_s_own_numbers() {
        // A reaction after 2 comments: warming by default, warm when 2 comments are enough.
        let reacted_after_two_comments = Relationship {
            signals: vec![make_signal(SignalKind::Reaction, 2)],
            ..make_commented_lead(&[12, 3])
        };
        let two_comments_enough = StageRule {
            warm: WarmRule {
                comments: 2,
                ..DEFAULT_RULE.warm
            },
            ..DEFAULT_RULE
        };
        // A reply and a reaction 40 days ago: warming in 30 days, warm in 60.
        let warm_40_days_ago = Relationship {
            signals: vec![
                make_signal(SignalKind::Reply, 40),
                make_signal(SignalKind::Reaction, 41),
            ],
            ..make_commented_lead(&[42])
        };
        let window_of_60_days = StageRule {
            warm: WarmRule {
                window_days: 60,
                ..DEFAULT_RULE.warm
            },
            ..DEFAULT_RULE
        };

        assert_eq!(
            decide_default_stage(&reacted_after_two_comments),
            Stage::Warming
        );
        assert_eq!(
            decide_stage(&reacted_after_two_comments, &two_comments_enough, NOW).stage,
            Stage::Warm
        );
        assert_eq!(decide_default_stage(&warm_40_days_ago), Stage::Warming);
        assert_eq!(
            decide_stage(&warm_40_days_ago, &window_of_60_days, NOW).stage,
            Stage::Warm
        );
    }
}
