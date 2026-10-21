//! A lead's profile: who they are, where they stand in the order a run checks leads, what they
//! did and what the user did with it, how they answered, the shape of their activity over a
//! year and by importance, what checking them cost, and their activities, the latest first.
//!
//! What it counts:
//!
//! - **standing**: their tier and band (src/priority.rs), their place in the order a run would
//!   check them now, when their posts were last checked and when they last posted; `None` for a
//!   lead off the list, which no run checks;
//! - **summary**: their posts and comments collected; the activities the user engaged with, and
//!   how (comments, reactions still standing, reposts); and what the lead itself did in answer to
//!   the user's comments (likes and replies), with how many of those comments it answered;
//! - **calendar**: their posts and comments by local day, over the [`WEEKS`] weeks to today,
//!   Sunday to Saturday, as GitHub draws contributions;
//! - **importance**: their posts and comments by the importance Claude judged them of, those it
//!   has not judged yet apart;
//! - **paths**: the way each post and comment went, from how important it was, to what the user
//!   did with it (commented; else reacted or reposted; else nothing), to whether the lead liked or
//!   replied to the user's comment: the profile's flow chart;
//! - **cost**: what Apify charged for checking them, every check (`Scrapes::lead_charges_since`);
//! - **timeline**: their activities, each with its proposal, schedules, the user's engagements
//!   and the responses to them, the latest done first, at most [`TIMELINE`].
//!
//! Pure: the lead's cards, its place in the order, its charges, today and the time zone come in
//! as values, so each count is a test.

use std::collections::{BTreeMap, HashSet};

use chrono::{Days, NaiveDate, TimeZone};
use schemars::JsonSchema;
use serde::Serialize;

use crate::analytics::leads::{local_date, week_start};
use crate::models::activities::{Importance, Kind};
use crate::models::engagements::Content as Done;
use crate::models::leads::Lead;
use crate::models::responses::Content as Answer;
use crate::models::scrapes::Charge;
use crate::models::text_enum;
use crate::priority::{Band, Candidate, Ranked, Tier};
use crate::state::ActivityCard;

/// How many weeks the activity calendar covers, this one, so far, the last: a year, as GitHub
/// draws it.
pub const WEEKS: u64 = 53;

/// How many activities the timeline holds at most, the latest; `older` says how many more.
pub const TIMELINE: usize = 50;

/// A lead's profile. See the module's doc for what each part counts.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Profile {
    pub lead: Lead,
    pub standing: Option<Standing>,
    pub summary: Summary,
    pub calendar: Calendar,
    pub importance: Shares,
    /// Their posts and comments by the way each went, ordered by level, then what the user did,
    /// then how the lead answered (see [`paths`]).
    pub paths: Vec<Path>,
    pub cost: Cost,
    pub timeline: Vec<ActivityCard>,
    /// Activities older than the timeline's, not in it.
    pub older: u32,
}

/// One way a post or comment of the lead's went, and how many went that way: how important
/// Claude judged it, what the user did with it, and, once the user commented, whether the lead
/// answered.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Path {
    pub level: Level,
    pub you: Move,
    /// `None` when the user did not comment: only a comment can be liked or replied to.
    pub they: Option<Outcome>,
    pub activities: u32,
}

/// How important Claude judged a post or comment: "high", "medium", "low" or "unjudged" (no
/// proposal written for it yet, or one written before importance existed).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    High,
    Medium,
    Low,
    Unjudged,
}

text_enum!(Level {
    High => "high",
    Medium => "medium",
    Low => "low",
    Unjudged => "unjudged",
});

/// What the user did with a post or comment, the most they did: "commented"; "reacted" (a
/// reaction still standing, or a repost, and no comment); or "nothing".
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Move {
    Commented,
    Reacted,
    Nothing,
}

text_enum!(Move {
    Commented => "commented",
    Reacted => "reacted",
    Nothing => "nothing",
});

/// How the lead answered the user's comment: "answered" (liked or replied to it themselves) or
/// "unanswered" (not yet, as far as LinkedIn's notifications told).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Outcome {
    Answered,
    Unanswered,
}

text_enum!(Outcome {
    Answered => "answered",
    Unanswered => "unanswered",
});

