//! Proposals (routes.rs): what Claude proposes doing with each new post and comment of a lead,
//! written by the writer of the lead's owner's desktop, on the owner's own Claude plan
//! (docs/cloud.md, "The desktop's long work"). A scrape's results open them
//! (collection.rs); the desktop builds the prompt, runs Claude Code, and reads the answer with its
//! self-checks (its engagement.rs); the API checks the answer again against the shape every
//! proposal has (packages/core, `proposals::proposed`) and stores it. Every route enters the org
//! first (orgs.rs, `enter`): a 404 for anyone outside it. Any member reads a proposal; only the
//! lead's owner writes it, retries or revises it, or reads its transcript, which holds what the
//! owner keeps about themselves.
//!
//! The writer, from the owner's desktop:
//!
//! ```text
//! POST /v1/orgs/<org>/proposals/lease          the oldest waiting, with a lease (204: none)
//! POST /v1/orgs/<org>/proposals/<id>/answer    { "lease": "…", "choices": [ … ], "pick": 2, … }
//!   or /v1/orgs/<org>/proposals/<id>/fail      { "lease": "…", "error": "Claude timed out" }
//! ```
//!
//! A lease lasts 15 minutes (models/proposals.rs, `LEASE_MS`). A writer that quit mid-write
//! holds nothing up: past it, the next lease takes the proposal over, and the late answer is
//! refused with a 409; so is the answer to one its owner cancelled meanwhile:
//!
//! ```text
//! POST /v1/orgs/<org>/proposals/cancel         { "from": "all" } or { "from": "ids", "ids": […] }
//! ```
//!
//! An answer also schedules what the owner lets the app make on its own of the post (their
//! auto-react and auto-repost; src/schedules.rs, `auto`), in the same batch, under the lease.

use futures_util::future::{join3, try_join};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use worker::{Request, Response};
use xsocial_core::activities::Importance;
use xsocial_core::proposals::{self, Suggestion};

use crate::Call;
use crate::http::{self, Refusal};
use crate::models::activities::Activity;
use crate::models::changes;
use crate::models::proposals::{Holding, LEASE_MS, NewChoice, Proposal, Provenance};
use crate::models::schedules::BulkCancel;
use crate::orgs::{self, Entered};
use crate::random;
use crate::schedules::{self, CancelAsked};

/// The longest error a failed proposal keeps, in characters.
const MAX_ERROR: usize = 2000;

/// The most tags an answer attaches to its activity.
const MAX_TAGS: usize = 100;

/// `POST /v1/orgs/<org>/proposals/lease`'s answer: the proposal to write, its activity, and the
/// lease to answer it under, until when.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Leased {
    lease: String,
    until: i64,
    proposal: Proposal,
    activity: Activity,
}

/// `POST /v1/orgs/<org>/proposals/<id>/answer`: what Claude wrote, as the desktop read it from
/// Claude's answer (its engagement.rs, `read`, and ranking.rs, `read`), and how.
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Answer {
    lease: String,
    /// What the post is about; a reply has none.
    #[serde(default)]
    summary: Option<String>,
    /// What Claude suggests doing with the post; a reply has none.
    #[serde(default)]
    suggestion: Option<Suggestion>,
    /// The three choices, as written: a post's are dropped when Claude suggests no comment.
    choices: Vec<Choice>,
    /// The number of Claude's pick among them: 1, 2 or 3.
    pick: usize,
    /// How much the activity matters, when the user described the levels.
    #[serde(default)]
    importance: Option<Importance>,
    /// The org's tags Claude attached to the activity.
    #[serde(default)]
    tag_ids: Vec<String>,
    /// How Claude wrote it: what it was given, and each attempt (the desktop's
    /// engagement.rs, `transcript`).
    #[serde(default)]
    transcript: Option<Value>,
    /// The version of the org's strategy it was written to (src/strategy.rs); none before one.
    #[serde(default)]
    strategy_id: Option<String>,
    /// The version of the writer's own strategy it was written to; none before one.
    #[serde(default)]
    member_strategy_id: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Choice {
    text: String,
    reason: String,
}

/// `POST /v1/orgs/<org>/proposals/<id>/fail`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Failure {
    lease: String,
    error: String,
    /// How far Claude got, when it got anywhere.
    #[serde(default)]
    transcript: Option<Value>,
}

/// `PUT /v1/orgs/<org>/proposals/<id>/choices`: three new choices, as Claude rewrote them with
/// the user in a chat.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Revision {
    choices: Vec<Choice>,
    pick: usize,
}

