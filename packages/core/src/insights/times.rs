//! Each channel's best time to post: the weekday and hour, in the member's time zone, whose posts
//! drew the highest median interaction rate. Only posts a week old or more count (younger ones
//! are still gathering), only times with 3 posts or more compete, and a channel with fewer than
//! 10 counted posts has none yet. The window shows it, and the agent suggests when to post by it.

use std::collections::BTreeMap;

use chrono::{Datelike, TimeZone, Timelike};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::insights::measured::{Measured, median};
use crate::text_enum;

/// How old a post must be to count: 7 days.
pub const SETTLED_MS: i64 = 7 * 24 * 60 * 60 * 1000;

/// The fewest posts a time needs to compete.
pub const SLOT_POSTS: usize = 3;

/// The fewest counted posts a channel needs to have a best time.
pub const CHANNEL_POSTS: usize = 10;

/// A channel's best time, or none yet. In JSON:
///
/// ```json
/// { "channel": "linkedin-Tz9W5i6ZYG", "counted": 14,
///   "best": { "weekday": "tuesday", "hour": 9, "rate": 0.041, "posts": 3 } }
/// ```
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BestTime {
    pub channel: String,
    /// How many of its posts counted: a week old or more, with a rate.
    pub counted: u32,
    /// Its best time; none while it has fewer than 10 counted posts, or no time with 3.
    pub best: Option<Slot>,
}

/// A weekday and an hour, with the median rate of its posts and how many there were.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Slot {
    pub weekday: Weekday,
    /// From 0 to 23: 9 is 9:00 to 9:59.
    pub hour: u8,
    pub rate: f64,
    pub posts: u32,
}

/// A day of the week, Monday first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Weekday {
    Monday,
    Tuesday,
    Wednesday,
    Thursday,
    Friday,
    Saturday,
    Sunday,
}

text_enum!(Weekday {
    Monday => "monday",
    Tuesday => "tuesday",
    Wednesday => "wednesday",
    Thursday => "thursday",
    Friday => "friday",
    Saturday => "saturday",
    Sunday => "sunday",
});

impl Weekday {
    fn of(day: chrono::Weekday) -> Weekday {
        match day {
            chrono::Weekday::Mon => Weekday::Monday,
            chrono::Weekday::Tue => Weekday::Tuesday,
            chrono::Weekday::Wed => Weekday::Wednesday,
            chrono::Weekday::Thu => Weekday::Thursday,
            chrono::Weekday::Fri => Weekday::Friday,
            chrono::Weekday::Sat => Weekday::Saturday,
            chrono::Weekday::Sun => Weekday::Sunday,
        }
    }
}

/// Each channel's best time from `measured` at `now`, in `zone`, the channels in their ids'
/// order.
///
///   LinkedIn, 12 posts a week old or more: Tuesdays 9:00 at 4.1%, 5.0%, 3.2% (median 4.1%);
///   Thursdays 13:00 at 6.0%, 2.0%, 2.5% (median 2.5%); 6 more, no time with 3 →
///   Tuesday 9:00, 4.1%, 3 posts
///   Bluesky, no impressions, so no rate: counted 0, none
pub fn best_times<Tz: TimeZone>(measured: &[Measured], zone: &Tz, now: i64) -> Vec<BestTime> {
    // Each channel's counted posts' rates, by their weekday and hour.
    let mut channels: BTreeMap<&str, BTreeMap<(Weekday, u8), Vec<f64>>> = BTreeMap::new();
    for post in measured {
        let slots = channels.entry(post.channel.as_str()).or_default();
        if now - post.at < SETTLED_MS {
            continue;
        }
        let (Some(rate), Some(local)) = (post.rate(), post.local(zone)) else {
            continue;
        };
        let hour = u8::try_from(local.hour()).unwrap_or_default();
        let slot = (Weekday::of(local.weekday()), hour);
        slots.entry(slot).or_default().push(rate);
    }
    channels
        .into_iter()
        .map(|(channel, slots)| best_of(channel, slots))
        .collect()
}

