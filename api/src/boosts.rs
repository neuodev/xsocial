//! Boosts (routes.rs; docs/advocacy.md, §4): a publication's plan of its advocates' engagements
//! on each of its LinkedIn posts, the org's or a member's own (a CEO's). Scheduling or publishing
//! a publication plans it ([`plan_boost`]): every advocate not paused, on every LinkedIn channel
//! of it but their own account's, with the parts they commit to, each due at random within its
//! part's window after the post goes out (`xsocial_core::boosting`). Rescheduled, its waiting
//! parts move with it; back to a draft or deleted, they are cancelled ([`cancel_boost`]). Its
//! parts are schedules (models/schedules.rs, `BoostPart`), sent by the publisher as each
//! advocate's account, paced by it.
//!
//! What members chose of it, before scheduling or after (models/boosts.rs), plans it: turned
//! off, nothing; else all but the parts it leaves out ("Sara: no repost on this one"). A part
//! taken off the post is one it leaves out from then on, rescheduled or not.
//!
//! ```text
//! GET  /v1/orgs/<org>/publications/<id>/boost   { "boosted": true, "skips": [{ "advocateId": "…", "part": "repost" }],
//!                                                 "parts": [{ "advocateId": "…", "channel": "linkedin-jane", "part": "reaction", … }] }
//! PUT  /v1/orgs/<org>/publications/<id>/boost   { "boosted": true, "skips": […] }: the choice, whole; the boost
//! POST /v1/orgs/<org>/boost-parts/<id>/cancel   one waiting part off its post, and left out; the boost
//! POST /v1/orgs/<org>/boost-parts/<id>/retry    a failed part again, due now; the boost
//! ```
//!
//! A publication is the org's, so any member of it chooses its boost, cancels or retries its
//! parts.
//!
//! Comments are written, approved and revised first (docs/advocacy.md, §5): not planned yet.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use worker::{Request, Response};
use xsocial_core::boosting;
use xsocial_core::channels::Platform;
use xsocial_core::engagements::{Content, Reaction};
use xsocial_core::publications::{Publication, Status};

use crate::Call;
use crate::http::{self, Refusal};
use crate::models::advocates::Advocate;
use crate::models::boosts::{BoostChoiceToSave, Skip, SkipToAdd};
use crate::models::schedules::{
    BoostPart, BoostPartRetry, BoostShift, ChannelBoostParts, NewBoostPart,
};
use crate::orgs;
use crate::publications;
use crate::random;

/// Whether a publication nobody chose for is boosted: every one, until the org's
/// `boost-by-default` setting (docs/advocacy.md, §4) lets it start off.
const BOOSTED_BY_DEFAULT: bool = true;

/// A publication's boost as the routes answer it: whether it is boosted, the parts it leaves
/// out, and its parts planned, on each channel, finished ones included.
#[derive(Serialize)]
struct Boost {
    boosted: bool,
    skips: Vec<Skip>,
    parts: Vec<BoostPart>,
}

/// `PUT /v1/orgs/<org>/publications/<id>/boost`'s body: the choice, whole, replacing the one
/// before. In JSON: `{ "boosted": true, "skips": [{ "advocateId": "…", "part": "repost" }] }`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct BoostChoiceBody {
    boosted: bool,
    skips: Vec<Skip>,
}

/// A part to plan, before its id and time are drawn: whose, on which channel, and what.
struct PartToPlan<'a> {
    advocate_id: &'a str,
    channel: &'a str,
    content: Content,
}

/// A boost to plan ([`plan_boost`]): `org`'s `publication`, just scheduled or published, going
/// out at `posted_at`, and when it was to go out before (`previous_posted_at`), when it was
/// scheduled already: its waiting parts move by the difference.
pub struct BoostToPlan<'a> {
    pub org: &'a str,
    pub publication: &'a Publication,
    pub posted_at: i64,
    pub previous_posted_at: Option<i64>,
}

/// A part's id and the time drawn for it, in milliseconds.
struct DrawnPart {
    id: String,
    due_at: i64,
}

// --- Routes ---------------------------------------------------------------------------------

/// Where a route on one publication's boost points: the org, and the publication's id.
pub struct BoostAt<'a> {
    pub org: &'a str,
    pub publication: &'a str,
}

