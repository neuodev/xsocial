//! What collection found: one post, comment or reaction of a lead, once however many scrapes find
//! it (`(lead_id, kind, external_id)`). Seen again, only a post's counts are refreshed. Its Apify
//! item is in R2, in the bundle of the scrape that first found it (collection.rs); what its post
//! shows besides its text is read from the item as it is stored, and kept with it (`media`). See
//! migrations/0003_collection.sql and 0005_review.sql.
//!
//! Read as the desktop's window shows it ([`Activity`]): with its lead, its tags and its
//! proposal. Three lists: a lead's activities, the org's feed, and a member's review, the
//! unsettled activities of the leads they own whose proposal Claude wrote, each waiting, snoozed
//! or archived ([`Shelf`]). A deleted one (`removed_at`, migrations/0034_archive.sql) is in none
//! of them; its row stays, so a run finding it again adds none.

use serde::{Deserialize, Serialize};
use worker::{D1PreparedStatement, D1Result, D1Type};
use xsocial_core::activities::{Importance, Kind};
use xsocial_core::engagements::Reaction;
use xsocial_core::media::Media;
use xsocial_core::proposals::Status as ProposalStatus;
use xsocial_core::stages::stage::Stage;

use super::proposals::{Holding, guarded, held};
use super::{Db, changes, json, ms, optional};

pub struct Activities<'a> {
    pub(super) db: &'a Db,
}

/// An activity about to be stored, as the desktop read it from its Apify item.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NewActivity {
    /// Its id, if it is new.
    pub id: String,
    pub kind: Kind,
    pub external_id: String,
    pub url: String,
    pub text: Option<String>,
    pub occurred_at: Option<i64>,
    pub target_url: Option<String>,
    pub target_text: Option<String>,
    pub target_author: Option<String>,
    pub target_author_picture: Option<String>,
    pub target_author_url: Option<String>,
    pub share_id: Option<String>,
    pub thread_id: Option<String>,
    /// What its post shows besides its text, read from its item, every image kept.
    pub media: Media,
}

/// A post's counts as one scrape saw them.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Counts {
    pub external_id: String,
    pub reactions: i64,
    pub comments: i64,
    pub shares: i64,
    pub like: i64,
    pub celebrate: i64,
    pub support: i64,
    pub love: i64,
    pub insightful: i64,
    pub funny: i64,
}

/// An activity, as the desktop's `Activity` (desktop/src-tauri/src/models/activities.rs): with
/// the lead who did it, and its owner, whose review it is in.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Activity {
    pub id: String,
    pub lead_id: String,
    pub lead_name: Option<String>,
    pub lead_url: String,
    /// The lead's profile picture, as the latest scrape found it.
    pub lead_picture: Option<String>,
    /// The lead's stage in the cycle from the first comment to a customer (docs/warm.md), shown
    /// as its coloured icon beside their name; `None` until first decided.
    pub lead_stage: Option<Stage>,
    /// The names of the org's lead tags on the lead ("Decision maker"), in the order the tags
    /// were added: who the lead is, beside the activity's own tags (what it is about).
    pub lead_tags: Vec<String>,
    pub owner_id: String,
    pub kind: Kind,
    pub url: String,
    pub text: Option<String>,
    pub occurred_at: Option<i64>,
    /// The post a comment or reaction was made on.
    pub target: Option<Target>,
    /// What its post shows besides its text, the images whose links expired left out.
    pub media: Media,
    /// What a post is about, written with its proposal; `None` for a comment, and until then.
    pub summary: Option<String>,
    /// How much it matters, judged with its proposal; `None` until then.
    pub importance: Option<Importance>,
    /// The names of the org's tags Claude attached to it, in the order they were added.
    pub tags: Vec<String>,
    /// How a post is doing, as last counted.
    pub engagement: Option<Engagement>,
    pub created_at: i64,
    /// When its lead's owner settled it; `None` while it waits in their review.
    pub settled_at: Option<i64>,
    /// Until when its lead's owner snoozed it; `None` for one never snoozed, or woken since.
    pub snoozed_until: Option<i64>,
    /// When its lead's owner archived it, out of their review; `None` for one in it.
    pub archived_at: Option<i64>,
    /// The proposal answering it, and where writing it stands; `None` for a reaction.
    pub proposal_id: Option<String>,
    pub proposal_status: Option<ProposalStatus>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Target {
    pub url: String,
    pub text: Option<String>,
    pub author: Option<String>,
    pub author_picture: Option<String>,
    pub author_url: Option<String>,
}

/// A post's reactions in all, comments and reposts, and its reactions by kind, the most given
/// first, those nobody gave left out.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Engagement {
    pub reactions: i64,
    pub comments: i64,
    pub shares: i64,
    pub kinds: Vec<ReactionCount>,
    pub counted_at: i64,
}

#[derive(Debug, Serialize)]
pub struct ReactionCount {
    pub reaction: Reaction,
    pub count: i64,
}

/// How many activities of a list are at each level of importance, the unranked ones with medium,
/// as the review files them: the counts of the review's and the feed's sub-tabs.
#[derive(Debug, Deserialize, Serialize)]
pub struct ImportanceCounts {
    pub high: i64,
    pub medium: i64,
    pub low: i64,
}

/// What a member's review is narrowed to, each list keeping an activity matching any of its
/// values, and every activity while it is empty: the levels of importance kept (the unranked
/// ones as medium), and the lead tags kept, by id (an activity of a lead tagged with any).
///
/// `{ importances: [High, Low], lead_tags: ["t1"] }` keeps the high and low activities of the
/// leads tagged t1; the default keeps all.
#[derive(Debug, Default)]
pub struct ReviewFilter {
    pub importances: Vec<Importance>,
    pub lead_tags: Vec<String>,
}

impl ReviewFilter {
    /// Writes the importances kept as the JSON array the query reads (`["high","low"]`), or
    /// `None`, keeping every level, when none is; the caller binds it with `optional`.
    fn write_importances(&self) -> worker::Result<Option<String>> {
        let names: Vec<&str> = self
            .importances
            .iter()
            .map(|level| level.as_str())
            .collect();
        write_json_list(&names)
    }

    /// Writes the lead tags kept as the JSON array the query reads (`["t1"]`), or `None`,
    /// keeping every lead, when none is.
    fn write_lead_tags(&self) -> worker::Result<Option<String>> {
        write_json_list(&self.lead_tags)
    }
}

/// Writes `values` as a JSON array, what `json_each` reads, or `None` for none.
fn write_json_list<T: Serialize>(values: &[T]) -> worker::Result<Option<String>> {
    if values.is_empty() {
        return Ok(None);
    }
    json(values).map(Some)
}