/// A channel's best time from its counted posts' rates by time: the time of 3 posts or more
/// with the highest median, the one with more posts on a tie, then the earliest in the week;
/// none under 10 counted posts.
fn best_of(channel: &str, slots: BTreeMap<(Weekday, u8), Vec<f64>>) -> BestTime {
    let counted = slots.values().map(Vec::len).sum::<usize>();
    let best = if counted < CHANNEL_POSTS {
        None
    } else {
        slots
            .into_iter()
            .filter(|(_, rates)| rates.len() >= SLOT_POSTS)
            .filter_map(|((weekday, hour), rates)| {
                let posts = u32::try_from(rates.len()).unwrap_or(u32::MAX);
                let rate = median(rates)?;
                Some(Slot {
                    weekday,
                    hour,
                    rate,
                    posts,
                })
            })
            .reduce(|best, slot| {
                let better =
                    slot.rate > best.rate || (slot.rate == best.rate && slot.posts > best.posts);
                if better { slot } else { best }
            })
    };
    BestTime {
        channel: channel.to_string(),
        counted: u32::try_from(counted).unwrap_or(u32::MAX),
        best,
    }
}

#[cfg(test)]
mod tests {
    use chrono::Utc;

    use super::*;
    use crate::insights::measured::tests::post;

    /// A moment in October 2026, UTC: the 6th is a Tuesday, the 8th a Thursday.
    fn october(day: u32, hour: u32) -> i64 {
        Utc.with_ymd_and_hms(2026, 10, day, hour, 0, 0)
            .unwrap()
            .timestamp_millis()
    }

    const NOW: i64 = 1_793_000_000_000;

    /// A LinkedIn post at `at` with a rate of `percent`: 1,000 impressions, `percent` × 10
    /// interactions.
    fn rated(id: &str, at: i64, percent: f64) -> Measured {
        post(
            id,
            "linkedin-j",
            at,
            Some(1_000),
            (percent * 10.0).round() as u64,
        )
    }

    // The plan's example: Tuesdays 9:00 (4.1%, 5.0%, 3.2%) beat Thursdays 13:00 (6.0%, 2.0%,
    // 2.5%); six more posts at other times make the 12 counted, none of them 3 to a time.
    #[test]
    fn finds_the_time_with_the_highest_median_rate() {
        let mut posts = vec![
            rated("t1", october(6, 9), 4.1),
            rated("t2", october(13, 9), 5.0),
            rated("t3", october(20, 9), 3.2),
            rated("h1", october(1, 13), 6.0),
            rated("h2", october(8, 13), 2.0),
            rated("h3", october(15, 13), 2.5),
        ];
        posts.extend((0..6).map(|n| rated(&format!("o{n}"), october(2 + n, 18), 9.0)));
        let read = best_times(&posts, &Utc, october(31, 0));
        let best = read[0].best.clone().unwrap();
        assert_eq!(read[0].counted, 12);
        assert_eq!(
            (best.weekday, best.hour, best.posts),
            (Weekday::Tuesday, 9, 3)
        );
        assert!((best.rate - 0.041).abs() < 1e-12);
    }

    // Under 10 counted posts, none yet; a post under a week old doesn't count; a post with no
    // rate (Bluesky) doesn't either.
    #[test]
    fn waits_for_enough_settled_posts() {
        let few: Vec<Measured> = (0..9)
            .map(|n| rated(&format!("p{n}"), october(1 + n, 9), 3.0))
            .collect();
        assert_eq!(best_times(&few, &Utc, NOW)[0].best, None);

        let mut young = few.clone();
        young.push(rated("new", NOW - 60_000, 3.0));
        let read = best_times(&young, &Utc, NOW);
        assert_eq!((read[0].counted, read[0].best.clone()), (9, None));

        let bluesky = best_times(
            &[post("b", "bluesky-j", october(1, 9), None, 40)],
            &Utc,
            NOW,
        );
        assert_eq!(
            (bluesky[0].channel.as_str(), bluesky[0].counted),
            ("bluesky-j", 0)
        );
    }
}
