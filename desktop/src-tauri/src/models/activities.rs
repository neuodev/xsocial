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
/// name, profile and picture, and the id and status of the proposal answering it, if any (a LEFT
/// JOIN, so an activity without one still comes back, with a null id and status). Each query
/// adds its own `WHERE` and `ORDER BY`.
const SELECT_ACTIVITY: &str = "
    SELECT activities.*, leads.name AS lead_name, leads.linkedin_url AS lead_url,
        leads.picture_url AS lead_picture, proposals.id AS proposal_id,
        proposals.status AS proposal_status
    FROM activities
    JOIN leads ON leads.id = activities.lead_id
    LEFT JOIN proposals ON proposals.activity_id = activities.id";

/// Which activities wait for the user's review, as a condition on `activities`, `leads` and
/// `proposals` ([`Activities::to_review`]).
const TO_REVIEW: &str = "activities.done_at IS NULL AND leads.removed_at IS NULL
     AND proposals.status = 'written'";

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
    /// How a post is doing, as last counted; `None` for a comment, and for a post whose item
    /// had no counts.
    pub engagement: Option<Counted>,
    /// When we first saw it.
    pub created_at: i64,
    /// When the user first saw it in the feed; `None` while it is new to them.
    pub seen_at: Option<i64>,
    /// When the user marked it done, having engaged with it or chosen not to; `None` while it
    /// waits in their review.
    pub done_at: Option<i64>,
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
            created_at: row.get("created_at")?,
            seen_at: row.get("seen_at")?,
            done_at: row.get("done_at")?,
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

// The column a kind of reaction is counted in: `like` → `like_count`.
fn count_column(reaction: Reaction) -> String {
    format!("{}_count", reaction.as_str())
}

/// Which activities the feed shows; every field left `None` (or empty) widens it. Sent by the
/// window, so its fields arrive camelCase:
/// `{ "kind": "comment", "leadIds": [], "from": null, "newAsOf": null }`.
#[derive(Debug, Clone, Default, PartialEq, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FeedQuery {
    pub kind: Option<Kind>,
    /// Only these leads' activity; every lead's when empty.
    #[serde(default)]
    pub lead_ids: Vec<String>,
    /// The activity the page starts at, from the previous page's `next`; `None` for the first.
    pub from: Option<String>,
    /// Only what was new to the user at this time, in milliseconds: not seen yet, or seen since.
    /// The window passes when its "New" view opened, so a card seen while reading it stays in
    /// the list until the view opens again. `None` for every activity, seen or not.
    ///
    /// For example, with the view opened at 10:00: an activity never seen is in it, one seen at
    /// 10:05 (while reading) is in it, one seen at 9:00 is not.
    pub new_as_of: Option<i64>,
}

