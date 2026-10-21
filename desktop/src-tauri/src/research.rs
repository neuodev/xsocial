//! Researching one LinkedIn profile for the Xsocial agent, when the user asks it to ("research
//! Jane Doe before I write to her"): the profile's details, its recent posts and its recent
//! comments, fetched through Apify on the user's account and handed to the agent. Nothing it
//! fetches is stored; only what it asked and cost is (models::researches), for the usage chart.
//!
//! Three actors, run at once, each only when asked:
//!
//! | part     | actor                                  | billed (HarvestAPI)        |
//! | -------- | -------------------------------------- | -------------------------- |
//! | details  | `harvestapi/linkedin-profile-scraper`  | $4 per 1,000 profiles      |
//! | posts    | `harvestapi/linkedin-profile-posts`    | about $2 per 1,000 posts   |
//! | comments | `harvestapi/linkedin-profile-comments` | about $2 per 1,000 comments |
//!
//! So a research of the details, 10 posts and 10 comments costs about $0.05. The posts and
//! comments are read as the monitor reads them (src/sources.rs); the details, which no other part
//! of the app reads, are passed on as Apify gives them, trimmed of what only costs tokens
//! ([`compact`]).
//!
//! What to ask each actor ([`jobs`]) and what to make of their answers ([`assemble`]) are pure,
//! and tested without a network; [`research`] runs them.

use std::time::Duration;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::apify::{Apify, Finished};
use crate::models::activities::{Engagement, Found, Target};
use crate::models::scrapes::Source;
use crate::sources::{self, Price, Read};

/// The actor that reads a profile's details, and the mode that skips the email search (which
/// costs more than twice as much).
const DETAILS_ACTOR: &str = "harvestapi/linkedin-profile-scraper";
const DETAILS_MODE: &str = "Profile details no email ($4 per 1k)";

/// What the details actor charges in that mode: `profile` $0.004 each, nothing else.
const DETAILS_PRICE: Price = Price {
    start_usd: 0.0,
    item_usd: 0.004,
    empty_usd: 0.0,
};

/// How long each actor run may take before Apify stops it: one profile takes well under a
/// minute, and the agent waits for the answer.
pub const RUN_TIMEOUT: Duration = Duration::from_secs(3 * 60);

/// The most posts, and comments, one research fetches. None are fetched unless asked for.
pub const MAX_ITEMS: u32 = 50;

/// The longest text kept of a post, a comment or a detail, in characters; a longer one is cut,
/// ending in "…".
const MAX_TEXT_CHARS: usize = 3_000;

const DAY_MS: i64 = 24 * 60 * 60 * 1000;

/// How far back to look for posts and comments.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Within {
    Day,
    Week,
    #[default]
    Month,
    /// As far back as the actors go, newest first, up to the number asked.
    Any,
}

impl Within {
    /// The earliest time kept, in milliseconds, from `now`; 0 for any time.
    ///
    /// | within | since           |
    /// | ------ | --------------- |
    /// | day    | now − 1 day     |
    /// | week   | now − 7 days    |
    /// | month  | now − 30 days   |
    /// | any    | 0               |
    fn since(self, now: i64) -> i64 {
        match self {
            Self::Day => now - DAY_MS,
            Self::Week => now - 7 * DAY_MS,
            Self::Month => now - 30 * DAY_MS,
            Self::Any => 0,
        }
    }

    /// The comments actor's age filter, which knows only these three; `None` for any time.
    fn posted_limit(self) -> Option<&'static str> {
        match self {
            Self::Day => Some("24h"),
            Self::Week => Some("week"),
            Self::Month => Some("month"),
            Self::Any => None,
        }
    }
}

/// What to research.
#[derive(Debug, Clone, PartialEq)]
pub struct Plan {
    /// Canonical: "https://www.linkedin.com/in/jane-doe".
    pub profile_url: String,
    /// Whether to read the profile's details.
    pub details: bool,
    /// At most how many posts, and comments, to fetch, each at most [`MAX_ITEMS`]; 0 for none.
    pub posts: u32,
    pub comments: u32,
    pub within: Within,
}

/// One actor run of a research: which actor, its input, and the most items it may return (and
/// Apify bill).
#[derive(Debug, Clone, PartialEq)]
pub struct Job {
    pub actor: &'static str,
    pub input: Value,
    pub max_items: u32,
}