/// The condition keeping the activities of one of the importances bound at `placeholder` (a
/// JSON array), or all when it is null.
fn keep_importances(placeholder: &str) -> String {
    format!(
        "({placeholder} IS NULL OR {IMPORTANCE} IN (SELECT value FROM json_each({placeholder})))"
    )
}

/// The condition keeping the activities of a lead tagged with one of the lead tags bound at
/// `placeholder` (a JSON array of ids), or all when it is null.
fn keep_lead_tags(placeholder: &str) -> String {
    format!(
        "({placeholder} IS NULL OR EXISTS (
             SELECT 1 FROM lead_tag_links
             WHERE lead_tag_links.lead_id = leads.id
               AND lead_tag_links.tag_id IN (SELECT value FROM json_each({placeholder}))))"
    )
}

/// Writes the `FROM … WHERE` of a member's review on the shelf `shelved` (its condition), with
/// `extra_join` after the leads' join ("" for none): `?1` the org, `?2` the owner, `?3` the
/// moment the shelf is read at.
fn write_reviewed(shelved: &str, extra_join: &str) -> String {
    format!(
        "FROM activities
         JOIN leads ON leads.id = activities.lead_id
         {extra_join}
         LEFT JOIN proposals ON proposals.activity_id = activities.id
         WHERE activities.org_id = ?1 AND leads.owner_id = ?2 AND {UNSETTLED} AND {shelved}"
    )
}

/// A page of a member's review asked for: theirs in `org`, on `shelf`, narrowed by `filter`, at
/// most `limit` from the activity `from` on, as read at `now`.
pub struct ReviewAsked<'a> {
    pub org: &'a str,
    pub owner: &'a str,
    pub shelf: Shelf,
    pub filter: &'a ReviewFilter,
    pub from: Option<&'a str>,
    pub limit: usize,
    pub now: i64,
}

/// How many activities of a member's review are at each level of importance, and of a lead
/// with each lead tag, as a filter menu counts them: each under the other's filter only, so a
/// level's count says what ticking it would add.
///
/// ```json
/// { "high": 2, "medium": 5, "low": 1, "countByLeadTag": { "t1": 3, "t2": 1 } }
/// ```
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReviewCounts {
    #[serde(flatten)]
    pub by_importance: ImportanceCounts,
    /// By lead tag id; a tag on none of the activities is left out. An activity of a lead with
    /// two tags counts under both.
    pub count_by_lead_tag: std::collections::BTreeMap<String, i64>,
}

/// One lead tag's count, as D1 answers [`Activities::review_counts`]'s second query.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct LeadTagCountRow {
    tag_id: String,
    count: i64,
}

/// The three lists a member's unsettled activities fall in, by their archive and snooze at a
/// moment: waiting in the review, snoozed until later, or archived, put aside until unarchived.
///
/// | archived_at   | snoozed_until | at 10:00 on Oct 22 |
/// | ------------- | ------------- | ------------------ |
/// | null          | null          | waiting            |
/// | null          | Oct 22, 00:00 | waiting (woken)    |
/// | null          | Oct 23, 00:00 | snoozed            |
/// | Oct 21, 09:00 | any           | archived           |
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Shelf {
    Waiting,
    Snoozed,
    Archived,
}

impl Shelf {
    /// The condition on `activities` for this list, `now` being the SQL placeholder of the moment
    /// it is read at ("?3").
    fn condition(self, now: &str) -> String {
        match self {
            // A `\` at a line's end joins it to the next without the indent, as one line.
            Shelf::Waiting => format!(
                "activities.archived_at IS NULL \
                 AND (activities.snoozed_until IS NULL OR activities.snoozed_until <= {now})"
            ),
            Shelf::Snoozed => {
                format!("activities.archived_at IS NULL AND activities.snoozed_until > {now}")
            }
            // The moment means nothing here, but stays in the condition, as D1 refuses a value
            // bound to no placeholder.
            Shelf::Archived => format!("activities.archived_at IS NOT NULL AND {now} IS {now}"),
        }
    }
}

/// One bulk update of a member's activities (settling, snoozing: [`Activities::settle_many`],
/// [`Activities::snooze_many`]): `owner`'s unsettled activities in `org` that `selection`
/// names, as they stand at `now`.
pub struct BulkUpdate<'a> {
    pub org: &'a str,
    pub owner: &'a str,
    pub selection: ActivitySelection<'a>,
    pub now: i64,
}

/// What a bulk update sets on each activity it selects ([`Activities::set_many`]). Its texts are
/// this module's own, never the caller's.
struct BulkChange<'a> {
    /// The column set: `settled_at`, `snoozed_until` or `archived_at`.
    column: &'static str,
    /// What it is set to.
    value: D1Type<'a>,
    /// The condition, on `activities`, of the selected activities left as they are: those
    /// archived or deleted already, for archiving; `FALSE` for none.
    passed_over: &'static str,
}

/// Which of a member's unsettled activities a bulk update takes.
pub enum ActivitySelection<'a> {
    /// Those waiting in their review at `now` (not snoozed, nor archived), of one importance
    /// (the unranked ones with medium), or all of them with `None`: what the review lists.
    Waiting(Option<Importance>),
    /// These, by id, a JSON array (`["a1","a2"]`), on any shelf, as acting on one does; an id
    /// not of the member's unsettled activities is passed over.
    Ids(&'a str),
}

impl ActivitySelection<'_> {
    /// The condition on `activities` (joined to `leads` and `proposals`) selecting these, the
    /// moment being `?3` and what they name `?4`.
    fn condition(&self) -> String {
        match self {
            ActivitySelection::Waiting(_) => format!(
                "{UNSETTLED} AND {} AND (?4 IS NULL OR {IMPORTANCE} = ?4)",
                Shelf::Waiting.condition("?3")
            ),
            // The moment means nothing here, but stays in the condition, as D1 refuses a value
            // bound to no placeholder.
            ActivitySelection::Ids(_) => "activities.settled_at IS NULL AND ?3 IS ?3
                 AND activities.id IN (SELECT value FROM json_each(?4))"
                .to_string(),
        }
    }

    /// What `?4` holds: the importance kept (null for all), or the ids.
    fn value(&self) -> D1Type<'_> {
        match self {
            ActivitySelection::Waiting(importance) => optional(importance.map(Importance::as_str)),
            ActivitySelection::Ids(ids) => D1Type::Text(ids),
        }
    }
}

/// Which activities of the org's feed to list; every field left `None` widens it.
pub struct FeedAsked<'a> {
    pub kind: Option<Kind>,
    /// Only these leads' activities, as a JSON array (`["id1","id2"]`); every lead's when `None`.
    pub leads: Option<&'a str>,
    pub importance: Option<Importance>,
    /// Holding every one of these words (lower-cased) in what it says, the post it was on, or
    /// its lead's name ([`SEARCHED`]); none for every one.
    pub words: &'a [String],
}