/// An activity as the analytics count it: when it was collected, where writing the proposal
/// answering it stands (`None` when it has none), what was done on it on LinkedIn (a comment; a
/// reaction or repost), whether something waits to go out for it, and whether the user marked it
/// done.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Collected {
    pub at: i64,
    pub proposal: Option<ProposalStatus>,
    pub commented: bool,
    pub engaged: bool,
    pub scheduled: bool,
    pub done: bool,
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
            let mut insert = transaction.prepare(
                "INSERT INTO activities (id, lead_id, scrape_id, kind, external_id, url, text,
                     occurred_at, target_url, target_text, target_author, target_author_picture,
                     target_author_url, raw, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)
                 ON CONFLICT (lead_id, kind, external_id) DO NOTHING",
            )?;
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
                 activities.done_at IS NOT NULL AS done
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
                done: row.get(5)?,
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
    /// | `comment` | the comment, urn:li:comment:(activity:…,{id}) | "7516091798717480963" |
    ///
    /// Usually one; more when two leads' runs both stored it. Empty for one no lead wrote.
    pub fn with_linkedin_id(&self, kind: Kind, linkedin_id: &str) -> rusqlite::Result<Vec<String>> {
        let connection = self.db.connection();
        let mut statement = connection.prepare(
            "SELECT id FROM activities WHERE kind = ?1 AND external_id = ?2
             ORDER BY created_at, id",
        )?;
        let rows = statement.query_map(params![kind, linkedin_id], |row| row.get(0))?;
        rows.collect()
    }

    /// Marks activities as seen by the user, now; one seen before keeps its first time. Returns
    /// how many were new to them. One transaction, so the count updates once.
    ///
    /// For example, marking [a, b] when b was already seen returns 1, and b keeps its time.
    pub fn mark_seen(&self, ids: &[String]) -> rusqlite::Result<usize> {
        let mut connection = self.db.connection();
        let transaction = connection.transaction()?;
        let time = now();
        let mut marked = 0;
        {
            let mut update = transaction
                .prepare("UPDATE activities SET seen_at = ?2 WHERE id = ?1 AND seen_at IS NULL")?;
            for id in ids {
                marked += update.execute(params![id, time])?;
            }
        }
        transaction.commit()?;
        Ok(marked)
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

    /// How many activities of the leads still on the list the user has not seen yet.
    pub fn unseen(&self) -> rusqlite::Result<i64> {
        self.db.connection().query_row(
            "SELECT count(*) FROM activities JOIN leads ON leads.id = activities.lead_id
             WHERE activities.seen_at IS NULL AND leads.removed_at IS NULL",
            [],
            |row| row.get(0),
        )
    }

    /// The activities waiting for the user's review, newest first (by when the lead posted or
    /// commented): those not marked done, of leads still on the list, whose proposal Claude has
    /// written. One still being written, or whose writing failed, waits in Writing instead.
    pub fn to_review(&self) -> rusqlite::Result<Vec<Activity>> {
        let connection = self.db.connection();
        let mut statement = connection.prepare(&format!(
            "{SELECT_ACTIVITY} WHERE {TO_REVIEW}
             ORDER BY coalesce(activities.occurred_at, activities.created_at) DESC,
                 activities.rowid DESC"
        ))?;
        let rows = statement.query_map([], Activity::from_row)?;
        rows.collect()
    }

    /// How many activities wait for the user's review ([`Self::to_review`]): the Activity tab's
    /// count.
    pub fn count_to_review(&self) -> rusqlite::Result<i64> {
        self.db.connection().query_row(
            &format!(
                "SELECT count(*) FROM activities
                 JOIN leads ON leads.id = activities.lead_id
                 LEFT JOIN proposals ON proposals.activity_id = activities.id
                 WHERE {TO_REVIEW}"
            ),
            [],
            |row| row.get(0),
        )
    }

    /// Marks an activity done at `at`: the user engaged with it, or chose not to, and it leaves
    /// their review. False for an unknown id, or one done already, which keeps its time.
    pub fn mark_done(&self, id: &str, at: i64) -> rusqlite::Result<bool> {
        let changed = self.db.connection().execute(
            "UPDATE activities SET done_at = ?2 WHERE id = ?1 AND done_at IS NULL",
            params![id, at],
        )?;
        Ok(changed == 1)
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
        // The leads go in as one JSON array, `["id1","id2"]`, which SQLite's json_each reads as
        // rows: one parameter, however many leads. Null when there are none: every lead.
        let lead_ids = (!query.lead_ids.is_empty())
            .then(|| serde_json::to_string(&query.lead_ids))
            .transpose()
            .map_err(|error| rusqlite::Error::ToSqlConversionFailure(Box::new(error)))?;
        let connection = self.db.connection();
        let mut statement = connection.prepare(&format!(
            "{SELECT_ACTIVITY}
             WHERE leads.removed_at IS NULL
               AND (?1 IS NULL OR activities.kind = ?1)
               AND (?2 IS NULL OR activities.lead_id IN (SELECT value FROM json_each(?2)))
               AND (?3 IS NULL OR (activities.created_at, activities.rowid) <= (
                     SELECT start.created_at, start.rowid FROM activities AS start
                     WHERE start.id = ?3))
               AND (?5 IS NULL OR activities.seen_at IS NULL OR activities.seen_at >= ?5)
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
                query.new_as_of,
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
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Database;
    use crate::models::scrapes::Source;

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

    #[test]
    fn counts_what_the_user_has_not_seen_and_marks_it_seen_once() {
        let db = Database::open_in_memory().unwrap();
        let (lead_id, scrape_id) = setup(&db, "linkedin.com/in/jane");
        db.activities()
            .record(&lead_id, &scrape_id, &[post("a"), post("b"), post("c")])
            .unwrap();
        let page = db.activities().feed(&FeedQuery::default(), 10).unwrap();
        let id = |external: &str| {
            page.activities
                .iter()
                .find(|activity| activity.external_id_for_test() == external)
                .map(|activity| activity.id.clone())
                .unwrap()
        };
        assert!(
            page.activities
                .iter()
                .all(|activity| activity.seen_at.is_none())
        );
        assert_eq!(db.activities().unseen().unwrap(), 3);

        assert_eq!(db.activities().mark_seen(&[id("a"), id("b")]).unwrap(), 2);
        let first = db.activities().get(&id("a")).unwrap().unwrap().seen_at;
        assert_eq!(db.activities().mark_seen(&[id("a"), id("c")]).unwrap(), 1);

        assert_eq!(db.activities().unseen().unwrap(), 0);
        assert_eq!(
            db.activities().get(&id("a")).unwrap().unwrap().seen_at,
            first
        );
        assert_eq!(db.activities().mark_seen(&["nope".to_string()]).unwrap(), 0);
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
    fn does_not_count_the_unseen_activity_of_a_removed_lead() {
        let db = Database::open_in_memory().unwrap();
        let (lead_id, scrape_id) = setup(&db, "linkedin.com/in/jane");
        db.activities()
            .record(&lead_id, &scrape_id, &[post("a")])
            .unwrap();

        db.leads().remove(&lead_id).unwrap();

        assert_eq!(db.activities().unseen().unwrap(), 0);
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
    fn narrows_the_feed_to_what_was_new_when_the_view_opened() {
        let db = Database::open_in_memory().unwrap();
        let (lead_id, scrape_id) = setup(&db, "linkedin.com/in/jane");
        let found = [post("before"), post("while"), post("never")];
        db.activities()
            .record(&lead_id, &scrape_id, &found)
            .unwrap();
        // Seen at 1,000, before the view opened at 2,000; seen at 3,000, while reading it; never.
        let seen = |external: &str, at: i64| {
            db.connection()
                .execute(
                    "UPDATE activities SET seen_at = ?2 WHERE url LIKE '%/' || ?1",
                    params![external, at],
                )
                .unwrap();
        };
        seen("before", 1_000);
        seen("while", 3_000);

        let new = FeedQuery {
            new_as_of: Some(2_000),
            ..FeedQuery::default()
        };

        assert_eq!(
            ids(&db.activities().feed(&new, 10).unwrap()),
            vec!["never", "while"]
        );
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
        let query: FeedQuery = serde_json::from_str(
            r#"{"kind":"comment","leadIds":["a","b"],"from":null,"newAsOf":null}"#,
        )
        .unwrap();
        assert_eq!(query.kind, Some(Kind::Comment));
        assert_eq!(query.lead_ids, ["a", "b"]);

        assert!(serde_json::from_str::<FeedQuery>(r#"{"kind":"like"}"#).is_err());
        assert!(serde_json::from_str::<FeedQuery>(r#"{"limit":5}"#).is_err());
        // The single lead the window sent before is refused, not silently ignored.
        assert!(serde_json::from_str::<FeedQuery>(r#"{"leadId":"a"}"#).is_err());
    }
}
