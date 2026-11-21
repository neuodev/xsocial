//! Schedules (routes.rs): what a member chose to send through Publora on their leads' activities,
//! each part in its own slot of their paced queue, and what the app plans on its own once a
//! proposal is written (auto-react, auto-repost). Every route enters the org first (orgs.rs,
//! `enter`): a 404 for anyone outside it. Each member's schedules are their own, sent on their
//! LinkedIn account; only a lead's owner schedules on its activities. The rules are
//! packages/core's (`pacing`, `schedules`), the same as the desktop's (its state.rs,
//! `schedule_engagement`), paced in the member's own time zone (their settings).
//!
//! ```text
//! POST /v1/orgs/<org>/activities/<id>/schedules  { "reaction": "like", "repost": false, "comment": "Well said!" }
//! POST /v1/orgs/<org>/activities/<id>/schedules?now=true   the same, sent at once ("Post now")
//! GET  /v1/orgs/<org>/activities/<id>/schedules  one's schedules of its proposal
//! GET  /v1/orgs/<org>/schedules?status=scheduled,sending&from=&limit=
//! GET  /v1/orgs/<org>/schedules/count?status=failed           { "count": 1 }
//! POST /v1/orgs/<org>/schedules/<id>/retry
//! POST /v1/orgs/<org>/schedules/<id>/cancel
//! POST /v1/orgs/<org>/schedules/cancel            { "from": "all" } or { "from": "ids", "ids": […] }
//! GET  /v1/orgs/<org>/publora/connections        the LinkedIn accounts to send as
//! ```
//!
//! The publisher (src/publisher.rs), run by the org's Durable Object, sends each part as it
//! falls due; "Post now" sends through it at once.

use std::collections::BTreeSet;
use std::convert::Infallible;

use chrono_tz::Tz;
use futures_util::future::{join, try_join, try_join4};
use serde::{Deserialize, Serialize};
use worker::{Request, Response};
use xsocial_core::engagements::{Content, Part};
use xsocial_core::limits::{DAY, Pace};
use xsocial_core::pacing::{self, Day};
use xsocial_core::proposals::Suggestion;
use xsocial_core::publora::Connection;
use xsocial_core::schedules::{Auto, Engage, Status, auto_parts};

use crate::Call;
use crate::http::{self, Refusal, sentence};
use crate::models::activities::Activity;
use crate::models::proposals::{Holding, Proposal};
use crate::models::schedules::{BulkCancel, NewSchedule, Queued, Schedule};
use crate::models::settings::MemberSettings;
use crate::orgs::{self, Entered};
use crate::publisher::NotSent;
use crate::random;

#[derive(Serialize)]
struct Schedules {
    schedules: Vec<Schedule>,
}

/// A page of schedules, with the activities they engage with, and where the next page starts.
#[derive(Serialize)]
struct Page {
    schedules: Vec<Schedule>,
    activities: Vec<Activity>,
    next: Option<String>,
}

#[derive(Serialize)]
struct Count {
    count: i64,
}

#[derive(Serialize)]
struct Connections {
    connections: Vec<Connection>,
}

/// The most schedules or proposals one bulk cancel names by id: 1,000 ids are some 40 KB of
/// JSON, one bound value well within D1's limits. Cancelling all of them has no limit.
const MAX_CANCELLED_IDS: usize = 1000;

/// `POST /v1/orgs/<org>/schedules/cancel` and `…/proposals/cancel` (proposals.rs): which of the
/// user's still waiting to cancel.
///
/// ```json
/// { "from": "all" }
/// { "from": "ids", "ids": ["s1", "s2"] }
/// ```
#[derive(Deserialize)]
#[serde(tag = "from", rename_all = "kebab-case", deny_unknown_fields)]
pub enum CancelAsked {
    /// Every one waiting.
    All,
    /// These, by id.
    Ids { ids: Vec<String> },
}