/// The runs a research makes, each only when asked.
#[derive(Debug, Clone, PartialEq)]
pub struct Jobs {
    pub details: Option<Job>,
    pub posts: Option<Job>,
    pub comments: Option<Job>,
}

/// What to ask each actor for a plan, at `now`.
///
/// For Jane Doe's details, 10 posts and no comments, within a week:
///
/// ```json
/// details: {"profileScraperMode": "Profile details no email ($4 per 1k)", "queries": ["…/in/jane-doe"]}
/// posts:   {"targetUrls": ["…/in/jane-doe"], "maxPosts": 10, "postedLimitDate": "2026-10-12T…Z"}
/// comments: none
/// ```
///
/// With `within` any, the posts carry no `postedLimitDate` and the comments no `postedLimit`.
pub fn jobs(plan: &Plan, now: i64) -> Jobs {
    let url = plan.profile_url.as_str();
    let details = plan.details.then(|| Job {
        actor: DETAILS_ACTOR,
        input: json!({ "profileScraperMode": DETAILS_MODE, "queries": [url] }),
        max_items: 1,
    });
    let posts = (plan.posts > 0).then(|| {
        let mut input = json!({ "targetUrls": [url], "maxPosts": plan.posts });
        if plan.within != Within::Any {
            input["postedLimitDate"] = json!(sources::iso(plan.within.since(now)));
        }
        Job {
            actor: sources::actor(Source::Posts),
            input,
            max_items: plan.posts,
        }
    });
    let comments = (plan.comments > 0).then(|| {
        let mut input = json!({ "profiles": [url], "maxItems": plan.comments });
        if let Some(limit) = plan.within.posted_limit() {
            input["postedLimit"] = json!(limit);
        }
        Job {
            actor: sources::actor(Source::Comments),
            input,
            max_items: plan.comments,
        }
    });
    Jobs {
        details,
        posts,
        comments,
    }
}

/// What a research found, for the agent.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Researched {
    pub profile_url: String,
    /// The profile's details as LinkedIn shows them (name, headline, about, location, experience,
    /// education, skills, languages, followers…), trimmed of pictures, internal ids and empty
    /// fields; `None` when not asked, or not found.
    pub details: Option<Value>,
    /// Their posts and reposts, newest first, within the time asked.
    pub posts: Vec<Written>,
    /// Their comments on other people's posts, newest first, within the time asked.
    pub comments: Vec<Written>,
    /// What could not be fetched, and why: "posts: the Apify account is out of credit (402)".
    pub failed: Vec<String>,
    /// The items Apify returned (and billed), and what it charged, in US dollars, each run priced
    /// from what it returned (sources::Price::charged); `None` when no run finished.
    pub returned: u32,
    pub cost_usd: Option<f64>,
}

/// A post or a comment they wrote.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Written {
    pub url: String,
    /// Its text, cut past 3,000 characters; `None` for a repost with nothing added.
    pub text: Option<String>,
    /// When they posted or commented, in milliseconds.
    pub at: Option<i64>,
    /// For a comment, the post it is on; for a repost, the original post.
    pub on: Option<OnPost>,
    /// A post's reactions, comments and reposts, as counted when fetched.
    pub engagement: Option<Engagement>,
}

/// The post a comment or a repost is about.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct OnPost {
    pub url: String,
    pub author: Option<String>,
    /// Its author's LinkedIn page.
    pub author_url: Option<String>,
    /// Its text, cut past 3,000 characters.
    pub text: Option<String>,
}

/// How one actor run ended: what it returned, or why it failed.
pub type Ran = Result<Finished, String>;

