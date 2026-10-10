//! When an approved comment is published. Comments go out one at a time, a random gap apart,
//! so approving ten at once does not post ten in a minute, which reads as a bot. "Post now"
//! skips the queue.
//!
//! The rule is pure: the randomness comes in as a number, so it is tested without chance.

use uuid::Uuid;

const MINUTE: i64 = 60 * 1000;

/// The shortest gap between two published comments.
pub const MIN_GAP: i64 = 20 * MINUTE;

/// The longest gap between two published comments.
pub const MAX_GAP: i64 = 90 * MINUTE;

/// When a newly approved comment is due: a random gap, from [`MIN_GAP`] to [`MAX_GAP`], after
/// the latest one already queued, or after now when the queue is empty or its latest is
/// overdue. `random` is a number from 0 (the shortest gap) to 1 (the longest).
///
/// | latest queued | now   | random | due                          |
/// | ------------- | ----- | ------ | ---------------------------- |
/// | none          | 12:00 | 0      | 12:20                        |
/// | none          | 12:00 | 1      | 13:30                        |
/// | none          | 12:00 | 0.5    | 12:55                        |
/// | 14:00         | 12:00 | 0      | 14:20, after the queue       |
/// | 11:00 (late)  | 12:00 | 0      | 12:20, after now             |
pub fn due(latest_queued: Option<i64>, now: i64, random: f64) -> i64 {
    let after = latest_queued.map_or(now, |latest| latest.max(now));
    let spread = (MAX_GAP - MIN_GAP) as f64 * random.clamp(0.0, 1.0);
    after + MIN_GAP + spread.round() as i64
}

/// A random number from 0 to 1, from the operating system's randomness (through a random
/// UUID, which the app already depends on, rather than adding a crate for one number).
pub fn random() -> f64 {
    let bits = Uuid::new_v4().as_u64_pair().0;
    bits as f64 / u64::MAX as f64
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOON: i64 = 12 * 60 * MINUTE;

    fn at(hours: i64, minutes: i64) -> i64 {
        hours * 60 * MINUTE + minutes * MINUTE
    }

    #[test]
    fn spaces_the_first_comment_after_now() {
        assert_eq!(due(None, NOON, 0.0), at(12, 20));
        assert_eq!(due(None, NOON, 1.0), at(13, 30));
        assert_eq!(due(None, NOON, 0.5), at(12, 55));
    }

    #[test]
    fn spaces_the_next_comment_after_the_queue() {
        assert_eq!(due(Some(at(14, 0)), NOON, 0.0), at(14, 20));
    }

    #[test]
    fn does_not_space_after_an_overdue_comment() {
        assert_eq!(due(Some(at(11, 0)), NOON, 0.0), at(12, 20));
    }

    #[test]
    fn keeps_an_out_of_range_random_within_the_gaps() {
        assert_eq!(due(None, NOON, -1.0), at(12, 20));
        assert_eq!(due(None, NOON, 2.0), at(13, 30));
    }

    #[test]
    fn draws_from_zero_to_one() {
        let draws: Vec<f64> = (0..100).map(|_| random()).collect();

        assert!(draws.iter().all(|draw| (0.0..=1.0).contains(draw)));
        assert!(draws.windows(2).any(|pair| pair[0] != pair[1]));
    }
}
