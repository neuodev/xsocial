//! Boosts (routes.rs; docs/advocacy.md, §4): a publication's plan of its advocates' engagements
//! on each of its LinkedIn posts, the org's or a member's own (a CEO's). Scheduling or publishing
//! a publication plans it ([`plan_boost`]): every advocate not paused, on every LinkedIn channel
//! of it but their own account's, with the parts they commit to, each due at random within its
//! part's window after the post goes out (`xsocial_core::boosting`). Rescheduled, its waiting
//! parts move with it; back to a draft or deleted, they are cancelled ([`cancel_boost`]). Its
//! parts are schedules (models/schedules.rs, `BoostPart`), sent by the publisher as each
//! advocate's account, paced by it.
//!
//! ```text
//! GET  /v1/orgs/<org>/publications/<id>/boost   { "parts": [{ "advocateId": "…", "channel": "linkedin-jane", "part": "reaction", … }] }
//! POST /v1/orgs/<org>/boost-parts/<id>/cancel   one waiting part off its post; the boost
//! POST /v1/orgs/<org>/boost-parts/<id>/retry    a failed part again, due now; the boost
//! ```
//!
//! A publication is the org's, so any member of it cancels or retries its parts.
//!
//! Comments are written, approved and revised first (docs/advocacy.md, §5): not planned yet.

use std::collections::HashMap;

use serde::Serialize;
use worker::{Request, Response};
use xsocial_core::boosting;
use xsocial_core::channels::Platform;
use xsocial_core::engagements::{Content, Reaction};
use xsocial_core::publications::Publication;

use crate::Call;
use crate::http::{self, Refusal};
use crate::models::advocates::Advocate;
use crate::models::schedules::{
    BoostPart, BoostPartRetry, BoostShift, ChannelBoostParts, NewBoostPart,
};
use crate::orgs;
use crate::random;

/// `GET /v1/orgs/<org>/publications/<id>/boost`'s answer.
#[derive(Serialize)]
struct Boost {
    parts: Vec<BoostPart>,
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

/// `GET /v1/orgs/<org>/publications/<id>/boost`: every part of the publication's boost, on each
/// channel, finished ones included; none for a publication never boosted.
pub async fn get_boost(
    boost_at: &BoostAt<'_>,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    orgs::enter(request, call, boost_at.org).await?;
    let parts = call
        .db
        .schedules()
        .boost_parts(boost_at.org, boost_at.publication)
        .await?;
    Ok(http::json(200, &Boost { parts })?)
}

/// Where a route on one boost part points: the org, and the part's id.
pub struct BoostPartAt<'a> {
    pub org: &'a str,
    pub part: &'a str,
}

/// `POST /v1/orgs/<org>/boost-parts/<id>/cancel`: takes one advocate's waiting part off its
/// post; the publication's boost, as it is then. A 409 for a part no longer waiting (sent, being
/// sent, cancelled), a 404 for none of the org's.
pub async fn cancel_boost_part(
    boost_part_at: &BoostPartAt<'_>,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let org = boost_part_at.org;
    orgs::enter(request, call, org).await?;
    let boost_part = find_boost_part(call, boost_part_at).await?;
    let schedules = call.db.schedules();
    if !schedules
        .cancel_boost_part(org, &boost_part.id, call.now)
        .await?
    {
        return Err(Refusal::new(
            409,
            "This part isn't waiting any more: it went out, is going out, or was cancelled.",
        ));
    }
    let parts = schedules
        .boost_parts(org, &boost_part.publication_id)
        .await?;
    Ok(http::json(200, &Boost { parts })?)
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
    let schedules = call.db.schedules();
    if !schedules.retry_boost_part(org, &retry).await? {
        return Err(Refusal::new(
            409,
            "Only a failed part is tried again, and only once it isn't waiting on the post again.",
        ));
    }
    let parts = schedules
        .boost_parts(org, &boost_part.publication_id)
        .await?;
    Ok(http::json(200, &Boost { parts })?)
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

// --- Planning -------------------------------------------------------------------------------

/// Plans `boost_to_plan` at `call.now`, in one batch: when its publication was boosted before,
/// for another time (rescheduled), its waiting parts first move by the difference; then each
/// advocate not paused gets the parts they commit to on each of its LinkedIn channels but their
/// own account's, those they have waiting there already keeping their time. A publication with
/// no LinkedIn channel, or an org with no advocate, plans nothing.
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

    // The advocates, and each one's account by Publora's id, to leave them off their own post.
    let (advocates, accounts) =
        futures_util::future::try_join(call.db.advocates().list(org), call.db.socials().list(org))
            .await?;
    let platform_id_by_account_id: HashMap<&str, &str> = accounts
        .iter()
        .map(|account| (account.id.as_str(), account.platform_id.as_str()))
        .collect();
    let linkedin_channels = publication
        .channels
        .iter()
        .filter(|channel| Platform::of(channel) == Some(Platform::Linkedin));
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
