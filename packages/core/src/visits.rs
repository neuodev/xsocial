//! Counts the LinkedIn pages a member's account views, so they can see when they are viewing
//! more profiles than LinkedIn is comfortable with (docs/visits.md).
//!
//! LinkedIn warns accounts that view "a lot of profile data". A member's account views pages for
//! two reasons: Xsocial opened them (from the side panel, the window or an agent's link), or the
//! member browsed to them on LinkedIn. Each page viewed is a "visit", and both sources count,
//! because LinkedIn sees one account. Each LinkedIn plan has fixed, healthy limits, and the
//! member's count is compared to their plan's over the last day, week and month.
//!
//! The Chrome extension records each LinkedIn page as it loads: Xsocial's when it opened the tab
//! for the side panel, the member's own otherwise. The window opens its pages in the browser and
//! records each open as Xsocial's itself, and the API merges it with the extension's record of
//! that load.
//!
//! This module holds the rules, shared by the API and the desktop:
//!
//! - what kind of page an address is, and the one address it is stored under;
//! - each plan's limits, and how close a count is to its limit.
//!
//! It reads no clock, file or network: every time and count is passed in.
//!
//! For example: the window asks the extension to open Sara's profile, and Chrome loads it. That
//! is one visit, Xsocial's. The member then clicks on to Mo's profile in the same tab. Xsocial
//! didn't open that one, so it is a second visit, the member's own.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use url::Url;

use crate::leads::is_linkedin;
use crate::text_enum;
use crate::{companies, leads};

/// Who made a page open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VisitSource {
    /// Xsocial opened it: from the side panel, the window, or a link in an agent's chat.
    Xsocial,
    /// The member opened it themselves, by typing or clicking on LinkedIn.
    Own,
}

text_enum!(VisitSource {
    Xsocial => "xsocial",
    Own => "own",
});

/// Where in Xsocial a page was opened from. Only Xsocial's visits have one; the member's own
/// visits don't.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VisitOrigin {
    /// The extension's side panel: a review card, a company's leads, a profile viewer, or the
    /// "To connect" list.
    Panel,
    /// The desktop app's window: a lead, a profile, an activity, a company or a ref.
    Window,
    /// A link in one of the agent's chats.
    Agent,
}

text_enum!(VisitOrigin {
    Panel => "panel",
    Window => "window",
    Agent => "agent",
});

/// What kind of LinkedIn page was viewed.
///
/// Only profiles count against the limits, because LinkedIn's warning is about profile data.
/// The other kinds are still recorded, so the member can see how their browsing breaks down.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VisitKind {
    /// A person's profile, `/in/<slug>`, including its sub-pages such as
    /// `/in/<slug>/recent-activity/`.
    Profile,
    /// A single post, at `/feed/update/<urn>` or `/posts/<slug>`.
    Post,
    /// A company's page, `/company/<slug>`, including its sub-pages.
    Company,
    /// A search for people, `/search/results/people/`. LinkedIn's monthly limit counts these too.
    Search,
    /// The home feed, `/feed/`.
    Feed,
    /// The member's messages, anywhere under `/messaging/`.
    Messaging,
    /// Any other LinkedIn page, such as notifications, jobs, the network, or a search for
    /// something other than people.
    Other,
}

text_enum!(VisitKind {
    Profile => "profile",
    Post => "post",
    Company => "company",
    Search => "search",
    Feed => "feed",
    Messaging => "messaging",
    Other => "other",
});

/// The LinkedIn subscription a member pays for. Paid plans let an account view more profiles
/// before LinkedIn warns it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkedinPlan {
    Free,
    Premium,
    SalesNavigator,
}

text_enum!(LinkedinPlan {
    Free => "free",
    Premium => "premium",
    SalesNavigator => "sales-navigator",
});

/// All the plans, in the order the settings list them.
pub const LINKEDIN_PLANS: [LinkedinPlan; 3] = [
    LinkedinPlan::Free,
    LinkedinPlan::Premium,
    LinkedinPlan::SalesNavigator,
];

/// How close a count is to its limit.
///
/// The levels are declared from best to worst, so Rust orders them `Calm < Near < Over`. That
/// way the worst of several levels is simply the largest: `[Near, Calm, Over]` gives `Over`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    /// Below 80% of the limit, or there is no limit.
    Calm,
    /// At 80% of the limit or above, but below the limit: LinkedIn may warn soon.
    Near,
    /// At the limit or above it.
    Over,
}

