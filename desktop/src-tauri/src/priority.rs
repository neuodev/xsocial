//! Which leads a run checks first. A run checks leads one by one until the run's budget is spent
//! (src/monitor.rs), so the order decides who is checked on a tight budget and who waits for the
//! next run. Sorted by, in turn:
//!
//! 1. **tier**: fresh leads first, then active, quiet and dormant ones ([`Tier`]);
//! 2. **turn**: within a tier, the leads last checked on an earlier day first (never checked
//!    first of all), so the leads a tight budget left out one day go first the next, rather than
//!    the same ones winning every day;
//! 3. **importance**: among leads last checked on the same day, the ones with more
//!    high-importance posts in the last [`DORMANT_MS`] first, then more medium ones, as Claude
//!    judged them (src/engagement.rs);
//! 4. **priority tags**: then the leads whose posts carry the tag the user ranked highest in
//!    Settings, before those with a lower-ranked one, before those with none;
//! 5. **longest since checked**: then the lead checked longest ago.
//!
//! So with 100 active leads all posting important content and a budget for 50 a day, day 1
//! checks the 50 most important, day 2 the other 50 (checked longest ago), day 3 the first 50
//! again. Within a day it works the same: when the 8am run leaves budget, the 1pm run starts
//! with the leads the morning did not reach.
//!
//! For example, today, with "Funding" ranked above "Hiring":
//!
//! | lead  | tier    | checked   | high | medium | tags    | place |
//! | ----- | ------- | --------- | ---- | ------ | ------- | ----- |
//! | Nour  | fresh   | never     | 0    | 0      |         | 1     |
//! | Jane  | active  | yesterday | 2    | 0      |         | 2     |
//! | Omar  | active  | yesterday | 0    | 3      | Hiring  | 3     |
//! | Sara  | active  | today     | 0    | 3      | Funding | 4     |
//! | Ali   | active  | today     | 0    | 3      | Hiring  | 5     |
//! | Mona  | quiet   | today     | 1    | 0      |         | 6     |
//! | Karim | dormant | last week | 0    | 0      |         | 7     |
//!
//! Sara's Funding tag would put her before Omar, but Omar's turn comes first: he was last checked
//! yesterday, she today.
//!
//! Pure: the leads, the ranked tags, the time and the time zone come in as values, so each rule
//! is a test.

use std::cmp::Reverse;

use chrono::{DateTime, NaiveDate, TimeZone};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::models::text_enum;

const DAY_MS: i64 = 24 * 60 * 60 * 1000;

/// A lead whose latest post is at most this old is active.
pub const ACTIVE_MS: i64 = 14 * DAY_MS;

/// A lead whose latest post is older than this is dormant; between the two, quiet. Also how far
/// back a lead's posts count for its importance and tags.
pub const DORMANT_MS: i64 = 60 * DAY_MS;

/// A lead as the order reads it: what Xsocial knows of its posts.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Candidate {
    pub lead_id: String,
    /// When its posts were last checked, successfully; `None` if never.
    pub checked_at: Option<i64>,
    /// When its latest post Xsocial collected was posted; `None` if none.
    pub posted_at: Option<i64>,
    /// Whether its latest post of the last [`DORMANT_MS`] was looked up (a fresh lead's first
    /// check), so a lead with no post is known not to have posted lately rather than not yet
    /// looked at.
    pub looked_up: bool,
    /// Its posts in the last [`DORMANT_MS`] that Claude judged of high importance.
    pub high: u32,
    /// And of medium importance.
    pub medium: u32,
    /// The ids of the tags Claude put on its posts in the last [`DORMANT_MS`].
    pub tags: Vec<String>,
}

