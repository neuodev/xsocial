//! How long a sign-in must wait after failed ones, so a password can't be guessed online: the
//! pure rule, apart from the `throttles` table that counts the failures (models/throttles.rs).
//!
//! Failures are counted in a row, per email address and per IP. Up to a limit they cost nothing
//! (a typo, a forgotten capital); from the limit on, each further attempt waits a minute after
//! the last failure, doubling with each failure past it, up to an hour. A day without a failure
//! forgets them. For an email address (limit 5):
//!
//! ```text
//! failures   1–4    5      6      7      8      …   11 and on
//! wait       none   1 min  2 min  4 min  8 min  …   1 hour
//! ```
//!
//! An IP gets ten times the room (limit 50): several people can share one, behind an office's
//! router, and one guesser trying many addresses is still held back.
//!
//! Invitation codes that open no invitation are counted per IP too, apart (limit 10): a code is
//! only 5 digits, so a guesser must be held back early. From one IP that is 10 guesses, then
//! about 30 a day, of 100,000 codes.

/// A minute, an hour and a day, in milliseconds.
const MINUTE_MS: i64 = 60 * 1000;
const HOUR_MS: i64 = 60 * MINUTE_MS;
pub const DAY_MS: i64 = 24 * HOUR_MS;

/// How many failures in a row cost nothing, for one email address.
pub const EMAIL_LIMIT: i64 = 5;

/// And for one IP.
pub const IP_LIMIT: i64 = 50;

/// How many unknown invitation codes in a row cost nothing, for one IP.
pub const CODE_LIMIT: i64 = 10;

/// How long, in milliseconds, an attempt at `now` must still wait, after `failures` failures in a
/// row, the last at `failed_at`, under `limit`; `None` if it may go ahead. With limit 5, and the
/// last failure 10 seconds ago: 4 failures → None; 5 → 50 s; 6 → 110 s; 20 → 3,590 s (the hour,
/// less 10 s). A day after the last failure, any number → None.
pub fn wait(limit: i64, failures: i64, failed_at: i64, now: i64) -> Option<i64> {
    if failures < limit || now - failed_at >= DAY_MS {
        return None;
    }
    // 2 to the power of the failures past the limit, in minutes; past 6 (64 minutes) it is the
    // hour anyway, which also keeps the power far from overflowing.
    let past = (failures - limit).min(6);
    let pause = (MINUTE_MS << past).min(HOUR_MS);
    let until = failed_at + pause;
    (now < until).then_some(until - now)
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 1_792_540_800_000;

    // The last failure, `seconds` before NOW.
    fn ago(seconds: i64) -> i64 {
        NOW - seconds * 1000
    }

    #[test]
    fn lets_a_few_failures_go_free() {
        assert_eq!(wait(EMAIL_LIMIT, 4, ago(1), NOW), None);
        assert_eq!(wait(IP_LIMIT, 49, ago(1), NOW), None);
    }

    #[test]
    fn waits_a_minute_from_the_limit_on() {
        assert_eq!(wait(EMAIL_LIMIT, 5, ago(10), NOW), Some(50_000));
        assert_eq!(wait(IP_LIMIT, 50, ago(10), NOW), Some(50_000));
    }

    #[test]
    fn doubles_the_wait_with_each_failure_past_it() {
        assert_eq!(wait(EMAIL_LIMIT, 6, ago(10), NOW), Some(110_000));
        assert_eq!(wait(EMAIL_LIMIT, 7, ago(10), NOW), Some(230_000));
    }

    #[test]
    fn never_waits_more_than_an_hour() {
        assert_eq!(wait(EMAIL_LIMIT, 11, ago(10), NOW), Some(3_590_000));
        assert_eq!(wait(EMAIL_LIMIT, 1_000, ago(10), NOW), Some(3_590_000));
    }

    #[test]
    fn lets_the_attempt_go_once_the_wait_is_over() {
        assert_eq!(wait(EMAIL_LIMIT, 5, ago(60), NOW), None);
        assert_eq!(wait(EMAIL_LIMIT, 6, ago(119), NOW), Some(1_000));
    }

    #[test]
    fn forgets_failures_after_a_day() {
        assert_eq!(wait(EMAIL_LIMIT, 1_000, NOW - DAY_MS, NOW), None);
    }
}