text_enum!(Level {
    Calm => "calm",
    Near => "near",
    Over => "over",
});

/// The span of time profiles are counted over, always ending now.
///
/// The spans roll rather than follow the calendar, because LinkedIn reacts to bursts. With a
/// calendar month, a member could view 900 profiles on the 30th and 900 more on the 1st without
/// either month looking busy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Period {
    /// The last 24 hours.
    Day,
    /// The last 7 days.
    Week,
    /// The last 30 days.
    Month,
}

text_enum!(Period {
    Day => "day",
    Week => "week",
    Month => "month",
});

/// One day, in milliseconds: 24 × 60 × 60 × 1,000 = 86,400,000.
const DAY_MS: i64 = 24 * 60 * 60 * 1000;

impl Period {
    /// Returns how long the period is, in milliseconds. For example, a week is
    /// 7 × 86,400,000 = 604,800,000.
    pub const fn to_duration_ms(self) -> i64 {
        match self {
            Period::Day => DAY_MS,
            Period::Week => 7 * DAY_MS,
            Period::Month => 30 * DAY_MS,
        }
    }
}

/// How many days visits are kept before they are deleted. The month's count and the chart only
/// need the last 30; the rest lets the member look back at what led to a warning.
pub const VISIT_DAYS_KEPT: i64 = 90;

/// How much of a plan's published daily figure its daily limit is, in percent. Our users have
/// already been warned, so they are held well below it.
pub const START_SHARE_PERCENT: u32 = 40;

/// How many days of the daily limit make up the weekly limit: 5 working days.
pub const WORKING_DAYS_PER_WEEK: u32 = 5;

/// How many weeks make up the monthly limit, in tenths of a week: 34 means 3.4 weeks, which is
/// 30 days with the weekends taken out.
pub const WEEKS_PER_MONTH_TENTHS: u32 = 34;

/// The monthly limit is rounded to the nearest multiple of this many profiles: 100, so 1,020
/// becomes 1,000.
const MONTH_LIMIT_STEP_PROFILES: u32 = 100;

/// The share of a limit at which a count becomes [`Level::Near`], in percent.
pub const NEAR_PERCENT: u32 = 80;

/// Returns roughly how many profiles a day an account on `plan` can view without trouble.
///
/// LinkedIn publishes no daily figure, so these come from tools that view profiles for their
/// users and publish their own estimates (Snov.io's): 150 on the free plan, 500 on Premium and
/// 1,000 on Sales Navigator.
pub const fn estimate_daily_profiles(plan: LinkedinPlan) -> u32 {
    match plan {
        LinkedinPlan::Free => 150,
        LinkedinPlan::Premium => 500,
        LinkedinPlan::SalesNavigator => 1_000,
    }
}

/// The most profiles a member may view in each period before Xsocial warns them.
///
/// Each limit is a whole number from 1 upwards, with no ceiling, even past the plan's daily
/// estimate. A period with no limit (`null` in JSON) never warns. In JSON, a Premium member's
/// limits with no monthly warning look like this:
///
/// ```json
/// { "day": 200, "week": 1000, "month": null }
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct VisitLimits {
    /// The most profiles in the last 24 hours, or null for no warning.
    pub day: Option<u32>,
    /// The most profiles in the last 7 days, or null for no warning.
    pub week: Option<u32>,
    /// The most profiles in the last 30 days, or null for no warning.
    pub month: Option<u32>,
}

impl VisitLimits {
    /// Returns the limit for `period`. For example, `Period::Week` returns `self.week`.
    pub fn read_limit(&self, period: Period) -> Option<u32> {
        match period {
            Period::Day => self.day,
            Period::Week => self.week,
            Period::Month => self.month,
        }
    }
}

