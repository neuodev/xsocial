//! The org's activities as its members review them, on the API (api/src/review.rs): each
//! member's review of their own leads' activities (waiting, snoozed or archived), archiving,
//! unarchiving and deleting one, the org's feed, one activity, and an
//! activity as the review shows it, with its proposal and the member's own schedules,
//! engagements and their responses: its card. A page's cards come in one request.

use futures_util::future::try_join_all;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::cloud::segment;
use crate::models::activities::{
    Activity, FeedPage, FeedQuery, Importance, ImportanceCounts, Kind, Shelf,
};
use crate::models::engagements::Engagement;
use crate::models::proposals::Proposal;
use crate::models::responses::Response;
use crate::models::schedules::Schedule;
use crate::remote::{Remote, query};
use crate::state::{ActivityCard, CardPage, Error};

/// The most activities one request asks the cards of (api/src/review.rs, `MAX_CARDS`).
pub const MAX_CARDS: usize = 100;

/// The most activities one bulk settle or snooze names by id (api/src/review.rs,
/// `MAX_SELECTED_IDS`).
pub const MAX_SELECTED_IDS: usize = 1000;

/// Which of the user's activities a bulk settle or snooze takes (api/src/review.rs,
/// `SelectionAsked`).
#[derive(Clone, Copy)]
pub enum ActivitySelection<'a> {
    /// Those waiting in their review, of one importance, or all of them with `None`.
    Waiting(Option<Importance>),
    /// These, by id, on any shelf.
    Ids(&'a [String]),
}

/// What a bulk update answers: the ids it updated, in no particular order.
#[derive(Deserialize)]
struct UpdatedIds {
    ids: Vec<String>,
}

/// The review's shelf as the API names it.
fn shelf(shelf: Shelf) -> &'static str {
    match shelf {
        Shelf::Waiting => "waiting",
        Shelf::Snoozed => "snoozed",
        Shelf::Archived => "archived",
    }
}

#[derive(Deserialize)]
struct Cards {
    cards: Vec<ActivityCard>,
}

#[derive(Deserialize)]
struct Activities {
    activities: Vec<Activity>,
}

/// A page of the review as the API answers `/review/cards`: its cards, in order.
#[derive(Deserialize)]
struct ReviewCards {
    cards: Vec<ActivityCard>,
    next: Option<String>,
}

/// What an act on an activity answers (api/src/review.rs, `Acted`): its card, the activity's own
/// fields flat beside the rest, so the act needs no second request for it.
#[derive(Deserialize)]
struct Acted {
    #[serde(flatten)]
    activity: Activity,
    proposal: Option<Proposal>,
    schedules: Vec<Schedule>,
    engagements: Vec<Engagement>,
    responses: Vec<Response>,
}

impl From<Acted> for ActivityCard {
    fn from(acted: Acted) -> Self {
        Self {
            activity: acted.activity,
            proposal: acted.proposal,
            schedules: acted.schedules,
            engagements: acted.engagements,
            responses: acted.responses,
        }
    }
}

impl Remote {
    /// One of the org's activities; `None` for an id it has none of.
    pub async fn activity(&self, id: &str) -> Result<Option<Activity>, Error> {
        self.maybe(&format!("/activities/{}", segment(id))).await
    }

    /// The activities `ids` as the review shows them to the member, in the order asked, an id
    /// the org has none of left out; [`MAX_CARDS`] a request.
    pub async fn cards(&self, ids: &[String]) -> Result<Vec<ActivityCard>, Error> {
        // Each chunk asked at once (a lead with 350 activities: 4 requests, one round trip's
        // wait), its cards kept in the chunks' order.
        let answers: Vec<Cards> = try_join_all(
            ids.chunks(MAX_CARDS)
                .map(|chunk| self.post("/activities/cards", json!({ "ids": chunk }))),
        )
        .await?;
        Ok(answers
            .into_iter()
            .flat_map(|answer| answer.cards)
            .collect())
    }

    /// The activity `id` as the review shows it; refused for an id the org has none of.
    pub async fn card(&self, id: &str) -> Result<ActivityCard, Error> {
        self.cards(&[id.to_string()])
            .await?
            .pop()
            .ok_or_else(|| Error(format!("no activity with id {id}")))
    }

    /// The cards of `activities`, in their order.
    pub async fn cards_of(&self, activities: Vec<Activity>) -> Result<Vec<ActivityCard>, Error> {
        let ids: Vec<String> = activities.into_iter().map(|activity| activity.id).collect();
        self.cards(&ids).await
    }