impl CancelAsked {
    /// The ids as the JSON array a bulk cancel reads (`BulkCancel::ids`); `None` for all of
    /// them. A 400 for more than [`MAX_CANCELLED_IDS`], naming `things`: "Name at most 1000
    /// schedules by id at once."
    pub fn ids_json(self, things: &str) -> Result<Option<String>, Refusal> {
        match self {
            CancelAsked::All => Ok(None),
            CancelAsked::Ids { ids } if ids.len() > MAX_CANCELLED_IDS => Err(Refusal::bad_request(
                format!("Name at most {MAX_CANCELLED_IDS} {things} by id at once."),
            )),
            CancelAsked::Ids { ids } => serde_json::to_string(&ids)
                .map(Some)
                .map_err(|error| Refusal::internal(format!("the ids to cancel: {error}"))),
        }
    }
}

/// What a bulk cancel answers: the ids it cancelled, in no particular order.
#[derive(Serialize)]
struct CancelledIds {
    ids: Vec<String>,
}

/// The answer to a bulk cancel: the ids it cancelled. None changes nothing, so no desktop is
/// told.
pub fn answer_cancelled(ids: Vec<String>) -> Result<Response, Refusal> {
    let nothing = ids.is_empty();
    http::unchanged_if(nothing, http::json(200, &CancelledIds { ids })?)
}

/// The activity a route names: `/v1/orgs/<org>/activities/<id>/…`.
pub struct ActivityAt<'a> {
    /// The org whose activity it is.
    pub org: &'a str,
    /// The activity's UUID.
    pub id: &'a str,
}

/// `POST /v1/orgs/<org>/activities/<id>/schedules`: schedules the engagement the user chose for
/// an activity of a lead they own ([`Engage`]): each part in its own slot of their paced queue,
/// in the order they go out, on the first day (in their time zone) its lead is under their daily
/// limit, a random gap after the one before, at any hour (`xsocial_core::pacing`). A part
/// already waiting keeps its time. Answers the user's schedules of the activity's proposal.
///
/// With `?now=true` ("Post now"), every part skips the queue and the gap, and
/// goes out on LinkedIn before this answers, in order, which needs Publora set up (a 409 until
/// it is). A part Publora refuses fails its schedule, and is a 502 saying why.
///
/// A 400 for what cannot be sent (a reaction or repost on a lead's comment, an empty comment,
/// nothing chosen), a 403 for another member's lead, a 404 for no such activity, and a 409 while
/// the user has scheduling off, for an activity Claude has proposed nothing for yet, or for only
/// what is waiting already.
pub async fn schedule(
    activity_at: &ActivityAt<'_>,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let org = activity_at.org;
    // Who asks, what they chose, the proposal it answers (refused for another member's lead,
    // or before Claude proposed anything), its parts, and the member's settings.
    let entered = orgs::enter(request, call, org).await?;
    let engage: Engage = http::body(request).await?;
    let proposal = proposal_of(call, &entered, org, activity_at.id).await?;
    let contents = engage
        .contents(proposal.kind)
        .map_err(|reason| Refusal::bad_request(sentence(reason)))?;
    let settings = call.db.settings().member(org, &entered.user).await?;
    if !settings.scheduling {
        return Err(Refusal::new(
            409,
            "Scheduling is off: react, repost and comment on LinkedIn yourself, or turn \
             scheduling on in Settings.",
        ));
    }
    // "Post now" needs a way to send as the member's account before anything is added.
    let now = http::query(request, "now")?.as_deref() == Some("true");
    let publisher = call.publisher();
    if now
        && publisher
            .find_member_senders(org, &entered.user, call.now)
            .await?
            .is_none()
    {
        return Err(Refusal::new(
            409,
            "Set up publishing first: an admin adds the org's Publora keys, and you choose your \
             LinkedIn account, in Settings.",
        ));
    }
    // Each part's time: now, past the queue, for "Post now"; else its slot in the paced queue.
    let planned = if now {
        at_once(contents, call.now)?
    } else {
        plan(call, org, &entered.user, &proposal, &settings, contents).await?
    };
    // Added in one batch; a part waiting already adds nothing (`schedules_open`), so only those
    // added are kept, and none added is a 409.
    let db = call.db;
    let statements = planned
        .iter()
        .map(|planned| {
            let new = planned.for_member(&entered.user, &proposal, call.now);
            db.schedules().add(org, &new, None)
        })
        .collect::<worker::Result<Vec<_>>>()?;
    let results = db.batch_results(statements).await?;
    let mut scheduled = Vec::new();
    for (planned, result) in planned.iter().zip(&results) {
        if crate::models::changes(result)? > 0 {
            scheduled.push(planned.id.as_str());
        }
    }
    if scheduled.is_empty() {
        return Err(Refusal::new(409, "All of it is scheduled already."));
    }
    if now {
        // In order, stopping at the first Publora refuses, or at a limit, which re-timed the
        // rest into the queue. One the publisher took first, being due, is on its way anyway.
        for id in scheduled {
            match publisher.send(org, id, call.now).await {
                Ok(()) | Err(NotSent::Taken | NotSent::NotSetUp) => {}
                Err(NotSent::Limited { until }) => {
                    return Err(Refusal::new(429, paused_until(until, &settings.zone())));
                }
                Err(NotSent::Failed(reason)) => {
                    return Err(Refusal::new(
                        502,
                        format!("Could not publish it: {reason}."),
                    ));
                }
                Err(NotSent::Retrying { retry_at, reason }) => {
                    return Err(Refusal::new(
                        502,
                        format!(
                            "Could not publish it yet: {reason}. It is tried again at {}.",
                            clock_in(retry_at, &settings.zone())
                        ),
                    ));
                }
                Err(NotSent::Broken(error)) => return Err(error.into()),
            }
        }
    }
    of_proposal(call, org, &entered.user, &proposal.id).await
}