/// Works out the limits every member on `plan` is held to. They are fixed: no one sets them.
///
/// - The daily limit is 40% of the plan's daily estimate.
/// - The weekly limit is 5 days of the daily limit.
/// - The monthly limit is 3.4 weeks of the weekly limit, rounded to the nearest hundred.
///
/// | plan              | estimate | day               | week            | month                     |
/// | ----------------- | -------- | ----------------- | --------------- | ------------------------- |
/// | `free`            | 150      | 150 × 40% = 60    | 60 × 5 = 300    | 300 × 3.4 = 1,020 → 1,000 |
/// | `premium`         | 500      | 500 × 40% = 200   | 200 × 5 = 1,000 | 1,000 × 3.4 = 3,400       |
/// | `sales-navigator` | 1,000    | 1,000 × 40% = 400 | 400 × 5 = 2,000 | 2,000 × 3.4 = 6,800       |
pub const fn compute_plan_limits(plan: LinkedinPlan) -> VisitLimits {
    let day = estimate_daily_profiles(plan) * START_SHARE_PERCENT / 100;
    let week = day * WORKING_DAYS_PER_WEEK;
    let unrounded_month = week * WEEKS_PER_MONTH_TENTHS / 10;
    // Adding half a step before dividing rounds to the nearest step instead of down:
    // (1,020 + 50) / 100 × 100 = 1,000, while (1,060 + 50) / 100 × 100 = 1,100.
    let step = MONTH_LIMIT_STEP_PROFILES;
    let month = (unrounded_month + step / 2) / step * step;
    VisitLimits {
        day: Some(day),
        week: Some(week),
        month: Some(month),
    }
}

/// Chooses the limits a member is held to: their plan's (`compute_plan_limits`). A member who
/// hasn't said which plan they are on is held to `free`'s, the safest.
///
/// | member's plan | limits                   |
/// | ------------- | ------------------------ |
/// | `premium`     | 200, 1,000, 3,400        |
/// | none          | 60, 300, 1,000 (free's)  |
pub fn choose_visit_limits(plan: Option<LinkedinPlan>) -> VisitLimits {
    compute_plan_limits(plan.unwrap_or(LinkedinPlan::Free))
}

/// Works out how close `count` profiles are to `limit`.
///
/// - At or above the limit, it is [`Level::Over`].
/// - At or above 80% of the limit, it is [`Level::Near`].
/// - Below that, or with no limit at all, it is [`Level::Calm`].
///
/// | count | limit | share of the limit | level  |
/// | ----- | ----- | ------------------ | ------ |
/// | 159   | 200   | 79.5%              | `calm` |
/// | 160   | 200   | 80%                | `near` |
/// | 200   | 200   | 100%               | `over` |
/// | 5,000 | none  | —                  | `calm` |
pub fn weigh_count(count: u32, limit: Option<u32>) -> Level {
    let Some(set_limit) = limit else {
        return Level::Calm;
    };
    // Multiplying both sides by 100 compares percentages in whole numbers, with no rounding:
    // 160 × 100 = 16,000 and 200 × 80 = 16,000, so 160 of 200 is exactly 80%. The numbers are
    // widened to u64 first, so even the largest count can't overflow.
    let count_times_hundred = u64::from(count) * 100;
    if count_times_hundred >= u64::from(set_limit) * 100 {
        return Level::Over;
    }
    if count_times_hundred >= u64::from(set_limit) * u64::from(NEAR_PERCENT) {
        return Level::Near;
    }
    Level::Calm
}

/// How many visits of one kind and one source a member made in each period. A visit counted in
/// the day is also counted in the week and the month.
///
/// ```json
/// { "source": "xsocial", "kind": "profile", "day": 90, "week": 410, "month": 1520 }
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct VisitCountsOfKind {
    pub source: VisitSource,
    pub kind: VisitKind,
    pub day: u32,
    pub week: u32,
    pub month: u32,
}

/// How many profiles were viewed from each source.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SourceCounts {
    /// The profiles Xsocial opened.
    pub xsocial: u32,
    /// The profiles the member browsed to themselves.
    pub own: u32,
}

impl SourceCounts {
    /// Returns both sources together, which is what LinkedIn sees: 90 Xsocial's and 44 own make
    /// 134.
    pub fn sum_sources(&self) -> u32 {
        self.xsocial + self.own
    }
}

/// How many profiles were viewed in each period, from each source.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ProfileCounts {
    pub day: SourceCounts,
    pub week: SourceCounts,
    pub month: SourceCounts,
}

/// How many comments and reactions a member made on LinkedIn in one period, on their leads'
/// posts and comments (the `engagements` the API keeps): their replies count as comments, a
/// reaction they took back counts for nothing, and reposts aren't counted.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PartCounts {
    pub comments: u32,
    pub reactions: u32,
}

