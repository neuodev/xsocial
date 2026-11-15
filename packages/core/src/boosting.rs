//! When each part of a boost falls due (docs/advocacy.md, §6): an advocate's reaction, comment
//! or repost on a post, drawn at random within its part's window after the post goes out, so a
//! team's engagement spreads over the post's first hours rather than landing in a burst. The
//! account's pace then moves it on as for any part (api/src/publisher.rs, `allowed_from`).
//!
//! ```text
//!   post out 09:00
//!   reactions   09:05 ─────────────── 10:00
//!   comments       09:15 ──────────────────────────── 11:00
//!   reposts                        11:00 ─────────────────────────────── 17:00
//! ```

use crate::engagements::Part;

/// A minute, in milliseconds.
const MINUTE_MS: i64 = 60 * 1000;

/// An hour, in milliseconds.
const HOUR_MS: i64 = 60 * MINUTE_MS;

/// When a part may fall due after the post goes out: from `earliest_ms` to `latest_ms` after it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Window {
    pub earliest_ms: i64,
    pub latest_ms: i64,
}

/// A reaction's window: 5 to 60 minutes after the post goes out. 14 advocates react about one
/// every 4 minutes in the first hour.
pub const REACTION_WINDOW: Window = Window {
    earliest_ms: 5 * MINUTE_MS,
    latest_ms: 60 * MINUTE_MS,
};

/// A comment's window: 15 minutes to 2 hours after.
pub const COMMENT_WINDOW: Window = Window {
    earliest_ms: 15 * MINUTE_MS,
    latest_ms: 2 * HOUR_MS,
};

/// A repost's window: 2 to 8 hours after, once the post has gathered its first reactions.
pub const REPOST_WINDOW: Window = Window {
    earliest_ms: 2 * HOUR_MS,
    latest_ms: 8 * HOUR_MS,
};

/// The window `part` falls due in after the post goes out.
pub fn part_window(part: Part) -> Window {
    match part {
        Part::Reaction => REACTION_WINDOW,
        Part::Comment => COMMENT_WINDOW,
        Part::Repost => REPOST_WINDOW,
    }
}

/// Draws when `part` falls due on a post going out at `posted_at`: `random_fraction` (a random
/// draw in [0, 1), clamped) of the way through its window.
///
///   a reaction on a post out at 09:00, random fraction 0.4 → 09:00 + 5 + 0.4 × 55 = 09:27
///   a repost, random fraction 0 → 11:00; random fraction 1 → 17:00
pub fn draw_part_due_at(posted_at: i64, part: Part, random_fraction: f64) -> i64 {
    let window = part_window(part);
    let window_span_ms = window.latest_ms - window.earliest_ms;
    let offset_into_window_ms =
        (random_fraction.clamp(0.0, 1.0) * window_span_ms as f64).round() as i64;
    posted_at + window.earliest_ms + offset_into_window_ms
}

#[cfg(test)]
mod tests {
    use super::*;

    const NINE_AM: i64 = 9 * HOUR_MS;

    #[test]
    fn draws_each_part_within_its_window_after_the_post() {
        assert_eq!(
            draw_part_due_at(NINE_AM, Part::Reaction, 0.4),
            NINE_AM + 27 * MINUTE_MS
        );
        assert_eq!(
            draw_part_due_at(NINE_AM, Part::Comment, 0.0),
            NINE_AM + 15 * MINUTE_MS
        );
        assert_eq!(
            draw_part_due_at(NINE_AM, Part::Repost, 0.0),
            NINE_AM + 2 * HOUR_MS
        );
        assert_eq!(
            draw_part_due_at(NINE_AM, Part::Repost, 1.0),
            NINE_AM + 8 * HOUR_MS
        );
    }

    #[test]
    fn keeps_a_draw_out_of_range_within_the_window() {
        assert_eq!(
            draw_part_due_at(NINE_AM, Part::Reaction, -1.0),
            NINE_AM + 5 * MINUTE_MS
        );
        assert_eq!(
            draw_part_due_at(NINE_AM, Part::Reaction, 7.0),
            NINE_AM + HOUR_MS
        );
    }
}