/// What "Post now" answers while LinkedIn has the member's account paused until `until`, said
/// in their time zone: "LinkedIn is limiting your account for now: it is queued, to go out
/// from Oct 25, 14:30."
fn paused_until(until: i64, zone: &Tz) -> String {
    let paused_until_text = clock_in(until, zone);
    format!(
        "LinkedIn is limiting your account for now: it is queued, to go out from {paused_until_text}."
    )
}

/// The moment `at` (milliseconds) as the member reads it in their `zone`: "Nov 15, 13:00";
/// "later" for one out of chrono's range (none the publisher makes).
fn clock_in(at: i64, zone: &Tz) -> String {
    chrono::DateTime::from_timestamp_millis(at)
        .map(|moment| {
            moment
                .with_timezone(zone)
                .format("%b %-d, %H:%M")
                .to_string()
        })
        .unwrap_or_else(|| "later".to_string())
}

/// `contents`, each to go out at once ("Post now"), skipping the queue: due `now`, each a
/// millisecond after the one before, so they keep their order (the reaction, the repost, then
/// the comment) wherever they are listed by when they are due.
fn at_once(contents: Vec<Content>, now: i64) -> Result<Vec<Planned>, Refusal> {
    contents
        .into_iter()
        .zip(now..)
        .map(|(content, due_at)| {
            Ok(Planned {
                id: random::id()?,
                content,
                due_at,
            })
        })
        .collect()
}

/// `GET /v1/orgs/<org>/activities/<id>/schedules`: the user's schedules of the activity's
/// proposal, the earliest made first, finished ones included; none before Claude proposed for it.
/// A 404 for no such activity.
pub async fn of_activity(
    org: &str,
    activity: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    // The activity and its proposal read at once (both by the activity's id); a 404 first.
    let (found, proposal) = join(
        call.db.activities().get(org, activity, call.now),
        call.db.proposals().for_activity(org, activity),
    )
    .await;
    found?.ok_or_else(Refusal::not_found)?;
    let Some(proposal) = proposal? else {
        return Ok(http::json(
            200,
            &Schedules {
                schedules: Vec::new(),
            },
        )?);
    };
    of_proposal(call, org, &entered.user, &proposal.id).await
}

