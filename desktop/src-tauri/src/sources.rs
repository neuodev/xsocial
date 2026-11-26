//! The three sources of a lead's activity, each a HarvestAPI actor on Apify that needs no
//! LinkedIn account: what to send each actor, and how to read what it returns.
//!
//! - posts:     https://apify.com/harvestapi/linkedin-profile-posts
//! - comments:  https://apify.com/harvestapi/linkedin-profile-comments
//! - reactions: https://apify.com/harvestapi/linkedin-profile-reactions
//!
//! A run asks an actor about one lead at a time ([`input`]), each actor run capped in items
//! ([`Plan::new`]) and in dollars ([`Price::most`]), so what checking a lead can cost is known
//! before it starts. Each actor bills per event, each its own way ([`price`]): a lead who posted
//! nothing new still costs $0.00105 to the posts actor, nothing to the comments actor.

use chrono::{DateTime, SecondsFormat};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::models::activities::{Engagement, Found, Kind, ReactionCount, Target};
use crate::models::engagements::Reaction;
use crate::models::leads::canonical_url;
use crate::models::scrapes::Source;
use crate::priority;

const HOUR_MS: i64 = 60 * 60 * 1000;

/// The longest window that is not "wide": a day, which already covers the longest gap between
/// the two daily runs (1pm to 8am, 19 hours), and is the comments actor's narrowest date filter.
pub const RECENT_MS: i64 = 24 * HOUR_MS;

/// How far back a check looks for a lead known neither by a check nor by a post.
pub const CATCH_UP_MS: i64 = 72 * HOUR_MS;

/// How far before the last successful scrape a window starts, so an activity posted while that
/// scrape was running is not missed.
const OVERLAP_MS: i64 = HOUR_MS;

/// What one of HarvestAPI's actors charges, in US dollars, per event, as Apify's pricing for it
/// says (an Apify run's `pricingInfo` and `chargedEventCounts`): each actor run started, each
/// item returned, and a run that returned none.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Price {
    pub start_usd: f64,
    pub item_usd: f64,
    pub empty_usd: f64,
}

/// The posts actor: `apify-actor-start` $0.00005, `post` $0.002, `no-result` $0.001.
pub const POSTS_PRICE: Price = Price {
    start_usd: 0.000_05,
    item_usd: 0.002,
    empty_usd: 0.001,
};

/// The comments and reactions actors: `apify-default-dataset-item` $0.002, nothing else, so a
/// run that returned nothing is free.
pub const DATASET_ITEM_PRICE: Price = Price {
    start_usd: 0.0,
    item_usd: 0.002,
    empty_usd: 0.0,
};

/// What `source`'s actor ([`actor`]) charges.
pub fn price(source: Source) -> Price {
    match source {
        Source::Posts => POSTS_PRICE,
        Source::Comments | Source::Reactions => DATASET_ITEM_PRICE,
    }
}

impl Price {
    /// The most a run asking for at most `max_items` can be charged: its start, and either that
    /// many items or, with none, what a run with none costs. The cap a scrape's actor run is
    /// given, and what a run sets aside from its budget for it.
    ///
    /// | price    | max items | most charged                      |
    /// | -------- | --------- | --------------------------------- |
    /// | posts    | 1         | $0.00005 + 1 × $0.002 = $0.00205  |
    /// | posts    | 15        | $0.00005 + 15 × $0.002 = $0.03005 |
    /// | posts    | 0         | $0.00005 + $0.001 = $0.00105      |
    /// | comments | 15        | 15 × $0.002 = $0.03               |
    pub fn most(self, max_items: u32) -> f64 {
        self.start_usd + (f64::from(max_items) * self.item_usd).max(self.empty_usd)
    }

    /// What a finished run was charged, from the `items` it returned: priced as the most a run
    /// asking for exactly that many can be. Apify's own figure (`said`, the run's
    /// `usageTotalUsd`) is taken only when higher: read as the run ends, it has counted the start
    /// but not yet the items, which Apify adds a few seconds later, so it reads $0.00005 for a
    /// posts run billed $0.00205.
    ///
    /// A posts run that returned nothing is sometimes billed its start alone; it counts here at
    /// $0.00105, $0.001 over, the safe side for the run's budget.
    ///
    /// | price    | items | said     | charged                          |
    /// | -------- | ----- | -------- | -------------------------------- |
    /// | posts    | 1     | $0.00005 | $0.00005 + 1 × $0.002 = $0.00205 |
    /// | posts    | 3     | none     | $0.00005 + 3 × $0.002 = $0.00605 |
    /// | posts    | 0     | $0       | $0.00005 + $0.001 = $0.00105     |
    /// | posts    | 1     | $0.004   | $0.004, Apify's, as it is higher |
    /// | comments | 0     | none     | $0                               |
    pub fn charged(self, items: usize, said: Option<f64>) -> f64 {
        let priced = self.most(u32::try_from(items).unwrap_or(u32::MAX));
        said.map_or(priced, |said| said.max(priced))
    }
}

