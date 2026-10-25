//! How a member's LinkedIn account paces itself to LinkedIn's limits. LinkedIn publishes none:
//! they differ by account and change without notice, and Publora passes them on as a refusal,
//! `429 LINKEDIN_RATE_LIMITED` with a `retryAfter` (https://docs.publora.com/guides/error-codes).
//! So the pace is learned, and leans to the account's safety: a limit pauses the account,
//! stretches its gaps and caps what it sends in 24 hours; clean sends win the room back slowly.
//!
//! ```text
//!   limit at 12:00 (sent 20 in 24h)   pause 1h → 13:00, gaps ×2 (20–40 min), at most 16 in 24h
//!   another limit before easing       pause 2h, gaps ×4, at most 80% of what it sent
//!   every 10 clean sends              gaps −10% (never under 10–20 min), one limit forgiven
//!   every day since the last limit    one more allowed in 24h
//! ```
//!
//! The rules are pure: the time, the sends and the randomness come in as values, so each case
//! below is a test. The API keeps each member's [`Pace`] and applies it (src/publisher.rs).

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::pacing::{Gaps, MAX_GAP, MIN_GAP};

const MINUTE: i64 = 60 * 1000;
const HOUR: i64 = 60 * MINUTE;

/// The window the ceiling counts sends in: any 24 hours, rolling.
pub const DAY: i64 = 24 * HOUR;

/// How long the first limit pauses an account; each one after it, before a clean stretch
/// forgives it, pauses twice as long.
pub const FIRST_PAUSE: i64 = HOUR;

/// The longest a limit pauses an account for on its own count; a longer `retryAfter` from
/// LinkedIn is kept.
pub const MAX_PAUSE: i64 = 24 * HOUR;

/// The gaps as [`crate::pacing`] has them, in percent: 10 to 20 minutes.
pub const BASE_STRETCH: u32 = 100;

/// The most a limit stretches the gaps to, in percent: ×8, 80 to 160 minutes.
pub const MAX_STRETCH: u32 = 800;

/// How many clean sends in a row ease the pace once ([`Pace::sent`]).
pub const EASE_EVERY: u32 = 10;

/// The share of what an account sent in the 24 hours before a limit it may send in 24 hours
/// after it, in percent: 20 sent → at most 16.
pub const CEILING_SHARE: u32 = 80;

/// The fewest a learned ceiling allows in 24 hours: a limit hit with little sent (LinkedIn
/// counting what the user did by hand) still lets a few go, the pause and the gaps doing the
/// rest.
pub const MIN_CEILING: u32 = 3;

/// A member's pace: how stretched their gaps are, the most they send in 24 hours, and whether
/// they are paused; with what it was learned from. [`Pace::default`] until a first limit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pace {
    /// The gaps between two parts, in percent of 10–20 minutes: 200 is 20–40 minutes.
    pub stretch: u32,
    /// The most sent in any 24 hours, learned at the last limit; `None` before any.
    pub ceiling: Option<Ceiling>,
    /// Until when nothing is sent, after a limit; `None` before any.
    pub paused_until: Option<i64>,
    /// The limits not yet forgiven: the next pause is [`FIRST_PAUSE`] doubled this many times.
    pub strikes: u32,
    /// Clean sends since the pace last changed: the [`EASE_EVERY`]th eases it.
    pub clean: u32,
}

/// The most an account sends in any 24 hours, as learned at `set_at`, before it rises by one a
/// day ([`Pace::most_at`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ceiling {
    pub most: u32,
    pub set_at: i64,
}

/// A member's pace as the app shows it at a moment ([`Pace::standing`]): to the member in
/// Settings, and to the agent (get_status, the `@settings` reference). In JSON, after a limit
/// at 12:00 and before it:
///
/// ```json
/// { "pausedUntil": 1792008000000, "minGapMinutes": 20, "maxGapMinutes": 40, "mostADay": 16, "strikes": 1 }
/// { "pausedUntil": null, "minGapMinutes": 10, "maxGapMinutes": 20, "mostADay": null, "strikes": 0 }
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PaceNow {
    /// Until when LinkedIn has the account paused, in milliseconds; null when it is not now.
    pub paused_until: Option<i64>,
    /// The shortest gap between two parts now, in minutes: 10 before any limit.
    pub min_gap_minutes: i64,
    /// The longest gap between two parts now, in minutes: 20 before any limit.
    pub max_gap_minutes: i64,
    /// The most it sends in any 24 hours now; null before any limit.
    pub most_a_day: Option<u32>,
    /// The limits LinkedIn set that clean sends have not forgiven yet: 0 before any.
    pub strikes: u32,
}

