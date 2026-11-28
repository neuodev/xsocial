//! The review (routes.rs): each member's list of what their leads did that Claude wrote a
//! proposal for, to engage with on LinkedIn and settle, snooze for later, or archive (and later
//! unarchive or delete); the org's feed of everything collected; and the member's proposals still
//! being written, or that failed. Every route enters the org first (orgs.rs, `enter`): a 404 for
//! anyone outside it. Any member reads the feed and any activity; only a lead's owner settles,
//! snoozes, wakes, archives, unarchives or deletes its activities, which are in their review alone.
//!
//! ```text
//! GET  /v1/orgs/<org>/review?shelf=waiting&importance=high,low&leadTags=<id>,<id>&from=&limit=
//! GET  /v1/orgs/<org>/review/cards?…                    (as /review, its page as cards)
//! GET  /v1/orgs/<org>/review/counts?shelf=&importance=&leadTags=
//!                                                       { "high": 2, "medium": 5, "low": 1,
//!                                                         "countByLeadTag": { "<id>": 3 } }
//! POST /v1/orgs/<org>/activities/<id>/snooze             { "until": 1792000000000 }
//! POST /v1/orgs/<org>/activities/<id>/settle
//! POST /v1/orgs/<org>/activities/settle                  { "from": "review", "importance": "low" }
//! POST /v1/orgs/<org>/activities/snooze                  { "from": "ids", "ids": […], "until": … }
//! POST /v1/orgs/<org>/activities/<id>/archive            (on the shelf `archived`)
//! POST /v1/orgs/<org>/activities/<id>/unarchive
//! POST /v1/orgs/<org>/activities/<id>/remove             (deletes it)
//! GET  /v1/orgs/<org>/feed?kind=post&leads=<id>,<id>&importance=&search=&from=&limit=
//! GET  /v1/orgs/<org>/proposals?status=failed&from=&limit=
//! POST /v1/orgs/<org>/activities/cards                   { "ids": ["…", "…"] }
//! PUT  /v1/orgs/<org>/activities/<id>/importance         { "importance": "high" }
//! PUT  /v1/orgs/<org>/activities/<id>/tags               { "tagIds": ["…"] }
//! GET  /v1/orgs/<org>/activities/<id>/raw
//! ```
//!
//! A card is an activity as the review shows it: with its proposal, and the user's own
//! schedules and engagements on it, and the responses to them. The desktop asks for a page's
//! cards at once, in six queries whatever their number, sent to D1 in one batch (`cards_of`);
//! an act on one answers its card, its activity's fields flat beside the rest (`Acted`), so a
//! desktop needs one round trip per click, and one per page.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use worker::{D1Result, Request, Response};
use xsocial_core::activities::{Importance, Kind};
use xsocial_core::proposals::Status;

use crate::Call;
use crate::collection::{bundle_key, item_key};
use crate::http::{self, Refusal};
use crate::models;
use crate::models::activities::{
    Activity, ActivitySelection, BulkUpdate, FeedAsked, ReviewAsked, ReviewFilter, Shelf,
};
use crate::models::engagements::Engagement;
use crate::models::proposals::Proposal;
use crate::models::responses::Response as ResponseMade;
use crate::models::schedules::Schedule;
use crate::orgs::{self, Entered};

/// The most leads a feed is narrowed to at once.
const MAX_LEADS: usize = 100;

/// `POST /v1/orgs/<org>/activities/<id>/snooze`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Snooze {
    /// Until when, in milliseconds: a moment to come.
    until: i64,
}

/// The most activities one bulk settle or snooze names by id: 1,000 ids are some 40 KB of JSON,
/// one bound value well within D1's limits. Selecting the review by importance has no limit.
const MAX_SELECTED_IDS: usize = 1000;

/// `POST /v1/orgs/<org>/activities/settle`: which of the user's activities to settle at once.
///
/// ```json
/// { "from": "review", "importance": "low" }
/// { "from": "review" }
/// { "from": "ids", "ids": ["a1", "a2"] }
/// ```
#[derive(Deserialize)]
#[serde(tag = "from", rename_all = "kebab-case", deny_unknown_fields)]
enum SelectionAsked {
    /// Those waiting in their review, of one importance, or all of them when none is given.
    Review { importance: Option<Importance> },
    /// These, by id, on any shelf.
    Ids { ids: Vec<String> },
}