/// The period one scrape collects.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Window {
    /// Its start, in milliseconds; it ends now.
    pub since: i64,
    /// Longer than a day (a lead not checked for a while), so the scrape may return more and
    /// gets the larger item caps.
    pub wide: bool,
}

/// What a scrape asks an actor for about one lead.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ask {
    /// The lead's latest post of the last [`priority::DORMANT_MS`] (60 days): a fresh lead's
    /// first check, which tells whether and when it posts (src/priority.rs). An older post would
    /// only make it dormant, which finding none does too, for $0.001 less, and would be proposed
    /// for engagement however stale.
    Latest,
    /// What the lead did in the window.
    Since(Window),
}

impl Ask {
    /// The earliest an item asked for was posted, in milliseconds, `now` being now: what the
    /// posts actor is told, and what is kept of what any actor returns.
    ///
    /// | ask                    | since                          |
    /// | ---------------------- | ------------------------------ |
    /// | latest, on Oct 21      | Aug 22, 60 days before         |
    /// | since Oct 20 at 7:00   | Oct 20 at 7:00                 |
    pub fn since(self, now: i64) -> i64 {
        match self {
            Ask::Latest => now - priority::DORMANT_MS,
            Ask::Since(window) => window.since,
        }
    }
}

/// The period to collect for a lead, from what is known of it: when it was last checked
/// successfully, else when its latest post Xsocial has was posted, else the last three days.
/// However long ago, so nothing a lead did between two checks is skipped.
///
/// It starts an hour before the last check, so each activity is billed about once however often
/// runs come (the 1pm run looks back 6 hours, not a whole day again):
///
/// | last check   | latest post | window                              |
/// | ------------ | ----------- | ----------------------------------- |
/// | 5 hours ago  | any         | the last 6 hours (from 1h before)   |
/// | 19 hours ago | any         | the last 20 hours                   |
/// | 30 hours ago | any         | the last 31 hours, wide             |
/// | 6 days ago   | any         | the last 6 days and an hour, wide   |
/// | never        | 4 days ago  | from that post on, wide             |
/// | never        | none        | the last 72 hours, wide             |
///
/// Only the posts actor takes an exact date; the comments actor gets the narrowest of "24h",
/// "week" and "month" that covers it ([`input`]), and [`read`] drops what is older than `since`.
pub fn window(checked_at: Option<i64>, posted_at: Option<i64>, now: i64) -> Window {
    let since = match (checked_at, posted_at) {
        (Some(checked), _) => checked - OVERLAP_MS,
        (None, Some(posted)) => posted,
        (None, None) => now - CATCH_UP_MS,
    };
    Window {
        since,
        wide: since < now - RECENT_MS,
    }
}

/// One item an actor returned, read as an activity, and the lead's name and profile picture if
/// the item gives them.
#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    pub activity: Found,
    pub lead_name: Option<String>,
    pub lead_picture: Option<String>,
    /// The lead's LinkedIn headline, which usually says what they do: "Chief AI Officer @ URCA".
    pub lead_headline: Option<String>,
}

/// What an item read as: an activity inside the window, one outside it, a comment the lead made
/// on their own post, or something that is not the shape we expect (an error item an actor
/// pushed, or a format change), which is skipped and counted rather than failing the scrape.
#[derive(Debug, Clone, PartialEq)]
pub enum Read {
    // Boxed: an Item is a few hundred bytes and the other variants none, so every Read would
    // otherwise be that big.
    Inside(Box<Item>),
    Outside,
    /// The lead replying under their own post: not wanted, as what matters is how they engage
    /// with other people's posts. The comments actor cannot leave these out (it takes only the
    /// profiles, a cap and an age), so they are returned, and billed, and dropped here.
    OwnPost,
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

/// The most items one scrape may return, so one very active lead cannot use up the run's budget
/// alone. The actors filter by date, so most leads return far fewer, and an inactive one none at
/// all; someone more active than the cap has their oldest activity in the window cut.
///
/// | ask             | posts | comments, reactions |
/// | --------------- | ----- | ------------------- |
/// | latest          | 1     | 1                   |
/// | up to a day     | 15    | 10                  |
/// | wide            | 30    | 25                  |
fn max_items(source: Source, ask: Ask) -> u32 {
    let Ask::Since(window) = ask else {
        return 1;
    };
    match (source, window.wide) {
        (Source::Posts, false) => 15,
        (Source::Posts, true) => 30,
        (Source::Comments | Source::Reactions, false) => 10,
        (Source::Comments | Source::Reactions, true) => 25,
    }
}

/// One scrape of a lead: a source, what to ask of it, at most how many items, and at most what
/// it can cost.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Plan {
    pub source: Source,
    pub ask: Ask,
    pub max_items: u32,
    pub most: f64,
}