/// `POST /v1/orgs/<org>/proposals/lease`: leases the oldest proposal waiting to be written among
/// the leads the user owns, to the writer asking: 200 with it, its activity and the lease, or 204
/// when none waits.
pub async fn lease(org: &str, request: &mut Request, call: &Call<'_>) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    let lease = random::id()?;
    let Some(id) = call
        .db
        .proposals()
        .lease(org, &entered.user, &lease, call.now)
        .await?
    else {
        return Ok(http::done()?);
    };
    let proposal = find(call, org, &id).await?;
    let activity = call
        .db
        .activities()
        .get(org, &proposal.activity_id, call.now)
        .await?
        .ok_or_else(|| Refusal::internal(format!("proposal {id} has no activity")))?;
    let leased = Leased {
        lease,
        until: call.now + LEASE_MS,
        proposal,
        activity,
    };
    Ok(http::json(200, &leased)?)
}

/// `GET /v1/orgs/<org>/proposals/<id>`: one proposal, with its choices.
pub async fn show(
    org: &str,
    id: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    orgs::enter(request, call, org).await?;
    let proposal = find(call, org, id).await?;
    Ok(http::json(200, &proposal)?)
}

/// `POST /v1/orgs/<org>/proposals/<id>/answer`: what Claude wrote for a proposal, from the writer
/// holding its lease. Checked against the shape every proposal has (a 400 says what breaks it),
/// its transcript put in R2, then in one batch: the activity's summary and importance, its tags,
/// the choices, and the proposal written, its lease let go. A 409 when the lease is no longer
/// held: it ran out and another writer took the proposal over, or it was answered or cancelled
/// already.
pub async fn answer(
    org: &str,
    id: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    let body: Answer = http::body(request).await?;
    let provenance = Provenance {
        strategy_id: body.strategy_id.as_deref(),
        member_strategy_id: body.member_strategy_id.as_deref(),
    };
    // Its three checks read at once, none waiting on another's answer; their refusals taken in
    // the order they always came (whose it is, the lease, then, once the answer reads, the
    // strategies' versions), whichever query answered first.
    let (proposal, holding, provenanced) = join3(
        own(call, &entered, org, id),
        held(call, org, id, &body.lease),
        check_provenance(call, org, &entered.user, &provenance),
    )
    .await;
    let proposal = proposal?;
    holding?;
    let texts = body
        .choices
        .into_iter()
        .map(|choice| (choice.text, choice.reason))
        .collect();
    let proposed = proposals::proposed(
        proposal.kind,
        body.summary.as_deref(),
        body.suggestion,
        texts,
        body.pick,
    )
    .map_err(Refusal::bad_request)?;
    if body.tag_ids.len() > MAX_TAGS {
        return Err(Refusal::bad_request(format!(
            "An activity takes at most {MAX_TAGS} tags."
        )));
    }
    provenanced?;
    if let Some(transcript) = &body.transcript {
        keep_transcript(call, org, id, transcript).await?;
    }
    let mut choices = Vec::with_capacity(proposed.choices.len());
    for written in &proposed.choices {
        choices.push(NewChoice {
            id: random::id()?,
            written,
        });
    }
    // What the owner lets the app make on its own of the post: planned now, scheduled with the
    // rest, under the lease.
    let planned = schedules::auto(
        call,
        org,
        &entered.user,
        &proposal,
        proposed.suggestion.as_ref(),
    )
    .await?;

    let db = call.db;
    let holding = Holding::Lease(&body.lease);
    let mut statements = vec![db.activities().judge(
        org,
        id,
        holding,
        &proposal.activity_id,
        proposed.summary.as_deref(),
        body.importance,
    )?];
    statements.extend(
        db.tags()
            .attach(org, id, holding, &proposal.activity_id, &body.tag_ids)?,
    );
    statements.extend(db.proposals().replace_choices(org, id, holding, &choices)?);
    statements.extend(schedules::auto_statements(
        call,
        org,
        &entered.user,
        &proposal,
        &planned,
        &holding,
    )?);
    statements.push(db.proposals().written(
        org,
        id,
        &body.lease,
        proposed.suggestion.as_ref(),
        &provenance,
        call.now,
    )?);
    landed(db.batch_results(statements).await?, NOT_HELD)?;
    respond(call, org, id).await
}

/// Nothing, when the strategies' versions an answer names are the org's own and its writer's
/// own (docs/strategy.md, §8); a 400 for any other: a version of another org's, of the org's
/// given as the writer's, or of another member's.
async fn check_provenance(
    call: &Call<'_>,
    org: &str,
    writer: &str,
    provenance: &Provenance<'_>,
) -> Result<(), Refusal> {
    let strategies = call.db.strategies();
    // Whose each version named is, both read at once; `None` for one not named.
    let (org_owner, member_owner) = try_join(
        async {
            match provenance.strategy_id {
                Some(id) => strategies.owner_of(org, id).await.map(Some),
                None => Ok(None),
            }
        },
        async {
            match provenance.member_strategy_id {
                Some(id) => strategies.owner_of(org, id).await.map(Some),
                None => Ok(None),
            }
        },
    )
    .await?;
    // The org's, its member none.
    if org_owner.is_some_and(|owner| owner != Some(None)) {
        return Err(Refusal::bad_request(
            "That is no version of the org's strategy.",
        ));
    }
    // The writer's own.
    if member_owner.is_some_and(|owner| owner != Some(Some(writer.to_string()))) {
        return Err(Refusal::bad_request("That is no version of your strategy."));
    }
    Ok(())
}