/// Where the lead stands in the order a run checks leads.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Standing {
    pub tier: Tier,
    pub band: Band,
    /// Its place in the order a run would check the leads now, from 1, of `of`.
    pub place: u32,
    pub of: u32,
    /// When its posts were last checked successfully, in milliseconds; `None` if never.
    pub checked_at: Option<i64>,
    /// When its latest post collected was posted, in milliseconds; `None` if none.
    pub posted_at: Option<i64>,
}

/// What the lead did, what the user did with it, and how the lead answered.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Summary {
    pub posts: u32,
    pub comments: u32,
    /// Its activities the user commented on, reacted to (a reaction taken back left out) or
    /// reposted.
    pub engaged: u32,
    pub your_comments: u32,
    pub your_reactions: u32,
    pub your_reposts: u32,
    /// The lead's own likes and replies to the user's comments.
    pub likes: u32,
    pub replies: u32,
    /// The user's comments the lead liked or replied to, at least once each.
    pub answered: u32,
}

/// The lead's posts and comments by local day, over the calendar's weeks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Calendar {
    /// Its first day, a Sunday [`WEEKS`] - 1 weeks before this week's: "2025-10-19".
    pub first: String,
    /// Its last day, today: "2026-10-21".
    pub today: String,
    /// The days with at least one post or comment, the earliest first; the others had none.
    pub days: Vec<Day>,
}

/// One day of the calendar.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Day {
    /// The local day, "2026-10-12".
    pub date: String,
    pub posts: u32,
    pub comments: u32,
}

/// The lead's posts and comments by the importance Claude judged them of.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Shares {
    pub high: u32,
    pub medium: u32,
    pub low: u32,
    /// Not judged yet: no proposal written for it, or one written before importance existed.
    pub unjudged: u32,
}

/// What checking the lead cost on Apify.
#[derive(Debug, Clone, Default, PartialEq, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Cost {
    /// In US dollars.
    pub usd: f64,
    /// The checks Apify gave a cost for.
    pub checks: u32,
}

/// What a profile is drawn from besides the lead and its cards: every lead in the order a run
/// checks them, what the order read of this lead (its times; `None` off the list), and what
/// each check of it cost.
pub struct Facts<'a> {
    pub ranked: &'a [Ranked],
    pub candidate: Option<&'a Candidate>,
    pub charges: &'a [Charge],
}

/// The lead's profile, from its cards (every activity's, the latest done first) and `facts`, as
/// of `today` in `zone`.
pub fn profile<Tz: TimeZone>(
    lead: Lead,
    mut cards: Vec<ActivityCard>,
    facts: &Facts,
    today: NaiveDate,
    zone: &Tz,
) -> Profile {
    let summary = summary(&cards);
    let calendar = calendar(&cards, today, zone);
    let importance = importance(&cards);
    let paths = paths(&cards);
    let standing = standing(&lead.id, facts.ranked, facts.candidate);
    let older = count(cards.len().saturating_sub(TIMELINE));
    cards.truncate(TIMELINE);
    Profile {
        lead,
        standing,
        summary,
        calendar,
        importance,
        paths,
        cost: Cost {
            usd: facts.charges.iter().map(|charge| charge.usd).sum(),
            checks: count(facts.charges.len()),
        },
        timeline: cards,
        older,
    }
}

/// Where the lead stands: its tier, band and place in `ranked`, and the times of `candidate`;
/// `None` for a lead not in the order (off the list).
///
/// For Jane third of 1,332, active with a high post, checked yesterday: `{ tier: active, band:
/// high, place: 3, of: 1332, checked_at: yesterday, posted_at: … }`.
pub fn standing(
    lead_id: &str,
    ranked: &[Ranked],
    candidate: Option<&Candidate>,
) -> Option<Standing> {
    let (index, found) = ranked
        .iter()
        .enumerate()
        .find(|(_, standing)| standing.lead_id == lead_id)?;
    Some(Standing {
        tier: found.tier,
        band: found.band,
        place: count(index + 1),
        of: count(ranked.len()),
        checked_at: candidate.and_then(|candidate| candidate.checked_at),
        posted_at: candidate.and_then(|candidate| candidate.posted_at),
    })
}