/// `GET /v1/orgs/<org>/schedules?status=&from=&limit=`: a page of the user's schedules in any
/// of `status` (comma-separated; `scheduled,sending` when none is), those still to go out
/// soonest due first, the others latest changed first, with the activities they engage with.
pub async fn list(org: &str, request: &mut Request, call: &Call<'_>) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    let statuses = statuses(request)?;
    let asked = http::page(request)?;
    let page = call
        .db
        .schedules()
        .page(
            org,
            &entered.user,
            &statuses,
            asked.from.as_deref(),
            asked.limit,
        )
        .await?;
    let ids: BTreeSet<&str> = page
        .schedules
        .iter()
        .map(|schedule| schedule.activity_id.as_str())
        .collect();
    let ids = serde_json::to_string(&ids)
        .map_err(|error| Refusal::internal(format!("a page's activities: {error}")))?;
    let activities = call.db.activities().among(org, &ids, call.now).await?;
    let page = Page {
        schedules: page.schedules,
        activities,
        next: page.next,
    };
    Ok(http::json(200, &page)?)
}

/// `GET /v1/orgs/<org>/schedules/count?status=`: how many of the user's schedules are in any of
/// `status`, as [`list`] reads it: `{ "count": 3 }`.
pub async fn count(org: &str, request: &mut Request, call: &Call<'_>) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    let statuses = statuses(request)?;
    let count = call
        .db
        .schedules()
        .count(org, &entered.user, &statuses)
        .await?;
    Ok(http::json(200, &Count { count })?)
}

/// `POST /v1/orgs/<org>/schedules/<id>/retry`: sends a failed schedule of the user's again: what
/// it held is scheduled anew, due now, so it goes out next (paced as everything is). Answers
/// the user's schedules of its proposal. A 404 for no such schedule of the user's, a 403 for one
/// on a lead given to another member since, a 409 for one that did not fail, whose part is
/// waiting again already, or that they made since.
pub async fn retry(
    org: &str,
    id: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    let schedule = own(call, &entered, org, id).await?;
    if schedule.status != Status::Failed {
        return Err(Refusal::new(
            409,
            "Only a schedule that failed can be retried.",
        ));
    }
    // A lead given to another member since is theirs to engage on, as themselves.
    let proposal = call
        .db
        .proposals()
        .get(org, &schedule.proposal_id)
        .await?
        .ok_or_else(Refusal::not_found)?;
    if proposal.owner_id != entered.user {
        return Err(Refusal::new(
            403,
            "This lead is another member's now: they engage on it as themselves.",
        ));
    }
    let again = random::id()?;
    let retried = call
        .db
        .schedules()
        .retry(org, &entered.user, id, &again, call.now, call.now)
        .await?;
    if !retried {
        return Err(Refusal::new(
            409,
            "It is scheduled again already, or was made since.",
        ));
    }
    of_proposal(call, org, &entered.user, &schedule.proposal_id).await
}

/// `POST /v1/orgs/<org>/schedules/<id>/cancel`: cancels a schedule of the user's still waiting:
/// it will not go out. Answers the user's schedules of its proposal. A 404 for no such schedule
/// of the user's, a 409 for one being sent or finished.
pub async fn cancel(
    org: &str,
    id: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    let schedule = own(call, &entered, org, id).await?;
    if !call
        .db
        .schedules()
        .cancel(org, &entered.user, id, call.now)
        .await?
    {
        return Err(Refusal::new(
            409,
            "Only a schedule still waiting can be cancelled.",
        ));
    }
    of_proposal(call, org, &entered.user, &schedule.proposal_id).await
}