impl Plan {
    /// A scrape of `source` for `ask`, at most [`max_items`] items, and at most `posts` of the
    /// lead's latest posts.
    ///
    /// | source   | ask         | posts | max items |
    /// | -------- | ----------- | ----- | --------- |
    /// | posts    | latest      | 2     | 1         |
    /// | posts    | up to a day | 2     | 2         |
    /// | posts    | wide        | 30    | 30        |
    /// | comments | up to a day | 2     | 10        |
    pub fn new(source: Source, ask: Ask, posts: u32) -> Self {
        let max_items = match source {
            Source::Posts => max_items(source, ask).min(posts),
            Source::Comments | Source::Reactions => max_items(source, ask),
        };
        Self {
            source,
            ask,
            max_items,
            most: price(source).most(max_items),
        }
    }
}

/// The actor's input for one lead's `profile`, as `plan` asks, `now` in milliseconds. The posts
/// actor takes the exact start ([`Ask::since`]); the comments actor only knows "24h", "week" and
/// "month", so it gets the narrowest that covers the window, and [`read`] drops the rest.
///
/// | source    | ask                 | date filter                                     |
/// | --------- | ------------------- | ----------------------------------------------- |
/// | posts     | latest, on Oct 21   | `postedLimitDate`: 60 days back, `maxPosts`: 1  |
/// | posts     | since               | `postedLimitDate`: "2026-10-11T07:00:00.000Z"   |
/// | comments  | since, up to a day  | `postedLimit`: "24h"                            |
/// | comments  | since, up to a week | `postedLimit`: "week"                           |
/// | comments  | since, longer       | `postedLimit`: "month"                          |
/// | comments  | latest              | `postedLimit`: "month", `maxItems`: 1           |
pub fn input(profile: &str, plan: &Plan, now: i64) -> Value {
    match plan.source {
        Source::Posts => json!({
            "targetUrls": [profile],
            "maxPosts": plan.max_items,
            "postedLimitDate": iso(plan.ask.since(now)),
        }),
        Source::Comments | Source::Reactions => json!({
            "profiles": [profile],
            "maxItems": plan.max_items,
            "postedLimit": posted_limit(plan.ask, now),
        }),
    }
}

// The comments actor's narrowest date filter that covers what is asked.
fn posted_limit(ask: Ask, now: i64) -> &'static str {
    let Ask::Since(window) = ask else {
        return "month";
    };
    let span = now - window.since;
    if span <= RECENT_MS {
        return "24h";
    }
    if span <= 7 * RECENT_MS {
        return "week";
    }
    "month"
}

/// The lead an item is for, as the canonical profile link (models::leads::canonical_url): the
/// profile the actor was asked about, which it echoes in the item's `query`. `None` when the item
/// does not say.
///
/// | source             | item's `query`                                                       |
/// | ------------------ | -------------------------------------------------------------------- |
/// | posts              | `{"targetUrl": "https://www.linkedin.com/in/jane-doe", "page": "1"}` |
/// | comments, reactions| `{"profile": "https://www.linkedin.com/in/jane-doe"}`                |
///
/// A repost is still the lead's, though its author is someone else: the query is the lead's.
pub fn profile(source: Source, item: &Value) -> Option<String> {
    let field = match source {
        Source::Posts => "targetUrl",
        Source::Comments | Source::Reactions => "profile",
    };
    let asked = item.get("query")?.get(field)?.as_str()?;
    canonical_url(asked)
}

/// A time as the actors take dates: "2026-10-07T08:00:00.000Z".
pub fn iso(ms: i64) -> String {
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
/// Something without a date is kept: better shown once than missed. A comment the lead wrote
/// under their own post is dropped whatever its date ([`Read::OwnPost`]).
pub fn read(source: Source, item: &Value, lead_url: &str, since: i64) -> Read {
    if matches!(source, Source::Comments) && on_own_post(item, lead_url) {
        return Read::OwnPost;
    }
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
    /// Who reposted it, on a repost; then the rest of the item (link, content, author) is the
    /// original post's.
    reposted_by: Option<Author>,
    /// "Mohamed Hatem reposted this", with the reposter's picture, on a repost.
    header: Option<Header>,
}

#[derive(Deserialize)]
struct Header {
    image: Option<Picture>,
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
    actor: Option<Author>,
    post: PostRef,
}

/// A person as the actors describe them. Their picture is `avatar` on a post's author and
/// `picture` on the actor of a comment or reaction.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Author {
    name: Option<String>,
    linkedin_url: Option<String>,
    avatar: Option<Picture>,
    picture: Option<Picture>,
    /// Their LinkedIn headline, as a post's author gives it: "Chief AI Officer @ URCA".
    info: Option<String>,
    /// The same headline, as a comment's or reaction's actor gives it.
    position: Option<String>,
}