impl Default for Pace {
    /// The pace before any limit: the base gaps, no ceiling, not paused.
    fn default() -> Self {
        Self {
            stretch: BASE_STRETCH,
            ceiling: None,
            paused_until: None,
            strikes: 0,
            clean: 0,
        }
    }
}

impl Pace {
    /// It as the app shows it at `now` ([`PaceNow`]): its pause only while it runs, its gaps in
    /// minutes, and the most it sends in 24 hours by then. At 200 with a pause until 14:00, at
    /// 12:00: paused until 14:00, gaps of 20 to 40; at 15:00, not paused.
    pub fn standing(&self, now: i64) -> PaceNow {
        let gaps = self.gaps();
        PaceNow {
            paused_until: self.paused_until.filter(|until| *until > now),
            min_gap_minutes: gaps.min / MINUTE,
            max_gap_minutes: gaps.max / MINUTE,
            most_a_day: self.most_at(now),
            strikes: self.strikes,
        }
    }

    /// The gaps, stretched: 100 → 10–20 minutes, 200 → 20–40, 800 → 80–160.
    pub fn gaps(&self) -> Gaps {
        let stretched = |gap: i64| gap * i64::from(self.stretch) / i64::from(BASE_STRETCH);
        Gaps {
            min: stretched(MIN_GAP),
            max: stretched(MAX_GAP),
        }
    }

    /// One gap, from the shortest (`random` 0) to the longest (1), clamped into that range: at
    /// 200, 0.5 → 20 + (40 − 20) × 0.5 = 30 minutes.
    pub fn gap(&self, random: f64) -> i64 {
        self.gaps().draw(random)
    }

    /// The most it may send in the 24 hours up to `at`: the ceiling, plus one for each whole day
    /// since it was learned; `None` without one. Learned at 3 on Oct 10 at 12:00: 3 until Oct 11
    /// at 11:59, 4 from 12:00, 10 a week on.
    pub fn most_at(&self, at: i64) -> Option<u32> {
        self.ceiling.map(|ceiling| {
            let days = (at - ceiling.set_at).max(0) / DAY;
            ceiling
                .most
                .saturating_add(u32::try_from(days).unwrap_or(u32::MAX))
        })
    }

    /// The pace after a limit at `now`, `retry_after` (milliseconds; `None` when LinkedIn gave
    /// none) and `sent_last_day` (what went out in the 24 hours before it) as it was told:
    ///
    /// - paused for the longer of `retry_after` and [`FIRST_PAUSE`] doubled once per strike,
    ///   at most [`MAX_PAUSE`]: 1h, 2h, 4h, 8h, 16h, then 24h;
    /// - its gaps stretched twice as long, at most [`MAX_STRETCH`];
    /// - at most [`CEILING_SHARE`] of `sent_last_day` in 24 hours, at least [`MIN_CEILING`],
    ///   and never more than the ceiling it had then.
    ///
    /// | strikes | retry after | sent in 24h | ceiling then | paused for | at most |
    /// | ------- | ----------- | ----------- | ------------ | ---------- | ------- |
    /// | 0       | none        | 20          | none         | 1h         | 16      |
    /// | 0       | 3h          | 20          | none         | 3h         | 16      |
    /// | 2       | none        | 10          | 12           | 4h         | 8       |
    /// | 7       | none        | 0           | none         | 24h        | 3       |
    /// | 0       | 30h         | 20          | 10           | 30h        | 10      |
    pub fn limited(self, now: i64, retry_after: Option<i64>, sent_last_day: u32) -> Self {
        // The pause: 1h doubled per strike, capped at 24h, or LinkedIn's longer wait; never
        // shorter than a pause already running.
        let doubled = FIRST_PAUSE.saturating_mul(1_i64 << self.strikes.min(16));
        let pause = doubled.min(MAX_PAUSE).max(retry_after.unwrap_or(0));
        let paused_until = (now + pause).max(self.paused_until.unwrap_or(now));
        // The ceiling: 80% of what went out (20 → 16), at least 3, no higher than the last.
        let share = sent_last_day.saturating_mul(CEILING_SHARE) / 100;
        let most = share.max(MIN_CEILING);
        let most = self.most_at(now).map_or(most, |then| most.min(then));
        Self {
            stretch: self.stretch.saturating_mul(2).min(MAX_STRETCH),
            ceiling: Some(Ceiling { most, set_at: now }),
            paused_until: Some(paused_until),
            strikes: self.strikes.saturating_add(1),
            clean: 0,
        }
    }