/// What the words of a search of the feed are looked for in, lower-cased, as one text: what an
/// activity says (a post's words, a comment), the post a comment or reaction was on and its
/// author, the lead's name, and what Claude made of it. "jane hiring" finds Jane Doe's post on
/// hiring, and her comment on someone's post about it.
const SEARCHED: &str = "lower(coalesce(activities.text, '') || ' ' ||
    coalesce(activities.target_text, '') || ' ' || coalesce(activities.target_author, '') || ' ' ||
    coalesce(leads.name, '') || ' ' || coalesce(activities.summary, ''))";

/// The conditions that an activity holds each of `words`, their placeholders numbered from
/// `first` on: for 2 words from 7, " AND instr(…, ?7) > 0 AND instr(…, ?8) > 0".
fn holding(words: &[String], first: usize) -> String {
    (0..words.len())
        .map(|index| format!(" AND instr({SEARCHED}, ?{}) > 0", first + index))
        .collect()
}

/// An activity as D1 answers it: flat.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Row {
    id: String,
    lead_id: String,
    lead_name: Option<String>,
    lead_url: String,
    lead_picture: Option<String>,
    lead_stage: Option<Stage>,
    lead_tag_names: String,
    owner_id: String,
    kind: Kind,
    url: String,
    text: Option<String>,
    occurred_at: Option<i64>,
    target_url: Option<String>,
    target_text: Option<String>,
    target_author: Option<String>,
    target_author_picture: Option<String>,
    target_author_url: Option<String>,
    media: Option<String>,
    counted_at: Option<i64>,
    reaction_count: Option<i64>,
    comment_count: Option<i64>,
    share_count: Option<i64>,
    like_count: Option<i64>,
    celebrate_count: Option<i64>,
    support_count: Option<i64>,
    love_count: Option<i64>,
    insightful_count: Option<i64>,
    funny_count: Option<i64>,
    summary: Option<String>,
    importance: Option<Importance>,
    tag_names: String,
    created_at: i64,
    settled_at: Option<i64>,
    snoozed_until: Option<i64>,
    archived_at: Option<i64>,
    proposal_id: Option<String>,
    proposal_status: Option<ProposalStatus>,
}

impl Row {
    /// Turns the flat row into the activity as read at `now`: its media without the images whose
    /// links have expired, its target and counts nested, its tags read from their JSON array.
    fn into_activity(self, now: i64) -> worker::Result<Activity> {
        let media = match self.media.as_deref() {
            Some(media) => serde_json::from_str::<Media>(media)
                .map_err(|error| bad_row(&self.id, "media", error))?
                .fresh(now),
            None => Media::default(),
        };
        let tags: Vec<String> = serde_json::from_str(&self.tag_names)
            .map_err(|error| bad_row(&self.id, "tags", error))?;
        let lead_tags: Vec<String> = serde_json::from_str(&self.lead_tag_names)
            .map_err(|error| bad_row(&self.id, "lead tags", error))?;
        let target = self.target_url.map(|url| Target {
            url,
            text: self.target_text,
            author: self.target_author,
            author_picture: self.target_author_picture,
            author_url: self.target_author_url,
        });
        let kinds = [
            (Reaction::Like, self.like_count),
            (Reaction::Celebrate, self.celebrate_count),
            (Reaction::Support, self.support_count),
            (Reaction::Love, self.love_count),
            (Reaction::Insightful, self.insightful_count),
            (Reaction::Funny, self.funny_count),
        ];
        let engagement = self.counted_at.map(|counted_at| Engagement {
            reactions: self.reaction_count.unwrap_or(0),
            comments: self.comment_count.unwrap_or(0),
            shares: self.share_count.unwrap_or(0),
            kinds: by_most(kinds),
            counted_at,
        });
        Ok(Activity {
            id: self.id,
            lead_id: self.lead_id,
            lead_name: self.lead_name,
            lead_url: self.lead_url,
            lead_picture: self.lead_picture,
            lead_stage: self.lead_stage,
            lead_tags,
            owner_id: self.owner_id,
            kind: self.kind,
            url: self.url,
            text: self.text,
            occurred_at: self.occurred_at,
            target,
            media,
            summary: self.summary,
            importance: self.importance,
            tags,
            engagement,
            created_at: self.created_at,
            settled_at: self.settled_at,
            snoozed_until: self.snoozed_until,
            archived_at: self.archived_at,
            proposal_id: self.proposal_id,
            proposal_status: self.proposal_status,
        })
    }
}

/// A column of activity `id` the table's CHECKs or this module wrote, which does not read back:
/// a bug, not the user's.
fn bad_row(id: &str, column: &str, error: serde_json::Error) -> worker::Error {
    worker::Error::RustError(format!("activity {id}'s {column}: {error}"))
}

/// The kinds of reactions given, the most first: like 3, love 8, celebrate 0 → love 8, like 3.
/// Two given as often keep the order they're listed in.
fn by_most(kinds: [(Reaction, Option<i64>); 6]) -> Vec<ReactionCount> {
    let mut given: Vec<ReactionCount> = kinds
        .into_iter()
        .filter_map(|(reaction, count)| {
            count
                .filter(|count| *count > 0)
                .map(|count| ReactionCount { reaction, count })
        })
        .collect();
    given.sort_by_key(|kind| std::cmp::Reverse(kind.count));
    given
}

/// The start of every query reading activities as [`Activity`]: each with its lead and the
/// lead's stage (null until first decided) and lead tags' names, its own tags' names (each a JSON
/// array, in the order the tags were added) and its proposal.
const SELECT_ACTIVITY: &str = "SELECT activities.id, activities.lead_id AS leadId,
        leads.name AS leadName, leads.linkedin_url AS leadUrl,
        leads.picture_url AS leadPicture,
        (SELECT stages.stage FROM stages
         WHERE stages.org_id = leads.org_id AND stages.lead_id = leads.id) AS leadStage,
        (SELECT json_group_array(name) FROM (
             SELECT lead_tags.name FROM lead_tag_links
             JOIN lead_tags ON lead_tags.id = lead_tag_links.tag_id
             WHERE lead_tag_links.lead_id = leads.id
             ORDER BY lead_tags.created_at, lead_tags.id)) AS leadTagNames,
        leads.owner_id AS ownerId, activities.kind,
        activities.url, activities.text, activities.occurred_at AS occurredAt,
        activities.target_url AS targetUrl, activities.target_text AS targetText,
        activities.target_author AS targetAuthor,
        activities.target_author_picture AS targetAuthorPicture,
        activities.target_author_url AS targetAuthorUrl, activities.media,
        activities.counted_at AS countedAt, activities.reaction_count AS reactionCount,
        activities.comment_count AS commentCount, activities.share_count AS shareCount,
        activities.like_count AS likeCount, activities.celebrate_count AS celebrateCount,
        activities.support_count AS supportCount, activities.love_count AS loveCount,
        activities.insightful_count AS insightfulCount, activities.funny_count AS funnyCount,
        activities.summary, activities.importance, activities.created_at AS createdAt,
        activities.settled_at AS settledAt, activities.snoozed_until AS snoozedUntil,
        activities.archived_at AS archivedAt,
        proposals.id AS proposalId, proposals.status AS proposalStatus,
        (SELECT json_group_array(name) FROM (
             SELECT tags.name FROM activity_tags JOIN tags ON tags.id = activity_tags.tag_id
             WHERE activity_tags.activity_id = activities.id
             ORDER BY tags.created_at, tags.id)) AS tagNames
    FROM activities
    JOIN leads ON leads.id = activities.lead_id
    LEFT JOIN proposals ON proposals.activity_id = activities.id";

