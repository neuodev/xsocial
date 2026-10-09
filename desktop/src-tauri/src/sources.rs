//! The three sources of a lead's activity, each a HarvestAPI actor on Apify that needs no
//! LinkedIn account: what to send each actor, and how to read what it returns.
//!
//! - posts:     https://apify.com/harvestapi/linkedin-profile-posts
//! - comments:  https://apify.com/harvestapi/linkedin-profile-comments
//! - reactions: https://apify.com/harvestapi/linkedin-profile-reactions
//!
//! Each bills per item (about $2 per 1,000), so each is capped by [`max_items`].

use chrono::{DateTime, SecondsFormat};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::models::activities::{Found, Kind, Target};
use crate::models::leads::canonical_url;
use crate::models::scrapes::Source;

/// How far back a run looks: the last 72 hours.
pub const WINDOW_MS: i64 = 72 * 60 * 60 * 1000;

/// One item an actor returned, read as an activity, and the lead's name if the item gives it.
#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    pub activity: Found,
    pub lead_name: Option<String>,
}

/// What an item read as: an activity inside the window, one outside it, or something that is
/// not the shape we expect (an error item an actor pushed, or a format change), which is
/// skipped and counted rather than failing the scrape.
#[derive(Debug, Clone, PartialEq)]
pub enum Read {
    // Boxed: an Item is a few hundred bytes and the other variants none, so every Read would
    // otherwise be that big.
    Inside(Box<Item>),
    Outside,
    Unreadable,
}

/// The Apify actor that collects a source.
pub fn actor(source: Source) -> &'static str {
    match source {
        Source::Posts => "harvestapi/linkedin-profile-posts",
        Source::Comments => "harvestapi/linkedin-profile-comments",
        Source::Reactions => "harvestapi/linkedin-profile-reactions",
    }
}

/// The most items one scrape may return, which caps what it costs: at most 30 + 40 + 40
/// items, about $0.22, per lead per run, and usually far less, since most people do little in
/// three days. Someone more active than that in 72 hours has their oldest activity cut.
pub fn max_items(source: Source) -> u32 {
    match source {
        Source::Posts => 30,
        Source::Comments | Source::Reactions => 40,
    }
}

/// The actor's input for one lead's activity since `since` (milliseconds). Only the posts actor
/// can filter by date itself; the others return the latest first, and [`read`] drops what is
/// older.
pub fn input(source: Source, profile_url: &str, since: i64) -> Value {
    match source {
        Source::Posts => json!({
            "targetUrls": [profile_url],
            "maxPosts": max_items(source),
            "postedLimitDate": iso(since),
        }),
        Source::Comments | Source::Reactions => json!({
            "profiles": [profile_url],
            "maxItems": max_items(source),
        }),
    }
}

// "2026-10-07T08:00:00.000Z"
fn iso(ms: i64) -> String {
    DateTime::from_timestamp_millis(ms)
        .unwrap_or_default()
        .to_rfc3339_opts(SecondsFormat::Millis, true)
}

/// Reads one item a source's actor returned for the lead at `lead_url`, keeping it only if it
/// happened at or after `since`.
///
/// - A post is dated by when it was posted.
/// - A comment, by when it was written.
/// - A reaction has no date of its own, so it is dated by the post it was made on: a reaction
///   to a post from last month is left out even if it was made today. People mostly react to
///   what is fresh in their feed, so this keeps nearly all of them, and keeps old ones out of
///   the very first run.
///
/// Something without a date is kept: better shown once than missed.
pub fn read(source: Source, item: &Value, lead_url: &str, since: i64) -> Read {
    let raw = item.to_string();
    let parsed = match source {
        Source::Posts => post(item, lead_url, raw),
        Source::Comments => comment(item, raw),
        Source::Reactions => reaction(item, raw),
    };
    let Some((item, date)) = parsed else {
        return Read::Unreadable;
    };
    match date {
        Some(date) if date < since => Read::Outside,
        _ => Read::Inside(Box::new(item)),
    }
}

// The fields we read, as each actor names them; serde ignores the many others. `Option` for
// anything a sample showed as possibly null or absent.

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PostItem {
    id: String,
    linkedin_url: String,
    content: Option<String>,
    author: Option<Author>,
    posted_at: Option<PostedAt>,
}

/// The post a comment or reaction was made on. Only its link is needed: it is not stored as
/// an activity of its own, so it needs no id.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PostRef {
    linkedin_url: String,
    content: Option<String>,
    author: Option<Author>,
    posted_at: Option<PostedAt>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CommentItem {
    id: String,
    linkedin_url: String,
    commentary: Option<String>,
    created_at_timestamp: Option<i64>,
    actor: Option<Author>,
    post: PostRef,
}