/// `GET /v1/orgs/<org>/publications/<id>/boost`: the publication's boost, boosted by default and
/// with no part planned for a publication never scheduled.
pub async fn get_boost(
    boost_at: &BoostAt<'_>,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    orgs::enter(request, call, boost_at.org).await?;
    Ok(http::json(200, &read_boost(call, boost_at).await?)?)
}

/// `PUT /v1/orgs/<org>/publications/<id>/boost`: saves what is chosen of the publication's boost,
/// whole, and applies it to what is planned already ([`apply_boost_choice`]); the boost, as it
/// is then. A 400 for a skip naming no advocate of the org's; a 404 for no such publication.
pub async fn set_boost(
    boost_at: &BoostAt<'_>,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let org = boost_at.org;
    let entered = orgs::enter(request, call, org).await?;
    let body: BoostChoiceBody = http::body(request).await?;
    // The publication (a 404 for none), and the advocates its skips must name.
    let (publication, advocates) = futures_util::future::try_join(
        publications::find_publication(call, org, boost_at.publication),
        async { Ok::<_, Refusal>(call.db.advocates().list(org).await?) },
    )
    .await?;
    let is_unknown_advocate = |skip: &Skip| {
        !advocates
            .iter()
            .any(|advocate| advocate.id == skip.advocate_id)
    };
    if body.skips.iter().any(is_unknown_advocate) {
        return Err(Refusal::bad_request(
            "A part left out names no advocate of the org's.",
        ));
    }
    let choice = BoostChoiceToSave {
        publication: &publication.id,
        boosted: body.boosted,
        skips: &body.skips,
        by: &entered.user,
        now: call.now,
    };
    call.db.boosts().save_choice(org, &choice).await?;
    let choice_to_apply = ChoiceToApply {
        org,
        publication: &publication,
        boosted: body.boosted,
    };
    apply_boost_choice(call, &choice_to_apply).await?;
    Ok(http::json(200, &read_boost(call, boost_at).await?)?)
}

/// Where a route on one boost part points: the org, and the part's id.
pub struct BoostPartAt<'a> {
    pub org: &'a str,
    pub part: &'a str,
}

/// `POST /v1/orgs/<org>/boost-parts/<id>/cancel`: takes one advocate's waiting part off its
/// post, and leaves it out of the publication from then on (rescheduled, it isn't planned
/// again); the publication's boost, as it is then. A 409 for a part no longer waiting (sent,
/// being sent, cancelled), a 404 for none of the org's.
pub async fn cancel_boost_part(
    boost_part_at: &BoostPartAt<'_>,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let org = boost_part_at.org;
    let entered = orgs::enter(request, call, org).await?;
    let boost_part = find_boost_part(call, boost_part_at).await?;
    if !call
        .db
        .schedules()
        .cancel_boost_part(org, &boost_part.id, call.now)
        .await?
    {
        return Err(Refusal::new(
            409,
            "This part isn't waiting any more: it went out, is going out, or was cancelled.",
        ));
    }
    let skip = Skip {
        advocate_id: boost_part.advocate_id.clone(),
        part: boost_part.content.part(),
    };
    let skip_to_add = SkipToAdd {
        publication: &boost_part.publication_id,
        skip: &skip,
        by: &entered.user,
        now: call.now,
    };
    call.db.boosts().add_skip(org, &skip_to_add)?.run().await?;
    let boost_at = BoostAt {
        org,
        publication: &boost_part.publication_id,
    };
    Ok(http::json(200, &read_boost(call, &boost_at).await?)?)
}

/// `POST /v1/orgs/<org>/boost-parts/<id>/retry`: schedules a failed part again, due now, the
/// failed one kept as its record; the publication's boost, as it is then. A 409 for a part that
/// didn't fail, or one already waiting on the post again; a 404 for none of the org's.
pub async fn retry_boost_part(
    boost_part_at: &BoostPartAt<'_>,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let org = boost_part_at.org;
    orgs::enter(request, call, org).await?;
    let boost_part = find_boost_part(call, boost_part_at).await?;
    let new_id = random::id()?;
    let retry = BoostPartRetry {
        failed_id: &boost_part.id,
        new_id: &new_id,
        now: call.now,
    };
    if !call.db.schedules().retry_boost_part(org, &retry).await? {
        return Err(Refusal::new(
            409,
            "Only a failed part is tried again, and only once it isn't waiting on the post again.",
        ));
    }
    let boost_at = BoostAt {
        org,
        publication: &boost_part.publication_id,
    };
    Ok(http::json(200, &read_boost(call, &boost_at).await?)?)
}