/// `POST /v1/orgs/<org>/schedules/cancel`: cancels at once the user's schedules still waiting,
/// all of them or those the body names ([`CancelAsked`]), in one statement however many they
/// are; none of them goes out. Answers the ids it cancelled: one being sent or finished,
/// another member's, or unknown, is passed over, not refused. A 400 for more than
/// [`MAX_CANCELLED_IDS`] ids. Cancelling none changes nothing, so no desktop is told.
///
///   { "from": "all" } → 200 { "ids": ["s1", "s2", …] }
pub async fn cancel_many(
    org: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    let body: CancelAsked = http::body(request).await?;
    let ids_json = body.ids_json("schedules")?;
    let cancelled = call
        .db
        .schedules()
        .cancel_many(&BulkCancel {
            org,
            member: &entered.user,
            ids: ids_json.as_deref(),
            now: call.now,
        })
        .await?;
    answer_cancelled(cancelled)
}

/// `GET /v1/orgs/<org>/publora/connections`: the LinkedIn accounts connected to the org's
/// Publora account, for the user to choose the one their schedules go out as (Settings,
/// `publoraPlatform`): `{ "connections": [{ "platformId": "linkedin-Tz9W5i6ZYG", … }] }`. A 409
/// until an admin saves the org's Publora key; a 502 saying why when Publora refuses.
pub async fn connections(
    org: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    orgs::enter(request, call, org).await?;
    let Some(publora) = call.publisher().client(org, call.now).await? else {
        return Err(Refusal::new(
            409,
            "The org has no Publora key yet: an admin saves it in Settings.",
        ));
    };
    let connections = publora
        .linkedin_connections()
        .await
        .map_err(|error| Refusal::new(502, sentence(&error.to_string())))?;
    Ok(http::json(200, &Connections { connections })?)
}

// --- Planning, for the writer too -----------------------------------------------------------

/// A part about to be scheduled: its id, what it sends and when it is due.
pub struct Planned {
    pub id: String,
    pub content: Content,
    pub due_at: i64,
}

impl Planned {
    /// It, to schedule for `member` on `proposal`, at `now`.
    pub fn for_member<'a>(
        &'a self,
        member: &'a str,
        proposal: &'a Proposal,
        now: i64,
    ) -> NewSchedule<'a> {
        NewSchedule {
            id: &self.id,
            member,
            proposal: &proposal.id,
            content: &self.content,
            due_at: self.due_at,
            now,
        }
    }
}

/// The parts the app plans on its own for `member`'s post just written for (`proposal`, with
/// Claude's `suggestion`), as their settings allow ([`Auto`], [`auto_parts`]): the suggested
/// reaction, and the repost when one is suggested and they have not reposted it yet; each in
/// the next slot of their paced queue. None for a reply, or with both turned off. For the
/// writer's batch, which schedules them as it answers (src/proposals.rs, `answer`), under its
/// lease ([`Holding`]).
pub async fn auto(
    call: &Call<'_>,
    org: &str,
    member: &str,
    proposal: &Proposal,
    suggestion: Option<&Suggestion>,
) -> Result<Vec<Planned>, Refusal> {
    // Nothing suggested, nothing made on its own: nothing to read.
    if suggestion.is_none() {
        return Ok(Vec::new());
    }
    // The member's settings and what they did on the post, read at once.
    let (settings, engaged) = try_join(
        call.db.settings().member(org, member),
        call.db
            .engagements()
            .on_activity(org, member, &proposal.activity_id),
    )
    .await?;
    let on = Auto::new(
        settings.scheduling,
        settings.auto_react,
        settings.auto_repost,
    );
    let parts = auto_parts(suggestion, on);
    let Some(suggestion) = suggestion.filter(|_| !parts.is_empty()) else {
        return Ok(Vec::new());
    };
    let reposted = parts.contains(&Part::Repost)
        && engaged
            .iter()
            .any(|engagement| engagement.content.part() == Part::Repost);
    let contents: Vec<Content> = parts
        .into_iter()
        .filter_map(|part| match part {
            Part::Reaction => Some(Content::Reaction {
                reaction: suggestion.reaction,
            }),
            Part::Repost => (!reposted).then_some(Content::Repost),
            Part::Comment => None,
        })
        .collect();
    if contents.is_empty() {
        return Ok(Vec::new());
    }
    plan(call, org, member, proposal, &settings, contents).await
}