/// An activity's importance as the review files it: the one Claude judged, or medium for one
/// not ranked, as what fits neither high nor low.
const IMPORTANCE: &str = "coalesce(activities.importance, 'medium')";

/// What is in a member's review, waiting, snoozed or archived: not settled nor deleted, of a lead
/// still on the list and not archived, its proposal written. One still being written, or whose
/// writing failed, is in none.
const UNSETTLED: &str = "activities.settled_at IS NULL AND activities.removed_at IS NULL
     AND leads.removed_at IS NULL AND leads.archived_at IS NULL
     AND proposals.status = 'written'";

/// The order of a member's review, as one key, ascending, compared as one row value to say what
/// comes from an activity on: the most important first, then newest first (by when the lead
/// posted or commented), then by id. `table` is the activities' name in the query.
fn review_key(table: &str) -> String {
    format!(
        "CASE {table}.importance WHEN 'high' THEN 0 WHEN 'low' THEN 2 ELSE 1 END,
         -coalesce({table}.occurred_at, {table}.created_at), {table}.id"
    )
}

/// What the org's feed shows, as a condition with a kind as `?2`, the leads as `?3` (a JSON
/// array) and an importance as `?4`, each null for every one: the activities not deleted of leads
/// still on the list, archived ones (and those of archived leads) too, as what was collected.
const IN_FEED: &str = "activities.org_id = ?1 AND leads.removed_at IS NULL
     AND activities.removed_at IS NULL
     AND (?2 IS NULL OR activities.kind = ?2)
     AND (?3 IS NULL OR activities.lead_id IN (SELECT value FROM json_each(?3)))
     AND (?4 IS NULL OR coalesce(activities.importance, 'medium') = ?4)";

/// Where an activity is: its kind and link, and where its Apify item is kept (in its scrape's
/// bundle in R2, under its kind and LinkedIn id: src/collection.rs, `item_key`).
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    pub kind: Kind,
    pub url: String,
    pub scrape_id: String,
    pub external_id: String,
}

/// What became of one collected activity, as the desktop's analytics count it (its
/// `models::activities::Collected`).
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Collected {
    /// When it was collected.
    pub at: i64,
    /// Where writing the proposal answering it stands; `None` when it has none.
    pub proposal: Option<ProposalStatus>,
    pub commented: bool,
    pub engaged: bool,
    pub scheduled: bool,
    pub settled: bool,
}

/// How many of something one lead had on one day: "2026-10-21", in the caller's time zone.
#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LeadDay {
    pub lead_id: String,
    pub day: String,
    pub count: i64,
}

/// A page of activities, and the activity the next page starts at; `None` after the last.
#[derive(Debug, Serialize)]
pub struct Page {
    pub activities: Vec<Activity>,
    pub next: Option<String>,
}

