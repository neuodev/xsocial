//! Everything a lead did on LinkedIn that a scrape collected, deduplicated: each post, comment
//! and reaction is stored once, however many runs find it again.

use rusqlite::{OptionalExtension, Row, params};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::db::{Database, new_id, now};
use crate::media::{self, Media};
use crate::models::proposals::{Reaction, Status as ProposalStatus};
use crate::models::text_enum;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// They published or reposted it.
    Post,
    /// They commented on someone's post.
    Comment,
    /// They reacted to someone's post.
    Reaction,
}

text_enum!(Kind {
    Post => "post",
    Comment => "comment",
    Reaction => "reaction",
});

/// How much an activity matters to the user, as Claude judges it with its proposal from what the
/// user described for each level in Settings (src/engagement.rs). Declared from the most to the
/// least, the order the review lists them in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Importance {
    High,
    /// Also what fits neither high nor low.
    Medium,
    Low,
}

text_enum!(Importance {
    High => "high",
    Medium => "medium",
    Low => "low",
});

impl Importance {
    /// Every level, from the most to the least.
    pub const ALL: [Self; 3] = [Self::High, Self::Medium, Self::Low];
}

/// How many activities of a list are at each level of importance, the unranked ones with medium:
/// those waiting for the user's review ([`Activities::count_to_review_by_importance`]), or the
/// feed's ([`Activities::count_feed_by_importance`]). The counts of the Activity screen's
/// sub-tabs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
pub struct ImportanceCounts {
    pub high: i64,
    pub medium: i64,
    pub low: i64,
}

impl ImportanceCounts {
    /// Reads a row of three counts, high, medium and low, in that order.
    fn from_row(row: &Row) -> rusqlite::Result<Self> {
        Ok(Self {
            high: row.get(0)?,
            medium: row.get(1)?,
            low: row.get(2)?,
        })
    }

    /// Every level together: `{ high: 2, medium: 5, low: 1 }` → 8.
    pub fn total(&self) -> i64 {
        self.high + self.medium + self.low
    }
}

/// An activity as a scrape found it, before it is stored.
#[derive(Debug, Clone, PartialEq)]
pub struct Found {
    pub kind: Kind,
    /// LinkedIn's own ID for it: the dedup key, with the lead and the kind.
    pub external_id: String,
    pub url: String,
    /// The post's or the comment's text; `None` for a reaction.
    pub text: Option<String>,
    /// When the lead did it, in milliseconds; `None` for a reaction.
    pub occurred_at: Option<i64>,
    /// The post a comment or reaction was made on; `None` for the lead's own posts.
    pub target: Option<Target>,
    /// How a post is doing, as the item counted it; `None` for a comment or a reaction, and
    /// for a post whose item had no counts.
    pub engagement: Option<Engagement>,
    /// The Apify item as received, as JSON.
    pub raw: String,
}

/// The post a comment or reaction was made on.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Target {
    pub url: String,
    pub text: Option<String>,
    pub author: Option<String>,
    /// The author's profile picture; the link expires after a few weeks.
    pub author_picture: Option<String>,
    /// The author's LinkedIn page, a person's or a company's, without tracking parameters.
    pub author_url: Option<String>,
}

/// How a post is doing: its reactions in all (LinkedIn calls them likes), comments and reposts,
/// and its reactions by kind, the most given first, without the kinds nobody gave. For a
/// repost, the original post's. Stored in the activity's `*_count` columns.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct Engagement {
    pub reactions: i64,
    pub comments: i64,
    pub shares: i64,
    pub kinds: Vec<ReactionCount>,
}

/// How many gave the post one kind of reaction.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct ReactionCount {
    pub reaction: Reaction,
    pub count: i64,
}

/// Every kind of reaction, in the order their columns are written: `like_count`,
/// `celebrate_count`, and so on.
const REACTIONS: [Reaction; 6] = [
    Reaction::Like,
    Reaction::Celebrate,
    Reaction::Support,
    Reaction::Love,
    Reaction::Insightful,
    Reaction::Funny,
];

impl Engagement {
    /// The kinds of reactions, in any order, kept the most given first, the ones nobody gave
    /// dropped. E.g. like 3, love 8, celebrate 0 → love 8, like 3.
    pub fn kinds(counts: impl IntoIterator<Item = ReactionCount>) -> Vec<ReactionCount> {
        let mut kinds: Vec<ReactionCount> =
            counts.into_iter().filter(|kind| kind.count > 0).collect();
        kinds.sort_by_key(|kind| std::cmp::Reverse(kind.count));
        kinds
    }

    /// How many gave this kind of reaction; 0 when nobody did.
    fn count_of(&self, reaction: Reaction) -> i64 {
        self.kinds
            .iter()
            .filter(|kind| kind.reaction == reaction)
            .map(|kind| kind.count)
            .sum()
    }
}

/// A post's engagement and when it was counted: when the run that last found the post stored
/// it. The counts only change when a run finds the post again, so they say as much about how
/// long it had been up then as about how well it does.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Counted {
    #[serde(flatten)]
    pub engagement: Engagement,
    pub counted_at: i64,
}

/// The start of every query that reads activities as the feed shows them: each with its lead's
/// name, profile and picture, the id and status of the proposal answering it, if any (a LEFT
/// JOIN, so an activity without one still comes back, with a null id and status), and the names
/// of its tags as a JSON array, in the order the user added them (`["Job post", "Hiring"]`, or
/// `[]`). Each query adds its own `WHERE` and `ORDER BY`.
const SELECT_ACTIVITY: &str = "
    SELECT activities.*, leads.name AS lead_name, leads.linkedin_url AS lead_url,
        leads.picture_url AS lead_picture, proposals.id AS proposal_id,
        proposals.status AS proposal_status,
        (SELECT json_group_array(tags.name ORDER BY tags.created_at, tags.rowid)
         FROM activity_tags JOIN tags ON tags.id = activity_tags.tag_id
         WHERE activity_tags.activity_id = activities.id) AS tag_names
    FROM activities
    JOIN leads ON leads.id = activities.lead_id
    LEFT JOIN proposals ON proposals.activity_id = activities.id";

/// A post's share id, from the Apify item being inserted (`?14`, its raw JSON, and `?4`, its
/// kind), as migration 0043 reads it for the posts stored before: the number in its `shareUrn`.
/// LinkedIn's requests and pages name a post by it at times instead of its activity id
/// ([`Activities::with_linkedin_id`]).
///
/// | kind    | `shareUrn`                            | share_id                |
/// | ------- | ------------------------------------- | ----------------------- |
/// | post    | `"urn:li:ugcPost:7514314028903628801"` | `"7514314028903628801"` |
/// | post    | `"urn:li:share:7515701585461559296"`   | `"7515701585461559296"` |
/// | post    | none, or raw that is not JSON         | null                    |
/// | comment | anything                              | null                    |
const SHARE_ID: &str = "CASE WHEN ?4 = 'post' AND json_valid(?14) THEN CASE
         WHEN json_extract(?14, '$.shareUrn') LIKE 'urn:li:share:%'
             THEN substr(json_extract(?14, '$.shareUrn'), length('urn:li:share:') + 1)
         WHEN json_extract(?14, '$.shareUrn') LIKE 'urn:li:ugcPost:%'
             THEN substr(json_extract(?14, '$.shareUrn'), length('urn:li:ugcPost:') + 1)
     END END";

/// The post a post's reactions and comments go to, from the Apify item being inserted, as
/// migration 0044 reads it for the posts stored before: its `engagement.id`. LinkedIn's
/// requests name a post by it when the user reacts or comments ([`Activities::with_linkedin_id`]),
/// which for a repost is the original post's, not the repost's own id.
///
/// | kind    | item                                                   | thread_id               |
/// | ------- | ------------------------------------------------------ | ----------------------- |
/// | post    | a repost, id `7515742371234562048`, engagement.id `7511362482314268672` | `"7511362482314268672"` |
/// | post    | a post of their own, engagement.id its own id          | its own id              |
/// | post    | no `engagement`, or raw that is not JSON               | null                    |
/// | comment | anything                                               | null                    |
const THREAD_ID: &str = "CASE WHEN ?4 = 'post' AND json_valid(?14)
         THEN CAST(json_extract(?14, '$.engagement.id') AS TEXT) END";

/// Which activities are for the user to review, snoozed or not, as a condition on `activities`,
/// `leads` and `proposals`: not settled, of leads still on the list, their proposal written.
const UNSETTLED: &str = "activities.settled_at IS NULL AND leads.removed_at IS NULL
     AND proposals.status = 'written'";

/// The two lists the unsettled activities fall in, by their snooze at a moment: waiting in the
/// review, or snoozed until later.
///
/// | snoozed_until        | at 10:00 on Oct 22 |
/// | -------------------- | ------------------ |
/// | null                 | waiting            |
/// | Oct 22, 00:00        | waiting (woken)    |
/// | Oct 23, 00:00        | snoozed            |
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shelf {
    Waiting,
    Snoozed,
}