/// The writer's guard for what [`auto`] planned: the statements adding them, which land only
/// while it holds the proposal's lease, before the statement that marks it written.
pub fn auto_statements(
    call: &Call<'_>,
    org: &str,
    member: &str,
    proposal: &Proposal,
    planned: &[Planned],
    holding: &Holding<'_>,
) -> worker::Result<Vec<worker::D1PreparedStatement>> {
    planned
        .iter()
        .map(|planned| {
            call.db.schedules().add(
                org,
                &planned.for_member(member, proposal, call.now),
                Some(holding),
            )
        })
        .collect()
}

/// When each of `contents` of `member`'s `proposal` goes out, in order, each after the one
/// before in their paced queue, by their pace (`xsocial_core::limits`), as [`Queue::slots`]
/// says.
async fn plan(
    call: &Call<'_>,
    org: &str,
    member: &str,
    proposal: &Proposal,
    settings: &MemberSettings,
    contents: Vec<Content>,
) -> Result<Vec<Planned>, Refusal> {
    // The member's queue as the pacing reads it: what waits, what they made today, what the
    // publisher sent as their identity in the last 24 hours, and its pace (none sent, and the
    // base pace, before they chose one).
    let zone = settings.zone();
    let today = pacing::day_of(call.now, &zone);
    let schedules = call.db.schedules();
    let account = settings.publora_platform.as_deref();
    // The four read at once: one round trip's wait, not four.
    let (waiting, made, recent, pace) = try_join4(
        schedules.queue(org, member),
        schedules.made_since(org, member, today.start),
        async {
            match account {
                Some(account) => schedules.sent_since(org, account, call.now - DAY).await,
                None => Ok(Vec::new()),
            }
        },
        call.db.paces().get_or_base(org, account),
    )
    .await?;
    let queue = Queue {
        waiting,
        made,
        recent,
        pace,
        proposal: &proposal.id,
        lead: &proposal.lead_id,
        limit: settings.daily_limit,
    };
    // One draw for each part's gap, then each part with its time.
    let mut randoms = Vec::with_capacity(contents.len());
    for _ in &contents {
        randoms.push(random::fraction()?);
    }
    let times = queue.slots(call.now, &randoms, &zone);
    contents
        .into_iter()
        .zip(times)
        .map(|(content, due_at)| {
            Ok(Planned {
                id: random::id()?,
                content,
                due_at,
            })
        })
        .collect()
}

/// A member's queue as the pacing reads it, for one part after another of `proposal` of
/// `lead`: what is waiting to go out, what they made today, when the publisher sent for them in
/// the last 24 hours (oldest first), their pace, and the most proposals of one lead they let go
/// out a day (`None` for no limit).
struct Queue<'a> {
    waiting: Vec<Queued>,
    made: Vec<Queued>,
    recent: Vec<i64>,
    pace: Pace,
    proposal: &'a str,
    lead: &'a str,
    limit: Option<u32>,
}