/// `POST /v1/orgs/<org>/activities/snooze`: which of the user's activities to snooze at once, as
/// [`SelectionAsked`], and until when, in milliseconds: a moment to come.
///
/// ```json
/// { "from": "review", "importance": "low", "until": 1792000000000 }
/// { "from": "ids", "ids": ["a1", "a2"], "until": 1792000000000 }
/// ```
#[derive(Deserialize)]
#[serde(tag = "from", rename_all = "kebab-case", deny_unknown_fields)]
enum SnoozeAsked {
    Review {
        importance: Option<Importance>,
        until: i64,
    },
    Ids {
        ids: Vec<String>,
        until: i64,
    },
}

impl SnoozeAsked {
    /// Which activities it selects, and until when.
    fn split(self) -> (SelectionAsked, i64) {
        match self {
            SnoozeAsked::Review { importance, until } => {
                (SelectionAsked::Review { importance }, until)
            }
            SnoozeAsked::Ids { ids, until } => (SelectionAsked::Ids { ids }, until),
        }
    }
}

/// What a bulk update answers: the ids it updated, in no particular order.
#[derive(Serialize)]
struct UpdatedIds {
    ids: Vec<String>,
}

#[derive(Serialize)]
struct Count {
    count: i64,
}

/// The most activities one request asks the cards of.
const MAX_CARDS: usize = 100;

/// `POST /v1/orgs/<org>/activities/cards`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CardsAsked {
    ids: Vec<String>,
}

/// `PUT /v1/orgs/<org>/activities/<id>/importance`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Ranking {
    importance: Importance,
}

/// `PUT /v1/orgs/<org>/activities/<id>/tags`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Tagging {
    tag_ids: Vec<String>,
}

/// An activity as the review shows it, for the user asking.
#[derive(Serialize)]
struct Card {
    activity: Activity,
    proposal: Option<Proposal>,
    schedules: Vec<Schedule>,
    engagements: Vec<Engagement>,
    responses: Vec<ResponseMade>,
}

#[derive(Serialize)]
struct Cards {
    cards: Vec<Card>,
}

/// A page of the review as cards, and the activity the next page starts at.
#[derive(Serialize)]
struct CardPage {
    cards: Vec<Card>,
    next: Option<String>,
}

/// What an act on an activity (settle, snooze, wake, archive, unarchive, remove) answers: the
/// activity's own fields, as it always did, and beside them the rest of its card, so the desktop
/// shows it with no second request. Flat, so a desktop reading the activity alone (2.3.0 and
/// before) still reads it.
///
///   { "id": "a1", "settledAt": 1792…, …, "proposal": {…}, "schedules": [], "engagements": [],
///     "responses": [] }
#[derive(Serialize)]
struct Acted {
    #[serde(flatten)]
    activity: Activity,
    proposal: Option<Proposal>,
    schedules: Vec<Schedule>,
    engagements: Vec<Engagement>,
    responses: Vec<ResponseMade>,
}

impl From<Card> for Acted {
    fn from(card: Card) -> Self {
        Self {
            activity: card.activity,
            proposal: card.proposal,
            schedules: card.schedules,
            engagements: card.engagements,
            responses: card.responses,
        }
    }
}

/// `GET /v1/orgs/<org>/review?shelf=&importance=&leadTags=&from=&limit=`: a page of the user's
/// review, the unsettled activities of the leads they own whose proposal Claude wrote, the most
/// important first, then newest first. `shelf` is `waiting` (the default), `snoozed` or
/// `archived`; `importance` keeps those levels (`high,low`), the unranked ones with medium;
/// `leadTags` those of a lead tagged with any of those lead tags, by id ([`review_filter`]).
pub async fn review(
    org: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    let filter = review_filter(request)?;
    let page_asked = http::page(request)?;
    let page = call
        .db
        .activities()
        .review(&ReviewAsked {
            org,
            owner: &entered.user,
            shelf: shelf(request)?,
            filter: &filter,
            from: page_asked.from.as_deref(),
            limit: page_asked.limit,
            now: call.now,
        })
        .await?;
    Ok(http::json(200, &page)?)
}