/// `POST /v1/orgs/<org>/proposals/<id>/fail`: why a proposal could not be written, from the
/// writer holding its lease, with the transcript of how far Claude got. A 409 when the lease is
/// no longer held.
pub async fn fail(
    org: &str,
    id: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    let body: Failure = http::body(request).await?;
    own(call, &entered, org, id).await?;
    let error = body.error.trim();
    if error.is_empty() {
        return Err(Refusal::bad_request("Say why the proposal failed."));
    }
    let error: String = error.chars().take(MAX_ERROR).collect();
    held(call, org, id, &body.lease).await?;
    if let Some(transcript) = &body.transcript {
        keep_transcript(call, org, id, transcript).await?;
    }
    if !call
        .db
        .proposals()
        .fail(org, id, &body.lease, &error, call.now)
        .await?
    {
        return Err(Refusal::new(409, NOT_HELD));
    }
    respond(call, org, id).await
}

/// `POST /v1/orgs/<org>/proposals/<id>/retry`: writes a failed or cancelled proposal again, for
/// the lead's owner: back to waiting for their writer. A 409 for one neither.
pub async fn retry(
    org: &str,
    id: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    own(call, &entered, org, id).await?;
    if !call.db.proposals().retry(org, id, call.now).await? {
        return Err(Refusal::new(
            409,
            "Only a proposal that failed or was cancelled can be retried.",
        ));
    }
    respond(call, org, id).await
}

/// `POST /v1/orgs/<org>/proposals/cancel`: cancels at once the user's proposals waiting to be
/// written or being written, all of them or those the body names (`schedules::CancelAsked`), in
/// one statement however many they are; a writer's answer to one is refused after. Answers the
/// ids it cancelled: one written, failed or cancelled already, another member's, or unknown, is
/// passed over, not refused. A 400 for more than 1,000 ids.
///
///   { "from": "all" } → 200 { "ids": ["p1", "p2", …] }
pub async fn cancel_many(
    org: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    let body: CancelAsked = http::body(request).await?;
    let ids_json = body.ids_json("proposals")?;
    let cancelled = call
        .db
        .proposals()
        .cancel_many(&BulkCancel {
            org,
            member: &entered.user,
            ids: ids_json.as_deref(),
            now: call.now,
        })
        .await?;
    schedules::answer_cancelled(cancelled)
}

/// `PUT /v1/orgs/<org>/proposals/<id>/choices`: replaces a written proposal's choices with three
/// Claude rewrote with its lead's owner in a chat, its pick marked; for a post without comments,
/// it gives it some again. A 400 for choices of the wrong shape, a 409 for a proposal not written.
pub async fn revise(
    org: &str,
    id: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    let body: Revision = http::body(request).await?;
    own(call, &entered, org, id).await?;
    let texts = body
        .choices
        .into_iter()
        .map(|choice| (choice.text, choice.reason))
        .collect();
    let written = proposals::choices(texts, body.pick).map_err(Refusal::bad_request)?;
    let mut choices = Vec::with_capacity(written.len());
    for written in &written {
        choices.push(NewChoice {
            id: random::id()?,
            written,
        });
    }

    let db = call.db;
    let mut statements =
        Vec::from(
            db.proposals()
                .replace_choices(org, id, Holding::Written, &choices)?,
        );
    statements.push(db.proposals().revised(org, id, call.now)?);
    landed(
        db.batch_results(statements).await?,
        "Only a written proposal can be revised.",
    )?;
    respond(call, org, id).await
}

/// `PUT /v1/orgs/<org>/proposals/<id>/suggestion`: replaces what Claude suggests doing with a
/// written post, as its lead's owner asked in a chat (e.g. a like for every job post). A
/// suggestion other than commenting removes the comments, which it no longer suggests. A 400 for
/// a blank reason, a 409 for a reply's proposal or one not written.
pub async fn suggest(
    org: &str,
    id: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    let body: Suggestion = http::body(request).await?;
    own(call, &entered, org, id).await?;
    // Trimmed as a written one is; for a post it fails only on a blank reason.
    let Ok(Some(suggestion)) = proposals::suggestion(Some(body), true) else {
        return Err(Refusal::bad_request("The suggestion needs a reason."));
    };
    let db = call.db;
    let statements = db.proposals().resuggest(org, id, &suggestion, call.now)?;
    landed(
        db.batch_results(statements).await?,
        "Only a written proposal for a post takes a suggestion.",
    )?;
    respond(call, org, id).await
}

