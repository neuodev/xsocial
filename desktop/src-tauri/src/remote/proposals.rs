//! The proposals on the API (api/src/proposals.rs), and the writer's protocol: this desktop's
//! writer (writer.rs) leases the next proposal to write on the leads its member owns, writes it
//! with Claude Code, and answers it, or says why it failed, under the lease; the API checks the
//! answer again against the shape every proposal has, stores it with its transcript, and plans
//! the member's automatic reaction or repost. A lease lasts 15 minutes: one lost (the desktop
//! slept, or another took it over) refuses the answer, and the proposal is written again.
//!
//! ```text
//! POST /proposals/lease          → {lease, until, proposal, activity}, or 204: none waits
//! POST /proposals/<id>/answer    {lease, summary, suggestion, choices, pick, importance,
//!                                 tagIds, transcript}
//! POST /proposals/<id>/fail      {lease, error, transcript}
//! ```
//!
//! The member may cancel one before it is written (`POST /proposals/cancel`): its writer's
//! answer is refused then too.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::cloud::segment;
use crate::engagement::Past;
use crate::models::activities::{Activity, Importance};
use crate::models::proposals::{Proposal, Status, Suggestion};
use crate::remote::{Remote, query};
use crate::state::Error;

/// A proposal this desktop's writer holds, to write: the lease to answer it under (for 15
/// minutes), the proposal and the activity it answers.
#[derive(Debug, Deserialize)]
pub struct Leased {
    pub lease: String,
    pub proposal: Proposal,
    pub activity: Activity,
}

/// What Claude wrote for a proposal, as the API takes it: the three choices and the pick as
/// written (the API keeps them only when it suggests a comment), the post's summary and
/// suggestion, how much it matters and its tags, and how it was written.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Answer<'a> {
    pub lease: &'a str,
    pub summary: Option<&'a str>,
    pub suggestion: Option<&'a Suggestion>,
    pub choices: Vec<Written<'a>>,
    /// 1 to 3.
    pub pick: usize,
    pub importance: Option<Importance>,
    pub tag_ids: &'a [String],
    pub transcript: &'a Value,
    /// The versions of the org's strategy and the member's own it was written to (provenance,
    /// docs/strategy.md, §8); `None` for one not saved yet.
    pub strategy_id: Option<&'a str>,
    pub member_strategy_id: Option<&'a str>,
}

/// One choice as Claude wrote it.
#[derive(Debug, Serialize)]
pub struct Written<'a> {
    pub text: &'a str,
    pub reason: &'a str,
}

/// One page of the member's proposals in one status, with the activities they answer.
#[derive(Debug, Deserialize)]
pub struct ProposalPage {
    pub proposals: Vec<Proposal>,
    pub activities: Vec<Activity>,
    pub next: Option<String>,
}

#[derive(Deserialize)]
struct Count {
    count: i64,
}

#[derive(Deserialize)]
struct PastList {
    past: Vec<Past>,
}

#[derive(Deserialize)]
struct Feed {
    activities: Vec<Activity>,
}

impl Remote {
    /// The next proposal to write on the leads the member owns, held for this desktop for 15
    /// minutes; `None` when none waits.
    pub async fn lease_proposal(&self) -> Result<Option<Leased>, Error> {
        self.post_or_nothing("/proposals/lease", json!({})).await
    }

    /// Answers the leased proposal `id` with what Claude wrote: it is written. The API's word
    /// for why not when the lease was lost (the proposal will be written again).
    pub async fn answer_proposal(
        &self,
        id: &str,
        answer: &Answer<'_>,
    ) -> Result<Result<Proposal, String>, Error> {
        let body = serde_json::to_value(answer)
            .map_err(|error| Error(format!("the answer can't be sent ({error})")))?;
        self.attempt(&format!("/proposals/{}/answer", segment(id)), body)
            .await
    }

    /// Fails the leased proposal `id`, saying why, with how it was tried, if it was.
    pub async fn fail_proposal(
        &self,
        id: &str,
        lease: &str,
        error: &str,
        transcript: Option<&Value>,
    ) -> Result<(), Error> {
        let body = json!({ "lease": lease, "error": error, "transcript": transcript });
        let _ = self
            .attempt::<Proposal>(&format!("/proposals/{}/fail", segment(id)), body)
            .await?;
        Ok(())
    }

