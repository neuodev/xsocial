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
use crate::publications::{Publication, Status};

/// A minute, in milliseconds.
const MINUTE_MS: i64 = 60 * 1000;

/// An hour, in milliseconds.
const HOUR_MS: i64 = 60 * MINUTE_MS;

/// How long a part waits before looking again for a post not out yet: 5 minutes.
pub const POST_RECHECK_MS: i64 = 5 * MINUTE_MS;

/// How long past its time a post may still go out before its parts give up on it: 2 hours.
pub const POST_WAIT_MS: i64 = 2 * HOUR_MS;

/// Where a boosted post stands for a part about to go out on it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PostStanding {
    /// Out on its channel, as this post on LinkedIn ("urn:li:share:7…").
    Out { posted_id: String },
    /// Not out yet: look again at `recheck_at`.
    NotOutYet { recheck_at: i64 },
    /// Still not out 2 hours past its time ([`POST_WAIT_MS`]): the part fails.
    NeverWentOut,
    /// Gone: deleted, back to a draft, or failed on its channel; the part is cancelled.
    Gone,
}

/// Where `channel`'s post of `publication` (none: deleted) stands at `now`, for a part to go
/// out on it.
///
/// | publication                 | its post on the channel   | at        | standing          |
/// | --------------------------- | ------------------------- | --------- | ----------------- |
/// | none, or a draft            | any                       | any       | gone              |
/// | any                         | failed                    | any       | gone              |
/// | any                         | out, `urn:li:share:7`     | any       | out there         |
/// | scheduled for 09:00         | none yet                  | 10:30     | not yet: 10:35    |
/// | scheduled for 09:00         | none yet                  | 11:05     | never went out    |
pub fn post_standing(publication: Option<&Publication>, channel: &str, now: i64) -> PostStanding {
    let Some(publication) = publication.filter(|publication| publication.status != Status::Draft)
    else {
        return PostStanding::Gone;
    };
    let channel_post = publication
        .posts
        .iter()
        .find(|post| post.platform_id == channel);
    if let Some(channel_post) = channel_post {
        if channel_post.status == Status::Failed {
            return PostStanding::Gone;
        }
        if let Some(posted_id) = &channel_post.posted_id {
            return PostStanding::Out {
                posted_id: posted_id.clone(),
            };
        }
    }
    let waited_too_long = publication
        .scheduled_at
        .is_some_and(|scheduled_at| now > scheduled_at + POST_WAIT_MS);
    if waited_too_long {
        return PostStanding::NeverWentOut;
    }
    PostStanding::NotOutYet {
        recheck_at: now + POST_RECHECK_MS,
    }
}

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

    /// A publication on Jane's LinkedIn, scheduled for 09:00, in `status`, its post there in
    /// `post_status` as `posted_id` (none: no post yet).
    fn janes_publication(
        status: Status,
        channel_post: Option<(Status, Option<&str>)>,
    ) -> Publication {
        let posts = channel_post
            .map(
                |(post_status, posted_id)| crate::publications::ChannelPost {
                    platform_id: "linkedin-jane".to_string(),
                    status: post_status,
                    posted_id: posted_id.map(str::to_string),
                    error: None,
                },
            )
            .into_iter()
            .collect();
        Publication {
            id: "pub1".to_string(),
            status,
            content: "We shipped it.".to_string(),
            channels: vec!["linkedin-jane".to_string()],
            scheduled_at: Some(NINE_AM),
            first_comment: None,
            media: Vec::new(),
            posts,
            idea_id: None,
            ref_ids: Vec::new(),
            tags: Vec::new(),
            created_by: None,
        }
    }

    // `post_standing`'s table, row by row.
    #[test]
    fn tells_where_a_boosted_post_stands() {
        let at_ten_thirty = NINE_AM + 90 * MINUTE_MS;
        let standing = |publication: Option<&Publication>, now: i64| {
            post_standing(publication, "linkedin-jane", now)
        };

        assert_eq!(standing(None, at_ten_thirty), PostStanding::Gone);
        let draft = janes_publication(Status::Draft, None);
        assert_eq!(standing(Some(&draft), at_ten_thirty), PostStanding::Gone);
        let failed = janes_publication(Status::Failed, Some((Status::Failed, None)));
        assert_eq!(standing(Some(&failed), at_ten_thirty), PostStanding::Gone);
        let out = janes_publication(
            Status::Published,
            Some((Status::Published, Some("urn:li:share:7"))),
        );
        assert_eq!(
            standing(Some(&out), at_ten_thirty),
            PostStanding::Out {
                posted_id: "urn:li:share:7".to_string()
            }
        );
        let waiting = janes_publication(Status::Scheduled, None);
        assert_eq!(
            standing(Some(&waiting), at_ten_thirty),
            PostStanding::NotOutYet {
                recheck_at: at_ten_thirty + 5 * MINUTE_MS
            }
        );
        assert_eq!(
            standing(Some(&waiting), NINE_AM + 2 * HOUR_MS + 5 * MINUTE_MS),
            PostStanding::NeverWentOut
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