    /// The pace after a clean send: counted, and every [`EASE_EVERY`]th eases it, its gaps 10%
    /// shorter (never under [`BASE_STRETCH`]) and one strike forgiven. From 200: 180 after 10
    /// clean sends, 162 after 20, … 100 after 70.
    pub fn sent(self) -> Self {
        let clean = self.clean.saturating_add(1);
        if clean < EASE_EVERY {
            return Self { clean, ..self };
        }
        Self {
            stretch: (self.stretch * 9 / 10).max(BASE_STRETCH),
            strikes: self.strikes.saturating_sub(1),
            clean: 0,
            ..self
        }
    }

    /// The first moment from `now` on it may send, given when it sent in the last 24 hours
    /// (`recent`, oldest first): once its pause is over, the shortest gap after its last send,
    /// and with room under its ceiling ([`Self::room_from`]).
    ///
    /// | now   | paused until | last sent | gaps     | ceiling, sent in 24h  | may send from      |
    /// | ----- | ------------ | --------- | -------- | --------------------- | ------------------ |
    /// | 12:00 | none         | 11:55     | 10–20    | none                  | 12:05              |
    /// | 12:00 | 13:00        | 11:55     | 20–40    | none                  | 13:00              |
    /// | 12:00 | none         | 11:50     | 20–40    | none                  | 12:10              |
    /// | 13:00 | none         | 12:00     | 10–20    | 3: 10:00, 11:00, 12:00 | 10:00 the next day |
    pub fn next_allowed(&self, now: i64, recent: &[i64]) -> i64 {
        // After the pause, and a shortest gap after the last send.
        let unpaused = self.paused_until.map_or(now, |until| until.max(now));
        let spaced = recent
            .last()
            .map_or(unpaused, |last| (last + self.gaps().min).max(unpaused));
        self.room_from(spaced, recent)
    }

    /// Whether it may send at `now`, given when it sent in the last 24 hours: once
    /// [`Self::next_allowed`] has come.
    pub fn may_send(&self, now: i64, recent: &[i64]) -> bool {
        self.next_allowed(now, recent) <= now
    }

    /// The first moment from `at` on with room under the ceiling, given the sends `times`
    /// (oldest first): when fewer than the most allowed went out in the 24 hours up to it. With
    /// 3 allowed and sends at 10:00, 11:00 and 12:00, at 13:00 there is none until 10:00 drops
    /// out of the window, at 10:00 the next day. `at` itself without a ceiling.
    pub fn room_from(&self, mut at: i64, times: &[i64]) -> i64 {
        while let Some(most) = self.most_at(at) {
            // The sends in the 24 hours up to `at`, oldest first: (at − 24h, at].
            let window: Vec<i64> = times
                .iter()
                .copied()
                .filter(|time| *time > at - DAY && *time <= at)
                .collect();
            let count = u32::try_from(window.len()).unwrap_or(u32::MAX);
            if count < most {
                return at;
            }
            // Room comes once enough of the oldest drop out: with 3 in it and 3 allowed, the
            // oldest, a day after it was sent. `most` is at least 1, so the index is in range.
            let leaving = usize::try_from(count - most).unwrap_or(0);
            let Some(oldest) = window.get(leaving) else {
                return at;
            };
            at = oldest + DAY;
        }
        at
    }