impl Queue<'_> {
    /// When each next part goes out, one per random draw (0 to 1, how long its gap is), in
    /// order: each in the paced queue after the one before (`xsocial_core::pacing::slot`), its
    /// pace's gaps apart, from the end of any pause, on the first day its lead has had fewer
    /// than the limit of its other proposals go out or due, and with room under its pace's
    /// ceiling (`Pace::room_from`).
    ///
    /// For example, at 12:00 with a like of John's due at 14:00 today and the base gaps (a draw
    /// of 0, 10 minutes): 14:10, then 14:20; with the gaps doubled after a limit, 14:20, then
    /// 14:40. With a limit of 1 and another of Jane's posts liked today, Jane's next go tomorrow
    /// from 0:10. Paused until 18:00 with nothing queued: 18:10.
    fn slots(&self, now: i64, randoms: &[f64], zone: &Tz) -> Vec<i64> {
        let from = self.pace.paused_until.map_or(now, |until| until.max(now));
        let gaps = self.pace.gaps();
        let mut taken: Vec<i64> = Vec::with_capacity(randoms.len());
        for random in randoms {
            let latest_on = |day: Day| -> Result<Option<i64>, Infallible> {
                let waiting = self.waiting.iter().map(|queued| queued.at);
                Ok(waiting
                    .chain(taken.iter().copied())
                    .filter(|at| day.holds(*at))
                    .max())
            };
            let used_on = |day: Day| -> Result<u32, Infallible> {
                let others: BTreeSet<&str> = self
                    .waiting
                    .iter()
                    .chain(&self.made)
                    .filter(|queued| {
                        queued.lead_id == self.lead
                            && queued.proposal_id != self.proposal
                            && day.holds(queued.at)
                    })
                    .map(|queued| queued.proposal_id.as_str())
                    .collect();
                Ok(u32::try_from(others.len()).unwrap_or(u32::MAX))
            };
            let Ok(at) = pacing::slot(
                from,
                gaps.draw(*random),
                zone,
                self.limit,
                latest_on,
                used_on,
            );
            // Under the ceiling, counting what went out, what waits and what was just taken,
            // oldest first: at 3 allowed with 3 sent since 10:00 yesterday, 10:00 today.
            let mut counted: Vec<i64> = self
                .recent
                .iter()
                .copied()
                .chain(self.waiting.iter().map(|queued| queued.at))
                .chain(taken.iter().copied())
                .collect();
            counted.sort_unstable();
            taken.push(self.pace.room_from(at, &counted));
        }
        taken
    }
}

// --- What the actions share -----------------------------------------------------------------

/// The `?status=` asked for, comma-separated: `scheduled,sending` when none is; a 400 for a
/// status that is not one.
fn statuses(request: &Request) -> Result<Vec<Status>, Refusal> {
    let Some(asked) = http::query(request, "status")? else {
        return Ok(vec![Status::Scheduled, Status::Sending]);
    };
    asked
        .split(',')
        .map(str::trim)
        .filter(|status| !status.is_empty())
        .map(|status| {
            serde_json::from_value(serde_json::Value::String(status.to_string()))
                .map_err(|_| Refusal::bad_request(format!("No schedule is {status:?}.")))
        })
        .collect()
}

/// The proposal of the org's activity `activity`, of a lead the user owns: a 404 for no such
/// activity, a 403 for another member's, a 409 before Claude proposed anything for it.
async fn proposal_of(
    call: &Call<'_>,
    entered: &Entered,
    org: &str,
    activity: &str,
) -> Result<Proposal, Refusal> {
    // The activity and its proposal read at once (both by the activity's id), refused in this
    // order: none, another member's, nothing proposed.
    let (found, proposal) = join(
        call.db.activities().get(org, activity, call.now),
        call.db.proposals().for_activity(org, activity),
    )
    .await;
    let found = found?.ok_or_else(Refusal::not_found)?;
    if found.owner_id != entered.user {
        return Err(Refusal::new(403, "This activity is another member's."));
    }
    proposal?.ok_or_else(|| Refusal::new(409, "Xsocial has not proposed anything for it yet."))
}

/// The user's schedule `id` in the org, or a 404: another member's is not theirs to see.
async fn own(call: &Call<'_>, entered: &Entered, org: &str, id: &str) -> Result<Schedule, Refusal> {
    call.db
        .schedules()
        .get(org, &entered.user, id)
        .await?
        .ok_or_else(Refusal::not_found)
}