/// How many comments and reactions a member made in each period: a comment of the day is also
/// counted in the week and the month.
///
/// ```json
/// { "day": { "comments": 4, "reactions": 12 }, "week": { "comments": 18, "reactions": 60 },
///   "month": { "comments": 41, "reactions": 130 } }
/// ```
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct EngagementCounts {
    pub day: PartCounts,
    pub week: PartCounts,
    pub month: PartCounts,
}

/// Where each period's count stands against its limit, and the worst of the three, which
/// decides the colour of the side panel's ring.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct VisitLevels {
    pub day: Level,
    pub week: Level,
    pub month: Level,
    pub worst: Level,
}

/// One day of the 30-day chart: its date in the member's time zone, and the profiles viewed
/// from each source that day.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct DayProfileCounts {
    /// The local date, such as "2026-11-22".
    pub date: String,
    pub xsocial: u32,
    pub own: u32,
}

/// A member's visits, as the API answers them (`GET …/me/visits`, `GET …/members/<user>/visits`)
/// and the app passes them on to its window and to Claude.
///
/// ```json
/// { "plan": "premium",
///   "profiles": { "day": { "xsocial": 90, "own": 44 }, "week": { … }, "month": { … } },
///   "limits": { "day": 200, "week": 1000, "month": 3400 },
///   "levels": { "day": "near", "week": "calm", "month": "calm", "worst": "near" },
///   "byKind": [{ "source": "own", "kind": "search", "day": 12, "week": 40, "month": 90 }],
///   "days": [{ "date": "2026-10-24", "xsocial": 0, "own": 3 }, …],
///   "engagements": { "day": { "comments": 4, "reactions": 12 }, "week": { … }, "month": { … } } }
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct MemberVisits {
    /// The plan they picked; null weighs them against `free`'s limits.
    pub plan: Option<LinkedinPlan>,
    pub profiles: ProfileCounts,
    pub limits: VisitLimits,
    pub levels: VisitLevels,
    /// Every kind's counts, profiles included, for the breakdown.
    pub by_kind: Vec<VisitCountsOfKind>,
    /// The last 30 days, oldest first, today last.
    pub days: Vec<DayProfileCounts>,
    /// The comments and reactions they made in each period, shown beside the profiles; all
    /// zero from an API that sends none yet (`default`).
    #[serde(default)]
    pub engagements: EngagementCounts,
}

/// Adds up the profiles viewed in each period from each source, from the counts by kind. Only
/// profiles count against the limits.
///
/// For example, Xsocial's profiles 90, 410 and 1,520, its posts 30, 80 and 200, and the member's
/// own profiles 44, 202 and 620 make the day 90 Xsocial's and 44 own.
pub fn sum_profiles(visit_counts_of_kinds: &[VisitCountsOfKind]) -> ProfileCounts {
    let mut profiles = ProfileCounts::default();
    for counts_of_kind in visit_counts_of_kinds
        .iter()
        .filter(|counts_of_kind| counts_of_kind.kind == VisitKind::Profile)
    {
        let add_to = |source_counts: &mut SourceCounts, count: u32| match counts_of_kind.source {
            VisitSource::Xsocial => source_counts.xsocial += count,
            VisitSource::Own => source_counts.own += count,
        };
        add_to(&mut profiles.day, counts_of_kind.day);
        add_to(&mut profiles.week, counts_of_kind.week);
        add_to(&mut profiles.month, counts_of_kind.month);
    }
    profiles
}

/// Weighs each period's profiles, both sources together, against its limit, and takes the
/// worst of the three.
///
/// For example, with Premium's starting limits (200, 1,000, 3,400): 160 profiles today is 80%,
/// so `near`; 612 this week and 2,140 this month are `calm`; the worst is `near`.
pub fn weigh_profiles(profiles: &ProfileCounts, limits: &VisitLimits) -> VisitLevels {
    let day = weigh_count(profiles.day.sum_sources(), limits.day);
    let week = weigh_count(profiles.week.sum_sources(), limits.week);
    let month = weigh_count(profiles.month.sum_sources(), limits.month);
    VisitLevels {
        day,
        week,
        month,
        worst: day.max(week).max(month),
    }
}