/// `GET /v1/orgs/<org>/review/counts?shelf=&importance=&leadTags=`: how many activities of the
/// user's review are on the shelf at each level of importance, under the lead tag filter, and
/// with each lead tag, under the importance filter: what each choice of a filter menu holds.
///
///   { "high": 2, "medium": 5, "low": 1, "countByLeadTag": { "t1": 3 } }
pub async fn review_counts(
    org: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    let filter = review_filter(request)?;
    let counts = call
        .db
        .activities()
        .review_counts(&ReviewAsked {
            org,
            owner: &entered.user,
            shelf: shelf(request)?,
            filter: &filter,
            from: None,
            limit: 0,
            now: call.now,
        })
        .await?;
    Ok(http::json(200, &counts)?)
}

/// The most lead tags a review is filtered by at once.
const MAX_LEAD_TAGS: usize = 100;

/// Reads what the review is narrowed to from `?importance=` (levels, comma-separated) and
/// `?leadTags=` (lead tag ids, comma-separated), each empty for all: `?importance=high,low`
/// keeps those two levels. A 400 for a level that isn't one, or more than 100 lead tags.
fn review_filter(request: &Request) -> Result<ReviewFilter, Refusal> {
    let importances: Vec<Importance> = http::query_list_as(request, "importance")?;
    let lead_tags: Vec<String> = http::query_list_as(request, "leadTags")?;
    if lead_tags.len() > MAX_LEAD_TAGS {
        return Err(Refusal::bad_request(format!(
            "A review is filtered by at most {MAX_LEAD_TAGS} lead tags."
        )));
    }
    Ok(ReviewFilter {
        importances,
        lead_tags,
    })
}

/// `GET /v1/orgs/<org>/feed?kind=&leads=&importance=&search=&from=&limit=`: a page of
/// everything collected of the org's leads still on the list, the newest found first, narrowed
/// to a kind, some leads (their ids, comma-separated), a level of importance, and those holding
/// every word of `search` (in what they say, the post they were on, or the lead's name).
pub async fn feed(org: &str, request: &mut Request, call: &Call<'_>) -> Result<Response, Refusal> {
    orgs::enter(request, call, org).await?;
    let leads = leads(request)?;
    let words = http::words(request, "search")?;
    let asked = FeedAsked {
        kind: http::query_as::<Kind>(request, "kind")?,
        leads: leads.as_deref(),
        importance: http::query_as::<Importance>(request, "importance")?,
        words: &words,
    };
    let page_asked = http::page(request)?;
    let page = call
        .db
        .activities()
        .feed(
            org,
            &asked,
            page_asked.from.as_deref(),
            page_asked.limit,
            call.now,
        )
        .await?;
    Ok(http::json(200, &page)?)
}

/// `GET /v1/orgs/<org>/feed/counts?kind=&leads=&search=`: how many activities the feed holds at
/// each level of importance, for a kind, some leads and a search: the counts of its sub-tabs.
pub async fn feed_counts(
    org: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    orgs::enter(request, call, org).await?;
    let leads = leads(request)?;
    let words = http::words(request, "search")?;
    let asked = FeedAsked {
        kind: http::query_as::<Kind>(request, "kind")?,
        leads: leads.as_deref(),
        importance: None,
        words: &words,
    };
    let counts = call.db.activities().feed_counts(org, &asked).await?;
    Ok(http::json(200, &counts)?)
}

/// `GET /v1/orgs/<org>/activities/<id>`: one activity, whoever's lead did it.
pub async fn show(
    org: &str,
    id: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    orgs::enter(request, call, org).await?;
    let activity = find(call, org, id).await?;
    Ok(http::json(200, &activity)?)
}

/// `POST /v1/orgs/<org>/activities/<id>/settle`: the lead's owner engaged with the activity, or
/// chose not to, and it leaves their review. A 409 for one settled already, which keeps its time.
pub async fn settle(
    org: &str,
    id: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    own(call, &entered, org, id).await?;
    if !call.db.activities().settle(org, id, call.now).await? {
        return Err(Refusal::new(409, "This activity is settled already."));
    }
    respond(call, &entered, org, id).await
}