/// The user's schedules of the org's proposal `proposal`, as the routes answer.
async fn of_proposal(
    call: &Call<'_>,
    org: &str,
    member: &str,
    proposal: &str,
) -> Result<Response, Refusal> {
    let schedules = call
        .db
        .schedules()
        .for_proposal(org, member, proposal)
        .await?;
    Ok(http::json(200, &Schedules { schedules })?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    // Cairo, three hours east of UTC in October, so local days differ from UTC's.
    fn zone() -> Tz {
        chrono_tz::Africa::Cairo
    }

    // 2026-10-`day` at `hour`:`minute` in Cairo, in milliseconds.
    fn at(day: u32, hour: u32, minute: u32) -> i64 {
        zone()
            .with_ymd_and_hms(2026, 10, day, hour, minute, 0)
            .unwrap()
            .timestamp_millis()
    }

    fn queued(proposal: &str, lead: &str, at: i64) -> Queued {
        Queued {
            proposal_id: proposal.to_string(),
            lead_id: lead.to_string(),
            at,
        }
    }

    fn queue(waiting: Vec<Queued>, made: Vec<Queued>, limit: Option<u32>) -> Queue<'static> {
        Queue {
            waiting,
            made,
            recent: Vec::new(),
            pace: Pace::default(),
            proposal: "p",
            lead: "jane",
            limit,
        }
    }

    #[test]
    fn paces_each_part_after_the_one_before_it() {
        let queue = queue(vec![queued("q", "john", at(10, 14, 0))], Vec::new(), None);

        assert_eq!(
            queue.slots(at(10, 12, 0), &[0.0, 0.0], &zone()),
            [at(10, 14, 10), at(10, 14, 20)]
        );
        assert!(queue.slots(at(10, 12, 0), &[], &zone()).is_empty());
    }

    #[test]
    fn paces_by_the_members_pace_after_a_limit() {
        let waiting = vec![queued("q", "john", at(10, 14, 0))];
        let stretched = Queue {
            pace: Pace {
                stretch: 200,
                ..Pace::default()
            },
            ..queue(waiting, Vec::new(), None)
        };
        let paused = Queue {
            pace: Pace {
                paused_until: Some(at(10, 18, 0)),
                ..Pace::default()
            },
            ..queue(Vec::new(), Vec::new(), None)
        };

        assert_eq!(
            stretched.slots(at(10, 12, 0), &[0.0, 0.0], &zone()),
            [at(10, 14, 20), at(10, 14, 40)]
        );
        assert_eq!(
            paused.slots(at(10, 12, 0), &[0.0], &zone()),
            [at(10, 18, 10)]
        );
    }

    #[test]
    fn keeps_under_the_members_ceiling() {
        // At most 3 in 24 hours, with 3 sent since 10:00 this morning.
        let capped = Queue {
            recent: vec![at(10, 10, 0), at(10, 11, 0), at(10, 11, 30)],
            pace: Pace {
                ceiling: Some(xsocial_core::limits::Ceiling {
                    most: 3,
                    set_at: at(10, 11, 45),
                }),
                ..Pace::default()
            },
            ..queue(Vec::new(), Vec::new(), None)
        };

        assert_eq!(
            capped.slots(at(10, 12, 0), &[0.0], &zone()),
            [at(11, 10, 0)]
        );
    }

    #[test]
    fn moves_a_lead_at_their_limit_to_the_next_day() {
        // Another post of Jane's was liked this morning; John's like waits at 14:00.
        let made = vec![queued("other", "jane", at(10, 9, 30))];
        let waiting = vec![queued("q", "john", at(10, 14, 0))];

        assert_eq!(
            queue(waiting.clone(), made.clone(), Some(2)).slots(at(10, 12, 0), &[0.0], &zone()),
            [at(10, 14, 10)]
        );
        assert_eq!(
            queue(waiting, made, Some(1)).slots(at(10, 12, 0), &[0.0], &zone()),
            [at(11, 0, 10)]
        );
    }

    #[test]
    fn does_not_count_the_proposal_itself_against_the_limit() {
        // Its own like went out this morning; its comment goes today.
        let made = vec![queued("p", "jane", at(10, 9, 30))];

        assert_eq!(
            queue(Vec::new(), made, Some(1)).slots(at(10, 12, 0), &[0.0], &zone()),
            [at(10, 12, 10)]
        );
    }
}