impl Author {
    fn picture_url(&self) -> Option<String> {
        let picture = self.avatar.as_ref().or(self.picture.as_ref())?;
        Some(picture.url.clone())
    }

    /// Their headline, trimmed, from whichever field the actor gives it in; `None` when it gives
    /// none, or a blank one.
    ///
    /// | info                    | position      | headline                  |
    /// | ----------------------- | ------------- | ------------------------- |
    /// | " Chief AI Officer "    | none          | "Chief AI Officer"        |
    /// | none                    | "CTO"         | "CTO"                     |
    /// | "  "                    | none          | none                      |
    fn headline(&self) -> Option<String> {
        self.info
            .as_deref()
            .or(self.position.as_deref())
            .map(str::trim)
            .filter(|headline| !headline.is_empty())
            .map(str::to_string)
    }
}

#[derive(Deserialize)]
struct Picture {
    url: String,
}

#[derive(Deserialize)]
struct PostedAt {
    timestamp: i64,
}

// Each reader returns the item and its date, or `None` when it is not the expected shape.

fn post(item: &Value, lead_url: &str, raw: String) -> Option<(Item, Option<i64>)> {
    let mut post = PostItem::deserialize(item).ok()?;
    let counts = engagement(item);
    if let Some(reposter) = post.reposted_by.take() {
        let (mut read, date) = repost(post, reposter, lead_url, raw);
        read.activity.engagement = counts;
        return Some((read, date));
    }
    let date = post.posted_at.as_ref().map(|posted| posted.timestamp);
    // The author is the lead only when the author's profile is the lead's, which it always is
    // for a post of their own; the check is there in case an item comes in another shape.
    let lead = post
        .author
        .as_ref()
        .filter(|author| is_lead(author, lead_url));
    let lead_name = lead.and_then(|author| author.name.clone());
    let lead_picture = lead.and_then(Author::picture_url);
    let lead_headline = lead.and_then(Author::headline);
    let activity = Found {
        kind: Kind::Post,
        external_id: post.id,
        url: post.linkedin_url,
        text: post.content,
        occurred_at: date,
        target: None,
        engagement: counts,
        raw,
    };
    Some((
        Item {
            activity,
            lead_name,
            lead_picture,
            lead_headline,
        },
        date,
    ))
}

// A post the lead reposted: stored as their post, like a comment, with the original as its
// target (its link, text and author), and no text of its own. Its link is the repost on the
// lead's feed. The reposter's picture is the header's; their name is `repostedBy`'s.
//
// | item field           | stored as                                                   |
// | -------------------- | ----------------------------------------------------------- |
// | `id`                 | the repost's id, and its link `…/feed/update/urn:li:activity:<id>` |
// | `linkedinUrl`        | the target's link: the original post                        |
// | `content`, `author`  | the target's text and author                                |
// | `postedAt`           | when they reposted it (the actor gives the repost's time)   |
fn repost(post: PostItem, reposter: Author, lead_url: &str, raw: String) -> (Item, Option<i64>) {
    let date = post.posted_at.as_ref().map(|posted| posted.timestamp);
    let lead = is_lead(&reposter, lead_url);
    let lead_picture = post
        .header
        .and_then(|header| header.image)
        .map(|image| image.url)
        .filter(|_| lead);
    let original = PostRef {
        linkedin_url: post.linkedin_url,
        content: post.content,
        author: post.author,
        posted_at: None,
    };
    let activity = Found {
        kind: Kind::Post,
        url: format!(
            "https://www.linkedin.com/feed/update/urn:li:activity:{}",
            post.id
        ),
        external_id: post.id,
        text: None,
        occurred_at: date,
        target: Some(target(original)),
        // The original post's counts, which `post` reads from the whole item.
        engagement: None,
        raw,
    };
    let item = Item {
        activity,
        lead_headline: reposter.headline().filter(|_| lead),
        lead_name: reposter.name.filter(|_| lead),
        lead_picture,
    };
    (item, date)
}

// Whether `person` is the lead, by their profile's link.
fn is_lead(person: &Author, lead_url: &str) -> bool {
    person
        .linkedin_url
        .as_deref()
        .and_then(canonical_url)
        .as_deref()
        == Some(lead_url)
}