/// `POST /v1/orgs/<org>/activities/settle`: settles at once the user's activities the body names
/// ([`SelectionAsked`]), in one statement however many they are, and answers the ids it settled.
/// Only those of leads the user owns: an id of another member's, or unknown, or settled
/// already, is passed over, not refused. A 400 for more than [`MAX_SELECTED_IDS`] ids. Settling
/// none changes nothing, so no desktop is told.
///
///   { "from": "review", "importance": "low" } → 200 { "ids": ["a1", "a2", …] }
pub async fn settle_many(
    org: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    let asked: SelectionAsked = http::body(request).await?;
    let mut ids_json = String::new();
    let update = BulkUpdate {
        org,
        owner: &entered.user,
        selection: selection(asked, &mut ids_json)?,
        now: call.now,
    };
    let settled = call.db.activities().settle_many(&update).await?;
    answer_ids(settled)
}

/// `POST /v1/orgs/<org>/activities/snooze`: snoozes at once the user's activities the body names
/// until its `until` ([`SnoozeAsked`]), as settling many does them; each is back in the review
/// then, on its own. A 400 for a moment past.
///
///   { "from": "review", "until": 1792000000000 } → 200 { "ids": ["a1", "a2", …] }
pub async fn snooze_many(
    org: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    let body: SnoozeAsked = http::body(request).await?;
    let (asked, until) = body.split();
    if until <= call.now {
        return Err(Refusal::bad_request("Snooze them until a moment to come."));
    }
    let mut ids_json = String::new();
    let update = BulkUpdate {
        org,
        owner: &entered.user,
        selection: selection(asked, &mut ids_json)?,
        now: call.now,
    };
    let snoozed = call.db.activities().snooze_many(&update, until).await?;
    answer_ids(snoozed)
}

/// `POST /v1/orgs/<org>/activities/archive`: archives at once the user's activities the body
/// names ([`SelectionAsked`]), as settling many does them: out of the review, on the Archived
/// shelf until unarchived or deleted. One archived, deleted or settled already is passed over.
///
///   { "from": "review", "importance": "low" } → 200 { "ids": ["a1", "a2", …] }
pub async fn archive_many(
    org: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    let asked: SelectionAsked = http::body(request).await?;
    let mut ids_json = String::new();
    let update = BulkUpdate {
        org,
        owner: &entered.user,
        selection: selection(asked, &mut ids_json)?,
        now: call.now,
    };
    let archived = call.db.activities().archive_many(&update).await?;
    answer_ids(archived)
}

/// The activities `asked` selects, as the bulk query reads them. The ids' JSON array is written
/// into `ids_json`, which the caller keeps, as `ActivitySelection::Ids` borrows it. A 400 for
/// more than [`MAX_SELECTED_IDS`] ids.
fn selection(
    asked: SelectionAsked,
    ids_json: &mut String,
) -> Result<ActivitySelection<'_>, Refusal> {
    match asked {
        SelectionAsked::Review { importance } => Ok(ActivitySelection::Waiting(importance)),
        SelectionAsked::Ids { ids } => {
            if ids.len() > MAX_SELECTED_IDS {
                return Err(Refusal::bad_request(format!(
                    "Name at most {MAX_SELECTED_IDS} activities by id at once."
                )));
            }
            *ids_json = serde_json::to_string(&ids)
                .map_err(|error| Refusal::internal(format!("the ids selected: {error}")))?;
            Ok(ActivitySelection::Ids(ids_json))
        }
    }
}

/// The answer to a bulk update: the ids it updated. None changes nothing, so no desktop is told.
fn answer_ids(ids: Vec<String>) -> Result<Response, Refusal> {
    let nothing = ids.is_empty();
    http::unchanged_if(nothing, http::json(200, &UpdatedIds { ids })?)
}

/// `POST /v1/orgs/<org>/activities/<id>/snooze`: out of the lead's owner's review until a moment
/// to come, and back after on its own; again on one snoozed moves it. A 400 for a moment past, a
/// 409 for one settled, no longer in the review to snooze.
pub async fn snooze(
    org: &str,
    id: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    let body: Snooze = http::body(request).await?;
    own(call, &entered, org, id).await?;
    if body.until <= call.now {
        return Err(Refusal::bad_request("Snooze it until a moment to come."));
    }
    if !call.db.activities().snooze(org, id, body.until).await? {
        return Err(Refusal::new(409, "A settled activity can't be snoozed."));
    }
    respond(call, &entered, org, id).await
}