    /// A page of the member's review on `shelf`, the most important first, then the newest:
    /// up to `limit`, from the activity `from`, as cards, in one request (`/review/cards`).
    pub async fn review(
        &self,
        shelf: Shelf,
        importance: Option<Importance>,
        from: Option<&str>,
        limit: u32,
    ) -> Result<CardPage, Error> {
        let path = query(
            "/review/cards",
            &[
                ("shelf", Some(self::shelf(shelf).to_string())),
                (
                    "importance",
                    importance.map(|level| level.as_str().to_string()),
                ),
                ("from", from.map(str::to_string)),
                ("limit", Some(limit.clamp(1, 100).to_string())),
            ],
        );
        let page: ReviewCards = self.get(&path).await?;
        Ok(CardPage {
            activities: page.cards,
            next: page.next,
        })
    }

    /// How many activities wait on the member's `shelf`, by importance.
    pub async fn review_counts(&self, shelf: Shelf) -> Result<ImportanceCounts, Error> {
        let path = query(
            "/review/counts",
            &[("shelf", Some(self::shelf(shelf).into()))],
        );
        self.get(&path).await
    }

    /// A page of the org's feed, as `query` narrows it, up to `limit` (1 to 100).
    pub async fn feed(&self, asked: &FeedQuery, limit: u32) -> Result<FeedPage, Error> {
        let path = query(
            "/feed",
            &[
                ("kind", asked.kind.map(|kind| kind.as_str().to_string())),
                ("leads", leads(&asked.lead_ids)),
                (
                    "importance",
                    asked.importance.map(|level| level.as_str().to_string()),
                ),
                ("from", asked.from.clone()),
                ("limit", Some(limit.clamp(1, 100).to_string())),
            ],
        );
        self.get(&path).await
    }

    /// How many activities the feed holds by importance, for `kind` and `lead_ids` (every
    /// kind, every lead, when none).
    pub async fn feed_counts(
        &self,
        kind: Option<Kind>,
        lead_ids: &[String],
    ) -> Result<ImportanceCounts, Error> {
        let path = query(
            "/feed/counts",
            &[
                ("kind", kind.map(|kind| kind.as_str().to_string())),
                ("leads", leads(lead_ids)),
            ],
        );
        self.get(&path).await
    }

    /// Settles the activity `id`, out of its lead's owner's review, and returns its card; one
    /// settled already stays, its card read as it is.
    pub async fn settle(&self, id: &str) -> Result<ActivityCard, Error> {
        let path = format!("/activities/{}/settle", segment(id));
        match self.attempt::<Acted>(&path, json!({})).await? {
            Ok(acted) => Ok(acted.into()),
            Err(_) => self.card(id).await,
        }
    }

    /// Settles at once the user's activities `selection` names; the ids it settled, those
    /// unknown, another member's or settled already left out.
    pub async fn settle_many(
        &self,
        selection: ActivitySelection<'_>,
    ) -> Result<Vec<String>, Error> {
        self.update_many("/activities/settle", selection, json!({}))
            .await
    }

    /// Snoozes at once until `until` the user's activities `selection` names; the ids it
    /// snoozed.
    pub async fn snooze_many(
        &self,
        selection: ActivitySelection<'_>,
        until: i64,
    ) -> Result<Vec<String>, Error> {
        self.update_many("/activities/snooze", selection, json!({ "until": until }))
            .await
    }

    /// Archives at once the user's activities `selection` names, out of their review; the ids it
    /// archived, those unknown, another member's, settled or archived already left out.
    pub async fn archive_many(
        &self,
        selection: ActivitySelection<'_>,
    ) -> Result<Vec<String>, Error> {
        self.update_many("/activities/archive", selection, json!({}))
            .await
    }

    /// Asks the bulk route `path` to update the activities `selection` names, with `extra`'s
    /// fields beside the selection (`{ "until": … }`): the review's in one request, however
    /// many; named ids [`MAX_SELECTED_IDS`] a request (2,500 ids → 3 requests). The ids it
    /// updated.
    async fn update_many(
        &self,
        path: &str,
        selection: ActivitySelection<'_>,
        extra: Value,
    ) -> Result<Vec<String>, Error> {
        let bodies: Vec<Value> = match selection {
            ActivitySelection::Waiting(importance) => {
                vec![json!({ "from": "review", "importance": importance })]
            }
            ActivitySelection::Ids(ids) => ids
                .chunks(MAX_SELECTED_IDS)
                .map(|chunk| json!({ "from": "ids", "ids": chunk }))
                .collect(),
        };
        let mut updated = Vec::new();
        for mut body in bodies {
            // `extra`'s fields join the selection's, as the API reads them side by side.
            if let (Some(fields), Value::Object(more)) = (body.as_object_mut(), &extra) {
                fields.extend(more.clone());
            }
            let answer: UpdatedIds = self.post(path, body).await?;
            updated.extend(answer.ids);
        }
        Ok(updated)
    }

