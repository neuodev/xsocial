//! Insights for a period, as the API answers them and the window and the agent read them: every
//! part of this module's, from the posts that went out in it.

use std::collections::BTreeSet;

use chrono::TimeZone;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::insights::measured::Measured;
use crate::insights::times::{BestTime, best_times};
use crate::insights::top::{Top, top};
use crate::insights::weeks::{Week, weeks};
use crate::insights::works::{WhatWorks, what_works};

/// The org's insights for a period. In JSON:
///
/// ```json
/// { "after": 1790000000000, "before": 1792600000000, "publications": 12, "posts": 18,
///   "weeks": [ … ], "bestTimes": [ … ], "whatWorks": { … }, "top": { … } }
/// ```
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Insights {
    /// The period, in milliseconds, both ends in: what went out within it.
    pub after: i64,
    pub before: i64,
    /// How many publications went out in it.
    pub publications: u32,
    /// How many posts, one per channel each went out on, Publora measured.
    pub posts: u32,
    pub weeks: Vec<Week>,
    pub best_times: Vec<BestTime>,
    pub what_works: WhatWorks,
    pub top: Top,
}

/// The insights of the posts `measured` that went out between `after` and `before`, read at
/// `now` in the member's `zone`.
pub fn insights<Tz: TimeZone>(
    measured: &[Measured],
    (after, before): (i64, i64),
    zone: &Tz,
    now: i64,
) -> Insights {
    let publications: BTreeSet<&str> = measured
        .iter()
        .map(|post| post.publication_id.as_str())
        .collect();
    Insights {
        after,
        before,
        publications: u32::try_from(publications.len()).unwrap_or(u32::MAX),
        posts: u32::try_from(measured.len()).unwrap_or(u32::MAX),
        weeks: weeks(measured, zone),
        best_times: best_times(measured, zone, now),
        what_works: what_works(measured),
        top: top(measured),
    }
}

#[cfg(test)]
mod tests {
    use chrono::Utc;

    use super::*;
    use crate::insights::measured::tests::post;

    // A publication on two channels is one publication and two posts; each part reads them.
    #[test]
    fn reads_every_part_of_a_period() {
        let read = insights(
            &[
                post("g1", "linkedin-j", 1_790_000_000_000, Some(1_000), 40),
                post("g1", "bluesky-j", 1_790_000_000_000, None, 12),
            ],
            (1_789_000_000_000, 1_791_000_000_000),
            &Utc,
            1_791_000_000_000,
        );
        assert_eq!((read.publications, read.posts), (1, 2));
        assert_eq!(read.weeks.len(), 1);
        assert_eq!(read.best_times.len(), 2);
        assert_eq!(read.top.by_interactions[0].interactions, 52);
        let json = serde_json::to_value(&read).unwrap();
        assert!(json["whatWorks"]["formats"].is_array());
        assert!(json["bestTimes"][0]["best"].is_null());
    }
}
