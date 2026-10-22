//! What collection found: one post, comment or reaction of a lead, once however many scrapes find
//! it (`(lead_id, kind, external_id)`). Seen again, only a post's counts are refreshed. Its Apify
//! item is in R2, in the bundle of the scrape that first found it (collection.rs). See
//! migrations/0003_collection.sql.

use serde::{Deserialize, Serialize};
use worker::{D1PreparedStatement, D1Type};
use xsocial_core::activities::{Importance, Kind};
use xsocial_core::proposals::Reaction;

use super::proposals::{Holding, guarded, held};
use super::{Db, json, ms, optional};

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

/// An activity, as a lead's list shows it.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Activity {
    pub id: String,
    pub lead_id: String,
    pub scrape_id: String,
    pub kind: Kind,
    pub url: String,
    pub text: Option<String>,
    pub occurred_at: Option<i64>,
    /// The post a comment or reaction was made on.
    pub target: Option<Target>,
    /// How a post is doing, as last counted.
    pub engagement: Option<Engagement>,
    pub summary: Option<String>,
    pub importance: Option<Importance>,
    pub created_at: i64,
    pub settled_at: Option<i64>,
    pub snoozed_until: Option<i64>,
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

/// An activity as D1 answers it: flat.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Row {
    id: String,
    lead_id: String,
    scrape_id: String,
    kind: Kind,
    url: String,
    text: Option<String>,
    occurred_at: Option<i64>,
    target_url: Option<String>,
    target_text: Option<String>,
    target_author: Option<String>,
    target_author_picture: Option<String>,
    target_author_url: Option<String>,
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
    created_at: i64,
    settled_at: Option<i64>,
    snoozed_until: Option<i64>,
}

impl Row {
    fn activity(self) -> Activity {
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
        Activity {
            id: self.id,
            lead_id: self.lead_id,
            scrape_id: self.scrape_id,
            kind: self.kind,
            url: self.url,
            text: self.text,
            occurred_at: self.occurred_at,
            target,
            engagement,
            summary: self.summary,
            importance: self.importance,
            created_at: self.created_at,
            settled_at: self.settled_at,
            snoozed_until: self.snoozed_until,
        }
    }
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

const ACTIVITY: &str = "id, lead_id AS leadId, scrape_id AS scrapeId, kind, url, text,
    occurred_at AS occurredAt, target_url AS targetUrl, target_text AS targetText,
    target_author AS targetAuthor, target_author_picture AS targetAuthorPicture,
    target_author_url AS targetAuthorUrl, counted_at AS countedAt,
    reaction_count AS reactionCount, comment_count AS commentCount, share_count AS shareCount,
    like_count AS likeCount, celebrate_count AS celebrateCount, support_count AS supportCount,
    love_count AS loveCount, insightful_count AS insightfulCount, funny_count AS funnyCount,
    summary, importance, created_at AS createdAt, settled_at AS settledAt,
    snoozed_until AS snoozedUntil";

/// One page of a lead's activities, the latest stored first, and the activity the next page
/// starts at.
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
                                     thread_id, created_at)
             SELECT value ->> 'id', ?1, ?2, ?3, value ->> 'kind', value ->> 'externalId',
                    value ->> 'url', value ->> 'text', value ->> 'occurredAt',
                    value ->> 'targetUrl', value ->> 'targetText', value ->> 'targetAuthor',
                    value ->> 'targetAuthorPicture', value ->> 'targetAuthorUrl',
                    value ->> 'shareId', value ->> 'threadId', ?4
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

    /// `org`'s activity `id`.
    pub async fn get(&self, org: &str, id: &str) -> worker::Result<Option<Activity>> {
        let row: Option<Row> = self
            .db
            .statement(
                &format!("SELECT {ACTIVITY} FROM activities WHERE org_id = ?1 AND id = ?2"),
                &[D1Type::Text(org), D1Type::Text(id)],
            )?
            .first(None)
            .await?;
        Ok(row.map(Row::activity))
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

    /// Up to `limit` of `org`'s lead `lead`'s activities, the latest stored first, from the
    /// activity `from` on. An unknown `from` gives an empty page.
    pub async fn page_of_lead(
        &self,
        org: &str,
        lead: &str,
        from: Option<&str>,
        limit: usize,
    ) -> worker::Result<Page> {
        let rows: Vec<Row> = self
            .db
            .statement(
                &format!(
                    "SELECT {ACTIVITY} FROM activities
                     WHERE org_id = ?1 AND lead_id = ?2
                       AND (?3 IS NULL OR (created_at, id) <= (SELECT created_at, id FROM activities
                                                               WHERE lead_id = ?2 AND id = ?3))
                     ORDER BY created_at DESC, id DESC LIMIT ?4"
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
        let mut activities: Vec<Activity> = rows.into_iter().map(Row::activity).collect();
        let next = (activities.len() > limit)
            .then(|| activities.pop().map(|activity| activity.id))
            .flatten();
        Ok(Page { activities, next })
    }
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
}
