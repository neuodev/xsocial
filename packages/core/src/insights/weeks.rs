//! The channels' figures by the week posts went out: how many went out, how many times they were
//! shown, what people did on them, and the rate of the two, for the window's chart and the
//! agent's reading of a trend.

use std::collections::BTreeMap;

use chrono::{Datelike, Duration, TimeZone};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::insights::measured::{Measured, rate_of};

/// One week's figures, from its Monday, in the member's time zone. In JSON:
///
/// ```json
/// { "start": "2026-10-19", "posts": 4, "impressions": 5200, "interactions": 230,
///   "rate": 0.036 }
/// ```
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Week {
    /// Its Monday's date.
    pub start: String,
    /// How many posts went out in it, one per channel.
    pub posts: u32,
    /// How many times they were shown, where counted (LinkedIn).
    pub impressions: u64,
    /// What people did on them, on every channel.
    pub interactions: u64,
    /// The interactions of the posts whose impressions are counted, over those impressions;
    /// none when none are.
    pub rate: Option<f64>,
}

/// What a week adds up as its posts are read.
#[derive(Default)]
struct Tally {
    posts: u32,
    impressions: u64,
    interactions: u64,
    // The interactions of the posts with impressions, for the rate.
    rated: u64,
}

/// `measured` by the week it went out in `zone`, the earliest week first; a week with nothing
/// out is left out.
///
///   LinkedIn Mon 19 Oct: 1,200 impressions, 46 interactions; Bluesky Wed 21 Oct: 12
///   interactions; LinkedIn Mon 26 Oct: 800 impressions, 20 interactions →
///   2026-10-19: 2 posts, 1,200 impressions, 58 interactions, rate 46 / 1,200 = 0.0383
///   2026-10-26: 1 post, 800 impressions, 20 interactions, rate 20 / 800 = 0.025
pub fn weeks<Tz: TimeZone>(measured: &[Measured], zone: &Tz) -> Vec<Week> {
    let mut tallies: BTreeMap<String, Tally> = BTreeMap::new();
    for post in measured {
        let Some(start) = week_of(post, zone) else {
            continue;
        };
        let tally = tallies.entry(start).or_default();
        let interactions = post.interactions();
        tally.posts += 1;
        tally.interactions += interactions;
        if let Some(impressions) = post.metrics.impressions {
            tally.impressions += impressions;
            tally.rated += interactions;
        }
    }
    tallies
        .into_iter()
        .map(|(start, tally)| Week {
            start,
            posts: tally.posts,
            impressions: tally.impressions,
            interactions: tally.interactions,
            rate: rate_of(tally.rated, tally.impressions),
        })
        .collect()
}

/// The Monday of the week `post` went out in, in `zone`: "2026-10-19" for any day from Monday 19
/// to Sunday 25 October; none for a moment the zone can't place.
fn week_of<Tz: TimeZone>(post: &Measured, zone: &Tz) -> Option<String> {
    let day = post.local(zone)?.date_naive();
    let monday = day - Duration::days(i64::from(day.weekday().num_days_from_monday()));
    Some(monday.format("%Y-%m-%d").to_string())
}

#[cfg(test)]
mod tests {
    use chrono::{FixedOffset, Utc};

    use super::*;
    use crate::insights::measured::tests::post;

    /// A moment in October 2026, UTC.
    fn october(day: u32, hour: u32) -> i64 {
        Utc.with_ymd_and_hms(2026, 10, day, hour, 0, 0)
            .unwrap()
            .timestamp_millis()
    }

    // The example above: two weeks, Bluesky's interactions counted but not in the rate.
    #[test]
    fn adds_up_each_week_from_its_monday() {
        let read = weeks(
            &[
                post("a", "linkedin-j", october(19, 9), Some(1_200), 46),
                post("b", "bluesky-j", october(21, 9), None, 12),
                post("c", "linkedin-j", october(26, 9), Some(800), 20),
            ],
            &Utc,
        );
        assert_eq!(read.len(), 2);
        let first = &read[0];
        assert_eq!(first.start, "2026-10-19");
        assert_eq!(
            (first.posts, first.impressions, first.interactions),
            (2, 1_200, 58)
        );
        assert!((first.rate.unwrap() - 46.0 / 1_200.0).abs() < 1e-12);
        assert_eq!(read[1].start, "2026-10-26");
    }

    // Sunday 23:00 UTC is Monday in Cairo (UTC+3): the next week there.
    #[test]
    fn reads_the_week_in_the_members_zone() {
        let late_sunday = post("a", "linkedin-j", october(25, 23), Some(100), 1);
        let cairo = FixedOffset::east_opt(3 * 3600).unwrap();
        assert_eq!(
            weeks(std::slice::from_ref(&late_sunday), &Utc)[0].start,
            "2026-10-19"
        );
        assert_eq!(weeks(&[late_sunday], &cairo)[0].start, "2026-10-26");
    }
}