impl Shelf {
    /// The condition on `activities`, `leads` and `proposals` for this list, `now` being the SQL
    /// placeholder of the moment it is read at ("?4").
    fn condition(self, now: &str) -> String {
        let snooze = match self {
            Shelf::Waiting => {
                format!("(activities.snoozed_until IS NULL OR activities.snoozed_until <= {now})")
            }
            Shelf::Snoozed => format!("activities.snoozed_until > {now}"),
        };
        format!("{UNSETTLED} AND {snooze}")
    }
}

/// An activity's importance as the review files it: the one Claude judged, or medium for one not
/// ranked (no level described, or written before ranking), as what fits neither high nor low.
const IMPORTANCE: &str = "coalesce(activities.importance, 'medium')";

/// Which activities the feed shows, as a condition on `activities` and `leads` with a kind as
/// `?1` and the leads as `?2` ([`lead_ids_json`]), each null for every one: those of leads still
/// on the list ([`Activities::feed`], [`Activities::count_feed_by_importance`]).
const IN_FEED: &str = "leads.removed_at IS NULL
     AND (?1 IS NULL OR activities.kind = ?1)
     AND (?2 IS NULL OR activities.lead_id IN (SELECT value FROM json_each(?2)))";

/// An activity in the feed, with the lead who did it.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Activity {
    pub id: String,
    pub lead_id: String,
    pub lead_name: Option<String>,
    pub lead_url: String,
    /// The lead's profile picture, as the latest scrape found it.
    pub lead_picture: Option<String>,
    pub kind: Kind,
    pub url: String,
    pub text: Option<String>,
    pub occurred_at: Option<i64>,
    pub target: Option<Target>,
    /// What the post shows besides its text (photos, a video's cover, a document's pages, the
    /// card of a link or job), read from the stored Apify item (src/media.rs): the lead's own
    /// post's, or, for a comment or repost, the post it was on. Images whose links expired are
    /// left out.
    pub media: Media,
    /// What a post is about, in one or two Arabic sentences, written with its proposal
    /// (src/engagement.rs); `None` for a comment, and until the proposal is written.
    pub summary: Option<String>,
    /// How much it matters to the user, judged with its proposal; `None` until the proposal is
    /// written, and for one written before importance existed.
    pub importance: Option<Importance>,
    /// The names of the user's tags Claude attached to it with its proposal, in the order the
    /// user added them; empty when none fits, or until the proposal is written.
    pub tags: Vec<String>,
    /// How a post is doing, as last counted; `None` for a comment, and for a post whose item
    /// had no counts.
    pub engagement: Option<Counted>,
    /// When we first saw it.
    pub created_at: i64,
    /// When the user settled it, having engaged with it or chosen not to; `None` while it waits
    /// in their review.
    pub settled_at: Option<i64>,
    /// Until when the user snoozed it, in milliseconds: it is out of their review until then,
    /// and back after on its own. `None` for one never snoozed, or woken since.
    pub snoozed_until: Option<i64>,
    /// The proposal answering it, and where it stands; both `None` when it has none (a reaction,
    /// or an activity collected before proposals existed). The proposal itself is read on demand.
    pub proposal_id: Option<String>,
    pub proposal_status: Option<ProposalStatus>,
}

impl Activity {
    fn from_row(row: &Row) -> rusqlite::Result<Self> {
        let target_url: Option<String> = row.get("target_url")?;
        let target = match target_url {
            Some(url) => Some(Target {
                url,
                text: row.get("target_text")?,
                author: row.get("target_author")?,
                author_picture: row.get("target_author_picture")?,
                author_url: row.get("target_author_url")?,
            }),
            None => None,
        };
        let kind: Kind = row.get("kind")?;
        let raw: String = row.get("raw")?;
        Ok(Self {
            media: media::read(&raw, kind, now()),
            engagement: counted(row)?,
            id: row.get("id")?,
            lead_id: row.get("lead_id")?,
            lead_name: row.get("lead_name")?,
            lead_url: row.get("lead_url")?,
            lead_picture: row.get("lead_picture")?,
            kind,
            url: row.get("url")?,
            text: row.get("text")?,
            occurred_at: row.get("occurred_at")?,
            target,
            summary: row.get("summary")?,
            importance: row.get("importance")?,
            tags: tag_names(row)?,
            created_at: row.get("created_at")?,
            settled_at: row.get("settled_at")?,
            snoozed_until: row.get("snoozed_until")?,
            proposal_id: row.get("proposal_id")?,
            proposal_status: row.get("proposal_status")?,
        })
    }
}

// A post's counts from its columns; `None` when it has none (`counted_at` is null, and with it,
// by the table's CHECKs, every count).
fn counted(row: &Row) -> rusqlite::Result<Option<Counted>> {
    let Some(counted_at) = row.get::<_, Option<i64>>("counted_at")? else {
        return Ok(None);
    };
    let kinds = REACTIONS
        .into_iter()
        .map(|reaction| {
            Ok(ReactionCount {
                reaction,
                count: row.get(count_column(reaction).as_str())?,
            })
        })
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(Some(Counted {
        engagement: Engagement {
            reactions: row.get("reaction_count")?,
            comments: row.get("comment_count")?,
            shares: row.get("share_count")?,
            kinds: Engagement::kinds(kinds),
        },
        counted_at,
    }))
}

// The names of an activity's tags, from the JSON array SELECT_ACTIVITY builds:
// `["Job post", "Hiring"]` → ["Job post", "Hiring"]. Anything else would be a bug in that query,
// so it fails the read rather than showing no tags.
fn tag_names(row: &Row) -> rusqlite::Result<Vec<String>> {
    let json: String = row.get("tag_names")?;
    serde_json::from_str(&json).map_err(|error| {
        rusqlite::Error::FromSqlConversionFailure(0, rusqlite::types::Type::Text, Box::new(error))
    })
}

// The column a kind of reaction is counted in: `like` → `like_count`.
fn count_column(reaction: Reaction) -> String {
    format!("{}_count", reaction.as_str())
}

/// Which activities the feed shows; every field left `None` (or empty) widens it. Sent by the
/// window, so its fields arrive camelCase:
/// `{ "kind": "comment", "leadIds": [], "importance": "high", "from": null }`.
#[derive(Debug, Clone, Default, PartialEq, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FeedQuery {
    pub kind: Option<Kind>,
    /// Only these leads' activity; every lead's when empty.
    #[serde(default)]
    pub lead_ids: Vec<String>,
    /// Only the activities of this level, the unranked ones (no proposal yet, no level
    /// described, or written before ranking) with medium, as the review files them.
    #[serde(default)]
    pub importance: Option<Importance>,
    /// The activity the page starts at, from the previous page's `next`; `None` for the first.
    pub from: Option<String>,
}

/// An activity as the analytics count it: when it was collected, where writing the proposal
/// answering it stands (`None` when it has none), what was done on it on LinkedIn (a comment; a
/// reaction or repost), whether something waits to go out for it, and whether the user settled
/// it.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Collected {
    pub at: i64,
    pub proposal: Option<ProposalStatus>,
    pub commented: bool,
    pub engaged: bool,
    pub scheduled: bool,
    pub settled: bool,
}

/// A page of the feed, and the activity the next page starts at; `None` after the last page.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct FeedPage {
    pub activities: Vec<Activity>,
    pub next: Option<String>,
}

pub struct Activities<'a> {
    db: &'a Database,
}

impl<'a> Activities<'a> {
    pub(crate) fn new(db: &'a Database) -> Self {
        Self { db }
    }