/// Whether a comment item was written under one of the lead's own posts: its post's author is
/// the lead, by profile link, whatever tracking the actor adds to it.
///
/// | `post.author.linkedinUrl`                                   | lead          | own post |
/// | ----------------------------------------------------------- | ------------- | -------- |
/// | `…/in/jane-doe?miniProfileUrn=urn%3Ali%3A…`                 | `…/in/jane-doe` | yes    |
/// | `…/in/mahmoud-soliman`                                      | `…/in/jane-doe` | no     |
/// | `…/company/oxigen-ai/posts` (a company's post)              | `…/in/jane-doe` | no     |
/// | none (the item does not say)                                | any           | no: kept |
fn on_own_post(item: &Value, lead_url: &str) -> bool {
    PostRef::deserialize(&item["post"])
        .ok()
        .and_then(|post| post.author)
        .is_some_and(|author| is_lead(&author, lead_url))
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
        engagement: None,
        raw,
    };
    // The comments actor lists the comments of the profile in the item's query, so whoever
    // commented is the lead.
    let lead_picture = comment.actor.as_ref().and_then(Author::picture_url);
    let lead_headline = comment.actor.as_ref().and_then(Author::headline);
    let lead_name = comment.actor.and_then(|actor| actor.name);
    Some((
        Item {
            activity,
            lead_name,
            lead_picture,
            lead_headline,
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
    // Likewise, whoever reacted is the lead. The actor gives their picture but not their name.
    let lead_picture = reaction.actor.as_ref().and_then(Author::picture_url);
    let lead_headline = reaction.actor.as_ref().and_then(Author::headline);
    let activity = Found {
        kind: Kind::Reaction,
        external_id: reaction.id,
        // The post's own link; the item's is a long feed URL with tracking parameters.
        url: reaction.post.linkedin_url.clone(),
        text: None,
        occurred_at: None,
        target: Some(target(reaction.post)),
        engagement: None,
        raw,
    };
    Some((
        Item {
            activity,
            lead_name: None,
            lead_picture,
            lead_headline,
        },
        date,
    ))
}

fn target(post: PostRef) -> Target {
    let author = post.author.as_ref();
    Target {
        url: post.linkedin_url,
        text: post.content,
        author_picture: author.and_then(Author::picture_url),
        author_url: author
            .and_then(|author| author.linkedin_url.as_deref())
            .and_then(page_link),
        author: post.author.and_then(|author| author.name),
    }
}

/// A LinkedIn page's link without its query and fragment, which only track where it was found;
/// `None` for anything that is not a link.
///
/// | link                                                         | result                                 |
/// | ------------------------------------------------------------ | -------------------------------------- |
/// | `https://www.linkedin.com/in/jane?miniProfileUrn=urn%3Ax`    | `https://www.linkedin.com/in/jane`     |
/// | `https://www.linkedin.com/company/acme/`                     | as it is                               |
/// | `not a link`                                                 | `None`                                 |
pub fn page_link(link: &str) -> Option<String> {
    let mut url = url::Url::parse(link).ok()?;
    url.set_query(None);
    url.set_fragment(None);
    Some(url.to_string())
}

/// A post item's `engagement`, as the posts actor gives it with every post:
///
/// ```json
/// { "likes": 9, "comments": 2, "shares": 1,
///   "reactions": [{ "type": "LIKE", "count": 8 }, { "type": "APPRECIATION", "count": 1 }] }
/// ```
///
/// read into the counts, the reactions by kind the most given first, named as the app names
/// them. LinkedIn's names for them:
///
/// | LinkedIn        | app          |
/// | --------------- | ------------ |
/// | `LIKE`          | `like`       |
/// | `PRAISE`        | `celebrate`  |
/// | `APPRECIATION`  | `support`    |
/// | `EMPATHY`       | `love`       |
/// | `INTEREST`      | `insightful` |
/// | `ENTERTAINMENT` | `funny`      |
///
/// A kind LinkedIn adds later is left out of the list (still counted in `likes`). `None` when
/// the item has no `engagement` or it is not this shape (a count missing, negative or not a
/// whole number): read apart from the rest of the item, so a format change loses the counts,
/// never the post. On a repost, they are the original post's.
fn engagement(item: &Value) -> Option<Engagement> {
    let counts = Counts::deserialize(item.get("engagement")?).ok()?;
    let kinds = counts.reactions.into_iter().filter_map(|count| {
        Some(ReactionCount {
            reaction: linkedin_reaction(&count.kind)?,
            count: i64::from(count.count),
        })
    });
    Some(Engagement {
        reactions: i64::from(counts.likes),
        comments: i64::from(counts.comments),
        shares: i64::from(counts.shares),
        kinds: Engagement::rank_kinds(kinds),
    })
}

// `u32`, so a negative count or a fraction fails the read rather than reaching the table.
#[derive(Deserialize)]
struct Counts {
    likes: u32,
    comments: u32,
    shares: u32,
    #[serde(default)]
    reactions: Vec<KindCount>,
}

#[derive(Deserialize)]
struct KindCount {
    #[serde(rename = "type")]
    kind: String,
    count: u32,
}

// LinkedIn's name for a reaction, as the app names it (see the table on [`engagement`]).
fn linkedin_reaction(name: &str) -> Option<Reaction> {
    match name {
        "LIKE" => Some(Reaction::Like),
        "PRAISE" => Some(Reaction::Celebrate),
        "APPRECIATION" => Some(Reaction::Support),
        "EMPATHY" => Some(Reaction::Love),
        "INTEREST" => Some(Reaction::Insightful),
        "ENTERTAINMENT" => Some(Reaction::Funny),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_posts_engagement_most_given_reaction_first() {
        let item = json!({ "engagement": {
            "id": "7", "likes": 12, "comments": 2, "shares": 1, "reactions": [
                { "type": "LIKE", "count": 3 }, { "type": "EMPATHY", "count": 8 },
                { "type": "SOMETHING_NEW", "count": 1 }, { "type": "PRAISE", "count": 0 }
            ]
        } });

        let read = engagement(&item).unwrap();

        assert_eq!((read.reactions, read.comments, read.shares), (12, 2, 1));
        let kinds: Vec<(Reaction, i64)> = read
            .kinds
            .iter()
            .map(|count| (count.reaction, count.count))
            .collect();
        assert_eq!(kinds, [(Reaction::Love, 8), (Reaction::Like, 3)]);
    }

    #[test]
    fn loses_only_the_counts_when_they_are_not_the_expected_shape() {
        let mut item = post_item(LEAD);
        item["engagement"] = json!({ "likes": -1, "comments": 0, "shares": 0 });

        let post = read_inside(Source::Posts, &item);

        assert_eq!(post.activity.engagement, None);
        assert_eq!(engagement(&json!({ "id": "7" })), None);
    }

    const LEAD: &str = "https://www.linkedin.com/in/jane-doe";
    // 2025-07-09T21:53:51.291Z, the samples' post date.
    const POSTED: i64 = 1_752_098_031_291;
    const PICTURE: &str = "https://media.licdn.com/dms/image/v2/jane/profile-displayphoto";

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
                "publicIdentifier": "jane-doe",
                "avatar": { "url": PICTURE, "width": 800, "height": 800 }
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
            "actor": { "id": "ACoAA", "name": "Jane Doe", "linkedinUrl": LEAD, "picture": { "url": PICTURE } },
            "post": {
                "id": "7348831781036400646",
                "linkedinUrl": "https://www.linkedin.com/posts/aboutasha_phi-4",
                "content": "Today we're announcing Phi-4-mini-flash-reasoning",
                "author": { "name": "Asha Sharma", "linkedinUrl": "https://www.linkedin.com/in/aboutasha", "avatar": { "url": "https://media.licdn.com/asha" } },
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
            "actor": { "id": "ACoAAAEkwwAB9KEc2TrQgOLEQ-vzRyZeCDyc6DQ", "picture": { "url": PICTURE } },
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
    fn looks_back_to_the_last_check_however_long_ago() {
        let now = 1_000 * HOUR_MS;
        let ago = |hours: i64| now - hours * HOUR_MS;
        let window_since = |checked, posted| window(checked, posted, now);

        assert_eq!(
            window_since(Some(ago(5)), None),
            Window {
                since: ago(6),
                wide: false
            }
        );
        assert_eq!(
            window_since(Some(ago(19)), Some(ago(100))),
            Window {
                since: ago(20),
                wide: false
            }
        );
        assert_eq!(
            window_since(Some(ago(30)), None),
            Window {
                since: ago(31),
                wide: true
            }
        );
        // Six days off: all six days, not the last three.
        assert_eq!(
            window_since(Some(ago(6 * 24)), None),
            Window {
                since: ago(6 * 24 + 1),
                wide: true
            }
        );
        // Never checked, but a post of theirs is known: from that post on.
        assert_eq!(
            window_since(None, Some(ago(4 * 24))),
            Window {
                since: ago(4 * 24),
                wide: true
            }
        );
        assert_eq!(
            window_since(None, None),
            Window {
                since: ago(72),
                wide: true
            }
        );
    }

    #[test]
    fn caps_what_a_scrape_can_be_charged() {
        let close = |a: f64, b: f64| (a - b).abs() < 1e-9;

        assert!(close(POSTS_PRICE.most(1), 0.002_05));
        assert!(close(POSTS_PRICE.most(15), 0.030_05));
        assert!(close(POSTS_PRICE.most(0), 0.001_05));
        assert!(close(price(Source::Comments).most(15), 0.03));
        assert!(close(price(Source::Reactions).most(0), 0.0));
    }

    #[test]
    fn prices_a_scrape_from_what_it_returned_not_apifys_early_figure() {
        let close = |a: f64, b: f64| (a - b).abs() < 1e-9;

        // As the run of Oct 21: one post, and Apify said only the start, or nothing yet.
        assert!(close(POSTS_PRICE.charged(1, Some(0.000_05)), 0.002_05));
        assert!(close(POSTS_PRICE.charged(1, Some(0.0)), 0.002_05));
        assert!(close(POSTS_PRICE.charged(3, None), 0.006_05));
        assert!(close(POSTS_PRICE.charged(0, Some(0.0)), 0.001_05));
        // Apify's own figure when it has counted more.
        assert!(close(POSTS_PRICE.charged(1, Some(0.004)), 0.004));
        // Comments: each one, nothing for none.
        assert!(close(DATASET_ITEM_PRICE.charged(20, Some(0.0)), 0.04));
        assert!(close(DATASET_ITEM_PRICE.charged(0, None), 0.0));
    }

    #[test]
    fn asks_each_actor_about_one_lead() {
        let now = POSTED + 40 * 24 * HOUR_MS;
        let since = |days: i64, wide| {
            Ask::Since(Window {
                since: now - days * 24 * HOUR_MS,
                wide,
            })
        };
        // Each source's input, at the most posts per lead that may be set: 30.
        let asked = |source, ask| input(LEAD, &Plan::new(source, ask, 30), now);
        assert_eq!(
            asked(
                Source::Posts,
                Ask::Since(Window {
                    since: POSTED,
                    wide: true
                })
            ),
            json!({
                "targetUrls": [LEAD],
                "maxPosts": 30,
                "postedLimitDate": "2025-07-09T21:53:51.291Z",
            })
        );
        assert_eq!(asked(Source::Posts, since(0, false))["maxPosts"], json!(15));
        assert_eq!(
            input(LEAD, &Plan::new(Source::Posts, since(0, false), 2), now)["maxPosts"],
            json!(2)
        );
        // A fresh lead: its latest post of the last 60 days, 20 days before POSTED here.
        assert_eq!(
            asked(Source::Posts, Ask::Latest),
            json!({
                "targetUrls": [LEAD],
                "maxPosts": 1,
                "postedLimitDate": "2025-06-19T21:53:51.291Z",
            })
        );
        assert_eq!(
            asked(Source::Comments, since(0, false)),
            json!({ "profiles": [LEAD], "maxItems": 10, "postedLimit": "24h" })
        );
        assert_eq!(
            asked(Source::Reactions, since(5, true)),
            json!({ "profiles": [LEAD], "maxItems": 25, "postedLimit": "week" })
        );
        assert_eq!(
            asked(Source::Comments, since(10, true))["postedLimit"],
            json!("month")
        );
        assert_eq!(
            actor(Source::Comments),
            "harvestapi/linkedin-profile-comments"
        );
    }

    // As the actors return them: the posts actor with paging details, the comments actor with
    // the profile alone, either in any form a link can take.
    #[test]
    fn knows_which_lead_an_item_is_for() {
        let post = json!({ "query": { "sortBy": "date", "page": "1",
            "targetUrl": "https://www.linkedin.com/in/Jane-Doe/" } });
        let comment = json!({ "query": { "profile": LEAD } });

        assert_eq!(profile(Source::Posts, &post).as_deref(), Some(LEAD));
        assert_eq!(profile(Source::Comments, &comment).as_deref(), Some(LEAD));
        assert_eq!(profile(Source::Posts, &comment), None);
        assert_eq!(profile(Source::Comments, &json!({ "id": "1" })), None);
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
        assert_eq!(item.lead_picture.as_deref(), Some(PICTURE));
        assert!(item.activity.raw.contains("\"engagement\""));
    }

    #[test]
    fn does_not_name_the_lead_after_someone_else() {
        let item = read_inside(
            Source::Posts,
            &post_item("https://www.linkedin.com/in/someone-else"),
        );

        assert_eq!(item.lead_name, None);
        assert_eq!(item.lead_picture, None);
    }

    // As the posts actor returned Mohamed Hatem's repost of Mahmoud Soliman's post, trimmed.
    #[test]
    fn reads_a_repost_as_the_leads_with_the_original_as_its_target() {
        let mut item = post_item("https://www.linkedin.com/in/asha?miniProfileUrn=x");
        item["id"] = json!("7514375607351136256");
        item["author"]["name"] = json!("Asha Sharma");
        item["repostedBy"] =
            json!({ "name": "Jane Doe", "linkedinUrl": format!("{LEAD}?miniProfileUrn=x") });
        item["header"] = json!({ "text": "Jane Doe reposted this", "image": { "url": "https://media.licdn.com/jane" } });

        let item = read_inside(Source::Posts, &item);

        assert_eq!(item.activity.kind, Kind::Post);
        assert_eq!(
            item.activity.url,
            "https://www.linkedin.com/feed/update/urn:li:activity:7514375607351136256"
        );
        assert_eq!(item.activity.text, None);
        assert_eq!(item.activity.occurred_at, Some(POSTED));
        assert_eq!(item.lead_name.as_deref(), Some("Jane Doe"));
        assert_eq!(
            item.lead_picture.as_deref(),
            Some("https://media.licdn.com/jane")
        );
        let target = item.activity.target.unwrap();
        assert_eq!(
            target.url,
            "https://www.linkedin.com/posts/jane-doe_hiring-activity-7348743038074089472"
        );
        assert_eq!(target.text.as_deref(), Some("We're hiring!"));
        assert_eq!(target.author.as_deref(), Some("Asha Sharma"));
        assert_eq!(target.author_picture.as_deref(), Some(PICTURE));
        assert_eq!(
            target.author_url.as_deref(),
            Some("https://www.linkedin.com/in/asha")
        );
    }

    #[test]
    fn reads_a_comment_with_the_post_it_was_made_on() {
        let item = read_inside(Source::Comments, &comment_item(POSTED + 1));

        assert_eq!(item.activity.kind, Kind::Comment);
        assert_eq!(item.activity.text.as_deref(), Some("Congrats!"));
        assert_eq!(item.activity.occurred_at, Some(POSTED + 1));
        assert_eq!(item.lead_name.as_deref(), Some("Jane Doe"));
        assert_eq!(item.lead_picture.as_deref(), Some(PICTURE));
        let target = item.activity.target.unwrap();
        assert_eq!(target.url, "https://www.linkedin.com/posts/aboutasha_phi-4");
        assert_eq!(target.author.as_deref(), Some("Asha Sharma"));
        assert_eq!(
            target.author_picture.as_deref(),
            Some("https://media.licdn.com/asha")
        );
        assert_eq!(
            target.author_url.as_deref(),
            Some("https://www.linkedin.com/in/aboutasha")
        );
    }

    #[test]
    fn reads_the_leads_headline_from_their_post_and_their_comment() {
        let mut post = post_item(LEAD);
        post["author"]["info"] = json!(" Chief AI Officer @ URCA ");
        let mut comment = comment_item(POSTED + 1);
        comment["actor"]["position"] = json!("CTO | Tech Lead");

        let from_post = read_inside(Source::Posts, &post);
        let from_comment = read_inside(Source::Comments, &comment);

        assert_eq!(
            from_post.lead_headline.as_deref(),
            Some("Chief AI Officer @ URCA")
        );
        assert_eq!(
            from_comment.lead_headline.as_deref(),
            Some("CTO | Tech Lead")
        );
        // Someone else's post says nothing of the lead.
        let mut theirs = post_item("https://www.linkedin.com/in/someone-else");
        theirs["author"]["info"] = json!("Recruiter");
        assert_eq!(read_inside(Source::Posts, &theirs).lead_headline, None);
    }

    #[test]
    fn drops_a_comment_the_lead_wrote_under_their_own_post() {
        let mut own = comment_item(POSTED + 1);
        // As the actor gives it: the lead's profile with tracking after it.
        own["post"]["author"]["linkedinUrl"] = json!(format!(
            "{LEAD}?miniProfileUrn=urn%3Ali%3Afsd_profile%3AACoAA"
        ));

        assert_eq!(read(Source::Comments, &own, LEAD, POSTED), Read::OwnPost);
        // Someone else's post, and a post that does not say whose it is, are kept.
        assert!(matches!(
            read(Source::Comments, &comment_item(POSTED + 1), LEAD, POSTED),
            Read::Inside(_)
        ));
        let mut unknown = comment_item(POSTED + 1);
        unknown["post"]["author"] = Value::Null;
        assert!(matches!(
            read(Source::Comments, &unknown, LEAD, POSTED),
            Read::Inside(_)
        ));
    }

    #[test]
    fn links_a_page_without_its_tracking() {
        assert_eq!(
            page_link("https://www.linkedin.com/in/jane?miniProfileUrn=urn%3Ax").as_deref(),
            Some("https://www.linkedin.com/in/jane")
        );
        assert_eq!(
            page_link("https://www.linkedin.com/company/acme/#about").as_deref(),
            Some("https://www.linkedin.com/company/acme/")
        );
        assert_eq!(page_link("not a link"), None);
    }

    #[test]
    fn reads_a_reaction_dated_by_its_post() {
        let item = read_inside(Source::Reactions, &reaction_item(POSTED));

        assert_eq!(item.activity.kind, Kind::Reaction);
        assert_eq!(item.activity.text, None);
        assert_eq!(item.activity.occurred_at, None);
        assert_eq!(item.lead_name, None);
        assert_eq!(item.lead_picture.as_deref(), Some(PICTURE));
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