    /// One proposal of the org's; `None` for an id it has none of.
    pub async fn proposal(&self, id: &str) -> Result<Option<Proposal>, Error> {
        self.maybe(&format!("/proposals/{}", segment(id))).await
    }

    /// A page of the member's proposals in `status`, the oldest first, from the proposal `from`.
    pub async fn proposals(
        &self,
        status: Status,
        from: Option<&str>,
        limit: u32,
    ) -> Result<ProposalPage, Error> {
        let path = query(
            "/proposals",
            &[
                ("status", Some(status.as_str().to_string())),
                ("from", from.map(str::to_string)),
                ("limit", Some(limit.clamp(1, 100).to_string())),
            ],
        );
        self.get(&path).await
    }

    /// How many of the member's proposals are in `status`.
    pub async fn count_proposals(&self, status: Status) -> Result<i64, Error> {
        let path = query(
            "/proposals/count",
            &[("status", Some(status.as_str().into()))],
        );
        let count: Count = self.get(&path).await?;
        Ok(count.count)
    }

    /// Writes the failed or cancelled proposal `id` again; false when it was neither.
    pub async fn retry_proposal(&self, id: &str) -> Result<bool, Error> {
        let path = format!("/proposals/{}/retry", segment(id));
        Ok(self.attempt::<Proposal>(&path, json!({})).await?.is_ok())
    }

    /// Cancels at once the member's proposals waiting to be written or being written
    /// (`cancel_in_bulk`); those written, failed, cancelled already or unknown left out. Their
    /// writer's answer is refused after.
    pub async fn cancel_proposals(&self, ids: Option<&[String]>) -> Result<Vec<String>, Error> {
        self.cancel_in_bulk("/proposals/cancel", ids).await
    }

    /// Replaces the written proposal `id`'s choices with `choices`, the pick marked among them.
    pub async fn revise_proposal(
        &self,
        id: &str,
        choices: &[crate::models::proposals::Written],
    ) -> Result<Proposal, Error> {
        let pick = choices
            .iter()
            .position(|choice| choice.pick)
            .map(|at| at + 1);
        let body = json!({
            "choices": choices.iter()
                .map(|choice| json!({ "text": choice.text, "reason": choice.reason }))
                .collect::<Vec<_>>(),
            "pick": pick,
        });
        self.put(&format!("/proposals/{}/choices", segment(id)), body)
            .await
    }

    /// Changes what the written proposal `id` suggests doing with its post.
    pub async fn suggest_proposal(
        &self,
        id: &str,
        suggestion: &Suggestion,
    ) -> Result<Proposal, Error> {
        let body = serde_json::to_value(suggestion)
            .map_err(|error| Error(format!("the suggestion can't be sent ({error})")))?;
        self.put(&format!("/proposals/{}/suggestion", segment(id)), body)
            .await
    }

    /// How the proposal `id` was written, as its writer kept it; `None` when there is none.
    pub async fn transcript(&self, id: &str) -> Result<Option<Value>, Error> {
        self.maybe(&format!("/proposals/{}/transcript", segment(id)))
            .await
    }

    /// A lead's latest activities as the feed shows them, the latest first, up to `limit`
    /// (1 to 100): what Claude reads of them before answering one.
    pub async fn lead_feed(&self, lead: &str, limit: u32) -> Result<Vec<Activity>, Error> {
        let path = query(
            "/feed",
            &[
                ("leads", Some(lead.to_string())),
                ("limit", Some(limit.clamp(1, 100).to_string())),
            ],
        );
        let feed: Feed = self.get(&path).await?;
        Ok(feed.activities)
    }

    /// The lead's earlier activities with an outcome for the member, the latest first, but
    /// `except`, up to `limit`: each with what Claude proposed and what the member did.
    pub async fn past(&self, lead: &str, except: &str, limit: u32) -> Result<Vec<Past>, Error> {
        let path = query(
            &format!("/leads/{}/past", segment(lead)),
            &[
                ("except", Some(except.to_string())),
                ("limit", Some(limit.clamp(1, 100).to_string())),
            ],
        );
        let list: PastList = self.get(&path).await?;
        Ok(list.past)
    }
}