/// What the lead did, what the user did with it, and how the lead answered.
///
/// For a post the user commented on and liked, the lead liking and replying to the comment, and
/// a comment of the lead's left alone: `{ posts: 1, comments: 1, engaged: 1, your_comments: 1,
/// your_reactions: 1, your_reposts: 0, likes: 1, replies: 1, answered: 1 }`.
pub fn summary(cards: &[ActivityCard]) -> Summary {
    let of_kind = |kind: Kind| {
        cards
            .iter()
            .filter(|card| card.activity.kind == kind)
            .count()
    };
    let done: Vec<&Done> = cards
        .iter()
        .flat_map(|card| &card.engagements)
        // A reaction taken back is as if never given.
        .filter(|engagement| engagement.undone_at.is_none())
        .map(|engagement| &engagement.content)
        .collect();
    let did = |part: fn(&Done) -> bool| count(done.iter().filter(|content| part(content)).count());
    let theirs: Vec<_> = cards
        .iter()
        .flat_map(|card| &card.responses)
        .filter(|response| response.by_lead)
        .collect();
    let answered: HashSet<&str> = theirs
        .iter()
        .map(|response| response.engagement_id.as_str())
        .collect();
    Summary {
        posts: count(of_kind(Kind::Post)),
        comments: count(of_kind(Kind::Comment)),
        engaged: count(
            cards
                .iter()
                .filter(|card| {
                    card.engagements
                        .iter()
                        .any(|engagement| engagement.undone_at.is_none())
                })
                .count(),
        ),
        your_comments: did(|content| matches!(content, Done::Comment { .. })),
        your_reactions: did(|content| matches!(content, Done::Reaction { .. })),
        your_reposts: did(|content| matches!(content, Done::Repost)),
        likes: count(
            theirs
                .iter()
                .filter(|response| matches!(response.content, Answer::Reaction { .. }))
                .count(),
        ),
        replies: count(
            theirs
                .iter()
                .filter(|response| matches!(response.content, Answer::Reply { .. }))
                .count(),
        ),
        answered: count(answered.len()),
    }
}

/// The lead's posts and comments by local day, from the Sunday [`WEEKS`] - 1 weeks before this
/// week's to `today`; a post or comment with no time counts on the day it was found.
///
/// For today Wednesday Oct 21, 2026, a post and a comment on Oct 12 and a post a year and a half
/// ago: `{ first: "2025-10-19", today: "2026-10-21", days: [{ "2026-10-12", posts: 1,
/// comments: 1 }] }`, the old post outside it.
pub fn calendar<Tz: TimeZone>(cards: &[ActivityCard], today: NaiveDate, zone: &Tz) -> Calendar {
    let first = week_start(today)
        .checked_sub_days(Days::new(7 * (WEEKS - 1)))
        .unwrap_or(today);
    let dated: Vec<(NaiveDate, Kind)> = cards
        .iter()
        .filter(|card| matches!(card.activity.kind, Kind::Post | Kind::Comment))
        .filter_map(|card| {
            let at = card
                .activity
                .occurred_at
                .unwrap_or(card.activity.created_at);
            local_date(at, zone).map(|date| (date, card.activity.kind))
        })
        .filter(|(date, _)| first <= *date && *date <= today)
        .collect();
    let mut dates: Vec<NaiveDate> = dated.iter().map(|(date, _)| *date).collect();
    dates.sort();
    dates.dedup();
    Calendar {
        first: first.format("%Y-%m-%d").to_string(),
        today: today.format("%Y-%m-%d").to_string(),
        days: dates
            .into_iter()
            .map(|date| {
                let on = |kind: Kind| {
                    count(
                        dated
                            .iter()
                            .filter(|(day, of)| *day == date && *of == kind)
                            .count(),
                    )
                };
                Day {
                    date: date.format("%Y-%m-%d").to_string(),
                    posts: on(Kind::Post),
                    comments: on(Kind::Comment),
                }
            })
            .collect(),
    }
}

/// The lead's posts and comments by importance: two high, one low and one not judged yet give
/// `{ high: 2, medium: 0, low: 1, unjudged: 1 }`. Reactions, which are not judged, are left out.
pub fn importance(cards: &[ActivityCard]) -> Shares {
    let judged: Vec<Option<Importance>> = cards
        .iter()
        .filter(|card| matches!(card.activity.kind, Kind::Post | Kind::Comment))
        .map(|card| card.activity.importance)
        .collect();
    let of =
        |level: Option<Importance>| count(judged.iter().filter(|each| **each == level).count());
    Shares {
        high: of(Some(Importance::High)),
        medium: of(Some(Importance::Medium)),
        low: of(Some(Importance::Low)),
        unjudged: of(None),
    }
}