/// The boost part `boost_part_at` names, or a 404 for none of its org's.
async fn find_boost_part(
    call: &Call<'_>,
    boost_part_at: &BoostPartAt<'_>,
) -> Result<BoostPart, Refusal> {
    call.db
        .schedules()
        .find_boost_part(boost_part_at.org, boost_part_at.part)
        .await?
        .ok_or_else(Refusal::not_found)
}

/// The boost of the publication `boost_at` names, as the routes answer it: what was chosen of
/// it, read at once with its parts.
async fn read_boost(call: &Call<'_>, boost_at: &BoostAt<'_>) -> Result<Boost, Refusal> {
    let (choice, parts) = futures_util::future::try_join(
        call.db
            .boosts()
            .find_choice(boost_at.org, boost_at.publication),
        call.db
            .schedules()
            .boost_parts(boost_at.org, boost_at.publication),
    )
    .await?;
    Ok(Boost {
        boosted: choice.boosted.unwrap_or(BOOSTED_BY_DEFAULT),
        skips: choice.skips,
        parts,
    })
}

/// A choice just saved ([`apply_boost_choice`]): `org`'s publication, and whether it is boosted
/// now; the parts it leaves out are read from the database, where they were just written.
struct ChoiceToApply<'a> {
    org: &'a str,
    publication: &'a Publication,
    boosted: bool,
}

/// Applies `choice_to_apply` to what is planned of its publication's boost: turned off, every
/// waiting part is cancelled; else those it leaves out are, and, while it still waits for its
/// time, those it takes back are planned. A publication out already gains no part: an advocate
/// added late would like a post long gone by.
///
///   off → all waiting cancelled; on, scheduled → skipped cancelled, the rest planned;
///   on, out or a draft → skipped cancelled
async fn apply_boost_choice(
    call: &Call<'_>,
    choice_to_apply: &ChoiceToApply<'_>,
) -> Result<(), Refusal> {
    let org = choice_to_apply.org;
    let publication = choice_to_apply.publication;
    let schedules = call.db.schedules();
    if !choice_to_apply.boosted {
        schedules
            .cancel_boost(org, &publication.id, call.now)
            .await?;
        return Ok(());
    }
    schedules
        .cancel_skipped_boost_parts(org, &publication.id, call.now)
        .await?;
    let Some(posted_at) = publication
        .scheduled_at
        .filter(|_| publication.status == Status::Scheduled)
    else {
        return Ok(());
    };
    let boost_to_plan = BoostToPlan {
        org,
        publication,
        posted_at,
        previous_posted_at: Some(posted_at),
    };
    plan_boost(call, &boost_to_plan).await
}

// --- Planning -------------------------------------------------------------------------------