#[derive(Deserialize)]
struct ReactionItem {
    id: String,
    post: PostRef,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Author {
    name: Option<String>,
    linkedin_url: Option<String>,
}

#[derive(Deserialize)]
struct PostedAt {
    timestamp: i64,
}

// Each reader returns the item and its date, or `None` when it is not the expected shape.

fn post(item: &Value, lead_url: &str, raw: String) -> Option<(Item, Option<i64>)> {
    let post = PostItem::deserialize(item).ok()?;
    let date = post.posted_at.as_ref().map(|posted| posted.timestamp);
    // A repost carries the original's author, so the author names the lead only when the
    // author's profile is the lead's.
    let lead_name = post
        .author
        .as_ref()
        .filter(|author| {
            author
                .linkedin_url
                .as_deref()
                .and_then(canonical_url)
                .as_deref()
                == Some(lead_url)
        })
        .and_then(|author| author.name.clone());
    let activity = Found {
        kind: Kind::Post,
        external_id: post.id,
        url: post.linkedin_url,
        text: post.content,
        occurred_at: date,
        target: None,
        raw,
    };
    Some((
        Item {
            activity,
            lead_name,
        },
        date,
    ))
}

fn comment(item: &Value, raw: String) -> Option<(Item, Option<i64>)> {
    let comment = CommentItem::deserialize(item).ok()?;
    let activity = Found {
        kind: Kind::Comment,
        external_id: comment.id,
        url: comment.linkedin_url,
        text: comment.commentary,
        occurred_at: comment.created_at_timestamp,
        target: Some(target(comment.post)),
        raw,
    };
    // The comments actor is asked for one profile, so whoever commented is the lead.
    let lead_name = comment.actor.and_then(|actor| actor.name);
    Some((
        Item {
            activity,
            lead_name,
        },
        comment.created_at_timestamp,
    ))
}

fn reaction(item: &Value, raw: String) -> Option<(Item, Option<i64>)> {
    let reaction = ReactionItem::deserialize(item).ok()?;
    let date = reaction
        .post
        .posted_at
        .as_ref()
        .map(|posted| posted.timestamp);
    let activity = Found {
        kind: Kind::Reaction,
        external_id: reaction.id,
        // The post's own link; the item's is a long feed URL with tracking parameters.
        url: reaction.post.linkedin_url.clone(),
        text: None,
        occurred_at: None,
        target: Some(target(reaction.post)),
        raw,
    };
    Some((
        Item {
            activity,
            lead_name: None,
        },
        date,
    ))
}

fn target(post: PostRef) -> Target {
    Target {
        url: post.linkedin_url,
        text: post.content,
        author: post.author.and_then(|author| author.name),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LEAD: &str = "https://www.linkedin.com/in/jane-doe";
    // 2025-07-09T21:53:51.291Z, the samples' post date.
    const POSTED: i64 = 1_752_098_031_291;

    fn read_inside(source: Source, item: &Value) -> Item {
        match read(source, item, LEAD, POSTED - 1) {
            Read::Inside(item) => *item,
            other => panic!("expected an activity inside the window, got {other:?}"),
        }
    }

    fn post_item(author_url: &str) -> Value {
        json!({
            "type": "post",
            "id": "7348743038074089472",
            "linkedinUrl": "https://www.linkedin.com/posts/jane-doe_hiring-activity-7348743038074089472",
            "content": "We're hiring!",
            "author": {
                "name": "Jane Doe",
                "linkedinUrl": author_url,
                "publicIdentifier": "jane-doe"
            },
            "postedAt": { "timestamp": POSTED, "date": "2025-07-09T21:53:51.291Z" },
            "engagement": { "likes": 3 }
        })
    }

    fn comment_item(created_at: i64) -> Value {
        json!({
            "id": "7349000000000000001",
            "linkedinUrl": "https://www.linkedin.com/feed/update/urn:li:activity:7348831781036400646?commentUrn=x",
            "commentary": "Congrats!",
            "createdAt": "2025-07-10T09:00:00.000Z",
            "createdAtTimestamp": created_at,
            "actor": { "id": "ACoAA", "name": "Jane Doe", "linkedinUrl": LEAD },
            "post": {
                "id": "7348831781036400646",
                "linkedinUrl": "https://www.linkedin.com/posts/aboutasha_phi-4",
                "content": "Today we're announcing Phi-4-mini-flash-reasoning",
                "author": { "name": "Asha Sharma", "linkedinUrl": "https://www.linkedin.com/in/aboutasha" },
                "postedAt": { "timestamp": POSTED }
            }
        })
    }

    // HarvestAPI's published reaction sample, trimmed.
    fn reaction_item(posted: i64) -> Value {
        json!({
            "id": "ACoAAAEkwwAB9KEc2TrQgOLEQ-vzRyZeCDyc6DQ_7348831781036400646_reaction",
            "action": "Satya Nadella likes this",
            "linkedinUrl": "https://www.linkedin.com/feed/update/urn:li:activity:7348831781036400646?updateEntityUrn=x",
            "postId": "7348831781036400646",
            "actor": { "id": "ACoAAAEkwwAB9KEc2TrQgOLEQ-vzRyZeCDyc6DQ" },
            "post": {
                "id": "7348831781036400646",
                "linkedinUrl": "https://www.linkedin.com/posts/aboutasha_today-were-announcing-phi-4-mini-flash-reasoning-activity-7348743038074089472-d-V7",
                "content": "Today we're announcing Phi-4-mini-flash-reasoning",
                "author": { "publicIdentifier": "aboutasha", "name": "Asha Sharma", "linkedinUrl": "https://www.linkedin.com/in/aboutasha?miniProfileUrn=x" },
                "postedAt": { "timestamp": posted, "date": "2025-07-09T21:53:51.291Z" }
            }
        })
    }

    #[test]
    fn asks_each_actor_for_one_profile() {
        assert_eq!(
            input(Source::Posts, LEAD, POSTED),
            json!({
                "targetUrls": [LEAD],
                "maxPosts": 30,
                "postedLimitDate": "2025-07-09T21:53:51.291Z",
            })
        );
        assert_eq!(
            input(Source::Reactions, LEAD, POSTED),
            json!({ "profiles": [LEAD], "maxItems": 40 })
        );
        assert_eq!(
            actor(Source::Comments),
            "harvestapi/linkedin-profile-comments"
        );
    }

    #[test]
    fn reads_a_post_and_names_the_lead_from_their_own_post() {
        let item = read_inside(
            Source::Posts,
            &post_item("https://www.linkedin.com/in/jane-doe?miniProfileUrn=x"),
        );

        assert_eq!(item.activity.kind, Kind::Post);
        assert_eq!(item.activity.external_id, "7348743038074089472");
        assert_eq!(item.activity.text.as_deref(), Some("We're hiring!"));
        assert_eq!(item.activity.occurred_at, Some(POSTED));
        assert_eq!(item.activity.target, None);
        assert_eq!(item.lead_name.as_deref(), Some("Jane Doe"));
        assert!(item.activity.raw.contains("\"engagement\""));
    }

    #[test]
    fn does_not_name_the_lead_after_the_author_of_a_repost() {
        let item = read_inside(
            Source::Posts,
            &post_item("https://www.linkedin.com/in/someone-else"),
        );

        assert_eq!(item.lead_name, None);
    }

    #[test]
    fn reads_a_comment_with_the_post_it_was_made_on() {
        let item = read_inside(Source::Comments, &comment_item(POSTED + 1));

        assert_eq!(item.activity.kind, Kind::Comment);
        assert_eq!(item.activity.text.as_deref(), Some("Congrats!"));
        assert_eq!(item.activity.occurred_at, Some(POSTED + 1));
        assert_eq!(item.lead_name.as_deref(), Some("Jane Doe"));
        let target = item.activity.target.unwrap();
        assert_eq!(target.url, "https://www.linkedin.com/posts/aboutasha_phi-4");
        assert_eq!(target.author.as_deref(), Some("Asha Sharma"));
    }

    #[test]
    fn reads_a_reaction_dated_by_its_post() {
        let item = read_inside(Source::Reactions, &reaction_item(POSTED));

        assert_eq!(item.activity.kind, Kind::Reaction);
        assert_eq!(item.activity.text, None);
        assert_eq!(item.activity.occurred_at, None);
        assert!(
            item.activity
                .url
                .starts_with("https://www.linkedin.com/posts/aboutasha_")
        );
        assert_eq!(
            item.activity.target.unwrap().author.as_deref(),
            Some("Asha Sharma")
        );
    }

    #[test]
    fn leaves_out_what_is_older_than_the_window() {
        let since = POSTED + 1;

        assert_eq!(
            read(Source::Posts, &post_item(LEAD), LEAD, since),
            Read::Outside
        );
        assert_eq!(
            read(Source::Comments, &comment_item(POSTED), LEAD, since),
            Read::Outside
        );
        assert_eq!(
            read(Source::Reactions, &reaction_item(POSTED), LEAD, since),
            Read::Outside
        );
    }

    #[test]
    fn keeps_what_has_no_date() {
        let mut item = post_item(LEAD);
        item.as_object_mut().unwrap().remove("postedAt");

        assert!(matches!(
            read(Source::Posts, &item, LEAD, POSTED + 1),
            Read::Inside(_)
        ));
    }

    #[test]
    fn skips_items_of_another_shape() {
        let error = json!({ "error": "Profile not found", "query": LEAD });

        for source in Source::ALL {
            assert_eq!(
                read(source, &error, LEAD, 0),
                Read::Unreadable,
                "{source:?}"
            );
        }
    }
}