/// Works out what kind of LinkedIn page `address` is. Returns `None` if it isn't a LinkedIn
/// address at all.
///
/// It looks only at the address's path, ignoring its query, so it works the same for every
/// LinkedIn domain (`www.`, `eg.`, `uk.`…).
///
/// | address                                                        | kind        |
/// | -------------------------------------------------------------- | ----------- |
/// | `https://www.linkedin.com/in/sara-ali/recent-activity/`        | `profile`   |
/// | `https://www.linkedin.com/feed/update/urn:li:activity:7514/`   | `post`      |
/// | `https://www.linkedin.com/posts/sara-ali_launch-activity-75…`  | `post`      |
/// | `https://eg.linkedin.com/company/neuodev/people/`              | `company`   |
/// | `https://www.linkedin.com/search/results/people/?keywords=cto` | `search`    |
/// | `https://www.linkedin.com/feed/`                               | `feed`      |
/// | `https://www.linkedin.com/messaging/thread/2-abc/`             | `messaging` |
/// | `https://www.linkedin.com/notifications/`, `…/in/`             | `other`     |
/// | `https://example.com/in/sara-ali`, `sara`                      | `None`      |
pub fn classify_page(address: &str) -> Option<VisitKind> {
    let url = Url::parse(address.trim()).ok()?;
    if !is_linkedin(url.host_str()?) {
        return None;
    }
    // The path's parts, without the empty ones a trailing slash leaves:
    // "/in/sara-ali/recent-activity/" → ["in", "sara-ali", "recent-activity"].
    let segments: Vec<&str> = url
        .path_segments()?
        .filter(|segment| !segment.is_empty())
        .collect();
    let kind = match segments.as_slice() {
        ["in", _, ..] => VisitKind::Profile,
        ["feed", "update", _, ..] | ["posts", _, ..] => VisitKind::Post,
        ["company", _, ..] => VisitKind::Company,
        ["search", "results", "people", ..] => VisitKind::Search,
        ["feed"] => VisitKind::Feed,
        ["messaging", ..] => VisitKind::Messaging,
        _ => VisitKind::Other,
    };
    Some(kind)
}

/// Returns the one address a visit to a page of `kind` is stored under, so the same page
/// reached through different links is recognised as one page.
///
/// - A profile is stored as leads are: `https://www.linkedin.com/in/<slug>`, in lower case.
/// - A company is stored as followed companies are: `https://www.linkedin.com/company/<slug>`.
/// - A post is stored without its query or trailing slash.
/// - Every other kind stores no address, and returns `None`. That keeps private details on the
///   member's computer: what they searched for, or who they were messaging.
///
/// | kind      | address                                                                  | stored as                                                   |
/// | --------- | ------------------------------------------------------------------------ | ----------------------------------------------------------- |
/// | `profile` | `https://eg.linkedin.com/in/Sara-Ali/details/experience/`                | `https://www.linkedin.com/in/sara-ali`                      |
/// | `post`    | `https://www.linkedin.com/feed/update/urn:li:activity:7514/?commentUrn=…` | `https://www.linkedin.com/feed/update/urn:li:activity:7514` |
/// | `company` | `https://www.linkedin.com/company/NeuoDev/posts/`                        | `https://www.linkedin.com/company/neuodev`                  |
/// | `search`  | `https://www.linkedin.com/search/results/people/?keywords=cto`           | `None`                                                      |
pub fn canonicalize_page_url(kind: VisitKind, address: &str) -> Option<String> {
    match kind {
        VisitKind::Profile => leads::canonical_url(address),
        VisitKind::Company => companies::canonical_url(address),
        VisitKind::Post => canonicalize_post_url(address),
        VisitKind::Search | VisitKind::Feed | VisitKind::Messaging | VisitKind::Other => None,
    }
}