/// How active a lead is, from its latest post. Declared in the order a run checks them. Stored
/// on each scrape (`scrapes.tier`) and sent as kebab-case text: "fresh", "active", …
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Tier {
    /// Nothing known yet: no post collected and its latest never looked up. First, as one check
    /// (its latest post of the last [`DORMANT_MS`], $0.00205 at most) tells which tier it belongs
    /// to.
    Fresh,
    /// Posted within [`ACTIVE_MS`].
    Active,
    /// Posted within [`DORMANT_MS`], but not within [`ACTIVE_MS`].
    Quiet,
    /// No post within [`DORMANT_MS`], or none ever.
    Dormant,
}

text_enum!(Tier {
    Fresh => "fresh",
    Active => "active",
    Quiet => "quiet",
    Dormant => "dormant",
});

impl Tier {
    /// Every tier, in the order a run checks them.
    pub const ALL: [Tier; 4] = [Tier::Fresh, Tier::Active, Tier::Quiet, Tier::Dormant];
}

/// Where a lead stands within its tier by the importance of its posts in the last
/// [`DORMANT_MS`], as Claude judged them: the importance step of the order, which the Leads
/// screen splits active and quiet leads by. Fresh and dormant leads have no posts in that time,
/// so they are all [`Band::Other`]. Sent as kebab-case text: "high", "medium", "other".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Band {
    /// At least one post of high importance.
    High,
    /// At least one of medium importance, none of high.
    Medium,
    /// Neither.
    Other,
}

text_enum!(Band {
    High => "high",
    Medium => "medium",
    Other => "other",
});

/// A lead's band: 2 high and 1 medium → high; 0 high and 3 medium → medium; neither → other.
pub fn band(lead: &Candidate) -> Band {
    if lead.high > 0 {
        return Band::High;
    }
    if lead.medium > 0 {
        return Band::Medium;
    }
    Band::Other
}

/// A lead as the Leads screen sorts and splits them: its place is its index in a list from
/// [`ranked`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ranked {
    pub lead_id: String,
    pub tier: Tier,
    pub band: Band,
}

/// The leads in the order a run checks them ([`order`]), each with its tier and band.
pub fn ranked<Tz: TimeZone>(
    leads: Vec<Candidate>,
    priority: &[String],
    now: i64,
    zone: &Tz,
) -> Vec<Ranked> {
    order(leads, priority, now, zone)
        .into_iter()
        .map(|lead| Ranked {
            tier: tier(&lead, now),
            band: band(&lead),
            lead_id: lead.lead_id,
        })
        .collect()
}

/// A count of leads in each tier, as a run plans them (`runs.planned_tiers`):
/// `{"fresh": 12, "active": 160, "quiet": 200, "dormant": 900}`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Tiers {
    pub fresh: u32,
    pub active: u32,
    pub quiet: u32,
    pub dormant: u32,
}

impl Tiers {
    /// The leads of each tier among `tiers`: [fresh, active, active, dormant] gives
    /// `{ fresh: 1, active: 2, quiet: 0, dormant: 1 }`.
    pub fn count(tiers: impl IntoIterator<Item = Tier>) -> Self {
        tiers.into_iter().fold(Self::default(), |mut counts, tier| {
            *counts.of_mut(tier) += 1;
            counts
        })
    }

    /// How many in all: `{ fresh: 1, active: 2, quiet: 0, dormant: 1 }` → 4.
    pub fn total(self) -> u32 {
        self.fresh + self.active + self.quiet + self.dormant
    }

    /// How many are of `tier`.
    pub fn of(self, tier: Tier) -> u32 {
        match tier {
            Tier::Fresh => self.fresh,
            Tier::Active => self.active,
            Tier::Quiet => self.quiet,
            Tier::Dormant => self.dormant,
        }
    }

    fn of_mut(&mut self, tier: Tier) -> &mut u32 {
        match tier {
            Tier::Fresh => &mut self.fresh,
            Tier::Active => &mut self.active,
            Tier::Quiet => &mut self.quiet,
            Tier::Dormant => &mut self.dormant,
        }
    }
}