/// `POST /v1/orgs/<org>/activities/<id>/wake`: a snoozed activity back in its lead's owner's
/// review now. A 409 for one not snoozed.
pub async fn wake(
    org: &str,
    id: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    own(call, &entered, org, id).await?;
    if !call.db.activities().wake(org, id).await? {
        return Err(Refusal::new(409, "This activity isn't snoozed."));
    }
    respond(call, &entered, org, id).await
}

/// `POST /v1/orgs/<org>/activities/<id>/archive`: out of the lead's owner's review, onto their
/// Archived shelf (`?shelf=archived`) until unarchived or deleted. A 409 for one settled, deleted
/// or archived already.
pub async fn archive(
    org: &str,
    id: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    own(call, &entered, org, id).await?;
    if !call.db.activities().archive(org, id, call.now).await? {
        return Err(Refusal::new(
            409,
            "Only an activity in review can be archived.",
        ));
    }
    respond(call, &entered, org, id).await
}

/// `POST /v1/orgs/<org>/activities/<id>/unarchive`: an archived activity back in its lead's
/// owner's review now, waiting. A 409 for one not archived, or deleted.
pub async fn unarchive(
    org: &str,
    id: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    own(call, &entered, org, id).await?;
    if !call.db.activities().unarchive(org, id).await? {
        return Err(Refusal::new(409, "This activity isn't archived."));
    }
    respond(call, &entered, org, id).await
}

/// `POST /v1/orgs/<org>/activities/<id>/remove`: deletes the activity, archived or not, for its
/// lead's owner: out of the review, the archive, the feed and its lead's page, and not collected
/// again. A 409 for one deleted already.
pub async fn remove(
    org: &str,
    id: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    own(call, &entered, org, id).await?;
    if !call.db.activities().remove(org, id, call.now).await? {
        return Err(Refusal::new(409, "This activity is deleted already."));
    }
    respond(call, &entered, org, id).await
}

/// `GET /v1/orgs/<org>/proposals?status=&from=&limit=`: a page of the proposals in one status
/// (`writing`, the default, `written` or `failed`) on the leads the user owns, the oldest first,
/// with the activities they answer (each once, in no order). A failed one whose activity was
/// settled is left out.
pub async fn proposals(
    org: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    let status = status(request)?;
    let asked = http::page(request)?;
    let page = call
        .db
        .proposals()
        .page(
            org,
            &entered.user,
            status,
            asked.from.as_deref(),
            asked.limit,
        )
        .await?;
    let ids: BTreeSet<&str> = page
        .proposals
        .iter()
        .map(|proposal| proposal.activity_id.as_str())
        .collect();
    let ids = serde_json::to_string(&ids)
        .map_err(|error| Refusal::internal(format!("a page's activities: {error}")))?;
    let activities = call.db.activities().among(org, &ids, call.now).await?;
    let page = ProposalPage {
        proposals: page.proposals,
        activities,
        next: page.next,
    };
    Ok(http::json(200, &page)?)
}

/// A page of proposals, with the activities they answer, and where the next page starts.
#[derive(Serialize)]
struct ProposalPage {
    proposals: Vec<Proposal>,
    activities: Vec<Activity>,
    next: Option<String>,
}

/// `GET /v1/orgs/<org>/proposals/count?status=`: how many of the user's proposals are in one
/// status, as [`proposals`] lists them: `{ "count": 2 }`.
pub async fn proposal_count(
    org: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    let status = status(request)?;
    let count = call
        .db
        .proposals()
        .count(org, &entered.user, status)
        .await?;
    Ok(http::json(200, &Count { count })?)
}

/// `POST /v1/orgs/<org>/activities/cards`: the activities `ids` as the review shows them to the
/// user, in the order asked, each with its proposal and the user's schedules, engagements and
/// their responses; an id the org has no activity of is left out. A 400 for more than 100.
pub async fn cards(org: &str, request: &mut Request, call: &Call<'_>) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    let body: CardsAsked = http::body(request).await?;
    if body.ids.len() > MAX_CARDS {
        return Err(Refusal::bad_request(format!(
            "Ask for the cards of at most {MAX_CARDS} activities."
        )));
    }
    let cards = cards_of(call, &entered, org, &body.ids).await?;
    Ok(http::json(200, &Cards { cards })?)
}