/// What the runs came to, for the profile at `profile_url`, keeping posts and comments made at
/// `since` or later. A run not made is `None`; one that failed is named in `failed`, and the
/// others are kept. A post or comment the monitor would skip (unreadable, or a reply under their
/// own post) is skipped here too.
///
/// Each finished run is priced by its actor from what it returned, not by what Apify said as it
/// ended, which lags behind: details found $0.004, 2 posts $0.00405, 20 comments $0.04.
pub fn assemble(
    profile_url: &str,
    since: i64,
    details: Option<Ran>,
    posts: Option<Ran>,
    comments: Option<Ran>,
) -> Researched {
    let runs = [
        ("details", &details, DETAILS_PRICE),
        ("posts", &posts, sources::price(Source::Posts)),
        ("comments", &comments, sources::price(Source::Comments)),
    ];
    let failed = runs
        .iter()
        .filter_map(|(part, ran, _)| match ran {
            Some(Err(error)) => Some(format!("{part}: {error}")),
            _ => None,
        })
        .collect();
    let finished: Vec<(&Finished, Price)> = runs
        .iter()
        .filter_map(|(_, ran, price)| Some((ran.as_ref()?.as_ref().ok()?, *price)))
        .collect();
    let returned = finished
        .iter()
        .map(|(run, _)| u32::try_from(run.items.len()).unwrap_or(u32::MAX))
        .sum();
    let cost_usd = (!finished.is_empty()).then(|| {
        finished
            .iter()
            .map(|(run, price)| price.charged(run.items.len(), run.cost_usd))
            .sum()
    });
    let read = |ran: &Option<Ran>, source: Source| -> Vec<Written> {
        let Some(Ok(run)) = ran else {
            return Vec::new();
        };
        run.items
            .iter()
            .filter_map(
                |item| match sources::read(source, item, profile_url, since) {
                    Read::Inside(item) => Some(written(item.activity)),
                    _ => None,
                },
            )
            .collect()
    };
    Researched {
        profile_url: profile_url.to_string(),
        details: details
            .as_ref()
            .and_then(|ran| ran.as_ref().ok())
            .and_then(|run| run.items.first().cloned())
            .and_then(compact),
        posts: read(&posts, Source::Posts),
        comments: read(&comments, Source::Comments),
        failed,
        returned,
        cost_usd,
    }
}

// A post or comment as the agent reads it.
fn written(found: Found) -> Written {
    Written {
        url: found.url,
        text: found.text.map(|text| cut(&text)),
        at: found.occurred_at,
        on: found.target.map(on_post),
        engagement: found.engagement,
    }
}

fn on_post(target: Target) -> OnPost {
    OnPost {
        url: target.url,
        author: target.author,
        author_url: target.author_url,
        text: target.text.map(|text| cut(&text)),
    }
}

/// A profile's details without what only costs tokens: pictures and logos, LinkedIn's internal
/// ids and URNs, the "people also viewed" list, the actor's own bookkeeping, and anything empty;
/// long texts cut. `None` when nothing is left.
///
/// | key or value                                              | kept?            |
/// | --------------------------------------------------------- | ---------------- |
/// | `firstName`, `headline`, `about`, `experience`, `skills`… | yes              |
/// | `linkedinUrl`, `publicIdentifier`                         | yes              |
/// | `id`, `companyId`, `entityUrn`                            | no: internal ids |
/// | `photo`, `profilePicture`, `logo`, `backgroundImage`      | no: pictures     |
/// | `moreProfiles`, `query`, `status`                         | no               |
/// | `null`, `""`, `[]`, `{}`                                  | no               |
pub fn compact(value: Value) -> Option<Value> {
    match value {
        Value::Null => None,
        Value::String(text) => {
            let text = text.trim();
            (!text.is_empty()).then(|| Value::String(cut(text)))
        }
        Value::Array(items) => {
            let kept: Vec<Value> = items.into_iter().filter_map(compact).collect();
            (!kept.is_empty()).then_some(Value::Array(kept))
        }
        Value::Object(fields) => {
            let kept: Map<String, Value> = fields
                .into_iter()
                .filter(|(key, _)| !dropped(key))
                .filter_map(|(key, value)| compact(value).map(|value| (key, value)))
                .collect();
            (!kept.is_empty()).then_some(Value::Object(kept))
        }
        other => Some(other),
    }
}

// Whether a profile's detail is left out (see `compact`).
fn dropped(key: &str) -> bool {
    let key = key.to_ascii_lowercase();
    let noise = ["moreprofiles", "query", "status"];
    let pictures = ["picture", "photo", "logo", "image"];
    noise.contains(&key.as_str())
        || pictures.iter().any(|word| key.contains(word))
        || key.contains("urn")
        || key == "id"
        || key.ends_with("id")
}