/// The ways the lead's posts and comments went, each with how many went it, ordered by level,
/// then what the user did, then how the lead answered; ways none went are left out.
///
/// For a high post the user commented on and the lead liked the comment, a high post the user
/// liked, and two low posts left alone: `[{ high, commented, answered, 1 }, { high, reacted,
/// None, 1 }, { low, nothing, None, 2 }]`.
pub fn paths(cards: &[ActivityCard]) -> Vec<Path> {
    let counted = cards
        .iter()
        .filter(|card| matches!(card.activity.kind, Kind::Post | Kind::Comment))
        .map(way)
        .fold(BTreeMap::<Way, u32>::new(), |mut counted, way| {
            *counted.entry(way).or_default() += 1;
            counted
        });
    counted
        .into_iter()
        .map(|((level, you, they), activities)| Path {
            level,
            you,
            they,
            activities,
        })
        .collect()
}

// The way one post or comment went: its level, what the user did, how the lead answered.
type Way = (Level, Move, Option<Outcome>);

fn way(card: &ActivityCard) -> Way {
    let level = match card.activity.importance {
        Some(Importance::High) => Level::High,
        Some(Importance::Medium) => Level::Medium,
        Some(Importance::Low) => Level::Low,
        None => Level::Unjudged,
    };
    // A reaction taken back is as if never given.
    let standing: Vec<&Done> = card
        .engagements
        .iter()
        .filter(|engagement| engagement.undone_at.is_none())
        .map(|engagement| &engagement.content)
        .collect();
    let comments: HashSet<&str> = card
        .engagements
        .iter()
        .filter(|engagement| matches!(engagement.content, Done::Comment { .. }))
        .map(|engagement| engagement.id.as_str())
        .collect();
    if !comments.is_empty() {
        let answered = card
            .responses
            .iter()
            .any(|response| response.by_lead && comments.contains(response.engagement_id.as_str()));
        let they = if answered {
            Outcome::Answered
        } else {
            Outcome::Unanswered
        };
        return (level, Move::Commented, Some(they));
    }
    if standing.is_empty() {
        return (level, Move::Nothing, None);
    }
    (level, Move::Reacted, None)
}