/// `GET /v1/orgs/<org>/review/cards?shelf=&importance=&leadTags=&from=&limit=`: a page of the
/// user's review, as `review` lists it, as its cards: what took the desktop two round trips
/// (`review`, then `activities/cards`) in one.
pub async fn review_cards(
    org: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    let filter = review_filter(request)?;
    let page_asked = http::page(request)?;
    let page = call
        .db
        .activities()
        .review(&ReviewAsked {
            org,
            owner: &entered.user,
            shelf: shelf(request)?,
            filter: &filter,
            from: page_asked.from.as_deref(),
            limit: page_asked.limit,
            now: call.now,
        })
        .await?;
    let ids: Vec<String> = page
        .activities
        .into_iter()
        .map(|activity| activity.id)
        .collect();
    let cards = cards_of(call, &entered, org, &ids).await?;
    Ok(http::json(
        200,
        &CardPage {
            cards,
            next: page.next,
        },
    )?)
}

/// The activities `asked` as the review shows them to the user, in the order asked, an id the
/// org has none of left out: six queries, however many they are (at most [`MAX_CARDS`]), sent
/// to D1 in one batch, one round trip where they were five after one another.
async fn cards_of(
    call: &Call<'_>,
    entered: &Entered,
    org: &str,
    asked: &[String],
) -> Result<Vec<Card>, Refusal> {
    let ids = serde_json::to_string(asked)
        .map_err(|error| Refusal::internal(format!("the cards' activities: {error}")))?;
    let db = call.db;
    let user = &entered.user;

    // The activities, their proposals and those's choices, and the user's schedules,
    // engagements and the responses to them, each statement's answer in its place.
    let [proposals, choices] = db.proposals().for_activities_statements(org, &ids)?;
    let statements = vec![
        db.activities().among_statement(org, &ids)?,
        proposals,
        choices,
        db.schedules().for_activities_statement(org, user, &ids)?,
        db.engagements()
            .prepare_list_on_activities(org, user, &ids)?,
        db.responses().on_activities_statement(org, user, &ids)?,
    ];
    let [
        activities,
        proposals,
        choices,
        schedules,
        engagements,
        responses,
    ] = <[D1Result; 6]>::try_from(db.batch_results(statements).await?)
        .map_err(|_| Refusal::internal("the cards' batch answered another number"))?;
    let mut activities = models::activities::among_from(&activities, call.now)?;
    let mut proposals = models::proposals::for_activities_from(&proposals, &choices)?;
    let mut schedules = models::schedules::for_activities_from(&schedules)?;
    let mut engagements = models::engagements::read_listed_engagements(&engagements)?;
    let mut responses = models::responses::on_activities_from(&responses)?;

    // Each activity asked, in order, with what of the others is its own.
    let mut cards = Vec::with_capacity(activities.len());
    for id in asked {
        let Some(at) = activities.iter().position(|activity| activity.id == *id) else {
            continue;
        };
        let activity = activities.swap_remove(at);
        let proposal = proposals
            .iter()
            .position(|proposal| proposal.activity_id == *id)
            .map(|at| proposals.swap_remove(at));
        cards.push(Card {
            activity,
            proposal,
            schedules: take(&mut schedules, |schedule| schedule.activity_id == *id),
            engagements: take(&mut engagements, |engagement| engagement.activity_id == *id),
            responses: take(&mut responses, |(activity, _)| activity == id)
                .into_iter()
                .map(|(_, response)| response)
                .collect(),
        });
    }
    Ok(cards)
}

/// `PUT /v1/orgs/<org>/activities/<id>/importance`: how much the activity matters, over what
/// Claude judged, as its lead's owner sets it; the review lists it by its new level.
pub async fn set_importance(
    org: &str,
    id: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    let body: Ranking = http::body(request).await?;
    own(call, &entered, org, id).await?;
    call.db
        .activities()
        .set_importance(org, id, body.importance)
        .await?;
    respond(call, &entered, org, id).await
}