/// Returns the address a post's page is stored under, or `None` if `address` isn't a post's.
///
/// - It is always on `www.linkedin.com`, whichever country domain the link used.
/// - The query, the `#` part and the trailing slash are dropped.
/// - An encoded post id is decoded: `urn%3Ali%3Aactivity%3A7514` becomes `urn:li:activity:7514`.
/// - A `/posts/` address keeps its letters' case, because its last part is a code of LinkedIn's.
///
/// For example, `https://uk.linkedin.com/posts/sara-ali_launch-activity-7514-AbCd/?utm_source=share`
/// is stored as `https://www.linkedin.com/posts/sara-ali_launch-activity-7514-AbCd`.
fn canonicalize_post_url(address: &str) -> Option<String> {
    let url = Url::parse(address.trim()).ok()?;
    if !is_linkedin(url.host_str()?) {
        return None;
    }
    // The path's parts, without the empty ones a trailing slash leaves.
    let segments: Vec<&str> = url
        .path_segments()?
        .filter(|segment| !segment.is_empty())
        .collect();
    match segments.as_slice() {
        ["feed", "update", encoded_urn, ..] => {
            let urn = percent_encoding::percent_decode_str(encoded_urn)
                .decode_utf8()
                .ok()?;
            Some(format!("https://www.linkedin.com/feed/update/{urn}"))
        }
        ["posts", slug, ..] => Some(format!("https://www.linkedin.com/posts/{slug}")),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SARA: &str = "https://www.linkedin.com/in/sara-ali";

    #[test]
    fn tells_what_a_page_is() {
        let cases = [
            (
                "https://www.linkedin.com/in/sara-ali/recent-activity/",
                Some(VisitKind::Profile),
            ),
            (
                "https://www.linkedin.com/in/sara-ali",
                Some(VisitKind::Profile),
            ),
            (
                "https://www.linkedin.com/feed/update/urn:li:activity:7514/",
                Some(VisitKind::Post),
            ),
            (
                "https://www.linkedin.com/posts/sara-ali_launch-activity-7514-AbCd",
                Some(VisitKind::Post),
            ),
            (
                "https://eg.linkedin.com/company/neuodev/people/",
                Some(VisitKind::Company),
            ),
            (
                "https://www.linkedin.com/search/results/people/?keywords=cto",
                Some(VisitKind::Search),
            ),
            (
                "https://www.linkedin.com/search/results/content/?keywords=cto",
                Some(VisitKind::Other),
            ),
            ("https://www.linkedin.com/feed/", Some(VisitKind::Feed)),
            (
                "https://www.linkedin.com/messaging/thread/2-abc/",
                Some(VisitKind::Messaging),
            ),
            (
                "https://www.linkedin.com/notifications/",
                Some(VisitKind::Other),
            ),
            ("https://www.linkedin.com/in/", Some(VisitKind::Other)),
            ("https://www.linkedin.com/", Some(VisitKind::Other)),
            ("https://example.com/in/sara-ali", None),
            ("https://linkedin.com.evil.io/in/sara-ali", None),
            ("sara", None),
        ];
        for (address, kind) in cases {
            assert_eq!(classify_page(address), kind, "{address}");
        }
    }

    #[test]
    fn keeps_one_address_for_profiles_posts_and_companies_only() {
        let cases = [
            (
                VisitKind::Profile,
                "https://eg.linkedin.com/in/Sara-Ali/details/experience/",
                Some(SARA),
            ),
            (
                VisitKind::Post,
                "https://www.linkedin.com/feed/update/urn:li:activity:7514/?commentUrn=urn%3Ali%3Acomment%3A1",
                Some("https://www.linkedin.com/feed/update/urn:li:activity:7514"),
            ),
            (
                VisitKind::Post,
                "https://www.linkedin.com/feed/update/urn%3Ali%3Aactivity%3A7514",
                Some("https://www.linkedin.com/feed/update/urn:li:activity:7514"),
            ),
            (
                VisitKind::Post,
                "https://uk.linkedin.com/posts/sara-ali_launch-activity-7514-AbCd/?utm_source=share",
                Some("https://www.linkedin.com/posts/sara-ali_launch-activity-7514-AbCd"),
            ),
            (
                VisitKind::Company,
                "https://www.linkedin.com/company/NeuoDev/posts/",
                Some("https://www.linkedin.com/company/neuodev"),
            ),
            (
                VisitKind::Search,
                "https://www.linkedin.com/search/results/people/?keywords=cto",
                None,
            ),
            (
                VisitKind::Messaging,
                "https://www.linkedin.com/messaging/thread/2-abc/",
                None,
            ),
            (VisitKind::Feed, "https://www.linkedin.com/feed/", None),
            (
                VisitKind::Other,
                "https://www.linkedin.com/notifications/",
                None,
            ),
        ];
        for (kind, address, kept) in cases {
            assert_eq!(
                canonicalize_page_url(kind, address).as_deref(),
                kept,
                "{address}"
            );
        }
    }

    #[test]
    fn weighs_a_count_against_its_limit() {
        assert_eq!(weigh_count(159, Some(200)), Level::Calm);
        assert_eq!(weigh_count(160, Some(200)), Level::Near);
        assert_eq!(weigh_count(199, Some(200)), Level::Near);
        assert_eq!(weigh_count(200, Some(200)), Level::Over);
        assert_eq!(weigh_count(201, Some(200)), Level::Over);
        assert_eq!(
            weigh_count(5_000, None),
            Level::Calm,
            "no limit means no warning"
        );
        assert_eq!(
            weigh_count(u32::MAX, Some(u32::MAX)),
            Level::Over,
            "the largest numbers don't overflow"
        );
    }

    #[test]
    fn takes_the_worst_level_as_the_largest() {
        let worst_level = [Level::Near, Level::Calm, Level::Over].into_iter().max();

        assert_eq!(worst_level, Some(Level::Over));
    }

    #[test]
    fn starts_each_plan_at_its_share_of_the_reference() {
        let limit_each_period = |day, week, month| VisitLimits {
            day: Some(day),
            week: Some(week),
            month: Some(month),
        };

        assert_eq!(
            compute_plan_limits(LinkedinPlan::Free),
            limit_each_period(60, 300, 1_000)
        );
        assert_eq!(
            compute_plan_limits(LinkedinPlan::Premium),
            limit_each_period(200, 1_000, 3_400)
        );
        assert_eq!(
            compute_plan_limits(LinkedinPlan::SalesNavigator),
            limit_each_period(400, 2_000, 6_800)
        );
    }

    #[test]
    fn weighs_a_member_against_their_plans_limits() {
        assert_eq!(
            choose_visit_limits(Some(LinkedinPlan::Premium)),
            compute_plan_limits(LinkedinPlan::Premium)
        );
        assert_eq!(
            choose_visit_limits(None),
            compute_plan_limits(LinkedinPlan::Free),
            "with no plan picked, free's limits apply, the safest"
        );
    }

    #[test]
    fn reads_limits_as_json() {
        let parse_limits = |json| serde_json::from_value::<VisitLimits>(json);

        assert_eq!(
            parse_limits(serde_json::json!({ "day": 200, "week": 1000, "month": null })).unwrap(),
            VisitLimits {
                day: Some(200),
                week: Some(1_000),
                month: None,
            }
        );
        assert!(
            parse_limits(serde_json::json!({ "day": 200, "week": 1000, "month": 1, "year": 9 }))
                .is_err()
        );
    }

    #[test]
    fn writes_its_enums_in_kebab_case() {
        assert_eq!(LinkedinPlan::SalesNavigator.as_str(), "sales-navigator");
        assert_eq!(VisitSource::Own.as_str(), "own");
        assert_eq!(Period::Month.to_duration_ms(), 2_592_000_000);
    }

    #[test]
    fn adds_up_profiles_by_period_and_source() {
        let visit_counts_of_kinds = [
            VisitCountsOfKind {
                source: VisitSource::Xsocial,
                kind: VisitKind::Profile,
                day: 90,
                week: 410,
                month: 1_520,
            },
            VisitCountsOfKind {
                source: VisitSource::Xsocial,
                kind: VisitKind::Post,
                day: 30,
                week: 80,
                month: 200,
            },
            VisitCountsOfKind {
                source: VisitSource::Own,
                kind: VisitKind::Profile,
                day: 44,
                week: 202,
                month: 620,
            },
        ];

        let profiles = sum_profiles(&visit_counts_of_kinds);

        assert_eq!(
            profiles.day,
            SourceCounts {
                xsocial: 90,
                own: 44
            }
        );
        assert_eq!(
            profiles.month,
            SourceCounts {
                xsocial: 1_520,
                own: 620
            }
        );
        assert_eq!(profiles.day.sum_sources(), 134);
    }

    #[test]
    fn weighs_both_sources_together_and_takes_the_worst() {
        let profiles = ProfileCounts {
            day: SourceCounts {
                xsocial: 100,
                own: 60,
            },
            week: SourceCounts {
                xsocial: 400,
                own: 212,
            },
            month: SourceCounts {
                xsocial: 1_500,
                own: 640,
            },
        };

        let levels = weigh_profiles(&profiles, &compute_plan_limits(LinkedinPlan::Premium));

        assert_eq!(
            levels,
            VisitLevels {
                day: Level::Near,
                week: Level::Calm,
                month: Level::Calm,
                worst: Level::Near,
            },
            "160 of 200 today is 80%"
        );
    }
}