// A number of things as the profile carries it; it stops at the largest a `u32` holds rather
// than wrapping around.
fn count(things: usize) -> u32 {
    u32::try_from(things).unwrap_or(u32::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::FixedOffset;

    use crate::media::Media;
    use crate::models::engagements::{Engagement, Source};
    use crate::models::proposals::Reaction;
    use crate::models::responses::{Person, Response};

    // Cairo's offset, so a local day differs from the UTC one and a mix-up would show.
    fn zone() -> FixedOffset {
        FixedOffset::east_opt(3 * 3600).unwrap()
    }

    fn date(year: i32, month: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(year, month, day).unwrap()
    }

    // `year`-`month`-`day` at noon in [`zone`], in milliseconds.
    fn at(year: i32, month: u32, day: u32) -> i64 {
        zone()
            .with_ymd_and_hms(year, month, day, 12, 0, 0)
            .unwrap()
            .timestamp_millis()
    }

    // A card for an activity of the lead's, done at `occurred_at`, nothing done with it.
    fn card(id: &str, kind: Kind, occurred_at: i64) -> ActivityCard {
        ActivityCard {
            activity: crate::models::activities::Activity {
                id: id.to_string(),
                lead_id: "jane".to_string(),
                lead_name: Some("Jane Doe".to_string()),
                lead_url: "https://www.linkedin.com/in/jane".to_string(),
                lead_picture: None,
                kind,
                url: format!("https://www.linkedin.com/feed/update/{id}"),
                text: Some("Hiring!".to_string()),
                occurred_at: Some(occurred_at),
                target: None,
                media: Media::default(),
                summary: None,
                importance: None,
                tags: Vec::new(),
                engagement: None,
                created_at: occurred_at,
                settled_at: None,
                proposal_id: None,
                proposal_status: None,
            },
            proposal: None,
            schedules: Vec::new(),
            engagements: Vec::new(),
            responses: Vec::new(),
        }
    }

    // What the user did on an activity, its id `id`.
    fn done(id: &str, activity_id: &str, content: Done) -> Engagement {
        Engagement {
            id: id.to_string(),
            activity_id: activity_id.to_string(),
            content,
            linkedin_urn: None,
            source: Source::Extension,
            made_at: 1_000,
            undone_at: None,
            created_at: 1_000,
        }
    }

    // An answer to the user's comment `engagement_id`, by the lead or not.
    fn answer(engagement_id: &str, content: Answer, by_lead: bool) -> Response {
        Response {
            id: format!("{engagement_id}-answer"),
            engagement_id: engagement_id.to_string(),
            content,
            by: Person {
                name: "Jane Doe".to_string(),
                url: None,
            },
            by_lead,
            made_at: 2_000,
            created_at: 2_000,
        }
    }

    #[test]
    fn sums_up_what_the_lead_did_what_the_user_did_and_how_the_lead_answered() {
        let comment = Done::Comment {
            text: "Well said!".to_string(),
        };
        let like = Done::Reaction {
            reaction: Reaction::Like,
        };
        let post = ActivityCard {
            engagements: vec![done("c1", "p1", comment), done("r1", "p1", like.clone())],
            responses: vec![
                answer("c1", Answer::Reaction { reaction: None }, true),
                answer(
                    "c1",
                    Answer::Reply {
                        text: "Thanks!".to_string(),
                        urn: "urn:li:comment:(activity:1,2)".to_string(),
                    },
                    true,
                ),
                // Someone else's like: not the lead's answer.
                answer("c1", Answer::Reaction { reaction: None }, false),
            ],
            ..card("p1", Kind::Post, 1)
        };
        // A like taken back: as if never given, so this comment counts as not engaged.
        let taken_back = Engagement {
            undone_at: Some(1_500),
            ..done("r2", "c2", like)
        };
        let left = ActivityCard {
            engagements: vec![taken_back],
            ..card("c2", Kind::Comment, 1)
        };

        assert_eq!(
            summary(&[post, left]),
            Summary {
                posts: 1,
                comments: 1,
                engaged: 1,
                your_comments: 1,
                your_reactions: 1,
                your_reposts: 0,
                likes: 1,
                replies: 1,
                answered: 1,
            }
        );
    }

    #[test]
    fn follows_each_post_from_its_level_to_what_the_user_did_to_the_leads_answer() {
        let judged = |id: &str, importance: Option<Importance>| {
            let mut judged = card(id, Kind::Post, 1);
            judged.activity.importance = importance;
            judged
        };
        let comment = |id: &str| {
            done(
                id,
                "any",
                Done::Comment {
                    text: "Well said!".to_string(),
                },
            )
        };
        let like = Done::Reaction {
            reaction: Reaction::Like,
        };
        // High, commented on, the lead liked the comment.
        let answered = ActivityCard {
            engagements: vec![comment("c1")],
            responses: vec![answer("c1", Answer::Reaction { reaction: None }, true)],
            ..judged("a", Some(Importance::High))
        };
        // High, commented on, only someone else liked the comment.
        let unanswered = ActivityCard {
            engagements: vec![comment("c2")],
            responses: vec![answer("c2", Answer::Reaction { reaction: None }, false)],
            ..judged("b", Some(Importance::High))
        };
        // High, liked and commented on: the comment is the most the user did.
        let both = ActivityCard {
            engagements: vec![done("r3", "c", like.clone()), comment("c3")],
            ..judged("c", Some(Importance::High))
        };
        // Medium, liked.
        let liked = ActivityCard {
            engagements: vec![done("r4", "d", like.clone())],
            ..judged("d", Some(Importance::Medium))
        };
        // Not judged, liked then the like taken back: nothing.
        let taken_back = ActivityCard {
            engagements: vec![Engagement {
                undone_at: Some(1_500),
                ..done("r5", "e", like)
            }],
            ..judged("e", None)
        };
        let cards = [
            answered,
            unanswered,
            both,
            liked,
            taken_back,
            judged("f", None),
        ];

        let ways: Vec<(Level, Move, Option<Outcome>, u32)> = paths(&cards)
            .into_iter()
            .map(|path| (path.level, path.you, path.they, path.activities))
            .collect();

        assert_eq!(
            ways,
            [
                (Level::High, Move::Commented, Some(Outcome::Answered), 1),
                (Level::High, Move::Commented, Some(Outcome::Unanswered), 2),
                (Level::Medium, Move::Reacted, None, 1),
                (Level::Unjudged, Move::Nothing, None, 2),
            ]
        );
    }

    #[test]
    fn draws_a_year_of_posts_and_comments_by_local_day() {
        let cards = [
            card("p1", Kind::Post, at(2026, 10, 12)),
            card("c1", Kind::Comment, at(2026, 10, 12)),
            // A reaction is not activity of the lead's own.
            card("r1", Kind::Reaction, at(2026, 10, 12)),
            card("p2", Kind::Post, at(2026, 10, 20)),
            // Before the calendar's first day, Sunday Oct 19, 2025.
            card("old", Kind::Post, at(2025, 10, 18)),
        ];

        let drawn = calendar(&cards, date(2026, 10, 21), &zone());

        assert_eq!(drawn.first, "2025-10-19");
        assert_eq!(drawn.today, "2026-10-21");
        assert_eq!(
            drawn.days,
            [
                Day {
                    date: "2026-10-12".to_string(),
                    posts: 1,
                    comments: 1,
                },
                Day {
                    date: "2026-10-20".to_string(),
                    posts: 1,
                    comments: 0,
                },
            ]
        );
    }

    #[test]
    fn shares_the_posts_and_comments_by_importance() {
        let judged = |id: &str, importance: Option<Importance>| {
            let mut judged = card(id, Kind::Post, 1);
            judged.activity.importance = importance;
            judged
        };
        let cards = [
            judged("a", Some(Importance::High)),
            judged("b", Some(Importance::High)),
            judged("c", Some(Importance::Low)),
            judged("d", None),
            card("r", Kind::Reaction, 1),
        ];

        assert_eq!(
            importance(&cards),
            Shares {
                high: 2,
                medium: 0,
                low: 1,
                unjudged: 1,
            }
        );
    }

    #[test]
    fn places_the_lead_in_the_order_with_its_times() {
        let ranked = [
            Ranked {
                lead_id: "omar".to_string(),
                tier: Tier::Fresh,
                band: Band::Other,
            },
            Ranked {
                lead_id: "jane".to_string(),
                tier: Tier::Active,
                band: Band::High,
            },
        ];
        let candidate = Candidate {
            lead_id: "jane".to_string(),
            checked_at: Some(5),
            posted_at: Some(3),
            ..Candidate::default()
        };

        assert_eq!(
            standing("jane", &ranked, Some(&candidate)),
            Some(Standing {
                tier: Tier::Active,
                band: Band::High,
                place: 2,
                of: 2,
                checked_at: Some(5),
                posted_at: Some(3),
            })
        );
        assert_eq!(standing("sara", &ranked, None), None, "off the list");
    }

    #[test]
    fn keeps_the_latest_activities_and_counts_the_older_ones() {
        let cards: Vec<ActivityCard> = (0..TIMELINE + 3)
            .map(|n| card(&format!("p{n}"), Kind::Post, 1))
            .collect();
        let lead = Lead {
            id: "jane".to_string(),
            linkedin_url: "https://www.linkedin.com/in/jane".to_string(),
            name: None,
            picture_url: None,
            headline: None,
            location: None,
            created_at: 1,
            removed_at: None,
        };
        let charges = [
            Charge {
                lead_id: "jane".to_string(),
                at: 1,
                usd: 0.25,
            },
            Charge {
                lead_id: "jane".to_string(),
                at: 2,
                usd: 0.5,
            },
        ];
        let facts = Facts {
            ranked: &[],
            candidate: None,
            charges: &charges,
        };

        let drawn = profile(lead, cards, &facts, date(2026, 10, 21), &zone());

        assert_eq!((drawn.timeline.len(), drawn.older), (TIMELINE, 3));
        assert_eq!(
            drawn.timeline.first().map(|card| card.activity.id.as_str()),
            Some("p0")
        );
        assert_eq!(drawn.summary.posts, 53, "counted over every activity");
        assert_eq!(
            drawn.cost,
            Cost {
                usd: 0.75,
                checks: 2
            }
        );
    }
}