/// `GET /v1/orgs/<org>/proposals/<id>/transcript`: how Claude wrote a proposal, for its lead's
/// owner: what it was given and each attempt, as the writer sent it. A 404 when it has none (not
/// written yet, or failed before Claude was asked).
pub async fn transcript(
    org: &str,
    id: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    own(call, &entered, org, id).await?;
    let object = call
        .files
        .get(transcript_key(org, id))
        .execute()
        .await?
        .ok_or_else(Refusal::not_found)?;
    let body = object
        .body()
        .ok_or_else(|| Refusal::internal(format!("proposal {id}'s transcript has no body")))?;
    let transcript: Value = serde_json::from_str(&body.text().await?)
        .map_err(|error| Refusal::internal(format!("proposal {id}'s transcript: {error}")))?;
    Ok(http::json(200, &transcript)?)
}

// --- What the actions share -----------------------------------------------------------------

/// Why a writer's answer is refused when it no longer holds the proposal's lease.
const NOT_HELD: &str = "This proposal is no longer this writer's to answer: its lease ran out, \
                        or it was answered or cancelled already.";

/// Where in R2 a proposal's transcript is: `orgs/<org>/proposals/<proposal>/transcript.json`.
pub fn transcript_key(org: &str, proposal: &str) -> String {
    format!("orgs/{org}/proposals/{proposal}/transcript.json")
}

/// Puts `transcript` in R2 as proposal `id`'s, replacing any it had: a proposal retried after
/// failing keeps how it was last written.
async fn keep_transcript(
    call: &Call<'_>,
    org: &str,
    id: &str,
    transcript: &Value,
) -> Result<(), Refusal> {
    let text = serde_json::to_string(transcript)
        .map_err(|error| Refusal::internal(format!("a proposal's transcript: {error}")))?;
    call.files
        .put(transcript_key(org, id), text)
        .execute()
        .await?;
    Ok(())
}

/// The org's proposal `id`, or a 404.
async fn find(call: &Call<'_>, org: &str, id: &str) -> Result<Proposal, Refusal> {
    call.db
        .proposals()
        .get(org, id)
        .await?
        .ok_or_else(Refusal::not_found)
}

/// The org's proposal `id`, on a lead the user owns: a 404 for no such proposal, a 403 for
/// another member's.
async fn own(call: &Call<'_>, entered: &Entered, org: &str, id: &str) -> Result<Proposal, Refusal> {
    let proposal = find(call, org, id).await?;
    if proposal.owner_id != entered.user {
        return Err(Refusal::new(403, "This proposal is another member's."));
    }
    Ok(proposal)
}

/// Nothing, when the org's proposal `id` is being written under `lease`; else a 409. Checked
/// before the transcript goes to R2, so a writer that lost the proposal never replaces the
/// transcript of the writer that took it over; the batch checks again as it lands.
async fn held(call: &Call<'_>, org: &str, id: &str, lease: &str) -> Result<(), Refusal> {
    if !call.db.proposals().holds(org, id, lease).await? {
        return Err(Refusal::new(409, NOT_HELD));
    }
    Ok(())
}

/// Nothing, when the last statement of a guarded batch changed its row; else a 409 saying
/// `refused`. Every statement before it was guarded by the same condition, so none of them
/// changed anything either.
fn landed(results: Vec<worker::D1Result>, refused: &str) -> Result<(), Refusal> {
    let last = results
        .last()
        .ok_or_else(|| Refusal::internal("a batch with no statements"))?;
    if changes(last)? == 0 {
        return Err(Refusal::new(409, refused));
    }
    Ok(())
}

async fn respond(call: &Call<'_>, org: &str, id: &str) -> Result<Response, Refusal> {
    let proposal = find(call, org, id).await?;
    Ok(http::json(200, &proposal)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_a_transcript_by_its_proposal() {
        assert_eq!(
            transcript_key("o", "p"),
            "orgs/o/proposals/p/transcript.json"
        );
    }

    #[test]
    fn reads_an_answer_closed() {
        let answer = serde_json::json!({
            "lease": "l",
            "summary": "منشور",
            "suggestion": { "reaction": "like", "action": "comment", "reason": "Why" },
            "choices": [{ "text": "a", "reason": "r" }],
            "pick": 1,
            "importance": "high",
            "tagIds": ["t"],
            "transcript": { "attempts": [] }
        });
        assert!(serde_json::from_value::<Answer>(answer.clone()).is_ok());

        let mut extra = answer;
        extra["status"] = serde_json::json!("written");
        assert!(serde_json::from_value::<Answer>(extra).is_err());
    }
}