/// Plans `boost_to_plan` at `call.now`, in one batch: when its publication was boosted before,
/// for another time (rescheduled), its waiting parts first move by the difference; then, unless
/// a member turned its boost off, each advocate not paused gets the parts they commit to on each
/// of its LinkedIn channels but their own account's, but those it leaves out, those they have
/// waiting there already keeping their time. A publication with no LinkedIn channel, or an org
/// with no advocate, plans nothing.
pub async fn plan_boost(call: &Call<'_>, boost_to_plan: &BoostToPlan<'_>) -> Result<(), Refusal> {
    let org = boost_to_plan.org;
    let publication = boost_to_plan.publication;
    let posted_at = boost_to_plan.posted_at;
    let schedules = call.db.schedules();
    let mut statements = Vec::new();
    if let Some(previous_posted_at) = boost_to_plan
        .previous_posted_at
        .filter(|previous_posted_at| *previous_posted_at != posted_at)
    {
        let boost_shift = BoostShift {
            publication: &publication.id,
            shift_ms: posted_at - previous_posted_at,
            now: call.now,
        };
        statements.push(schedules.shift_boost(org, &boost_shift)?);
    }

    // The advocates, each one's account by Publora's id (to leave them off their own post), and
    // what members chose of this boost.
    let (advocates, accounts, choice) = futures_util::future::try_join3(
        call.db.advocates().list(org),
        call.db.socials().list(org),
        call.db.boosts().find_choice(org, &publication.id),
    )
    .await?;
    let boosted = choice.boosted.unwrap_or(BOOSTED_BY_DEFAULT);
    let platform_id_by_account_id: HashMap<&str, &str> = accounts
        .iter()
        .map(|account| (account.id.as_str(), account.platform_id.as_str()))
        .collect();
    let is_skipped = |part_to_plan: &PartToPlan<'_>| {
        choice.skips.iter().any(|skip| {
            skip.advocate_id == part_to_plan.advocate_id && skip.part == part_to_plan.content.part()
        })
    };
    let linkedin_channels = publication
        .channels
        .iter()
        .filter(|channel| Platform::of(channel) == Some(Platform::Linkedin))
        // None at all when a member turned the boost off.
        .filter(|_| boosted);
    let parts_to_plan: Vec<PartToPlan<'_>> = linkedin_channels
        .flat_map(|channel| {
            advocates
                .iter()
                .filter(|advocate| advocate.paused_at.is_none())
                .filter(|advocate| {
                    platform_id_by_account_id.get(advocate.account_id.as_str())
                        != Some(&channel.as_str())
                })
                .flat_map(move |advocate| committed_parts(advocate, channel))
        })
        .filter(|part_to_plan| !is_skipped(part_to_plan))
        .collect();

    // An id and a time drawn within its window for each part, then one statement per channel.
    let mut drawn_parts = Vec::with_capacity(parts_to_plan.len());
    for part_to_plan in &parts_to_plan {
        let part = part_to_plan.content.part();
        drawn_parts.push(DrawnPart {
            id: random::id()?,
            due_at: boosting::draw_part_due_at(posted_at, part, random::fraction()?),
        });
    }
    for channel in &publication.channels {
        let channel_parts: Vec<NewBoostPart<'_>> = parts_to_plan
            .iter()
            .zip(&drawn_parts)
            .filter(|(part_to_plan, _)| part_to_plan.channel == channel)
            .map(|(part_to_plan, drawn_part)| NewBoostPart {
                id: &drawn_part.id,
                advocate_id: part_to_plan.advocate_id,
                content: &part_to_plan.content,
                due_at: drawn_part.due_at,
            })
            .collect();
        if channel_parts.is_empty() {
            continue;
        }
        let channel_boost_parts = ChannelBoostParts {
            publication: &publication.id,
            channel,
            parts: &channel_parts,
            now: call.now,
        };
        statements.push(schedules.add_boost_parts(org, &channel_boost_parts)?);
    }
    if statements.is_empty() {
        return Ok(());
    }
    call.db.batch(statements).await?;
    Ok(())
}

/// Cancels at `call.now` every part of the publication `publication`'s boost still waiting: it
/// went back to a draft, or was deleted.
pub async fn cancel_boost(call: &Call<'_>, org: &str, publication: &str) -> Result<(), Refusal> {
    call.db
        .schedules()
        .cancel_boost(org, publication, call.now)
        .await?;
    Ok(())
}

/// The parts `advocate` commits to on `channel`'s post, but comments (written and approved
/// first: docs/advocacy.md, §5): a like for a reaction, and a repost.
///
///   reacts, comments, reposts → [like, repost]; comments only → []
fn committed_parts<'a>(advocate: &'a Advocate, channel: &'a str) -> Vec<PartToPlan<'a>> {
    let like = Content::Reaction {
        reaction: Reaction::Like,
    };
    let commitment_and_content_pairs =
        [(advocate.reacts, like), (advocate.reposts, Content::Repost)];
    commitment_and_content_pairs
        .into_iter()
        .filter(|(committed, _)| *committed)
        .map(|(_, content)| PartToPlan {
            advocate_id: &advocate.id,
            channel,
            content,
        })
        .collect()
}