    /// When each of a member's parts waiting to go out (`due`, in the order they go out) goes
    /// now, from `now`, given when they sent in the last 24 hours (`recent`, oldest first): one
    /// after another, the first once the pause is over, each a stretched gap (one draw of
    /// `randoms` each, 0.5 for one missing) after the one before, with room under the ceiling;
    /// none earlier than it was due, so a part held for a later day stays there. After a limit,
    /// this re-times the whole queue.
    ///
    /// Paused until 13:00 with gaps of 20–40 minutes and draws of 0, last sent 11:55:
    ///
    /// | due before            | due after             |
    /// | --------------------- | --------------------- |
    /// | 12:10, 12:25, 12:40   | 13:00, 13:20, 13:40   |
    /// | 12:10, 20:00, 20:05   | 13:00, 20:00, 20:20   |
    pub fn retime(&self, due: &[i64], recent: &[i64], now: i64, randoms: &[f64]) -> Vec<i64> {
        let unpaused = self.paused_until.map_or(now, |until| until.max(now));
        let mut times = recent.to_vec();
        let mut previous = recent.last().copied();
        let mut retimed = Vec::with_capacity(due.len());
        for (index, was) in due.iter().enumerate() {
            let random = randoms.get(index).copied().unwrap_or(0.5);
            let gap = self.gap(random);
            // A gap after the one before, and after the pause by the gap's random part (so
            // members paused alike don't all go at 13:00 sharp): 0.5 at 20–40 → 13:10.
            let after_pause = unpaused + (gap - self.gaps().min);
            let spaced = previous.map_or(after_pause, |before| (before + gap).max(after_pause));
            // With room under the ceiling, and never earlier than it was due.
            let at = self.room_from(spaced, &times).max(*was);
            times.push(at);
            previous = Some(at);
            retimed.push(at);
        }
        retimed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Oct 10 at `hour`:`minute`, in milliseconds from Oct 10's midnight; day 11 is a day on.
    fn at(day: i64, hour: i64, minute: i64) -> i64 {
        (day - 10) * DAY + hour * HOUR + minute * MINUTE
    }

    fn paced(stretch: u32, paused_until: Option<i64>, ceiling: Option<Ceiling>) -> Pace {
        Pace {
            stretch,
            ceiling,
            paused_until,
            ..Pace::default()
        }
    }

    #[test]
    fn shows_the_pace_as_it_stands_at_a_moment() {
        let limited = Pace::default().limited(at(10, 12, 0), Some(2 * HOUR), 20);

        assert_eq!(
            limited.standing(at(10, 13, 0)),
            PaceNow {
                paused_until: Some(at(10, 14, 0)),
                min_gap_minutes: 20,
                max_gap_minutes: 40,
                most_a_day: Some(16),
                strikes: 1,
            }
        );
        assert_eq!(limited.standing(at(10, 15, 0)).paused_until, None);
        assert_eq!(limited.standing(at(11, 12, 0)).most_a_day, Some(17));
        assert_eq!(
            serde_json::to_value(Pace::default().standing(at(10, 12, 0))).unwrap(),
            serde_json::json!({ "pausedUntil": null, "minGapMinutes": 10, "maxGapMinutes": 20,
                                "mostADay": null, "strikes": 0 })
        );
    }

    #[test]
    fn stretches_the_gaps() {
        let gaps = |stretch| paced(stretch, None, None).gaps();

        assert_eq!(
            gaps(100),
            Gaps {
                min: 10 * MINUTE,
                max: 20 * MINUTE
            }
        );
        assert_eq!(
            gaps(200),
            Gaps {
                min: 20 * MINUTE,
                max: 40 * MINUTE
            }
        );
        assert_eq!(paced(200, None, None).gap(0.5), 30 * MINUTE);
        assert_eq!(paced(200, None, None).gap(7.0), 40 * MINUTE);
    }

    #[test]
    fn pauses_longer_after_each_limit_and_for_linkedins_wait() {
        let now = at(10, 12, 0);
        let pause = |strikes, retry_after| {
            let limited = Pace {
                strikes,
                ..Pace::default()
            }
            .limited(now, retry_after, 20);
            limited.paused_until.unwrap() - now
        };

        assert_eq!(pause(0, None), HOUR);
        assert_eq!(pause(0, Some(3 * HOUR)), 3 * HOUR);
        assert_eq!(pause(2, None), 4 * HOUR);
        assert_eq!(pause(7, None), 24 * HOUR);
        assert_eq!(pause(40, None), 24 * HOUR);
        assert_eq!(pause(0, Some(30 * HOUR)), 30 * HOUR);
    }

    #[test]
    fn keeps_a_longer_pause_already_running() {
        let now = at(10, 12, 0);
        let pausing = paced(100, Some(at(10, 20, 0)), None);

        assert_eq!(
            pausing.limited(now, None, 5).paused_until,
            Some(at(10, 20, 0))
        );
    }

    #[test]
    fn doubles_the_gaps_up_to_eight_times() {
        let now = at(10, 12, 0);
        let mut pace = Pace::default();
        let mut stretches = Vec::new();
        for _ in 0..5 {
            pace = pace.limited(now, None, 20);
            stretches.push(pace.stretch);
        }

        assert_eq!(stretches, [200, 400, 800, 800, 800]);
        assert_eq!(pace.strikes, 5);
        assert_eq!(pace.clean, 0);
    }

    #[test]
    fn caps_sends_at_most_of_what_went_out_before_the_limit() {
        let now = at(10, 12, 0);
        let most = |pace: Pace, sent| pace.limited(now, None, sent).most_at(now);
        let capped = |most| paced(100, None, Some(Ceiling { most, set_at: now }));

        assert_eq!(most(Pace::default(), 20), Some(16));
        assert_eq!(most(Pace::default(), 0), Some(MIN_CEILING));
        assert_eq!(most(capped(12), 10), Some(8));
        assert_eq!(most(capped(10), 20), Some(10));
    }

    #[test]
    fn allows_one_more_each_day_since_the_ceiling_was_learned() {
        let pace = paced(
            100,
            None,
            Some(Ceiling {
                most: 3,
                set_at: at(10, 12, 0),
            }),
        );

        assert_eq!(pace.most_at(at(11, 11, 59)), Some(3));
        assert_eq!(pace.most_at(at(11, 12, 0)), Some(4));
        assert_eq!(pace.most_at(at(17, 12, 0)), Some(10));
        assert_eq!(Pace::default().most_at(at(10, 12, 0)), None);
    }

    #[test]
    fn eases_every_ten_clean_sends() {
        let mut pace = Pace {
            stretch: 200,
            strikes: 2,
            ..Pace::default()
        };
        for _ in 0..9 {
            pace = pace.sent();
        }
        assert_eq!((pace.stretch, pace.strikes, pace.clean), (200, 2, 9));

        pace = pace.sent();
        assert_eq!((pace.stretch, pace.strikes, pace.clean), (180, 1, 0));

        for _ in 0..60 {
            pace = pace.sent();
        }
        assert_eq!((pace.stretch, pace.strikes), (100, 0));
    }

    #[test]
    fn waits_for_the_pause_the_gap_and_room_under_the_ceiling() {
        let now = at(10, 12, 0);
        let ceiling = Some(Ceiling {
            most: 3,
            set_at: at(10, 12, 30),
        });

        assert_eq!(
            Pace::default().next_allowed(now, &[at(10, 11, 55)]),
            at(10, 12, 5)
        );
        assert_eq!(
            paced(200, Some(at(10, 13, 0)), None).next_allowed(now, &[at(10, 11, 55)]),
            at(10, 13, 0)
        );
        assert_eq!(
            paced(200, None, None).next_allowed(now, &[at(10, 11, 50)]),
            at(10, 12, 10)
        );
        let sent = [at(10, 10, 0), at(10, 11, 0), at(10, 12, 0)];
        assert_eq!(
            paced(100, None, ceiling).next_allowed(at(10, 13, 0), &sent),
            at(11, 10, 0)
        );
        assert!(!paced(100, None, ceiling).may_send(at(10, 13, 0), &sent));
        assert!(paced(100, None, ceiling).may_send(at(11, 10, 0), &sent));
    }

    #[test]
    fn retimes_the_queue_after_the_pause_with_the_stretched_gaps() {
        let pace = paced(200, Some(at(10, 13, 0)), None);
        let recent = [at(10, 11, 55)];
        let retime = |due: &[i64]| pace.retime(due, &recent, at(10, 12, 0), &[0.0, 0.0, 0.0]);

        assert_eq!(
            retime(&[at(10, 12, 10), at(10, 12, 25), at(10, 12, 40)]),
            [at(10, 13, 0), at(10, 13, 20), at(10, 13, 40)]
        );
        assert_eq!(
            retime(&[at(10, 12, 10), at(10, 20, 0), at(10, 20, 5)]),
            [at(10, 13, 0), at(10, 20, 0), at(10, 20, 20)]
        );
    }

    #[test]
    fn spreads_the_first_after_the_pause_and_draws_for_missing_randoms() {
        let pace = paced(200, Some(at(10, 13, 0)), None);

        assert_eq!(
            pace.retime(
                &[at(10, 12, 10), at(10, 12, 25)],
                &[],
                at(10, 12, 0),
                &[0.5]
            ),
            [at(10, 13, 10), at(10, 13, 40)]
        );
    }

    #[test]
    fn retimes_the_queue_under_the_ceiling() {
        let pace = paced(
            100,
            None,
            Some(Ceiling {
                most: 2,
                set_at: at(10, 11, 45),
            }),
        );
        let recent = [at(10, 11, 0), at(10, 11, 30)];

        assert_eq!(
            pace.retime(
                &[at(10, 12, 0), at(10, 12, 15)],
                &recent,
                at(10, 12, 0),
                &[0.0, 0.0]
            ),
            [at(11, 11, 0), at(11, 11, 30)]
        );
    }
}