    /// Stores what a scrape found for a lead and returns how many of them were new. An activity
    /// already stored for the lead (same kind, same LinkedIn ID) is skipped: that is the dedup;
    /// only its engagement counts are updated, to the ones just found. One transaction, so a
    /// failure part-way stores none of them.
    ///
    /// For example, the 8am run finds posts A and B (2 new); the 1pm run finds A, B and C, since
    /// A and B are still inside the 72-hour window, and only C is new (1).
    pub fn record(
        &self,
        lead_id: &str,
        scrape_id: &str,
        found: &[Found],
    ) -> rusqlite::Result<usize> {
        // The lock is held for the whole transaction, so no other query can slip in between its
        // inserts.
        let mut connection = self.db.connection();
        let transaction = connection.transaction()?;
        let mut added = 0;
        {
            let mut insert = transaction.prepare(&format!(
                "INSERT INTO activities (id, lead_id, scrape_id, kind, external_id, url, text,
                     occurred_at, target_url, target_text, target_author, target_author_picture,
                     target_author_url, raw, created_at, share_id, thread_id)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15,
                     {SHARE_ID}, {THREAD_ID})
                 ON CONFLICT (lead_id, kind, external_id) DO NOTHING"
            ))?;
            let created_at = now();
            for activity in found {
                let target = activity.target.as_ref();
                added += insert.execute(params![
                    new_id(),
                    lead_id,
                    scrape_id,
                    activity.kind,
                    activity.external_id,
                    activity.url,
                    activity.text,
                    activity.occurred_at,
                    target.map(|t| &t.url),
                    target.and_then(|t| t.text.as_ref()),
                    target.and_then(|t| t.author.as_ref()),
                    target.and_then(|t| t.author_picture.as_ref()),
                    target.and_then(|t| t.author_url.as_ref()),
                    activity.raw,
                    created_at,
                ])?;
            }
            // Then the counts of every post that came with them, new or found again, so each
            // post shows its latest.
            let mut count = transaction.prepare(
                "UPDATE activities
                 SET counted_at = ?4, reaction_count = ?5, comment_count = ?6, share_count = ?7,
                     like_count = ?8, celebrate_count = ?9, support_count = ?10,
                     love_count = ?11, insightful_count = ?12, funny_count = ?13
                 WHERE lead_id = ?1 AND kind = ?2 AND external_id = ?3",
            )?;
            for activity in found {
                let Some(engagement) = &activity.engagement else {
                    continue;
                };
                let [like, celebrate, support, love, insightful, funny] =
                    REACTIONS.map(|reaction| engagement.count_of(reaction));
                count.execute(params![
                    lead_id,
                    activity.kind,
                    activity.external_id,
                    created_at,
                    engagement.reactions,
                    engagement.comments,
                    engagement.shares,
                    like,
                    celebrate,
                    support,
                    love,
                    insightful,
                    funny,
                ])?;
            }
        }
        transaction.commit()?;
        Ok(added)
    }

    /// When each lead posted or commented at or after `since` (milliseconds), as (the lead's id,
    /// when, or when it was collected for an activity with no time), oldest first, once per post
    /// or comment: what makes a lead active, as the analytics count it. Leads removed since count
    /// too: they were checked, and cost, while on the list.
    pub fn posted_since(&self, since: i64) -> rusqlite::Result<Vec<(String, i64)>> {
        let connection = self.db.connection();
        let mut statement = connection.prepare(
            "SELECT lead_id, coalesce(occurred_at, created_at) AS at FROM activities
             WHERE kind IN ('post', 'comment') AND coalesce(occurred_at, created_at) >= ?1
             ORDER BY at, rowid",
        )?;
        let rows = statement.query_map([since], |row| Ok((row.get(0)?, row.get(1)?)))?;
        rows.collect()
    }

    /// Every activity collected at or after `since` (milliseconds), oldest first, with what became
    /// of it ([`Collected`]), for the analytics (src/analytics.rs). Leads removed since count too:
    /// what was collected for them was collected.
    pub fn collected_since(&self, since: i64) -> rusqlite::Result<Vec<Collected>> {
        let connection = self.db.connection();
        let mut statement = connection.prepare(
            "SELECT activities.created_at, proposals.status,
                 EXISTS (
                     SELECT 1 FROM engagements
                     WHERE engagements.activity_id = activities.id AND engagements.part = 'comment'
                 ) AS commented,
                 EXISTS (
                     SELECT 1 FROM engagements
                     WHERE engagements.activity_id = activities.id
                         AND engagements.part IN ('reaction', 'repost')
                 ) AS engaged,
                 EXISTS (
                     SELECT 1 FROM schedules
                     WHERE schedules.proposal_id = proposals.id
                         AND schedules.status IN ('scheduled', 'sending')
                 ) AS scheduled,
                 activities.settled_at IS NOT NULL AS settled
             FROM activities
             LEFT JOIN proposals ON proposals.activity_id = activities.id
             WHERE activities.created_at >= ?1
             ORDER BY activities.created_at",
        )?;
        let rows = statement.query_map([since], |row| {
            Ok(Collected {
                at: row.get(0)?,
                proposal: row.get(1)?,
                commented: row.get(2)?,
                engaged: row.get(3)?,
                scheduled: row.get(4)?,
                settled: row.get(5)?,
            })
        })?;
        rows.collect()
    }

    /// The Apify item an activity was stored from, as received (JSON text): everything the actor
    /// returned, including what the feed does not show (engagement counts, images, the author's
    /// headline). `None` for an unknown id.
    pub fn raw(&self, id: &str) -> rusqlite::Result<Option<String>> {
        self.db
            .connection()
            .query_row("SELECT raw FROM activities WHERE id = ?1", [id], |row| {
                row.get(0)
            })
            .optional()
    }

    /// The leads' activities of `kind` with this LinkedIn id, as LinkedIn names them in its own
    /// requests (the Chrome extension sees them when the user reacts, comments or replies): their
    /// ids here, oldest first.
    ///
    /// | kind      | LinkedIn id                                   | e.g.                  |
    /// | --------- | --------------------------------------------- | --------------------- |
    /// | `post`    | the post's activity, urn:li:activity:{id}     | "7515743575968473088" |
    /// | `post`    | or its share, urn:li:ugcPost:{id} or urn:li:share:{id} ([`SHARE_ID`]) | "7514314028903628801" |
    /// | `post`    | or the post its reactions go to, the original of a repost ([`THREAD_ID`]) | "7511362482314268672" |
    /// | `comment` | the comment, urn:li:comment:(activity:…,{id}) | "7516091798717480963" |
    ///
    /// Usually one; more when two leads' runs both stored it, or when a lead's post and their
    /// repost of it are both stored (the user reacted to the one post both are about).
    /// Empty for one no lead wrote.
    pub fn with_linkedin_id(&self, kind: Kind, linkedin_id: &str) -> rusqlite::Result<Vec<String>> {
        let connection = self.db.connection();
        let mut statement = connection.prepare(
            "SELECT id FROM activities
             WHERE kind = ?1 AND (external_id = ?2 OR share_id = ?2 OR thread_id = ?2)
             ORDER BY created_at, id",
        )?;
        let rows = statement.query_map(params![kind, linkedin_id], |row| row.get(0))?;
        rows.collect()
    }

    /// The lead activities on one post, by LinkedIn's id for it (an activity id or a share's, as
    /// [`Self::with_linkedin_id`] finds a post): the post itself, a lead's repost of it, and the
    /// leads' comments on it, by their links, which name the post. Oldest first.
    ///
    /// | activity                                                            | on post 7348743038074089472 |
    /// | ------------------------------------------------------------------- | --------------------------- |
    /// | post 7348743038074089472                                            | yes                         |
    /// | comment, target_url `…/posts/jane_hiring-activity-7348743038074089472` | yes                      |
    /// | comment, url `…/feed/update/urn:li:activity:7348743038074089472?commentUrn=…` | yes            |
    /// | post 7348831781036400646                                            | no                          |
    pub fn on_post(&self, post_id: &str) -> rusqlite::Result<Vec<String>> {
        let connection = self.db.connection();
        let mut statement = connection.prepare(
            "SELECT id FROM activities
             WHERE (kind = 'post' AND (external_id = ?1 OR share_id = ?1 OR thread_id = ?1))
                OR (kind = 'comment' AND (instr(target_url, ?1) > 0 OR instr(url, ?1) > 0))
             ORDER BY created_at, id",
        )?;
        let rows = statement.query_map([post_id], |row| row.get(0))?;
        rows.collect()
    }

    /// Sets what an activity is about, replacing any summary it had (a proposal written again
    /// summarizes its post again). False for an unknown id.
    pub fn summarize(&self, id: &str, summary: &str) -> rusqlite::Result<bool> {
        let changed = self.db.connection().execute(
            "UPDATE activities SET summary = ?2 WHERE id = ?1",
            params![id, summary],
        )?;
        Ok(changed == 1)
    }

    /// Sets how much an activity matters, as Claude judged it with its proposal
    /// (src/ranking.rs). False for an unknown id.
    pub fn rank(&self, id: &str, importance: Importance) -> rusqlite::Result<bool> {
        let changed = self.db.connection().execute(
            "UPDATE activities SET importance = ?2 WHERE id = ?1",
            params![id, importance],
        )?;
        Ok(changed == 1)
    }

    /// The activities waiting for the user's review, the most important first, then newest
    /// first (by when the lead posted or commented): those not settled, of leads still on the
    /// list, whose proposal Claude has written. One still being written, or whose writing failed,
    /// waits in Writing instead. One not ranked (no level described, or written before ranking)
    /// stands with medium, as what fits neither high nor low does.
    ///
    /// For a low post from today, a high one from yesterday and an unranked one from an hour
    /// ago: the high one, the unranked one, then the low one.
    ///
    /// `importance` keeps only those of one level, the unranked ones standing with medium again:
    /// `Some(Medium)` on the same three gives the unranked one alone; `None` keeps all three.
    ///
    /// A page at a time: up to `limit`, from the activity `from` on (the first when `None`), and
    /// the activity the next page starts at; `None` after the last. Paged by an activity rather
    /// than an offset, as `Proposals::page`: `from` keeps its place in the order once settled, so
    /// the next page starts where it should; an unknown `from` gives an empty page.
    ///
    /// `shelf` picks those waiting, or those the user snoozed, as they stand at `now`
    /// (milliseconds): one snoozed until a moment past is waiting again.
    pub fn to_review_page(
        &self,
        shelf: Shelf,
        importance: Option<Importance>,
        from: Option<&str>,
        limit: u32,
        now: i64,
    ) -> rusqlite::Result<(Vec<Activity>, Option<String>)> {
        // The order is one key, ascending: the importance's rank, then the time and the row,
        // negated so that newer comes first; comparing it as one row value says what comes from
        // `from` on.
        let key = |table: &str| {
            format!(
                "CASE {table}.importance WHEN 'high' THEN 0 WHEN 'low' THEN 2 ELSE 1 END,
                 -coalesce({table}.occurred_at, {table}.created_at), -{table}.rowid"
            )
        };
        let (order, start) = (key("activities"), key("start"));
        let shelved = shelf.condition("?4");
        let connection = self.db.connection();
        let mut statement = connection.prepare(&format!(
            "{SELECT_ACTIVITY} WHERE {shelved}
               AND (?3 IS NULL OR {IMPORTANCE} = ?3)
               AND (?1 IS NULL OR ({order}) >= (
                     SELECT {start} FROM activities AS start WHERE start.id = ?1))
             ORDER BY {order}
             LIMIT ?2"
        ))?;
        // One more than the page holds: if it comes back, it is where the next page starts.
        let rows = statement.query_map(
            params![from, limit.saturating_add(1), importance, now],
            Activity::from_row,
        )?;
        let mut activities = rows.collect::<rusqlite::Result<Vec<_>>>()?;
        let size = usize::try_from(limit).unwrap_or(usize::MAX);
        let next = activities.get(size).map(|activity| activity.id.clone());
        activities.truncate(size);
        Ok((activities, next))
    }

    /// How many activities wait for the user's review ([`Self::to_review_page`]) at each level of
    /// importance, the unranked ones with medium, as the review files them: the counts of To
    /// review's sub-tabs, which add up to the Activity tab's. A high, an unranked and a low one
    /// → `{ high: 1, medium: 1, low: 1 }`. `shelf` counts those waiting, or those snoozed, at
    /// `now`, as [`Self::to_review_page`] lists them.
    pub fn count_to_review_by_importance(
        &self,
        shelf: Shelf,
        now: i64,
    ) -> rusqlite::Result<ImportanceCounts> {
        let shelved = shelf.condition("?1");
        self.db.connection().query_row(
            &format!(
                "SELECT count(*) FILTER (WHERE {IMPORTANCE} = 'high'),
                        count(*) FILTER (WHERE {IMPORTANCE} = 'medium'),
                        count(*) FILTER (WHERE {IMPORTANCE} = 'low')
                 FROM activities
                 JOIN leads ON leads.id = activities.lead_id
                 LEFT JOIN proposals ON proposals.activity_id = activities.id
                 WHERE {shelved}"
            ),
            [now],
            ImportanceCounts::from_row,
        )
    }

    /// Snoozes an activity until `until` (milliseconds), out of the review until then; again on
    /// one snoozed already moves it. False for an unknown id, or one settled, which is no longer
    /// in the review to snooze.
    pub fn snooze(&self, id: &str, until: i64) -> rusqlite::Result<bool> {
        let changed = self.db.connection().execute(
            "UPDATE activities SET snoozed_until = ?2 WHERE id = ?1 AND settled_at IS NULL",
            params![id, until],
        )?;
        Ok(changed == 1)
    }

    /// Wakes a snoozed activity: back in the review now. False for an unknown id, or one not
    /// snoozed.
    pub fn wake(&self, id: &str) -> rusqlite::Result<bool> {
        let changed = self.db.connection().execute(
            "UPDATE activities SET snoozed_until = NULL WHERE id = ?1 AND snoozed_until IS NOT NULL",
            [id],
        )?;
        Ok(changed == 1)
    }

    /// A lead's activities that have an outcome, besides `except`, newest first (by when the lead
    /// posted or commented), at most `limit`: those engaged with on LinkedIn, or settled. The
    /// writer shows Claude what came of its earlier proposals for them (src/engagement.rs). One
    /// still waiting for review, with nothing done on it, has no outcome yet, so it is left out.
    ///
    /// | Jane's activity                   | in the list   |
    /// | --------------------------------- | ------------- |
    /// | liked, not settled yet            | yes           |
    /// | settled, nothing engaged          | yes (skipped) |
    /// | to review, nothing engaged        | no            |
    /// | `except`, the one being answered  | no            |
    pub fn settled_for_lead(
        &self,
        lead_id: &str,
        except: &str,
        limit: u32,
    ) -> rusqlite::Result<Vec<Activity>> {
        let connection = self.db.connection();
        let mut statement = connection.prepare(&format!(
            "{SELECT_ACTIVITY}
             WHERE activities.lead_id = ?1 AND activities.id <> ?2
                 AND (activities.settled_at IS NOT NULL OR EXISTS (
                     SELECT 1 FROM engagements WHERE engagements.activity_id = activities.id))
             ORDER BY coalesce(activities.occurred_at, activities.created_at) DESC,
                 activities.rowid DESC
             LIMIT ?3"
        ))?;
        let rows = statement.query_map(params![lead_id, except, limit], Activity::from_row)?;
        rows.collect()
    }

    /// Settles an activity at `at`: the user engaged with it, or chose not to, and it leaves
    /// their review. False for an unknown id, or one settled already, which keeps its time.
    pub fn settle(&self, id: &str, at: i64) -> rusqlite::Result<bool> {
        let changed = self.db.connection().execute(
            "UPDATE activities SET settled_at = ?2 WHERE id = ?1 AND settled_at IS NULL",
            params![id, at],
        )?;
        Ok(changed == 1)
    }

    /// Every activity of one lead, as the feed shows them, the latest done first (by when it was
    /// done, or found for one with no time): what their profile is drawn from (src/profile.rs).
    /// Whether or not the lead is still on the list.
    pub fn for_lead(&self, lead_id: &str) -> rusqlite::Result<Vec<Activity>> {
        let connection = self.db.connection();
        let mut statement = connection.prepare(&format!(
            "{SELECT_ACTIVITY}
             WHERE activities.lead_id = ?1
             ORDER BY coalesce(activities.occurred_at, activities.created_at) DESC,
                 activities.rowid DESC"
        ))?;
        let rows = statement.query_map([lead_id], Activity::from_row)?;
        rows.collect()
    }

    /// A page of [`Self::for_lead`]: up to `limit`, from the activity `from` on (the latest when
    /// `None`), and the activity the next page starts at; `None` after the last. Paged by an
    /// activity rather than an offset, as `Proposals::page`; an unknown `from` gives an empty
    /// page. The order is one key, ascending, compared as one row value: the time and the row,
    /// negated so that the latest comes first.
    pub fn for_lead_page(
        &self,
        lead_id: &str,
        from: Option<&str>,
        limit: u32,
    ) -> rusqlite::Result<(Vec<Activity>, Option<String>)> {
        let key = |table: &str| {
            format!("-coalesce({table}.occurred_at, {table}.created_at), -{table}.rowid")
        };
        let (order, start) = (key("activities"), key("start"));
        let connection = self.db.connection();
        let mut statement = connection.prepare(&format!(
            "{SELECT_ACTIVITY}
             WHERE activities.lead_id = ?1
               AND (?2 IS NULL OR ({order}) >= (
                     SELECT {start} FROM activities AS start WHERE start.id = ?2))
             ORDER BY {order}
             LIMIT ?3"
        ))?;
        // One more than the page holds: if it comes back, it is where the next page starts.
        let rows = statement.query_map(
            params![lead_id, from, limit.saturating_add(1)],
            Activity::from_row,
        )?;
        let mut activities = rows.collect::<rusqlite::Result<Vec<_>>>()?;
        let size = usize::try_from(limit).unwrap_or(usize::MAX);
        let next = activities.get(size).map(|activity| activity.id.clone());
        activities.truncate(size);
        Ok((activities, next))
    }

    /// The activity with this id, as the feed shows it, whether or not its lead is still on the
    /// list; `None` for an unknown id.
    pub fn get(&self, id: &str) -> rusqlite::Result<Option<Activity>> {
        self.db
            .connection()
            .query_row(
                &format!("{SELECT_ACTIVITY} WHERE activities.id = ?1"),
                [id],
                Activity::from_row,
            )
            .optional()
    }

    /// A page of the feed: up to `limit` activities, newest finds first, of the leads still on
    /// the list, narrowed by `query`. Paged by an activity rather than an offset, so pages stay
    /// steady while a run adds activities; a `from` that does not exist gives an empty page.
    pub fn feed(&self, query: &FeedQuery, limit: u32) -> rusqlite::Result<FeedPage> {
        let lead_ids = lead_ids_json(&query.lead_ids)?;
        let connection = self.db.connection();
        let mut statement = connection.prepare(&format!(
            "{SELECT_ACTIVITY}
             WHERE {IN_FEED}
               AND (?5 IS NULL OR {IMPORTANCE} = ?5)
               AND (?3 IS NULL OR (activities.created_at, activities.rowid) <= (
                     SELECT start.created_at, start.rowid FROM activities AS start
                     WHERE start.id = ?3))
             ORDER BY activities.created_at DESC, activities.rowid DESC
             LIMIT ?4"
        ))?;
        // One more than the page holds: if it comes back, it is where the next page starts.
        let rows = statement.query_map(
            params![
                query.kind,
                lead_ids,
                query.from,
                limit.saturating_add(1),
                query.importance
            ],
            Activity::from_row,
        )?;
        let mut activities = rows.collect::<rusqlite::Result<Vec<_>>>()?;
        let page_size = usize::try_from(limit).unwrap_or(usize::MAX);
        let next = activities
            .get(page_size)
            .map(|activity| activity.id.clone());
        activities.truncate(page_size);
        Ok(FeedPage { activities, next })
    }

    /// How many activities the feed holds at each level of importance, the unranked ones with
    /// medium, for a kind (every kind when `None`) and some leads (every lead when empty): the
    /// counts of the feed's sub-tabs, which follow its pills and its lead picker. Jane's high and
    /// low posts and John's unranked one: every lead → `{ high: 1, medium: 1, low: 1 }`; Jane's
    /// → `{ high: 1, medium: 0, low: 1 }`; comments → all 0.
    pub fn count_feed_by_importance(
        &self,
        kind: Option<Kind>,
        lead_ids: &[String],
    ) -> rusqlite::Result<ImportanceCounts> {
        let lead_ids = lead_ids_json(lead_ids)?;
        self.db.connection().query_row(
            &format!(
                "SELECT count(*) FILTER (WHERE {IMPORTANCE} = 'high'),
                        count(*) FILTER (WHERE {IMPORTANCE} = 'medium'),
                        count(*) FILTER (WHERE {IMPORTANCE} = 'low')
                 FROM activities
                 JOIN leads ON leads.id = activities.lead_id
                 WHERE {IN_FEED}"
            ),
            params![kind, lead_ids],
            ImportanceCounts::from_row,
        )
    }
}