/// A lead's tier at `now`, in milliseconds.
///
/// | latest post                  | looked up | tier    |
/// | ---------------------------- | --------- | ------- |
/// | none                         | no        | fresh   |
/// | none                         | yes       | dormant |
/// | 14 days ago, or less         | any       | active  |
/// | over 14 days, up to 60 days  | any       | quiet   |
/// | over 60 days ago             | any       | dormant |
pub fn tier(lead: &Candidate, now: i64) -> Tier {
    let Some(posted_at) = lead.posted_at else {
        if lead.looked_up {
            return Tier::Dormant;
        }
        return Tier::Fresh;
    };
    let age = now - posted_at;
    if age <= ACTIVE_MS {
        return Tier::Active;
    }
    if age <= DORMANT_MS {
        return Tier::Quiet;
    }
    Tier::Dormant
}

/// The leads in the order a run checks them (see the module's doc), at `now` in milliseconds,
/// a day being a local day in `zone`. `priority` is the user's ranked tags, by id, the highest
/// first; a tag not in it does not count.
pub fn order<Tz: TimeZone>(
    mut leads: Vec<Candidate>,
    priority: &[String],
    now: i64,
    zone: &Tz,
) -> Vec<Candidate> {
    leads.sort_by_cached_key(|lead| {
        let rank = tag_rank(lead, priority);
        (
            tier(lead, now),
            // `None` sorts before any `Some`: never checked first, then the earliest day.
            lead.checked_at.and_then(|at| local_date(at, zone)),
            Reverse(lead.high),
            Reverse(lead.medium),
            // `false` sorts before `true`: a lead with a ranked tag before one with none.
            rank.is_none(),
            rank,
            // `None` sorts before any `Some`: never checked first, then the oldest check.
            lead.checked_at,
        )
    });
    leads
}

/// The place in `priority` of the highest-ranked tag on the lead's posts; `None` when none of
/// its tags is ranked.
///
/// For `priority` ["funding", "hiring", "launch"]: tags ["hiring", "launch"] → 1; ["event"] →
/// none; [] → none.
fn tag_rank(lead: &Candidate, priority: &[String]) -> Option<usize> {
    lead.tags
        .iter()
        .filter_map(|tag| priority.iter().position(|ranked| ranked == tag))
        .min()
}