/// A text cut to [`MAX_TEXT_CHARS`] characters, ending in "…" when it was longer.
fn cut(text: &str) -> String {
    match text.char_indices().nth(MAX_TEXT_CHARS) {
        Some((end, _)) => format!("{}…", text.get(..end).unwrap_or_default()),
        None => text.to_string(),
    }
}

/// Researches a profile: runs the jobs at once on `apify`, and reads what they returned.
pub async fn research(apify: &Apify, plan: &Plan, now: i64) -> Researched {
    let jobs = jobs(plan, now);
    let run = |job: Option<Job>| async move {
        let job = job?;
        let ran = apify
            .run(job.actor, &job.input, job.max_items, None, |_| {})
            .await
            .map_err(|error| error.to_string());
        Some(ran)
    };
    // `join!` waits for all three together, so the research takes as long as the slowest.
    let (details, posts, comments) =
        tokio::join!(run(jobs.details), run(jobs.posts), run(jobs.comments));
    assemble(
        &plan.profile_url,
        plan.within.since(now),
        details,
        posts,
        comments,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const JANE: &str = "https://www.linkedin.com/in/jane-doe";
    // 2026-10-19T12:00:00Z
    const NOW: i64 = 1_792_411_200_000;

    fn plan() -> Plan {
        Plan {
            profile_url: JANE.to_string(),
            details: true,
            posts: 10,
            comments: 0,
            within: Within::Week,
        }
    }

    #[test]
    fn asks_each_actor_only_for_what_was_asked() {
        let jobs = jobs(&plan(), NOW);

        let details = jobs.details.unwrap();
        assert_eq!(details.actor, "harvestapi/linkedin-profile-scraper");
        assert_eq!(
            details.input,
            json!({ "profileScraperMode": "Profile details no email ($4 per 1k)", "queries": [JANE] })
        );
        assert_eq!(details.max_items, 1);
        let posts = jobs.posts.unwrap();
        assert_eq!(
            posts.input,
            json!({ "targetUrls": [JANE], "maxPosts": 10, "postedLimitDate": "2026-10-12T12:00:00.000Z" })
        );
        assert_eq!(jobs.comments, None);
    }

    #[test]
    fn asks_for_any_time_without_a_date_filter() {
        let any = Plan {
            details: false,
            posts: 5,
            comments: 5,
            within: Within::Any,
            ..plan()
        };

        let jobs = jobs(&any, NOW);

        assert_eq!(jobs.details, None);
        assert_eq!(
            jobs.posts.unwrap().input,
            json!({ "targetUrls": [JANE], "maxPosts": 5 })
        );
        assert_eq!(
            jobs.comments.unwrap().input,
            json!({ "profiles": [JANE], "maxItems": 5 })
        );
    }

    #[test]
    fn filters_comments_by_the_ages_the_actor_knows() {
        let month = Plan {
            comments: 3,
            within: Within::Month,
            ..plan()
        };

        let comments = jobs(&month, NOW).comments.unwrap();

        assert_eq!(comments.input["postedLimit"], json!("month"));
        assert_eq!(comments.max_items, 3);
    }

    #[test]
    fn trims_the_details_to_what_reads() {
        let item = json!({
            "id": "ACoAA…",
            "publicIdentifier": "jane-doe",
            "firstName": "Jane",
            "headline": "Founder at Acme",
            "about": "",
            "photo": "https://media.licdn.com/…",
            "location": { "linkedinText": "Paris", "countryCode": null },
            "experience": [
                { "position": "Founder", "companyName": "Acme", "companyId": "123",
                  "companyLogo": "https://…", "description": null },
            ],
            "skills": [],
            "moreProfiles": [{ "firstName": "John" }],
            "followerCount": 1200,
        });

        assert_eq!(
            compact(item),
            Some(json!({
                "publicIdentifier": "jane-doe",
                "firstName": "Jane",
                "headline": "Founder at Acme",
                "location": { "linkedinText": "Paris" },
                "experience": [{ "position": "Founder", "companyName": "Acme" }],
                "followerCount": 1200,
            }))
        );
        assert_eq!(compact(json!({ "id": "1", "photo": "x" })), None);
    }

    #[test]
    fn cuts_a_long_text() {
        let long = "x".repeat(MAX_TEXT_CHARS + 5);

        assert_eq!(cut(&long), format!("{}…", "x".repeat(MAX_TEXT_CHARS)));
        assert_eq!(cut("short"), "short");
    }

    // A post item as the posts actor returns it, trimmed.
    fn post_item(id: &str, timestamp: i64, text: &str) -> Value {
        json!({
            "id": id,
            "linkedinUrl": format!("https://www.linkedin.com/posts/{id}"),
            "content": text,
            "author": { "name": "Jane Doe", "linkedinUrl": JANE },
            "postedAt": { "timestamp": timestamp },
            "query": { "targetUrl": JANE },
        })
    }

    #[test]
    fn assembles_what_each_run_found_and_names_what_failed() {
        let since = NOW - 7 * DAY_MS;
        let details = Finished {
            items: vec![json!({ "firstName": "Jane", "photo": "x" })],
            cost_usd: Some(0.004),
        };
        let posts = Finished {
            items: vec![
                post_item("1", NOW - DAY_MS, "Raised our seed round."),
                // Older than the week asked: left out, though billed.
                post_item("2", NOW - 20 * DAY_MS, "Old news."),
            ],
            // Apify's figure as the run ends: its start alone, the two posts not counted yet.
            cost_usd: Some(0.000_05),
        };

        let found = assemble(
            JANE,
            since,
            Some(Ok(details)),
            Some(Ok(posts)),
            Some(Err("the Apify account is out of credit (402)".to_string())),
        );

        assert_eq!(found.details, Some(json!({ "firstName": "Jane" })));
        let texts: Vec<Option<&str>> = found
            .posts
            .iter()
            .map(|post| post.text.as_deref())
            .collect();
        assert_eq!(texts, [Some("Raised our seed round.")]);
        assert_eq!(found.posts[0].url, "https://www.linkedin.com/posts/1");
        assert!(found.comments.is_empty());
        assert_eq!(
            found.failed,
            ["comments: the Apify account is out of credit (402)"]
        );
        assert_eq!(found.returned, 3);
        // The details $0.004, the posts $0.00005 + 2 × $0.002.
        let cost = found.cost_usd.expect("a cost");
        assert!((cost - 0.008_05).abs() < 1e-9, "{cost}");
    }

    // Runs the real actors on a public profile, billed (a few cents) to the Apify account whose
    // token is in XSOCIAL_APIFY_TOKEN, so it is left out of `cargo test`. Run it after changing
    // an actor's input: `XSOCIAL_APIFY_TOKEN=apify_api_… cargo test research -- --ignored`.
    #[tokio::test]
    #[ignore = "runs Apify actors, billed to the account in XSOCIAL_APIFY_TOKEN"]
    async fn researches_a_real_profile() {
        let token = std::env::var("XSOCIAL_APIFY_TOKEN").expect("XSOCIAL_APIFY_TOKEN");
        let apify = Apify::with_timeout(token, RUN_TIMEOUT);
        let plan = Plan {
            profile_url: "https://www.linkedin.com/in/satyanadella".to_string(),
            details: true,
            posts: 2,
            comments: 2,
            within: Within::Any,
        };

        let found = research(&apify, &plan, crate::db::now()).await;

        assert!(found.failed.is_empty(), "{:?}", found.failed);
        let details = found.details.expect("the profile's details");
        assert!(details["firstName"].is_string(), "{details}");
        assert!(!found.posts.is_empty());
    }

    #[test]
    fn prices_a_run_apify_said_nothing_of() {
        let found = assemble(
            JANE,
            0,
            None,
            Some(Ok(Finished {
                items: Vec::new(),
                cost_usd: None,
            })),
            Some(Ok(Finished {
                items: Vec::new(),
                cost_usd: None,
            })),
        );

        // No posts: the start and the charge for none, $0.00105; no comments: free.
        let cost = found.cost_usd.expect("a cost");
        assert!((cost - 0.001_05).abs() < 1e-9, "{cost}");
        assert_eq!(found.returned, 0);
        assert!(found.failed.is_empty());
    }

    #[test]
    fn says_nothing_of_cost_when_no_run_finished() {
        let found = assemble(JANE, 0, None, Some(Err("timed out".to_string())), None);

        assert_eq!(found.cost_usd, None);
    }
}