impl Activities<'_> {
    /// Stores `found` as `org`'s lead `lead`'s activities, found by `scrape` at `now`, in one
    /// statement: one already stored (the same lead, kind and LinkedIn id) stays as it is.
    pub fn record(
        &self,
        org: &str,
        lead: &str,
        scrape: &str,
        found: &[NewActivity],
        now: i64,
    ) -> worker::Result<D1PreparedStatement> {
        let rows = json(found)?;
        // "WHERE true" lets SQLite tell the upsert's ON CONFLICT from a join's ON.
        self.db.statement(
            "INSERT INTO activities (id, org_id, lead_id, scrape_id, kind, external_id, url, text,
                                     occurred_at, target_url, target_text, target_author,
                                     target_author_picture, target_author_url, share_id,
                                     thread_id, media, created_at)
             SELECT value ->> 'id', ?1, ?2, ?3, value ->> 'kind', value ->> 'externalId',
                    value ->> 'url', value ->> 'text', value ->> 'occurredAt',
                    value ->> 'targetUrl', value ->> 'targetText', value ->> 'targetAuthor',
                    value ->> 'targetAuthorPicture', value ->> 'targetAuthorUrl',
                    value ->> 'shareId', value ->> 'threadId', value -> 'media', ?4
             FROM json_each(?5) WHERE true
             ON CONFLICT (lead_id, kind, external_id) DO NOTHING",
            &[
                D1Type::Text(org),
                D1Type::Text(lead),
                D1Type::Text(scrape),
                ms(now),
                D1Type::Text(&rows),
            ],
        )
    }

    /// Sets the counts of `org`'s lead `lead`'s posts, new or seen before, as `counts` saw them
    /// at `now`, in one statement.
    pub fn count(
        &self,
        org: &str,
        lead: &str,
        counts: &[Counts],
        now: i64,
    ) -> worker::Result<D1PreparedStatement> {
        let rows = json(counts)?;
        self.db.statement(
            "UPDATE activities SET counted_at = ?3,
                 reaction_count = seen.value ->> 'reactions',
                 comment_count = seen.value ->> 'comments',
                 share_count = seen.value ->> 'shares',
                 like_count = seen.value ->> 'like',
                 celebrate_count = seen.value ->> 'celebrate',
                 support_count = seen.value ->> 'support',
                 love_count = seen.value ->> 'love',
                 insightful_count = seen.value ->> 'insightful',
                 funny_count = seen.value ->> 'funny'
             FROM json_each(?4) AS seen
             WHERE activities.org_id = ?1 AND activities.lead_id = ?2
               AND activities.kind = 'post'
               AND activities.external_id = seen.value ->> 'externalId'",
            &[
                D1Type::Text(org),
                D1Type::Text(lead),
                ms(now),
                D1Type::Text(&rows),
            ],
        )
    }

    /// `org`'s activity `id`, as read at `now`, whether or not its lead is still on the list.
    pub async fn get(&self, org: &str, id: &str, now: i64) -> worker::Result<Option<Activity>> {
        let row: Option<Row> = self
            .db
            .statement(
                &format!("{SELECT_ACTIVITY} WHERE activities.org_id = ?1 AND activities.id = ?2"),
                &[D1Type::Text(org), D1Type::Text(id)],
            )?
            .first(None)
            .await?;
        row.map(|row| row.into_activity(now)).transpose()
    }

    /// Where `org`'s activity `id` is, as the publisher needs it to answer it on LinkedIn: its
    /// kind, its link, and where its Apify item is (the scrape that first found it, and its
    /// LinkedIn id).
    pub async fn item(&self, org: &str, id: &str) -> worker::Result<Option<Item>> {
        self.db
            .statement(
                "SELECT kind, url, scrape_id AS scrapeId, external_id AS externalId
                 FROM activities WHERE org_id = ?1 AND id = ?2",
                &[D1Type::Text(org), D1Type::Text(id)],
            )?
            .first(None)
            .await
    }

    /// `org`'s activities among `ids` (a JSON array of ids), as read at `now`, in no particular
    /// order: those a page of schedules is about. An id not of `org`'s matches nothing.
    pub async fn among(&self, org: &str, ids: &str, now: i64) -> worker::Result<Vec<Activity>> {
        let result = self.among_statement(org, ids)?.all().await?;
        among_from(&result, now)
    }

    /// The statement [`Self::among`] runs, to send in a batch with others (review.rs,
    /// `cards_of`); its rows read by [`among_from`].
    pub fn among_statement(&self, org: &str, ids: &str) -> worker::Result<D1PreparedStatement> {
        self.db.statement(
            &format!(
                "{SELECT_ACTIVITY}
                 WHERE activities.org_id = ?1
                   AND activities.id IN (SELECT value FROM json_each(?2))"
            ),
            &[D1Type::Text(org), D1Type::Text(ids)],
        )
    }

    /// Sets what Claude made of `org`'s activity `activity` with proposal `proposal`'s answer:
    /// its summary and its importance, each only when given (a reply's activity has no summary;
    /// importance only when the user described its levels). Only while `holding` holds
    /// ([`held`]), for the writer's batch.
    pub fn judge(
        &self,
        org: &str,
        proposal: &str,
        holding: Holding,
        activity: &str,
        summary: Option<&str>,
        importance: Option<Importance>,
    ) -> worker::Result<D1PreparedStatement> {
        let [org_value, proposal_value, holding_value] = guarded(org, proposal, &holding);
        self.db.statement(
            &format!(
                "UPDATE activities
                 SET summary = coalesce(?5, summary), importance = coalesce(?6, importance)
                 WHERE org_id = ?1 AND id = ?4 AND {}",
                held(holding)
            ),
            &[
                org_value,
                proposal_value,
                holding_value,
                D1Type::Text(activity),
                optional(summary),
                optional(importance.map(Importance::as_str)),
            ],
        )
    }

    /// Up to `limit` of `org`'s lead `lead`'s activities, the latest done first (when the lead
    /// did it, or when it was stored, for a reaction, which has no time), from the activity
    /// `from` on, as read at `now`, none deleted. An unknown `from` gives an empty page.
    pub async fn page_of_lead(
        &self,
        org: &str,
        lead: &str,
        from: Option<&str>,
        limit: usize,
        now: i64,
    ) -> worker::Result<Page> {
        let rows: Vec<Row> = self
            .db
            .statement(
                &format!(
                    "{SELECT_ACTIVITY}
                     WHERE activities.org_id = ?1 AND activities.lead_id = ?2
                       AND activities.removed_at IS NULL
                       AND (?3 IS NULL
                            OR (coalesce(activities.occurred_at, activities.created_at),
                                activities.id) <= (
                                 SELECT coalesce(occurred_at, created_at), id FROM activities
                                 WHERE lead_id = ?2 AND id = ?3))
                     ORDER BY coalesce(activities.occurred_at, activities.created_at) DESC,
                              activities.id DESC
                     LIMIT ?4"
                ),
                &[
                    D1Type::Text(org),
                    D1Type::Text(lead),
                    optional(from),
                    D1Type::Integer((limit + 1) as i32),
                ],
            )?
            .all()
            .await?
            .results()?;
        page(rows, limit, now)
    }

    /// Lists a page of a member's review, as `asked`: the unsettled activities of the leads they
    /// own whose proposal Claude wrote, on its shelf, narrowed by its filter (importances, lead
    /// tags), the most important first, then newest first, from the activity `from` on.
    ///
    /// For a low post from today, a high one from yesterday and an unranked one from an hour
    /// ago: the high one, the unranked one, then the low one; filtered to high and low, the high
    /// one then the low one. Paged by an activity, which keeps its place in the order once
    /// settled, so the next page starts where it should.
    pub async fn review(&self, asked: &ReviewAsked<'_>) -> worker::Result<Page> {
        let (order, start) = (review_key("activities"), review_key("start"));
        let shelved = asked.shelf.condition("?3");
        let (importances_kept, lead_tags_kept) = (keep_importances("?4"), keep_lead_tags("?5"));
        let importances = asked.filter.write_importances()?;
        let lead_tags = asked.filter.write_lead_tags()?;
        let rows: Vec<Row> = self
            .db
            .statement(
                &format!(
                    "{SELECT_ACTIVITY}
                     WHERE activities.org_id = ?1 AND leads.owner_id = ?2 AND {UNSETTLED}
                       AND {shelved} AND {importances_kept} AND {lead_tags_kept}
                       AND (?6 IS NULL OR ({order}) >= (
                             SELECT {start} FROM activities AS start
                             WHERE start.org_id = ?1 AND start.id = ?6))
                     ORDER BY {order} LIMIT ?7"
                ),
                &[
                    D1Type::Text(asked.org),
                    D1Type::Text(asked.owner),
                    ms(asked.now),
                    optional(importances.as_deref()),
                    optional(lead_tags.as_deref()),
                    optional(asked.from),
                    D1Type::Integer((asked.limit + 1) as i32),
                ],
            )?
            .all()
            .await?
            .results()?;
        page(rows, asked.limit, asked.now)
    }

    /// Counts a member's review on `asked`'s shelf, as a filter menu counts it: at each level of
    /// importance under its lead tag filter, and by lead tag under its importance filter (its
    /// `from` and `limit` unused). With a high post of a lead tagged t1 and a low one of an
    /// untagged lead, filtered to high: `{ high: 1, medium: 0, low: 1, t1: 1 }`.
    pub async fn review_counts(&self, asked: &ReviewAsked<'_>) -> worker::Result<ReviewCounts> {
        let shelved = asked.shelf.condition("?3");
        let importances = asked.filter.write_importances()?;
        let lead_tags = asked.filter.write_lead_tags()?;
        let reviewed = write_reviewed(&shelved, "");
        let lead_tags_kept = keep_lead_tags("?4");
        let by_importance = self
            .counts(
                &format!("{reviewed} AND {lead_tags_kept}"),
                &[
                    D1Type::Text(asked.org),
                    D1Type::Text(asked.owner),
                    ms(asked.now),
                    optional(lead_tags.as_deref()),
                ],
            )
            .await?;
        // Each activity once per tag of its lead, so grouping by tag counts each tag's.
        let reviewed_by_tag = write_reviewed(
            &shelved,
            "JOIN lead_tag_links ON lead_tag_links.lead_id = leads.id",
        );
        let importances_kept = keep_importances("?4");
        let lead_tag_rows: Vec<LeadTagCountRow> = self
            .db
            .statement(
                &format!(
                    "SELECT lead_tag_links.tag_id AS tagId, count(*) AS count
                     {reviewed_by_tag} AND {importances_kept}
                     GROUP BY lead_tag_links.tag_id"
                ),
                &[
                    D1Type::Text(asked.org),
                    D1Type::Text(asked.owner),
                    ms(asked.now),
                    optional(importances.as_deref()),
                ],
            )?
            .all()
            .await?
            .results()?;
        Ok(ReviewCounts {
            by_importance,
            count_by_lead_tag: lead_tag_rows
                .into_iter()
                .map(|row| (row.tag_id, row.count))
                .collect(),
        })
    }

    /// Up to `limit` activities of `org`'s feed, as `asked`, the newest found first, from the
    /// activity `from` on, as read at `now`: those of every member's leads still on the list.
    pub async fn feed(
        &self,
        org: &str,
        asked: &FeedAsked<'_>,
        from: Option<&str>,
        limit: usize,
        now: i64,
    ) -> worker::Result<Page> {
        let mut values = vec![
            D1Type::Text(org),
            optional(asked.kind.map(Kind::as_str)),
            optional(asked.leads),
            optional(asked.importance.map(Importance::as_str)),
            optional(from),
            D1Type::Integer((limit + 1) as i32),
        ];
        values.extend(asked.words.iter().map(|word| D1Type::Text(word)));
        let holding = holding(asked.words, 7);
        let rows: Vec<Row> = self
            .db
            .statement(
                &format!(
                    "{SELECT_ACTIVITY}
                     WHERE {IN_FEED}{holding}
                       AND (?5 IS NULL OR (activities.created_at, activities.id) <= (
                             SELECT created_at, id FROM activities
                             WHERE org_id = ?1 AND id = ?5))
                     ORDER BY activities.created_at DESC, activities.id DESC LIMIT ?6"
                ),
                &values,
            )?
            .all()
            .await?
            .results()?;
        page(rows, limit, now)
    }

    /// How many activities `org`'s feed holds at each level of importance, for a kind and some
    /// leads as `asked` (its importance aside): the counts of the feed's sub-tabs.
    pub async fn feed_counts(
        &self,
        org: &str,
        asked: &FeedAsked<'_>,
    ) -> worker::Result<ImportanceCounts> {
        let mut values = vec![
            D1Type::Text(org),
            optional(asked.kind.map(Kind::as_str)),
            optional(asked.leads),
            D1Type::Null,
        ];
        values.extend(asked.words.iter().map(|word| D1Type::Text(word)));
        let holding = holding(asked.words, 5);
        self.counts(
            &format!(
                "FROM activities JOIN leads ON leads.id = activities.lead_id
                 WHERE {IN_FEED}{holding}"
            ),
            &values,
        )
        .await
    }

    /// `org`'s activities of `kind` LinkedIn names `linkedin_id`: by their own id, a post's share
    /// id, or the id its reactions and comments go to (`thread_id`). Oldest first. A repost and
    /// its original are both found by the original's thread.
    pub async fn with_linkedin_id(
        &self,
        org: &str,
        kind: Kind,
        linkedin_id: &str,
    ) -> worker::Result<Vec<String>> {
        self.ids(
            "SELECT id FROM activities
             WHERE org_id = ?1 AND kind = ?2
               AND (external_id = ?3 OR share_id = ?3 OR thread_id = ?3)
             ORDER BY created_at, id",
            &[
                D1Type::Text(org),
                D1Type::Text(kind.as_str()),
                D1Type::Text(linkedin_id),
            ],
        )
        .await
    }

    /// `org`'s activities on one post, by LinkedIn's id for it (as [`Self::with_linkedin_id`]
    /// finds a post): the post itself, a lead's repost of it, and the leads' comments on it, by
    /// their links, which name the post. Oldest first.
    ///
    /// | activity                                                            | on post 7348743038074089472 |
    /// | ------------------------------------------------------------------- | --------------------------- |
    /// | post 7348743038074089472                                            | yes                         |
    /// | comment, target_url `…/posts/jane_hiring-activity-7348743038074089472` | yes                      |
    /// | post 7348831781036400646                                            | no                          |
    pub async fn on_post(&self, org: &str, post_id: &str) -> worker::Result<Vec<String>> {
        self.ids(
            "SELECT id FROM activities
             WHERE org_id = ?1 AND (
                 (kind = 'post' AND (external_id = ?2 OR share_id = ?2 OR thread_id = ?2))
                 OR (kind = 'comment' AND (instr(target_url, ?2) > 0 OR instr(url, ?2) > 0)))
             ORDER BY created_at, id",
            &[D1Type::Text(org), D1Type::Text(post_id)],
        )
        .await
    }

    /// Up to `limit` of `org`'s lead `lead`'s activities that have an outcome for `member`,
    /// besides `except`, newest first (by when the lead posted or commented): those `member`
    /// engaged with on LinkedIn, or settled. The writer shows Claude what came of its earlier
    /// proposals for the lead. One still waiting, with nothing done on it, has none yet.
    pub async fn past(
        &self,
        org: &str,
        member: &str,
        lead: &str,
        except: Option<&str>,
        limit: usize,
        now: i64,
    ) -> worker::Result<Vec<Activity>> {
        let rows: Vec<Row> = self
            .db
            .statement(
                &format!(
                    "{SELECT_ACTIVITY}
                     WHERE activities.org_id = ?1 AND activities.lead_id = ?3
                       AND (?4 IS NULL OR activities.id <> ?4)
                       AND (activities.settled_at IS NOT NULL OR EXISTS (
                             SELECT 1 FROM engagements
                             WHERE engagements.activity_id = activities.id
                               AND engagements.member_id = ?2))
                     ORDER BY coalesce(activities.occurred_at, activities.created_at) DESC,
                              activities.id DESC
                     LIMIT ?5"
                ),
                &[
                    D1Type::Text(org),
                    D1Type::Text(member),
                    D1Type::Text(lead),
                    optional(except),
                    D1Type::Integer(limit as i32),
                ],
            )?
            .all()
            .await?
            .results()?;
        rows.into_iter().map(|row| row.into_activity(now)).collect()
    }

    /// What became of each activity collected of `owner`'s leads in `org` since `since`, oldest
    /// first, as the desktop's analytics count it (its `Collected`): its proposal's status, and
    /// whether `owner` commented on it, reacted to or reposted it, has something of it waiting
    /// to go out, or settled it.
    pub async fn collected(
        &self,
        org: &str,
        owner: &str,
        since: i64,
    ) -> worker::Result<Vec<Collected>> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Row {
            at: i64,
            proposal: Option<ProposalStatus>,
            commented: i64,
            engaged: i64,
            scheduled: i64,
            settled: i64,
        }
        let rows: Vec<Row> = self
            .db
            .statement(
                "SELECT activities.created_at AS at, proposals.status AS proposal,
                        EXISTS (SELECT 1 FROM engagements
                                WHERE engagements.activity_id = activities.id
                                  AND engagements.member_id = ?2
                                  AND engagements.part = 'comment') AS commented,
                        EXISTS (SELECT 1 FROM engagements
                                WHERE engagements.activity_id = activities.id
                                  AND engagements.member_id = ?2
                                  AND engagements.part IN ('reaction', 'repost')) AS engaged,
                        EXISTS (SELECT 1 FROM schedules
                                WHERE schedules.proposal_id = proposals.id
                                  AND schedules.member_id = ?2
                                  AND schedules.status IN ('scheduled', 'sending')) AS scheduled,
                        activities.settled_at IS NOT NULL AS settled
                 FROM activities
                 JOIN leads ON leads.id = activities.lead_id
                 LEFT JOIN proposals ON proposals.activity_id = activities.id
                 WHERE activities.org_id = ?1 AND leads.owner_id = ?2
                   AND activities.created_at >= ?3
                 ORDER BY activities.created_at, activities.id",
                &[D1Type::Text(org), D1Type::Text(owner), ms(since)],
            )?
            .all()
            .await?
            .results()?;
        Ok(rows
            .into_iter()
            .map(|row| Collected {
                at: row.at,
                proposal: row.proposal,
                commented: row.commented == 1,
                engaged: row.engaged == 1,
                scheduled: row.scheduled == 1,
                settled: row.settled == 1,
            })
            .collect())
    }

    /// How many posts and comments each of `org`'s leads made each day since `since`, by when
    /// they made it (or were found, for one with no time), its day taken `offset` milliseconds
    /// from UTC (the caller's time zone): what checking a lead brought, for the costs.
    pub async fn posted_by_day(
        &self,
        org: &str,
        since: i64,
        offset: i64,
    ) -> worker::Result<Vec<LeadDay>> {
        self.db
            .statement(
                "SELECT lead_id AS leadId,
                        date((coalesce(occurred_at, created_at) + ?3) / 1000, 'unixepoch') AS day,
                        count(*) AS count
                 FROM activities
                 WHERE org_id = ?1 AND kind IN ('post', 'comment')
                   AND coalesce(occurred_at, created_at) >= ?2
                 GROUP BY lead_id, day ORDER BY day, lead_id",
                &[D1Type::Text(org), ms(since), ms(offset)],
            )?
            .all()
            .await?
            .results()
    }

    /// The ids `sql` reads, with `values`.
    async fn ids(&self, sql: &str, values: &[D1Type<'_>]) -> worker::Result<Vec<String>> {
        #[derive(Deserialize)]
        struct Id {
            id: String,
        }
        let ids: Vec<Id> = self.db.statement(sql, values)?.all().await?.results()?;
        Ok(ids.into_iter().map(|id| id.id).collect())
    }

    /// Settles `org`'s activity `id` at `at`: its lead's owner engaged with it, or chose not to,
    /// and it leaves their review. False for an unknown id, or one settled already, which keeps
    /// its time.
    pub async fn settle(&self, org: &str, id: &str, at: i64) -> worker::Result<bool> {
        self.change(
            "UPDATE activities SET settled_at = ?3
             WHERE org_id = ?1 AND id = ?2 AND settled_at IS NULL",
            org,
            id,
            ms(at),
        )
        .await
    }

    /// Settles at `update.now` every activity `update` selects, in one statement however many
    /// they are, and returns their ids, in no particular order. One settled already keeps its
    /// time and is not among them: 2,357 waiting, settled with `ActivitySelection::Waiting(None)`
    /// → their 2,357 ids; asked again → none.
    pub async fn settle_many(&self, update: &BulkUpdate<'_>) -> worker::Result<Vec<String>> {
        let settling = BulkChange {
            column: "settled_at",
            value: ms(update.now),
            passed_over: "FALSE",
        };
        self.set_many(update, settling).await
    }

    /// Snoozes until `until` every activity `update` selects, in one statement however many they
    /// are, out of the review until then; one snoozed already moves to `until`. Returns their
    /// ids, in no particular order.
    pub async fn snooze_many(
        &self,
        update: &BulkUpdate<'_>,
        until: i64,
    ) -> worker::Result<Vec<String>> {
        let snoozing = BulkChange {
            column: "snoozed_until",
            value: ms(until),
            passed_over: "FALSE",
        };
        self.set_many(update, snoozing).await
    }

    /// Archives at `update.now` every activity `update` selects, in one statement however many
    /// they are: out of its lead's owner's review, on their Archived shelf, snoozed or not. One
    /// archived already keeps its time, and one deleted stays deleted: neither is among the ids
    /// returned. 952 waiting, archived with `ActivitySelection::Waiting(None)` → their 952 ids;
    /// asked again → none.
    pub async fn archive_many(&self, update: &BulkUpdate<'_>) -> worker::Result<Vec<String>> {
        let archiving = BulkChange {
            column: "archived_at",
            value: ms(update.now),
            passed_over: "activities.archived_at IS NOT NULL OR activities.removed_at IS NOT NULL",
        };
        self.set_many(update, archiving).await
    }

    /// Sets `change.column` to `change.value` on every activity `update` selects but those
    /// `change.passed_over` names, in one statement, and returns their ids.
    async fn set_many(
        &self,
        update: &BulkUpdate<'_>,
        change: BulkChange<'_>,
    ) -> worker::Result<Vec<String>> {
        // The outer `activities` is the table updated; the inner, in the subquery, the one
        // joined to its lead and proposal to pick the rows.
        let sql = format!(
            "UPDATE activities SET {} = ?5
             WHERE id IN (
                 SELECT activities.id FROM activities
                 JOIN leads ON leads.id = activities.lead_id
                 LEFT JOIN proposals ON proposals.activity_id = activities.id
                 WHERE activities.org_id = ?1 AND leads.owner_id = ?2 AND {}
                   AND NOT ({}))
             RETURNING id",
            change.column,
            update.selection.condition(),
            change.passed_over,
        );
        self.ids(
            &sql,
            &[
                D1Type::Text(update.org),
                D1Type::Text(update.owner),
                ms(update.now),
                update.selection.value(),
                change.value,
            ],
        )
        .await
    }

    /// Sets how much `org`'s activity `id` matters, over what Claude judged, as its lead's owner
    /// asked. False for an unknown id.
    pub async fn set_importance(
        &self,
        org: &str,
        id: &str,
        importance: Importance,
    ) -> worker::Result<bool> {
        self.change(
            "UPDATE activities SET importance = ?3 WHERE org_id = ?1 AND id = ?2",
            org,
            id,
            D1Type::Text(importance.as_str()),
        )
        .await
    }

    /// Snoozes `org`'s activity `id` until `until`, out of the review until then; again on one
    /// snoozed already moves it. False for an unknown id, or one settled, no longer in the review
    /// to snooze.
    pub async fn snooze(&self, org: &str, id: &str, until: i64) -> worker::Result<bool> {
        self.change(
            "UPDATE activities SET snoozed_until = ?3
             WHERE org_id = ?1 AND id = ?2 AND settled_at IS NULL",
            org,
            id,
            ms(until),
        )
        .await
    }

    /// Wakes `org`'s snoozed activity `id`: back in the review now. False for an unknown id, or
    /// one not snoozed.
    pub async fn wake(&self, org: &str, id: &str) -> worker::Result<bool> {
        self.change(
            "UPDATE activities SET snoozed_until = NULL
             WHERE org_id = ?1 AND id = ?2 AND snoozed_until IS NOT NULL AND ?3 IS NULL",
            org,
            id,
            D1Type::Null,
        )
        .await
    }

    /// Archives `org`'s activity `id` at `at`: out of its lead's owner's review, on their
    /// Archived shelf, snoozed or not. False for an unknown id, or one settled, deleted or
    /// archived already.
    pub async fn archive(&self, org: &str, id: &str, at: i64) -> worker::Result<bool> {
        self.change(
            "UPDATE activities SET archived_at = ?3
             WHERE org_id = ?1 AND id = ?2 AND settled_at IS NULL AND removed_at IS NULL
               AND archived_at IS NULL",
            org,
            id,
            ms(at),
        )
        .await
    }

    /// Unarchives `org`'s archived activity `id`: back in the review now, waiting, its snooze
    /// dropped. False for an unknown id, or one not archived, or deleted.
    pub async fn unarchive(&self, org: &str, id: &str) -> worker::Result<bool> {
        self.change(
            "UPDATE activities SET archived_at = NULL, snoozed_until = NULL
             WHERE org_id = ?1 AND id = ?2 AND archived_at IS NOT NULL AND removed_at IS NULL
               AND ?3 IS NULL",
            org,
            id,
            D1Type::Null,
        )
        .await
    }

    /// Deletes `org`'s activity `id` at `at`, archived or not: out of every list, its row kept so
    /// a run finding it again adds none. False for an unknown id, or one deleted already.
    pub async fn remove(&self, org: &str, id: &str, at: i64) -> worker::Result<bool> {
        self.change(
            "UPDATE activities SET removed_at = ?3
             WHERE org_id = ?1 AND id = ?2 AND removed_at IS NULL",
            org,
            id,
            ms(at),
        )
        .await
    }

    /// Runs `sql` on `org`'s activity `id`, with `value` as `?3`; whether it changed it.
    async fn change(
        &self,
        sql: &str,
        org: &str,
        id: &str,
        value: D1Type<'_>,
    ) -> worker::Result<bool> {
        let result = self
            .db
            .statement(sql, &[D1Type::Text(org), D1Type::Text(id), value])?
            .run()
            .await?;
        Ok(changes(&result)? == 1)
    }

    /// The counts by importance of the activities `from` (the query after the SELECT) reads.
    async fn counts(&self, from: &str, values: &[D1Type<'_>]) -> worker::Result<ImportanceCounts> {
        let counts: Option<ImportanceCounts> = self
            .db
            .statement(
                &format!(
                    "SELECT count(*) FILTER (WHERE {IMPORTANCE} = 'high') AS high,
                            count(*) FILTER (WHERE {IMPORTANCE} = 'medium') AS medium,
                            count(*) FILTER (WHERE {IMPORTANCE} = 'low') AS low
                     {from}"
                ),
                values,
            )?
            .first(None)
            .await?;
        counts.ok_or_else(|| worker::Error::RustError("a count gave no row".into()))
    }
}

/// The activities of `result`, the answer to [`Activities::among_statement`], as read at `now`.
pub fn among_from(result: &D1Result, now: i64) -> worker::Result<Vec<Activity>> {
    let rows: Vec<Row> = result.results()?;
    rows.into_iter().map(|row| row.into_activity(now)).collect()
}

/// A page of `limit` from `rows`, read with one more than it holds: if that one came, it is
/// where the next page starts.
fn page(rows: Vec<Row>, limit: usize, now: i64) -> worker::Result<Page> {
    let mut activities = rows
        .into_iter()
        .map(|row| row.into_activity(now))
        .collect::<worker::Result<Vec<_>>>()?;
    let next = (activities.len() > limit)
        .then(|| activities.pop().map(|activity| activity.id))
        .flatten();
    Ok(Page { activities, next })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_the_reactions_given_the_most_first() {
        let kinds = [
            (Reaction::Like, Some(3)),
            (Reaction::Celebrate, Some(0)),
            (Reaction::Support, None),
            (Reaction::Love, Some(8)),
            (Reaction::Insightful, Some(3)),
            (Reaction::Funny, Some(0)),
        ];

        let given: Vec<_> = by_most(kinds)
            .into_iter()
            .map(|kind| (kind.reaction, kind.count))
            .collect();

        assert_eq!(
            given,
            [
                (Reaction::Love, 8),
                (Reaction::Like, 3),
                (Reaction::Insightful, 3)
            ]
        );
    }

    #[test]
    fn reads_a_shelf_as_of_a_moment() {
        assert_eq!(
            Shelf::Waiting.condition("?3"),
            "activities.archived_at IS NULL \
             AND (activities.snoozed_until IS NULL OR activities.snoozed_until <= ?3)"
        );
        assert_eq!(
            Shelf::Snoozed.condition("?3"),
            "activities.archived_at IS NULL AND activities.snoozed_until > ?3"
        );
        assert_eq!(
            Shelf::Archived.condition("?3"),
            "activities.archived_at IS NOT NULL AND ?3 IS ?3"
        );
    }
}