/// Some leads as one JSON array, `["id1","id2"]`, which SQLite's json_each reads as rows: one
/// parameter, however many leads. `None` for none, which [`IN_FEED`] reads as every lead.
fn lead_ids_json(lead_ids: &[String]) -> rusqlite::Result<Option<String>> {
    (!lead_ids.is_empty())
        .then(|| serde_json::to_string(lead_ids))
        .transpose()
        .map_err(|error| rusqlite::Error::ToSqlConversionFailure(Box::new(error)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Database;
    use crate::models::scrapes::Source;

    // The moment the review is read at in these tests, in milliseconds.
    const NOW: i64 = 1_792_000_000_000;

    // A lead and a scrape of it, ready to record into.
    fn setup(db: &Database, profile: &str) -> (String, String) {
        let run = db.runs().start(None).unwrap();
        let lead = db.leads().add(profile).unwrap().unwrap();
        let scrape = db
            .scrapes()
            .start(&run.id, &lead.id, Source::Posts)
            .unwrap();
        (lead.id, scrape.id)
    }

    fn post(external_id: &str) -> Found {
        Found {
            kind: Kind::Post,
            external_id: external_id.to_string(),
            url: format!("https://www.linkedin.com/feed/update/{external_id}"),
            text: Some("Hiring!".to_string()),
            occurred_at: Some(1_000),
            target: None,
            engagement: None,
            raw: "{}".to_string(),
        }
    }

    fn reaction(external_id: &str) -> Found {
        Found {
            kind: Kind::Reaction,
            external_id: external_id.to_string(),
            url: "https://www.linkedin.com/feed/update/1".to_string(),
            text: None,
            occurred_at: None,
            target: Some(Target {
                url: "https://www.linkedin.com/feed/update/1".to_string(),
                text: Some("We raised!".to_string()),
                author: Some("Acme".to_string()),
                author_picture: Some("https://media.licdn.com/acme".to_string()),
                author_url: Some("https://www.linkedin.com/company/acme".to_string()),
            }),
            engagement: None,
            raw: "{}".to_string(),
        }
    }

    fn ids(page: &FeedPage) -> Vec<&str> {
        page.activities
            .iter()
            .map(|a| a.external_id_for_test())
            .collect()
    }

    impl Activity {
        // The feed carries our id, not LinkedIn's; tests name activities by LinkedIn's, kept in
        // the URL.
        fn external_id_for_test(&self) -> &str {
            self.url.rsplit('/').next().unwrap()
        }
    }

    #[test]
    fn lists_one_leads_activities_the_latest_done_first() {
        let db = Database::open_in_memory().unwrap();
        // Jane: a post at 1,000 ms and one at 3,000 ms; Omar: one of his own.
        let (jane, jane_scrape) = setup(&db, "linkedin.com/in/jane");
        let later = Found {
            occurred_at: Some(3_000),
            ..post("later")
        };
        db.activities()
            .record(&jane, &jane_scrape, &[post("earlier"), later])
            .unwrap();
        let (omar, omar_scrape) = setup(&db, "linkedin.com/in/omar");
        db.activities()
            .record(&omar, &omar_scrape, &[post("his")])
            .unwrap();

        let janes = db.activities().for_lead(&jane).unwrap();

        assert_eq!(
            janes
                .iter()
                .map(|activity| activity.external_id_for_test())
                .collect::<Vec<_>>(),
            ["later", "earlier"]
        );

        // A page at a time, in the same order.
        let (first, next) = db.activities().for_lead_page(&jane, None, 1).unwrap();
        assert_eq!(first[0].id, janes[0].id);
        assert_eq!(next.as_deref(), Some(janes[1].id.as_str()));
        let (second, next) = db
            .activities()
            .for_lead_page(&jane, Some(&janes[1].id), 1)
            .unwrap();
        assert_eq!((second[0].id.as_str(), next), (janes[1].id.as_str(), None));
    }

    #[test]
    fn tells_when_each_lead_posted_or_commented_but_not_what_it_reacted_to() {
        let db = Database::open_in_memory().unwrap();
        // Jane: a post at 1,000 ms and a reaction, which does not make a lead active.
        let (jane, jane_scrape) = setup(&db, "linkedin.com/in/jane");
        db.activities()
            .record(&jane, &jane_scrape, &[post("7515"), reaction("7516")])
            .unwrap();
        // Omar: a post at 3,000 ms.
        let (omar, omar_scrape) = setup(&db, "linkedin.com/in/omar");
        let later = Found {
            occurred_at: Some(3_000),
            ..post("7517")
        };
        db.activities()
            .record(&omar, &omar_scrape, &[later])
            .unwrap();

        assert_eq!(
            db.activities().posted_since(0).unwrap(),
            [(jane, 1_000), (omar.clone(), 3_000)]
        );
        assert_eq!(
            db.activities().posted_since(2_000).unwrap(),
            [(omar, 3_000)]
        );
    }

    // A low post from today, a high one from two days ago and an unranked one from yesterday:
    // high first, then the unranked one as medium, then low, whatever their age; and each level
    // on its own.
    #[test]
    fn lists_what_to_review_the_most_important_first_then_newest() {
        use crate::models::proposals::fixtures::{get, written_post};
        use crate::models::proposals::{Action, Reaction};

        let db = Database::open_in_memory().unwrap();
        let post = |occurred_at: i64, importance: Option<Importance>| {
            let proposal = written_post(&db, Reaction::Like, Action::None);
            let activity = get(&db, &proposal).activity_id;
            db.connection()
                .execute(
                    "UPDATE activities SET occurred_at = ?2 WHERE id = ?1",
                    params![activity, occurred_at],
                )
                .unwrap();
            if let Some(importance) = importance {
                db.activities().rank(&activity, importance).unwrap();
            }
            activity
        };
        let low_today = post(3, Some(Importance::Low));
        let high_two_days_ago = post(1, Some(Importance::High));
        let unranked_yesterday = post(2, None);
        let medium_two_days_ago = post(1, Some(Importance::Medium));

        let order: Vec<String> = db
            .activities()
            .to_review_page(Shelf::Waiting, None, None, 10, NOW)
            .unwrap()
            .0
            .into_iter()
            .map(|activity| activity.id)
            .collect();

        assert_eq!(
            order,
            [
                high_two_days_ago.clone(),
                unranked_yesterday.clone(),
                medium_two_days_ago.clone(),
                low_today.clone()
            ]
        );

        // One level only: the unranked one stands with medium, ahead of the older medium one.
        let of = |importance: Importance| -> Vec<String> {
            let (activities, _) = db
                .activities()
                .to_review_page(Shelf::Waiting, Some(importance), None, 10, NOW)
                .unwrap();
            activities.into_iter().map(|activity| activity.id).collect()
        };
        assert_eq!(of(Importance::High), [high_two_days_ago.as_str()]);
        assert_eq!(
            of(Importance::Medium),
            [unranked_yesterday.as_str(), medium_two_days_ago.as_str()]
        );
        assert_eq!(of(Importance::Low), [low_today.as_str()]);

        // The same order a page at a time, each from where the one before said.
        let page = |from: Option<&str>| {
            let (activities, next) = db
                .activities()
                .to_review_page(Shelf::Waiting, None, from, 2, NOW)
                .unwrap();
            let ids: Vec<String> = activities.into_iter().map(|activity| activity.id).collect();
            (ids, next)
        };
        let (first, next) = page(None);
        assert_eq!(first, [high_two_days_ago, unranked_yesterday]);
        assert_eq!(next.as_deref(), Some(medium_two_days_ago.as_str()));
        // The next page's first one settled meanwhile: the page still starts where it was.
        db.activities().settle(&medium_two_days_ago, 10).unwrap();
        assert_eq!(page(next.as_deref()), (vec![low_today], None));
    }

    // Two high, an unranked one and a low one, then a high one settled: the unranked one counts
    // with medium, the settled one no more.
    #[test]
    fn counts_what_to_review_at_each_importance() {
        use crate::models::proposals::fixtures::{get, written_post};
        use crate::models::proposals::{Action, Reaction};

        let db = Database::open_in_memory().unwrap();
        let post = |importance: Option<Importance>| {
            let proposal = written_post(&db, Reaction::Like, Action::None);
            let activity = get(&db, &proposal).activity_id;
            if let Some(importance) = importance {
                db.activities().rank(&activity, importance).unwrap();
            }
            activity
        };
        let high = post(Some(Importance::High));
        post(Some(Importance::High));
        post(None);
        post(Some(Importance::Low));
        let counts = || {
            db.activities()
                .count_to_review_by_importance(Shelf::Waiting, NOW)
                .unwrap()
        };

        let expected = ImportanceCounts {
            high: 2,
            medium: 1,
            low: 1,
        };
        assert_eq!(counts(), expected);

        db.activities().settle(&high, 10).unwrap();
        assert_eq!(
            counts(),
            ImportanceCounts {
                high: 1,
                ..expected
            }
        );
    }

    // Two written posts, one snoozed until an hour from now: it leaves the waiting list and its
    // counts for the snoozed one; an hour on it waits again on its own; woken, at once.
    #[test]
    fn snoozes_an_activity_out_of_the_review_until_its_time() {
        use crate::models::proposals::fixtures::{get, written_post};
        use crate::models::proposals::{Action, Reaction};

        let db = Database::open_in_memory().unwrap();
        let post = || {
            let proposal = written_post(&db, Reaction::Like, Action::None);
            get(&db, &proposal).activity_id
        };
        let kept = post();
        let later = post();
        let hour = 60 * 60 * 1000;
        let ids = |shelf: Shelf, now: i64| -> Vec<String> {
            let (activities, _) = db
                .activities()
                .to_review_page(shelf, None, None, 10, now)
                .unwrap();
            activities.into_iter().map(|activity| activity.id).collect()
        };
        let count = |shelf: Shelf, now: i64| {
            db.activities()
                .count_to_review_by_importance(shelf, now)
                .unwrap()
                .total()
        };

        assert!(db.activities().snooze(&later, NOW + hour).unwrap());
        assert_eq!(ids(Shelf::Waiting, NOW), [kept.as_str()]);
        assert_eq!(ids(Shelf::Snoozed, NOW), [later.as_str()]);
        assert_eq!(
            (count(Shelf::Waiting, NOW), count(Shelf::Snoozed, NOW)),
            (1, 1)
        );
        assert_eq!(
            db.activities().get(&later).unwrap().unwrap().snoozed_until,
            Some(NOW + hour)
        );

        // Its time come, it waits again, with nothing done.
        assert_eq!(ids(Shelf::Waiting, NOW + hour).len(), 2);
        assert!(ids(Shelf::Snoozed, NOW + hour).is_empty());

        // Woken early: back at once; waking it again changes nothing.
        assert!(db.activities().wake(&later).unwrap());
        assert_eq!(ids(Shelf::Waiting, NOW).len(), 2);
        assert!(!db.activities().wake(&later).unwrap());

        // A settled one is out of the review: nothing to snooze. Nor an unknown one.
        db.activities().settle(&kept, NOW).unwrap();
        assert!(!db.activities().snooze(&kept, NOW + hour).unwrap());
        assert!(!db.activities().snooze("nope", NOW + hour).unwrap());
    }

    #[test]
    fn ranks_an_activity() {
        let db = Database::open_in_memory().unwrap();
        let post = crate::models::proposals::fixtures::with_post(&db);
        let importance = || db.activities().get(&post).unwrap().unwrap().importance;
        assert_eq!(importance(), None);

        assert!(db.activities().rank(&post, Importance::Low).unwrap());
        assert_eq!(importance(), Some(Importance::Low));
        assert!(!db.activities().rank("nope", Importance::High).unwrap());
    }

    // Two leads' runs stored the same post; a comment with that id is found as a comment, not a
    // post, and no lead wrote "elsewhere".
    #[test]
    fn finds_the_leads_activities_by_their_linkedin_id() {
        let db = Database::open_in_memory().unwrap();
        let (jane, jane_scrape) = setup(&db, "linkedin.com/in/jane");
        let (omar, omar_scrape) = setup(&db, "linkedin.com/in/omar");
        db.activities()
            .record(&jane, &jane_scrape, &[post("7515"), post("other")])
            .unwrap();
        db.activities()
            .record(&omar, &omar_scrape, &[post("7515")])
            .unwrap();
        let comment = Found {
            kind: Kind::Comment,
            ..reaction("7515")
        };
        db.activities()
            .record(&omar, &omar_scrape, &[comment])
            .unwrap();

        let found = |kind: Kind, id: &str| db.activities().with_linkedin_id(kind, id).unwrap();
        assert_eq!(found(Kind::Post, "7515").len(), 2);
        assert_eq!(found(Kind::Comment, "7515").len(), 1);
        assert!(found(Kind::Post, "elsewhere").is_empty());
    }

    // A notification names the post the user commented on: Jane's post 7348743038074089472 and
    // Omar's comment on it, by its post's link or its own, are on it; Jane's other post and a
    // comment elsewhere are not.
    #[test]
    fn finds_the_activities_on_a_post() {
        let db = Database::open_in_memory().unwrap();
        let (jane, jane_scrape) = setup(&db, "linkedin.com/in/jane");
        let (omar, omar_scrape) = setup(&db, "linkedin.com/in/omar");
        let on = |external_id: &str, url: &str, target_url: &str| {
            let base = reaction(external_id);
            Found {
                kind: Kind::Comment,
                url: url.to_string(),
                target: base.target.map(|target| Target {
                    url: target_url.to_string(),
                    ..target
                }),
                ..base
            }
        };
        db.activities()
            .record(
                &jane,
                &jane_scrape,
                &[post("7348743038074089472"), post("7348831781036400646")],
            )
            .unwrap();
        let by_target = on(
            "1",
            "https://www.linkedin.com/feed/update/1",
            "https://www.linkedin.com/posts/jane_hiring-activity-7348743038074089472-d-V7",
        );
        let by_url = on(
            "2",
            "https://www.linkedin.com/feed/update/urn:li:activity:7348743038074089472?commentUrn=x",
            "https://www.linkedin.com/posts/jane_hiring",
        );
        let elsewhere = on(
            "3",
            "https://www.linkedin.com/feed/update/9",
            "https://www.linkedin.com/posts/9",
        );
        db.activities()
            .record(&omar, &omar_scrape, &[by_target, by_url, elsewhere])
            .unwrap();

        let on_post = db.activities().on_post("7348743038074089472").unwrap();

        let post = db
            .activities()
            .with_linkedin_id(Kind::Post, "7348743038074089472")
            .unwrap();
        let comments = [
            db.activities()
                .with_linkedin_id(Kind::Comment, "1")
                .unwrap(),
            db.activities()
                .with_linkedin_id(Kind::Comment, "2")
                .unwrap(),
        ];
        assert_eq!(on_post.len(), 3);
        assert!(on_post.contains(&post[0]));
        assert!(comments.iter().all(|found| on_post.contains(&found[0])));
    }

    // Ammar's post, which LinkedIn named by its share when the user reacted to it: found by its
    // activity id and by its share's alike; a comment's item with a shareUrn is not a post's.
    #[test]
    fn finds_a_post_by_its_share_too() {
        let db = Database::open_in_memory().unwrap();
        let (lead_id, scrape_id) = setup(&db, "linkedin.com/in/ammar");
        let ugc = Found {
            raw: r#"{"shareUrn":"urn:li:ugcPost:7514314028903628801"}"#.to_string(),
            ..post("7515992340226887680")
        };
        let share = Found {
            raw: r#"{"shareUrn":"urn:li:share:7515701585461559296"}"#.to_string(),
            ..post("7515701586623561729")
        };
        let comment = Found {
            kind: Kind::Comment,
            raw: r#"{"shareUrn":"urn:li:share:1"}"#.to_string(),
            ..reaction("7516")
        };
        db.activities()
            .record(&lead_id, &scrape_id, &[ugc, share, comment])
            .unwrap();

        let found = |kind: Kind, id: &str| db.activities().with_linkedin_id(kind, id).unwrap();
        assert_eq!(
            found(Kind::Post, "7515992340226887680"),
            found(Kind::Post, "7514314028903628801")
        );
        assert_eq!(found(Kind::Post, "7515701585461559296").len(), 1);
        assert!(found(Kind::Post, "1").is_empty());
        assert!(found(Kind::Comment, "1").is_empty());
    }

    // Ammar's repost of his own post: the user's like goes to the original, which LinkedIn names
    // by the original's activity id, and finds the repost by it.
    #[test]
    fn finds_a_repost_by_the_post_its_reactions_go_to() {
        let db = Database::open_in_memory().unwrap();
        let (lead_id, scrape_id) = setup(&db, "linkedin.com/in/ammar");
        let repost = Found {
            raw: r#"{"shareUrn":"urn:li:share:7510397338985578496",
                     "engagement":{"id":"7511362482314268672"}}"#
                .to_string(),
            ..post("7515742371234562048")
        };
        db.activities()
            .record(&lead_id, &scrape_id, &[repost])
            .unwrap();

        let found = |id: &str| db.activities().with_linkedin_id(Kind::Post, id).unwrap();
        let by_own = found("7515742371234562048");
        assert_eq!(by_own.len(), 1);
        assert_eq!(found("7511362482314268672"), by_own);
        assert_eq!(found("7510397338985578496"), by_own);
    }

    // For the analytics: a post counts as engaged with once it was reacted to or reposted,
    // whoever did it and whether or not it has a proposal; a comment alone does not count.
    #[test]
    fn tells_which_activities_were_reacted_to_or_reposted() {
        use crate::models::engagements::{Content, Made, Source};

        let db = Database::open_in_memory().unwrap();
        let (lead_id, scrape_id) = setup(&db, "linkedin.com/in/jane");
        db.activities()
            .record(&lead_id, &scrape_id, &[post("a"), post("b"), post("c")])
            .unwrap();
        let engage = |external_id: &str, content: Content| {
            let activity_id = db
                .activities()
                .with_linkedin_id(Kind::Post, external_id)
                .unwrap();
            db.engagements()
                .record(&Made {
                    activity_id: activity_id[0].clone(),
                    content,
                    linkedin_urn: None,
                    source: Source::Extension,
                    made_at: 5_000,
                })
                .unwrap();
        };
        engage("a", Content::Repost);
        engage(
            "b",
            Content::Comment {
                text: "Hi".to_string(),
            },
        );

        let engaged: Vec<bool> = db
            .activities()
            .collected_since(0)
            .unwrap()
            .iter()
            .map(|collected| collected.engaged)
            .collect();
        assert_eq!(engaged, [true, false, false]);
    }

    // Settled once, at its first time: settling again changes nothing, and an unknown id is
    // refused.
    #[test]
    fn settles_an_activity_once() {
        let db = Database::open_in_memory().unwrap();
        let (lead_id, scrape_id) = setup(&db, "linkedin.com/in/jane");
        db.activities()
            .record(&lead_id, &scrape_id, &[post("a")])
            .unwrap();
        let id = db
            .activities()
            .with_linkedin_id(Kind::Post, "a")
            .unwrap()
            .remove(0);

        assert!(db.activities().settle(&id, 5_000).unwrap());
        assert!(!db.activities().settle(&id, 6_000).unwrap());
        assert!(!db.activities().settle("nope", 6_000).unwrap());

        let activity = db.activities().get(&id).unwrap().unwrap();
        assert_eq!(activity.settled_at, Some(5_000));
    }

    // What the writer shows Claude: Jane's liked post and the one she skipped, newest first;
    // neither the one still to review nor the one being answered.
    #[test]
    fn lists_what_came_of_a_leads_activities_newest_first() {
        use crate::models::engagements::{Content, Made, Source};
        use crate::models::proposals::Reaction;

        let db = Database::open_in_memory().unwrap();
        let (lead_id, scrape_id) = setup(&db, "linkedin.com/in/jane");
        let found = [
            post("liked"),
            post("skipped"),
            post("waiting"),
            post("answered"),
        ];
        db.activities()
            .record(&lead_id, &scrape_id, &found)
            .unwrap();
        let id = |external_id: &str| {
            db.activities()
                .with_linkedin_id(Kind::Post, external_id)
                .unwrap()
                .remove(0)
        };
        for liked in ["liked", "answered"] {
            let like = Made {
                activity_id: id(liked),
                content: Content::Reaction {
                    reaction: Reaction::Like,
                },
                linkedin_urn: None,
                source: Source::Extension,
                made_at: 5_000,
            };
            db.engagements().record(&like).unwrap();
        }
        db.activities().settle(&id("skipped"), 6_000).unwrap();

        let settled: Vec<String> = db
            .activities()
            .settled_for_lead(&lead_id, &id("answered"), 10)
            .unwrap()
            .into_iter()
            .map(|activity| activity.id)
            .collect();
        assert_eq!(settled, [id("skipped"), id("liked")]);
    }

    #[test]
    fn keeps_the_latest_summary_of_a_post() {
        let db = Database::open_in_memory().unwrap();
        let (lead_id, scrape_id) = setup(&db, "linkedin.com/in/jane");
        db.activities()
            .record(&lead_id, &scrape_id, &[post("a")])
            .unwrap();
        let page = db.activities().feed(&FeedQuery::default(), 10).unwrap();
        let id = page.activities.first().unwrap().id.clone();
        assert_eq!(page.activities.first().unwrap().summary, None);

        assert!(db.activities().summarize(&id, "عن التوظيف").unwrap());
        assert!(db.activities().summarize(&id, "عن جولة تمويل").unwrap());

        let activity = db.activities().get(&id).unwrap().unwrap();
        assert_eq!(activity.summary.as_deref(), Some("عن جولة تمويل"));
        assert!(!db.activities().summarize("nope", "عن شيء").unwrap());
    }

    #[test]
    fn stores_a_posts_counts_and_updates_them_when_found_again() {
        let db = Database::open_in_memory().unwrap();
        let (lead_id, scrape_id) = setup(&db, "linkedin.com/in/jane");
        let counted = |reactions: i64, love: i64| Found {
            engagement: Some(Engagement {
                reactions,
                comments: 2,
                shares: 1,
                kinds: vec![
                    ReactionCount {
                        reaction: Reaction::Like,
                        count: reactions - love,
                    },
                    ReactionCount {
                        reaction: Reaction::Love,
                        count: love,
                    },
                ],
            }),
            ..post("a")
        };
        let engagement = |db: &Database| {
            let page = db.activities().feed(&FeedQuery::default(), 10).unwrap();
            page.activities.first().unwrap().engagement.clone().unwrap()
        };

        db.activities()
            .record(&lead_id, &scrape_id, &[counted(5, 1)])
            .unwrap();
        let first = engagement(&db).engagement;
        assert_eq!((first.reactions, first.comments, first.shares), (5, 2, 1));
        let kinds: Vec<(Reaction, i64)> =
            first.kinds.iter().map(|k| (k.reaction, k.count)).collect();
        assert_eq!(kinds, [(Reaction::Like, 4), (Reaction::Love, 1)]);

        // Found again later, with more: not new, but counted again.
        let added = db
            .activities()
            .record(&lead_id, &scrape_id, &[counted(20, 15)])
            .unwrap();
        assert_eq!(added, 0);
        let kinds: Vec<(Reaction, i64)> = engagement(&db)
            .engagement
            .kinds
            .iter()
            .map(|k| (k.reaction, k.count))
            .collect();
        assert_eq!(kinds, [(Reaction::Love, 15), (Reaction::Like, 5)]);
        // A post found without counts keeps the last ones.
        db.activities()
            .record(&lead_id, &scrape_id, &[post("a")])
            .unwrap();
        assert_eq!(engagement(&db).engagement.reactions, 20);
    }

    #[test]
    fn records_only_what_it_has_not_seen_before() {
        let db = Database::open_in_memory().unwrap();
        let (lead_id, scrape_id) = setup(&db, "linkedin.com/in/jane");

        assert_eq!(
            db.activities()
                .record(&lead_id, &scrape_id, &[post("a"), post("b")])
                .unwrap(),
            2
        );
        let again = [post("a"), post("b"), post("c")];
        assert_eq!(
            db.activities()
                .record(&lead_id, &scrape_id, &again)
                .unwrap(),
            1
        );

        let page = db.activities().feed(&FeedQuery::default(), 10).unwrap();
        assert_eq!(page.activities.len(), 3);
    }

    #[test]
    fn keeps_the_same_id_apart_across_kinds_and_leads() {
        let db = Database::open_in_memory().unwrap();
        let (jane, jane_scrape) = setup(&db, "linkedin.com/in/jane");
        let (john, john_scrape) = setup(&db, "linkedin.com/in/john");

        db.activities()
            .record(&jane, &jane_scrape, &[post("1"), reaction("1")])
            .unwrap();
        let added = db
            .activities()
            .record(&john, &john_scrape, &[post("1")])
            .unwrap();

        assert_eq!(added, 1);
        assert_eq!(
            db.activities()
                .feed(&FeedQuery::default(), 10)
                .unwrap()
                .activities
                .len(),
            3
        );
    }

    #[test]
    fn stores_the_post_a_reaction_was_made_on() {
        let db = Database::open_in_memory().unwrap();
        let (lead_id, scrape_id) = setup(&db, "linkedin.com/in/jane");

        db.activities()
            .record(&lead_id, &scrape_id, &[reaction("r1")])
            .unwrap();

        let page = db.activities().feed(&FeedQuery::default(), 10).unwrap();
        let [activity] = page.activities.try_into().unwrap();
        assert_eq!(activity.kind, Kind::Reaction);
        assert_eq!(activity.text, None);
        assert_eq!(activity.lead_url, "https://www.linkedin.com/in/jane");
        assert_eq!(
            db.activities().raw(&activity.id).unwrap().as_deref(),
            Some("{}")
        );
        assert_eq!(db.activities().raw("nope").unwrap(), None);
        let target = activity.target.unwrap();
        assert_eq!(target.author.as_deref(), Some("Acme"));
        assert_eq!(target.text.as_deref(), Some("We raised!"));
    }

    #[test]
    fn stores_nothing_when_one_activity_is_invalid() {
        let db = Database::open_in_memory().unwrap();
        let (lead_id, scrape_id) = setup(&db, "linkedin.com/in/jane");
        let mut invalid = post("b");
        invalid.raw = "not json".to_string();

        assert!(
            db.activities()
                .record(&lead_id, &scrape_id, &[post("a"), invalid])
                .is_err()
        );
        assert!(
            db.activities()
                .feed(&FeedQuery::default(), 10)
                .unwrap()
                .activities
                .is_empty()
        );
    }

    #[test]
    fn pages_through_the_feed_newest_first() {
        let db = Database::open_in_memory().unwrap();
        let (lead_id, scrape_id) = setup(&db, "linkedin.com/in/jane");
        let found = [post("1"), post("2"), post("3")];
        db.activities()
            .record(&lead_id, &scrape_id, &found)
            .unwrap();

        let first = db.activities().feed(&FeedQuery::default(), 2).unwrap();
        assert_eq!(ids(&first), vec!["3", "2"]);

        let query = FeedQuery {
            from: first.next.clone(),
            ..FeedQuery::default()
        };
        let last = db.activities().feed(&query, 2).unwrap();
        assert_eq!(ids(&last), vec!["1"]);
        assert_eq!(last.next, None);
    }

    #[test]
    fn narrows_the_feed_by_kind_and_lead() {
        let db = Database::open_in_memory().unwrap();
        let (jane, jane_scrape) = setup(&db, "linkedin.com/in/jane");
        let (john, john_scrape) = setup(&db, "linkedin.com/in/john");
        db.activities()
            .record(&jane, &jane_scrape, &[post("p1"), reaction("r1")])
            .unwrap();
        db.activities()
            .record(&john, &john_scrape, &[post("p2")])
            .unwrap();

        let reactions = FeedQuery {
            kind: Some(Kind::Reaction),
            ..FeedQuery::default()
        };
        assert_eq!(
            db.activities()
                .feed(&reactions, 10)
                .unwrap()
                .activities
                .len(),
            1
        );

        let johns = FeedQuery {
            lead_ids: vec![john.clone()],
            ..FeedQuery::default()
        };
        assert_eq!(ids(&db.activities().feed(&johns, 10).unwrap()), vec!["p2"]);
    }

    // Jane's high and low posts and John's unranked one: each level of the feed on its own, the
    // unranked one with medium, and how many each level holds, narrowed by kind and lead as the
    // feed is.
    #[test]
    fn narrows_the_feed_by_importance_and_counts_each_level() {
        let db = Database::open_in_memory().unwrap();
        let (jane, jane_scrape) = setup(&db, "linkedin.com/in/jane");
        let (john, john_scrape) = setup(&db, "linkedin.com/in/john");
        db.activities()
            .record(&jane, &jane_scrape, &[post("h"), post("l")])
            .unwrap();
        db.activities()
            .record(&john, &john_scrape, &[post("j")])
            .unwrap();
        let everything = db.activities().feed(&FeedQuery::default(), 10).unwrap();
        for activity in &everything.activities {
            let importance = match activity.external_id_for_test() {
                "h" => Importance::High,
                "l" => Importance::Low,
                _ => continue,
            };
            db.activities().rank(&activity.id, importance).unwrap();
        }

        let of = |importance: Importance| -> Vec<String> {
            let query = FeedQuery {
                importance: Some(importance),
                ..FeedQuery::default()
            };
            let page = db.activities().feed(&query, 10).unwrap();
            ids(&page).into_iter().map(str::to_string).collect()
        };
        assert_eq!(of(Importance::High), ["h"]);
        assert_eq!(of(Importance::Medium), ["j"]);
        assert_eq!(of(Importance::Low), ["l"]);

        let count = |kind: Option<Kind>, lead_ids: &[String]| {
            db.activities()
                .count_feed_by_importance(kind, lead_ids)
                .unwrap()
        };
        let counts = |high, medium, low| ImportanceCounts { high, medium, low };
        assert_eq!(count(None, &[]), counts(1, 1, 1));
        assert_eq!(count(Some(Kind::Post), &[]), counts(1, 1, 1));
        assert_eq!(count(Some(Kind::Comment), &[]), counts(0, 0, 0));
        assert_eq!(count(None, &[jane]), counts(1, 0, 1));
        assert_eq!(count(None, &[john]), counts(0, 1, 0));
    }

    #[test]
    fn narrows_the_feed_to_several_leads() {
        let db = Database::open_in_memory().unwrap();
        let (jane, jane_scrape) = setup(&db, "linkedin.com/in/jane");
        let (john, john_scrape) = setup(&db, "linkedin.com/in/john");
        let (ann, ann_scrape) = setup(&db, "linkedin.com/in/ann");
        db.activities()
            .record(&jane, &jane_scrape, &[post("j")])
            .unwrap();
        db.activities()
            .record(&john, &john_scrape, &[post("o")])
            .unwrap();
        db.activities()
            .record(&ann, &ann_scrape, &[post("a")])
            .unwrap();

        let two = FeedQuery {
            lead_ids: vec![jane, ann],
            ..FeedQuery::default()
        };
        let none = FeedQuery::default();

        assert_eq!(
            ids(&db.activities().feed(&two, 10).unwrap()),
            vec!["a", "j"]
        );
        assert_eq!(db.activities().feed(&none, 10).unwrap().activities.len(), 3);
    }

    #[test]
    fn leaves_removed_leads_out_of_the_feed() {
        let db = Database::open_in_memory().unwrap();
        let (lead_id, scrape_id) = setup(&db, "linkedin.com/in/jane");
        db.activities()
            .record(&lead_id, &scrape_id, &[post("a")])
            .unwrap();

        db.leads().remove(&lead_id).unwrap();

        assert!(
            db.activities()
                .feed(&FeedQuery::default(), 10)
                .unwrap()
                .activities
                .is_empty()
        );
    }

    #[test]
    fn reads_the_window_query_strictly() {
        let query: FeedQuery =
            serde_json::from_str(r#"{"kind":"comment","leadIds":["a","b"],"from":null}"#).unwrap();
        assert_eq!(query.kind, Some(Kind::Comment));
        assert_eq!(query.lead_ids, ["a", "b"]);

        // The "New" view's time, from before the feed stopped tracking what was seen.
        assert!(serde_json::from_str::<FeedQuery>(r#"{"newAsOf":5}"#).is_err());
        assert!(serde_json::from_str::<FeedQuery>(r#"{"kind":"like"}"#).is_err());
        assert!(serde_json::from_str::<FeedQuery>(r#"{"limit":5}"#).is_err());
        // The single lead the window sent before is refused, not silently ignored.
        assert!(serde_json::from_str::<FeedQuery>(r#"{"leadId":"a"}"#).is_err());
    }
}