/// `PUT /v1/orgs/<org>/activities/<id>/tags`: exactly these of the org's tags on the activity, in
/// place of those Claude put on it, as its lead's owner sets them; none takes every tag off. A
/// 400 for an id not of the org's tags, changing nothing.
pub async fn set_tags(
    org: &str,
    id: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    let body: Tagging = http::body(request).await?;
    own(call, &entered, org, id).await?;
    let tags = call.db.tags().list(org).await?;
    if let Some(unknown) = body
        .tag_ids
        .iter()
        .find(|tag| !tags.iter().any(|known| known.id == **tag))
    {
        return Err(Refusal::bad_request(format!(
            "No tag of the org's has the id {unknown}."
        )));
    }
    let db = call.db;
    db.batch(db.tags().set_on(org, id, &body.tag_ids)?.into())
        .await?;
    respond(call, &entered, org, id).await
}

/// `GET /v1/orgs/<org>/activities/<id>/raw`: the item Apify returned for the activity, as
/// collected (kept in R2 with its scrape's); `null` when it is no longer there.
pub async fn raw(
    org: &str,
    id: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    orgs::enter(request, call, org).await?;
    let item = call
        .db
        .activities()
        .item(org, id)
        .await?
        .ok_or_else(Refusal::not_found)?;
    let bundle = call
        .files
        .get(bundle_key(org, &item.scrape_id))
        .execute()
        .await?;
    let text = match bundle.as_ref().and_then(|object| object.body()) {
        Some(body) => body.text().await?,
        None => String::new(),
    };
    let items: Map<String, Value> = serde_json::from_str(&text).unwrap_or_default();
    let raw = items
        .get(&item_key(item.kind, &item.external_id))
        .cloned()
        .unwrap_or(Value::Null);
    Ok(http::json(200, &raw)?)
}

/// What of `rows` `keep` keeps, taken out of them, in their order.
fn take<T>(rows: &mut Vec<T>, keep: impl Fn(&T) -> bool) -> Vec<T> {
    let (kept, rest) = std::mem::take(rows).into_iter().partition(|row| keep(row));
    *rows = rest;
    kept
}

// --- What the actions share -----------------------------------------------------------------

/// The `?shelf=` asked for: `waiting` when none is.
fn shelf(request: &Request) -> Result<Shelf, Refusal> {
    Ok(http::query_as(request, "shelf")?.unwrap_or(Shelf::Waiting))
}

/// The `?status=` asked for: `writing` when none is.
fn status(request: &Request) -> Result<Status, Refusal> {
    Ok(http::query_as(request, "status")?.unwrap_or(Status::Writing))
}

/// The `?leads=` asked for, comma-separated ids, as the JSON array the feed's query reads:
/// `a,b` → `["a","b"]`; `None` when none is, for every lead. A 400 for more than 100.
fn leads(request: &Request) -> Result<Option<String>, Refusal> {
    let Some(leads) = http::query(request, "leads")? else {
        return Ok(None);
    };
    let ids: Vec<&str> = leads
        .split(',')
        .map(str::trim)
        .filter(|id| !id.is_empty())
        .collect();
    if ids.len() > MAX_LEADS {
        return Err(Refusal::bad_request(format!(
            "A feed takes at most {MAX_LEADS} leads."
        )));
    }
    if ids.is_empty() {
        return Ok(None);
    }
    let json = serde_json::to_string(&ids)
        .map_err(|error| Refusal::internal(format!("a feed's leads: {error}")))?;
    Ok(Some(json))
}

/// The org's activity `id`, or a 404.
async fn find(call: &Call<'_>, org: &str, id: &str) -> Result<Activity, Refusal> {
    call.db
        .activities()
        .get(org, id, call.now)
        .await?
        .ok_or_else(Refusal::not_found)
}

/// The org's activity `id`, of a lead the user owns: a 404 for no such activity, a 403 for
/// another member's.
async fn own(call: &Call<'_>, entered: &Entered, org: &str, id: &str) -> Result<Activity, Refusal> {
    let activity = find(call, org, id).await?;
    if activity.owner_id != entered.user {
        return Err(Refusal::new(403, "This activity is another member's."));
    }
    Ok(activity)
}

/// The answer to an act on the org's activity `id`: its card, flat ([`Acted`]).
async fn respond(
    call: &Call<'_>,
    entered: &Entered,
    org: &str,
    id: &str,
) -> Result<Response, Refusal> {
    let card = cards_of(call, entered, org, &[id.to_string()])
        .await?
        .pop()
        .ok_or_else(Refusal::not_found)?;
    Ok(http::json(200, &Acted::from(card))?)
}