    /// Snoozes the activity `id` until `until`, and returns its card.
    pub async fn snooze(&self, id: &str, until: i64) -> Result<ActivityCard, Error> {
        let path = format!("/activities/{}/snooze", segment(id));
        let acted: Acted = self.post(&path, json!({ "until": until })).await?;
        Ok(acted.into())
    }

    /// Wakes the snoozed activity `id`, back in its owner's review now, and returns its card.
    pub async fn wake(&self, id: &str) -> Result<ActivityCard, Error> {
        self.act(id, "wake").await
    }

    /// Archives the activity `id`, out of its owner's review onto their Archived shelf, and
    /// returns its card; refused (with the API's reason) for one settled, deleted or archived
    /// already.
    pub async fn archive(&self, id: &str) -> Result<ActivityCard, Error> {
        self.act(id, "archive").await
    }

    /// Unarchives the activity `id`, back in its owner's review now, and returns its card;
    /// refused for one not archived.
    pub async fn unarchive(&self, id: &str) -> Result<ActivityCard, Error> {
        self.act(id, "unarchive").await
    }

    /// Deletes the activity `id`, out of every list for good, and returns its card as it was
    /// last shown; refused for one deleted already.
    pub async fn remove_activity(&self, id: &str) -> Result<ActivityCard, Error> {
        self.act(id, "remove").await
    }

    /// Does `action` to the activity `id`, which takes no body (`/activities/<id>/<action>`), and
    /// returns its card, which the API answers with.
    async fn act(&self, id: &str, action: &str) -> Result<ActivityCard, Error> {
        let path = format!("/activities/{}/{action}", segment(id));
        let acted: Acted = self.post(&path, json!({})).await?;
        Ok(acted.into())
    }

    /// Sets how much the activity `id` matters, over what Claude judged, and returns its card.
    pub async fn set_importance(
        &self,
        id: &str,
        importance: Importance,
    ) -> Result<ActivityCard, Error> {
        let path = format!("/activities/{}/importance", segment(id));
        let acted: Acted = self.put(&path, json!({ "importance": importance })).await?;
        Ok(acted.into())
    }

    /// Puts exactly the tags `tag_ids` on the activity `id`, and returns its card.
    pub async fn set_tags(&self, id: &str, tag_ids: &[String]) -> Result<ActivityCard, Error> {
        let path = format!("/activities/{}/tags", segment(id));
        let acted: Acted = self.put(&path, json!({ "tagIds": tag_ids })).await?;
        Ok(acted.into())
    }

    /// The Apify item the activity `id` was read from, as collected; `None` for an unknown id,
    /// and `Some(Value::Null)` for one whose item is no longer kept.
    pub async fn raw(&self, id: &str) -> Result<Option<Value>, Error> {
        self.maybe(&format!("/activities/{}/raw", segment(id)))
            .await
    }

    /// A page of what was collected of the lead `lead`, the latest done first, as cards.
    pub async fn lead_activities(
        &self,
        lead: &str,
        from: Option<&str>,
        limit: u32,
    ) -> Result<CardPage, Error> {
        let path = query(
            &format!("/leads/{}/activities", segment(lead)),
            &[
                ("from", from.map(str::to_string)),
                ("limit", Some(limit.clamp(1, 100).to_string())),
            ],
        );
        let page: FeedPage = self.get(&path).await?;
        Ok(CardPage {
            activities: self.cards_of(page.activities).await?,
            next: page.next,
        })
    }

    /// Every activity collected of the lead `lead`, the latest done first, page after page.
    pub async fn all_lead_activities(&self, lead: &str) -> Result<Vec<Activity>, Error> {
        let mut all = Vec::new();
        let mut from: Option<String> = None;
        loop {
            let path = query(
                &format!("/leads/{}/activities", segment(lead)),
                &[("from", from.clone()), ("limit", Some("100".into()))],
            );
            let page: FeedPage = self.get(&path).await?;
            all.extend(page.activities);
            match page.next {
                Some(next) => from = Some(next),
                None => return Ok(all),
            }
        }
    }

    /// The activities an answer names (`{"activities": […]}`), as cards.
    pub(crate) async fn cards_answered(&self, answer: Value) -> Result<Vec<ActivityCard>, Error> {
        let activities: Activities = serde_json::from_value(answer).map_err(|error| {
            Error(format!(
                "the server answered in an unexpected shape ({error})"
            ))
        })?;
        self.cards_of(activities.activities).await
    }
}

/// Lead ids as the feed takes them, comma-separated; `None` for none, every lead.
fn leads(ids: &[String]) -> Option<String> {
    (!ids.is_empty()).then(|| ids.join(","))
}