// The local day of a time in milliseconds; `None` for one out of range.
fn local_date<Tz: TimeZone>(at: i64, zone: &Tz) -> Option<NaiveDate> {
    DateTime::from_timestamp_millis(at).map(|utc| utc.with_timezone(zone).date_naive())
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::FixedOffset;

    // A moment to measure ages from: Oct 21, 2026 at 00:00 UTC (03:00 in Cairo), in
    // milliseconds.
    const NOW: i64 = 1_792_540_800_000;

    // Cairo's offset, so a local day differs from the UTC one and a mix-up would show.
    fn zone() -> FixedOffset {
        FixedOffset::east_opt(3 * 3600).unwrap()
    }

    fn days_ago(days: i64) -> Option<i64> {
        Some(NOW - days * DAY_MS)
    }

    fn lead(id: &str) -> Candidate {
        Candidate {
            lead_id: id.to_string(),
            looked_up: true,
            ..Candidate::default()
        }
    }

    // A lead that posted `days` ago.
    fn posted(id: &str, days: i64) -> Candidate {
        Candidate {
            posted_at: days_ago(days),
            checked_at: days_ago(0),
            ..lead(id)
        }
    }

    fn ids(leads: &[Candidate]) -> Vec<&str> {
        leads.iter().map(|lead| lead.lead_id.as_str()).collect()
    }

    #[test]
    fn tiers_a_lead_by_its_latest_post() {
        let fresh = Candidate {
            looked_up: false,
            ..lead("fresh")
        };
        let never_posted = lead("never");

        assert_eq!(tier(&fresh, NOW), Tier::Fresh);
        assert_eq!(tier(&never_posted, NOW), Tier::Dormant);
        assert_eq!(tier(&posted("today", 0), NOW), Tier::Active);
        // The edges belong to the newer tier: 14 days exactly is still active, 60 still quiet.
        assert_eq!(tier(&posted("14 days", 14), NOW), Tier::Active);
        assert_eq!(tier(&posted("15 days", 15), NOW), Tier::Quiet);
        assert_eq!(tier(&posted("60 days", 60), NOW), Tier::Quiet);
        assert_eq!(tier(&posted("61 days", 61), NOW), Tier::Dormant);
    }

    #[test]
    fn a_lead_with_a_post_is_never_fresh() {
        // Collected before looking up its latest post existed: what it posted is known.
        let collected = Candidate {
            looked_up: false,
            ..posted("collected", 3)
        };

        assert_eq!(tier(&collected, NOW), Tier::Active);
    }

    #[test]
    fn checks_fresh_then_active_then_quiet_then_dormant() {
        let fresh = Candidate {
            looked_up: false,
            ..lead("fresh")
        };
        // Importance only orders leads within a tier: the quiet lead's high posts do not lift
        // it above the active one.
        let quiet = Candidate {
            high: 5,
            ..posted("quiet", 30)
        };
        let leads = vec![posted("dormant", 90), quiet, posted("active", 2), fresh];

        let ordered = order(leads, &[], NOW, &zone());

        assert_eq!(ids(&ordered), ["fresh", "active", "quiet", "dormant"]);
    }

    #[test]
    fn checks_more_high_then_more_medium_importance_first_within_a_tier() {
        let leads = vec![
            Candidate {
                medium: 4,
                ..posted("four medium", 1)
            },
            Candidate {
                high: 1,
                ..posted("one high", 1)
            },
            posted("none", 1),
            Candidate {
                high: 2,
                ..posted("two high", 1)
            },
            Candidate {
                high: 1,
                medium: 1,
                ..posted("one high, one medium", 1)
            },
        ];

        let ordered = order(leads, &[], NOW, &zone());

        assert_eq!(
            ids(&ordered),
            [
                "two high",
                "one high, one medium",
                "one high",
                "four medium",
                "none"
            ]
        );
    }

    #[test]
    fn checks_the_highest_ranked_tag_first_then_any_ranked_tag_then_none() {
        let priority = ["funding".to_string(), "hiring".to_string()];
        let tagged = |id: &str, tags: &[&str]| Candidate {
            tags: tags.iter().map(|tag| tag.to_string()).collect(),
            ..posted(id, 1)
        };
        let leads = vec![
            tagged("unranked tag", &["event"]),
            tagged("hiring", &["hiring"]),
            tagged("no tag", &[]),
            // Its best tag counts: "funding", though it also has "hiring".
            tagged("hiring and funding", &["hiring", "funding"]),
        ];

        let ordered = order(leads, &priority, NOW, &zone());

        assert_eq!(
            ids(&ordered),
            ["hiring and funding", "hiring", "unranked tag", "no tag"]
        );
    }

    #[test]
    fn checks_the_lead_checked_longest_ago_first_when_all_else_is_equal() {
        let checked = |id: &str, days| Candidate {
            checked_at: days_ago(days),
            ..posted(id, 20)
        };
        let leads = vec![
            checked("today", 0),
            checked("last week", 7),
            checked("yesterday", 1),
        ];

        let ordered = order(leads, &[], NOW, &zone());

        assert_eq!(ids(&ordered), ["last week", "yesterday", "today"]);
    }

    #[test]
    fn orders_the_modules_example() {
        let priority = ["funding".to_string(), "hiring".to_string()];
        let leads = vec![
            Candidate {
                checked_at: days_ago(7),
                ..posted("Karim", 90)
            },
            Candidate {
                high: 1,
                ..posted("Mona", 30)
            },
            Candidate {
                medium: 3,
                tags: vec!["hiring".to_string()],
                ..posted("Ali", 1)
            },
            Candidate {
                medium: 3,
                tags: vec!["hiring".to_string()],
                checked_at: days_ago(1),
                ..posted("Omar", 1)
            },
            Candidate {
                medium: 3,
                tags: vec!["funding".to_string()],
                ..posted("Sara", 1)
            },
            Candidate {
                high: 2,
                checked_at: days_ago(1),
                ..posted("Jane", 1)
            },
            Candidate {
                looked_up: false,
                checked_at: None,
                ..lead("Nour")
            },
        ];

        let ordered = order(leads, &priority, NOW, &zone());

        assert_eq!(
            ids(&ordered),
            ["Nour", "Jane", "Omar", "Sara", "Ali", "Mona", "Karim"]
        );
    }

    #[test]
    fn bands_a_lead_by_its_most_important_posts() {
        let bands = [(2, 1), (0, 3), (0, 0)].map(|(high, medium)| {
            band(&Candidate {
                high,
                medium,
                ..lead("any")
            })
        });

        assert_eq!(bands, [Band::High, Band::Medium, Band::Other]);
    }

    #[test]
    fn ranks_the_leads_in_run_order_with_their_tier_and_band() {
        let leads = vec![
            posted("dormant", 90),
            Candidate {
                medium: 1,
                ..posted("quiet", 30)
            },
            Candidate {
                high: 1,
                ..posted("active", 2)
            },
        ];

        let ranked = ranked(leads, &[], NOW, &zone());

        assert_eq!(
            ranked
                .iter()
                .map(|lead| (lead.lead_id.as_str(), lead.tier, lead.band))
                .collect::<Vec<_>>(),
            [
                ("active", Tier::Active, Band::High),
                ("quiet", Tier::Quiet, Band::Medium),
                ("dormant", Tier::Dormant, Band::Other),
            ]
        );
    }

    #[test]
    fn takes_turns_before_importance() {
        // Checked today with five high-importance posts, against checked yesterday with none:
        // yesterday's lead has waited longer, so its turn comes first.
        let leads = vec![
            Candidate {
                high: 5,
                ..posted("important, checked today", 1)
            },
            Candidate {
                checked_at: days_ago(1),
                ..posted("plain, checked yesterday", 1)
            },
        ];

        let ordered = order(leads, &[], NOW, &zone());

        assert_eq!(
            ids(&ordered),
            ["plain, checked yesterday", "important, checked today"]
        );
    }

    #[test]
    fn checks_the_other_half_the_next_day_when_the_budget_covers_half() {
        // 100 active leads, all posting important content, lead 0 the most important and lead
        // 99 the least; the budget covers 50 a day.
        let leads: Vec<Candidate> = (0..100)
            .map(|place| Candidate {
                high: 100 - place,
                checked_at: None,
                ..posted(&place.to_string(), 1)
            })
            .collect();
        let day = |n: i64| NOW + n * DAY_MS;
        let first_50: Vec<String> = (0..50).map(|place| place.to_string()).collect();
        let second_50: Vec<String> = (50..100).map(|place| place.to_string()).collect();

        // A day's run: orders the leads, checks the first 50, and marks them checked then.
        let run = |leads: Vec<Candidate>, now: i64| -> (Vec<String>, Vec<Candidate>) {
            let ordered = order(leads, &[], now, &zone());
            let checked: Vec<String> = ordered
                .iter()
                .take(50)
                .map(|lead| lead.lead_id.clone())
                .collect();
            let after = ordered
                .into_iter()
                .map(|lead| {
                    if !checked.contains(&lead.lead_id) {
                        return lead;
                    }
                    Candidate {
                        checked_at: Some(now),
                        ..lead
                    }
                })
                .collect();
            (checked, after)
        };

        let (checked, leads) = run(leads, day(0));
        assert_eq!(checked, first_50, "day 1: the 50 most important");
        let (checked, leads) = run(leads, day(1));
        assert_eq!(checked, second_50, "day 2: the 50 left out on day 1");
        let (checked, _) = run(leads, day(2));
        assert_eq!(
            checked, first_50,
            "day 3: the first 50 again, checked longest ago"
        );
    }
}
