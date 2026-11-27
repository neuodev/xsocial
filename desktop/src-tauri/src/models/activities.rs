//! Everything a lead did on LinkedIn that a scrape collected, deduplicated: each post, comment
//! and reaction is stored once, however many runs find it again.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::media::Media;
use crate::models::engagements::Reaction;
use crate::models::leads::Stage;
use crate::models::proposals::Status as ProposalStatus;

// An activity's kind and importance, shared with the API (packages/core).
pub use xsocial_core::activities::{Importance, Kind};

/// How many activities of a list are at each level of importance, the unranked ones with medium:
/// those waiting for the user's review, or the feed's. The counts of the Activity screen's
/// sub-tabs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ImportanceCounts {
    pub high: i64,
    pub medium: i64,
    pub low: i64,
}

impl ImportanceCounts {
    /// Adds every level together: `{ high: 2, medium: 5, low: 1 }` → 8.
    pub fn sum_levels(&self) -> i64 {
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
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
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
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Engagement {
    pub reactions: i64,
    pub comments: i64,
    pub shares: i64,
    pub kinds: Vec<ReactionCount>,
}

/// How many gave the post one kind of reaction.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ReactionCount {
    pub reaction: Reaction,
    pub count: i64,
}

impl Engagement {
    /// Ranks the kinds of reactions, given in any order: the most given first, the ones nobody
    /// gave dropped. For example, like 3, love 8, celebrate 0 → love 8, like 3.
    pub fn rank_kinds(counts: impl IntoIterator<Item = ReactionCount>) -> Vec<ReactionCount> {
        let mut given_kinds: Vec<ReactionCount> = counts
            .into_iter()
            .filter(|reaction_count| reaction_count.count > 0)
            .collect();
        given_kinds.sort_by_key(|reaction_count| std::cmp::Reverse(reaction_count.count));
        given_kinds
    }
}

/// A post's engagement and when it was counted: when the run that last found the post stored
/// it. The counts only change when a run finds the post again, so they say as much about how
/// long it had been up then as about how well it does.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Counted {
    #[serde(flatten)]
    pub engagement: Engagement,
    pub counted_at: i64,
}

/// The three lists the unsettled activities fall in, by their archive and snooze at a moment:
/// waiting in the review, snoozed until later, or archived until unarchived (api/src/models/
/// activities.rs, `Shelf`).
///
/// | archived_at   | snoozed_until | at 10:00 on Oct 22 |
/// | ------------- | ------------- | ------------------ |
/// | null          | null          | waiting            |
/// | null          | Oct 22, 00:00 | waiting (woken)    |
/// | null          | Oct 23, 00:00 | snoozed            |
/// | Oct 21, 09:00 | any           | archived           |
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shelf {
    Waiting,
    Snoozed,
    Archived,
}

/// An activity in the feed, with the lead who did it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Activity {
    pub id: String,
    pub lead_id: String,
    pub lead_name: Option<String>,
    pub lead_url: String,
    /// The lead's profile picture, as the latest scrape found it.
    pub lead_picture: Option<String>,
    /// The lead's stage in the cycle from the first comment to a customer (docs/warm.md), as the
    /// API decided it, shown as its coloured icon beside their name; `None` until first decided,
    /// and from an API that sends none yet (`default`).
    #[serde(default)]
    pub lead_stage: Option<Stage>,
    /// The names of the org's lead tags on the lead ("Decision maker"), in the order the tags
    /// were added: who the lead is, beside the activity's own `tags`. Empty for an untagged
    /// lead, and from an API that sends none yet (`default`).
    #[serde(default)]
    pub lead_tags: Vec<String>,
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
    /// When the user archived it out of their review, onto its Archived shelf; `None` for one
    /// in it.
    pub archived_at: Option<i64>,
    /// The proposal answering it, and where it stands; both `None` when it has none (a reaction,
    /// or an activity collected before proposals existed). The proposal itself is read on demand.
    pub proposal_id: Option<String>,
    pub proposal_status: Option<ProposalStatus>,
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
#[derive(Debug, Clone, Copy, PartialEq, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Collected {
    pub at: i64,
    pub proposal: Option<ProposalStatus>,
    pub commented: bool,
    pub engaged: bool,
    pub scheduled: bool,
    pub settled: bool,
}

/// A page of the feed, and the activity the next page starts at; `None` after the last page.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct FeedPage {
    pub activities: Vec<Activity>,
    pub next: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_window_query_strictly() {
        let feed_query: FeedQuery =
            serde_json::from_str(r#"{"kind":"comment","leadIds":["a","b"],"from":null}"#).unwrap();
        assert_eq!(feed_query.kind, Some(Kind::Comment));
        assert_eq!(feed_query.lead_ids, ["a", "b"]);

        // The "New" view's time, from before the feed stopped tracking what was seen.
        assert!(serde_json::from_str::<FeedQuery>(r#"{"newAsOf":5}"#).is_err());
        assert!(serde_json::from_str::<FeedQuery>(r#"{"kind":"like"}"#).is_err());
        assert!(serde_json::from_str::<FeedQuery>(r#"{"limit":5}"#).is_err());
        // The single lead the window sent before is refused, not silently ignored.
        assert!(serde_json::from_str::<FeedQuery>(r#"{"leadId":"a"}"#).is_err());
    }
}
