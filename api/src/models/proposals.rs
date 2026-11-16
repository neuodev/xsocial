//! Proposals: for each new post or comment of a lead, what Claude proposes doing with it, with
//! its choices, written on the desktop of the lead's owner. See migrations/0004_proposals.sql,
//! and the desktop's models/proposals for what a proposal is.
//!
//! # Its life
//!
//! ```text
//!   writing ──> written
//!      │
//!      ├─> failed ────(retry)──> writing
//!      └─> cancelled ─(retry)──> writing
//! ```
//!
//! A scrape's results open one for each post and comment new to the lead ([`Proposals::open`]).
//! The writer of the owner's desktop leases the oldest waiting ([`Proposals::lease`]), and
//! answers it under that lease: written ([`Proposals::written`]) or failed
//! ([`Proposals::fail`]). A lease lasts [`LEASE_MS`]; past it, the next lease takes the proposal
//! over, so a desktop that quit mid-write holds nothing up, and its late answer is refused. The
//! owner may cancel one before it is written ([`Proposals::cancel_many`]), its lease let go, so
//! its writer's answer is refused too.
//!
//! What answering a proposal writes besides it (the activity's summary, importance and tags,
//! the choices) is only written while the lease is held ([`held`]), so all of it lands with the
//! proposal's own change in one batch, or none of it.

use serde::{Deserialize, Serialize};
use worker::{D1PreparedStatement, D1Result, D1Type};
use xsocial_core::engagements::Reaction;
use xsocial_core::proposals::{Action, Kind, Status, Suggestion, Written};

use super::schedules::BulkCancel;
use super::{Db, json, ms, optional};

/// How long a writer has a proposal to itself: 15 minutes, a few of Claude Code's attempts.
pub const LEASE_MS: i64 = 15 * 60 * 1000;

pub struct Proposals<'a> {
    pub(super) db: &'a Db,
}

/// A proposal, as the desktop's `Proposal` (desktop/src-tauri/src/models/proposals), with the
/// lead it is about and its owner, whose desktop writes it. Never its lease: only the writer
/// that took it has that.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Proposal {
    pub id: String,
    pub activity_id: String,
    pub lead_id: String,
    pub owner_id: String,
    pub kind: Kind,
    pub status: Status,
    /// Claude's choices, in its order; empty until it has written them, and for a post Claude
    /// suggests no comment on.
    pub choices: Vec<Choice>,
    /// What Claude suggests doing with the post; `None` for a reply.
    pub suggestion: Option<Suggestion>,
    /// Why writing it failed; set when it did.
    pub error: Option<String>,
    /// The versions of the org's strategy and its lead's owner's it was written to (models/
    /// strategies.rs); `None` before it is, for one written before strategies, or once gone.
    pub strategy_id: Option<String>,
    pub member_strategy_id: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
}

/// One comment (or reply) Claude proposed, as stored.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Choice {
    pub id: String,
    /// 1 to 3, in Claude's order.
    pub position: i64,
    pub text: String,
    pub reason: String,
    /// Claude's pick; exactly one choice of a proposal has it.
    pub pick: bool,
}

/// A proposal as D1 answers it: flat, its suggestion in three columns.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Row {
    id: String,
    activity_id: String,
    lead_id: String,
    owner_id: String,
    kind: Kind,
    status: Status,
    suggested_reaction: Option<Reaction>,
    suggested_action: Option<Action>,
    suggestion_reason: Option<String>,
    error: Option<String>,
    strategy_id: Option<String>,
    member_strategy_id: Option<String>,
    created_at: i64,
    updated_at: i64,
}

/// A choice as D1 answers it: its pick a number, 0 or 1.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ChoiceRow {
    id: String,
    proposal_id: String,
    position: i64,
    text: String,
    reason: String,
    pick: i64,
}

const PROPOSAL: &str = "proposals.id, proposals.activity_id AS activityId,
    activities.lead_id AS leadId, leads.owner_id AS ownerId, proposals.kind, proposals.status,
    proposals.suggested_reaction AS suggestedReaction,
    proposals.suggested_action AS suggestedAction,
    proposals.suggestion_reason AS suggestionReason, proposals.error,
    proposals.strategy_id AS strategyId, proposals.member_strategy_id AS memberStrategyId,
    proposals.created_at AS createdAt, proposals.updated_at AS updatedAt";

/// What [`PROPOSAL`] reads from: each proposal with its activity and lead.
const PROPOSAL_FROM: &str = "FROM proposals
    JOIN activities ON activities.id = proposals.activity_id
    JOIN leads ON leads.id = activities.lead_id";

/// A failed proposal whose activity its owner settled: nothing waits on it, so it is in no list
/// of its status. Retrying it still writes it again.
const SETTLED_FAILURE: &str = "(proposals.status = 'failed' AND activities.settled_at IS NOT NULL)";

/// A page of proposals, and the proposal the next page starts at; `None` after the last.
#[derive(Debug, Serialize)]
pub struct Page {
    pub proposals: Vec<Proposal>,
    pub next: Option<String>,
}

/// A proposal to open for an activity a scrape is storing: both ids, made in Rust.
#[derive(Debug, Serialize)]
pub struct Opening {
    pub activity: String,
    pub proposal: String,
}

/// The versions of the strategies a proposal was written to: the org's, and its lead's owner's
/// (models/strategies.rs); `None` for one with no version yet.
pub struct Provenance<'a> {
    pub strategy_id: Option<&'a str>,
    pub member_strategy_id: Option<&'a str>,
}

/// A choice about to be stored, with its id, made by the caller.
pub struct NewChoice<'a> {
    pub id: String,
    pub written: &'a Written,
}

/// A choice as the statement storing it reads it, numbered.
#[derive(Serialize)]
struct Numbered<'a> {
    id: &'a str,
    position: usize,
    text: &'a str,
    reason: &'a str,
    pick: bool,
}

/// What a write on a proposal needs of it to land: that it is still being written under this
/// lease (the writer answering it), or that it is written (the user revising it in a chat).
#[derive(Debug, Clone, Copy)]
pub enum Holding<'a> {
    Lease(&'a str),
    Written,
}

impl Holding<'_> {
    /// The lease, as the `?3` every guarded statement binds; null when none is needed.
    fn value(&self) -> D1Type<'_> {
        match self {
            Holding::Lease(lease) => D1Type::Text(lease),
            Holding::Written => D1Type::Null,
        }
    }
}

/// The condition a write on proposal `?2` of org `?1` lands under, for a statement of any table
/// to add to its `WHERE`, binding the org as `?1`, the proposal as `?2` and the
/// [`Holding`]'s value as `?3`, its own values from `?4` on.
///
/// For `Holding::Lease`: `EXISTS (SELECT 1 FROM proposals WHERE org_id = ?1 AND id = ?2 AND
/// status = 'writing' AND lease_id = ?3)`.
pub fn held(holding: Holding) -> String {
    let condition = match holding {
        Holding::Lease(_) => "status = 'writing' AND lease_id = ?3",
        Holding::Written => "status = 'written' AND ?3 IS NULL",
    };
    format!("EXISTS (SELECT 1 FROM proposals WHERE org_id = ?1 AND id = ?2 AND {condition})")
}

/// The values every guarded statement starts with: the org, the proposal and the holding's.
pub(super) fn guarded<'a>(
    org: &'a str,
    proposal: &'a str,
    holding: &'a Holding<'a>,
) -> [D1Type<'a>; 3] {
    [D1Type::Text(org), D1Type::Text(proposal), holding.value()]
}

impl Proposals<'_> {
    /// Opens a proposal for each of `openings` whose activity scrape `scrape` of `org` stored,
    /// a post's to `comment` on it and a comment's to `reply`, in one statement. An activity a
    /// scrape found again keeps the id an earlier scrape gave it, so its opening matches nothing:
    /// only what is new to the lead is proposed for. Reactions are left out: there is nothing of
    /// the lead's own to answer. One already open stays as it is.
    ///
    /// For example, a scrape that stored 2 posts, 1 comment and 4 reactions, and found 3 more
    /// posts it already had, opens 3.
    pub fn open(
        &self,
        org: &str,
        scrape: &str,
        openings: &[Opening],
        now: i64,
    ) -> worker::Result<D1PreparedStatement> {
        let rows = json(openings)?;
        self.db.statement(
            "INSERT INTO proposals (id, org_id, activity_id, kind, status, created_at, updated_at)
             SELECT opening.value ->> 'proposal', ?1, activities.id,
                    CASE activities.kind WHEN 'post' THEN 'comment' ELSE 'reply' END,
                    'writing', ?3, ?3
             FROM json_each(?4) AS opening
             JOIN activities ON activities.id = opening.value ->> 'activity'
             WHERE activities.org_id = ?1 AND activities.scrape_id = ?2
               AND activities.kind IN ('post', 'comment')
             ON CONFLICT (activity_id) DO NOTHING",
            &[
                D1Type::Text(org),
                D1Type::Text(scrape),
                ms(now),
                D1Type::Text(&rows),
            ],
        )
    }

    /// Leases `org`'s oldest proposal waiting to be written among the leads `owner` owns, to the
    /// writer `lease` names, until [`LEASE_MS`] after `now`: one no writer holds, or whose lease
    /// ran out. Its id; `None` when none waits. One statement, so two writers asking at once
    /// never take the same one.
    pub async fn lease(
        &self,
        org: &str,
        owner: &str,
        lease: &str,
        now: i64,
    ) -> worker::Result<Option<String>> {
        #[derive(Deserialize)]
        struct Leased {
            id: String,
        }
        let leased: Option<Leased> = self
            .db
            .statement(
                "UPDATE proposals SET lease_id = ?3, lease_until = ?4 + ?5
                 WHERE id = (SELECT proposals.id FROM proposals
                             JOIN activities ON activities.id = proposals.activity_id
                             JOIN leads ON leads.id = activities.lead_id
                             WHERE proposals.org_id = ?1 AND proposals.status = 'writing'
                               AND leads.owner_id = ?2
                               AND (proposals.lease_until IS NULL OR proposals.lease_until <= ?4)
                             ORDER BY proposals.created_at, proposals.id LIMIT 1)
                 RETURNING id",
                &[
                    D1Type::Text(org),
                    D1Type::Text(owner),
                    D1Type::Text(lease),
                    ms(now),
                    ms(LEASE_MS),
                ],
            )?
            .first(None)
            .await?;
        Ok(leased.map(|leased| leased.id))
    }

    /// `org`'s proposal `id`, with its choices: both read in one batch.
    pub async fn get(&self, org: &str, id: &str) -> worker::Result<Option<Proposal>> {
        let row = self.db.statement(
            &format!(
                "SELECT {PROPOSAL} {PROPOSAL_FROM}
                 WHERE proposals.org_id = ?1 AND proposals.id = ?2"
            ),
            &[D1Type::Text(org), D1Type::Text(id)],
        )?;
        let choices = self.db.statement(
            "SELECT id, proposal_id AS proposalId, position, text, reason, pick FROM choices
             WHERE org_id = ?1 AND proposal_id = ?2
             ORDER BY position",
            &[D1Type::Text(org), D1Type::Text(id)],
        )?;
        let [rows, choices] = pair(self.db.batch_results(vec![row, choices]).await?)?;
        let Some(row) = rows.results::<Row>()?.into_iter().next() else {
            return Ok(None);
        };
        Ok(Some(proposal(row, choices.results()?)?))
    }

    /// The two statements reading the proposals answering `org`'s activities `activities` (a
    /// JSON array of ids) and their choices, neither waiting on the other's answer, so both go in
    /// one batch with the rest of the cards' (review.rs, `cards_of`); read back by
    /// [`for_activities_from`].
    pub fn for_activities_statements(
        &self,
        org: &str,
        activities: &str,
    ) -> worker::Result<[D1PreparedStatement; 2]> {
        let proposals = self.db.statement(
            &format!(
                "SELECT {PROPOSAL} {PROPOSAL_FROM}
                 WHERE proposals.org_id = ?1
                   AND proposals.activity_id IN (SELECT value FROM json_each(?2))"
            ),
            &[D1Type::Text(org), D1Type::Text(activities)],
        )?;
        let choices = self.db.statement(
            "SELECT choices.id, choices.proposal_id AS proposalId, choices.position, choices.text,
                    choices.reason, choices.pick
             FROM choices JOIN proposals ON proposals.id = choices.proposal_id
             WHERE choices.org_id = ?1
               AND proposals.activity_id IN (SELECT value FROM json_each(?2))
             ORDER BY choices.proposal_id, choices.position",
            &[D1Type::Text(org), D1Type::Text(activities)],
        )?;
        Ok([proposals, choices])
    }

    /// The proposal answering `org`'s activity `activity`, with its choices; `None` for an
    /// activity with none (a reaction).
    pub async fn for_activity(
        &self,
        org: &str,
        activity: &str,
    ) -> worker::Result<Option<Proposal>> {
        // As for many activities, for this one: the proposal and its choices in one batch.
        let [rows, choices] = self.for_activities_statements(org, &json(&[activity])?)?;
        let [rows, choices] = pair(self.db.batch_results(vec![rows, choices]).await?)?;
        Ok(for_activities_from(&rows, &choices)?.pop())
    }

    /// Up to `limit` of `org`'s proposals in `status` on the leads `owner` owns, with their
    /// choices, the oldest first (the order the writer takes them in), from the proposal `from`
    /// on, and the proposal the next page starts at. A failed one whose activity its owner
    /// settled is left out: nothing waits on it. Of proposals a b c d e, limit 2: from none →
    /// [a b], next c; from c → [c d], next e; from e → [e], no next.
    pub async fn page(
        &self,
        org: &str,
        owner: &str,
        status: Status,
        from: Option<&str>,
        limit: usize,
    ) -> worker::Result<Page> {
        let rows: Vec<Row> = self
            .db
            .statement(
                &format!(
                    "SELECT {PROPOSAL} {PROPOSAL_FROM}
                     WHERE proposals.org_id = ?1 AND leads.owner_id = ?2
                       AND proposals.status = ?3 AND NOT {SETTLED_FAILURE}
                       AND (?4 IS NULL OR (proposals.created_at, proposals.id) >= (
                             SELECT created_at, id FROM proposals WHERE org_id = ?1 AND id = ?4))
                     ORDER BY proposals.created_at, proposals.id LIMIT ?5"
                ),
                &[
                    D1Type::Text(org),
                    D1Type::Text(owner),
                    D1Type::Text(status.as_str()),
                    optional(from),
                    D1Type::Integer((limit + 1) as i32),
                ],
            )?
            .all()
            .await?
            .results()?;
        let ids: Vec<&str> = rows.iter().map(|row| row.id.as_str()).collect();
        let mut choices = self.choices_of(org, &ids).await?;
        let mut proposals = Vec::with_capacity(rows.len());
        for row in rows {
            let (its, rest) = choices
                .into_iter()
                .partition(|choice| choice.proposal_id == row.id);
            choices = rest;
            proposals.push(proposal(row, its)?);
        }
        let next = (proposals.len() > limit)
            .then(|| proposals.pop().map(|proposal| proposal.id))
            .flatten();
        Ok(Page { proposals, next })
    }

    /// How many of `org`'s proposals on the leads `owner` owns are in `status`, as [`Self::page`]
    /// lists them: e.g. 2 being written.
    pub async fn count(&self, org: &str, owner: &str, status: Status) -> worker::Result<i64> {
        #[derive(Deserialize)]
        struct Count {
            count: i64,
        }
        let counted: Option<Count> = self
            .db
            .statement(
                &format!(
                    "SELECT count(*) AS count {PROPOSAL_FROM}
                     WHERE proposals.org_id = ?1 AND leads.owner_id = ?2
                       AND proposals.status = ?3 AND NOT {SETTLED_FAILURE}"
                ),
                &[
                    D1Type::Text(org),
                    D1Type::Text(owner),
                    D1Type::Text(status.as_str()),
                ],
            )?
            .first(None)
            .await?;
        Ok(counted.map_or(0, |counted| counted.count))
    }

    /// The choices of `org`'s proposals `ids`, in each one's order.
    async fn choices_of(&self, org: &str, ids: &[&str]) -> worker::Result<Vec<ChoiceRow>> {
        let ids = json(ids)?;
        self.db
            .statement(
                "SELECT id, proposal_id AS proposalId, position, text, reason, pick FROM choices
                 WHERE org_id = ?1 AND proposal_id IN (SELECT value FROM json_each(?2))
                 ORDER BY proposal_id, position",
                &[D1Type::Text(org), D1Type::Text(&ids)],
            )?
            .all()
            .await?
            .results()
    }

    /// Whether `org`'s proposal `id` is being written under `lease`.
    pub async fn holds(&self, org: &str, id: &str, lease: &str) -> worker::Result<bool> {
        #[derive(Deserialize)]
        struct Held {
            held: i64,
        }
        let holding = Holding::Lease(lease);
        let answer: Option<Held> = self
            .db
            .statement(
                &format!("SELECT {} AS held", held(holding)),
                &guarded(org, id, &holding),
            )?
            .first(None)
            .await?;
        Ok(answer.is_some_and(|answer| answer.held == 1))
    }

    /// Replaces the choices of `org`'s proposal `id` with `choices`, numbered 1, 2, 3 in their
    /// order, while `holding` holds: two statements, the old ones out and the new in, for the
    /// caller's batch.
    pub fn replace_choices(
        &self,
        org: &str,
        id: &str,
        holding: Holding,
        choices: &[NewChoice],
    ) -> worker::Result<[D1PreparedStatement; 2]> {
        let numbered: Vec<Numbered> = (1..)
            .zip(choices)
            .map(|(position, choice)| Numbered {
                id: &choice.id,
                position,
                text: &choice.written.text,
                reason: &choice.written.reason,
                pick: choice.written.pick,
            })
            .collect();
        let rows = json(&numbered)?;
        let guard = held(holding);
        let remove = self.db.statement(
            &format!("DELETE FROM choices WHERE org_id = ?1 AND proposal_id = ?2 AND {guard}"),
            &guarded(org, id, &holding),
        )?;
        let [org_value, id_value, holding_value] = guarded(org, id, &holding);
        let add = self.db.statement(
            &format!(
                "INSERT INTO choices (id, org_id, proposal_id, position, text, reason, pick)
                 SELECT value ->> 'id', ?1, ?2, value ->> 'position', value ->> 'text',
                        value ->> 'reason', value ->> 'pick'
                 FROM json_each(?4) WHERE {guard}"
            ),
            &[org_value, id_value, holding_value, D1Type::Text(&rows)],
        )?;
        Ok([remove, add])
    }

    /// Marks `org`'s proposal `id`, being written under `lease`, written at `now`, with
    /// `suggestion` (a post's; `None` for a reply) and the strategies' versions it was written
    /// to (`provenance`), and lets the lease go: the last statement of the writer's batch, which
    /// changes one row only while the lease is held.
    pub fn written(
        &self,
        org: &str,
        id: &str,
        lease: &str,
        suggestion: Option<&Suggestion>,
        provenance: &Provenance<'_>,
        now: i64,
    ) -> worker::Result<D1PreparedStatement> {
        self.db.statement(
            "UPDATE proposals
             SET status = 'written', error = NULL, lease_id = NULL, lease_until = NULL,
                 suggested_reaction = ?4, suggested_action = ?5, suggestion_reason = ?6,
                 strategy_id = ?7, member_strategy_id = ?8, updated_at = ?9
             WHERE org_id = ?1 AND id = ?2 AND status = 'writing' AND lease_id = ?3",
            &[
                D1Type::Text(org),
                D1Type::Text(id),
                D1Type::Text(lease),
                optional(suggestion.map(|suggestion| suggestion.reaction.as_str())),
                optional(suggestion.map(|suggestion| suggestion.action.as_str())),
                optional(suggestion.map(|suggestion| suggestion.reason.as_str())),
                optional(provenance.strategy_id),
                optional(provenance.member_strategy_id),
                ms(now),
            ],
        )
    }

    /// Records why `org`'s proposal `id`, being written under `lease`, could not be, at `now`,
    /// and lets the lease go. Whether it was held: false once the lease ran out and another
    /// writer took it over, or the proposal is no longer being written.
    pub async fn fail(
        &self,
        org: &str,
        id: &str,
        lease: &str,
        error: &str,
        now: i64,
    ) -> worker::Result<bool> {
        let result = self
            .db
            .statement(
                "UPDATE proposals
                 SET status = 'failed', error = ?4, lease_id = NULL, lease_until = NULL,
                     updated_at = ?5
                 WHERE org_id = ?1 AND id = ?2 AND status = 'writing' AND lease_id = ?3",
                &[
                    D1Type::Text(org),
                    D1Type::Text(id),
                    D1Type::Text(lease),
                    D1Type::Text(error),
                    ms(now),
                ],
            )?
            .run()
            .await?;
        Ok(super::changes(&result)? == 1)
    }

    /// Sends `org`'s failed or cancelled proposal `id` back to be written, its error cleared, at
    /// `now`. Whether it had failed or was cancelled.
    pub async fn retry(&self, org: &str, id: &str, now: i64) -> worker::Result<bool> {
        let result = self
            .db
            .statement(
                "UPDATE proposals SET status = 'writing', error = NULL, updated_at = ?3
                 WHERE org_id = ?1 AND id = ?2 AND status IN ('failed', 'cancelled')",
                &[D1Type::Text(org), D1Type::Text(id), ms(now)],
            )?
            .run()
            .await?;
        Ok(super::changes(&result)? == 1)
    }

    /// Cancels at once `cancel.member`'s proposals waiting to be written or being written in
    /// `cancel.org`, all of them or those `cancel.ids` names, in one statement however many they
    /// are, their leases let go; returns their ids, in no particular order. One written, failed
    /// or cancelled already, another member's, or unknown, is passed over: 3 writing, all
    /// cancelled → their 3 ids; asked again → none.
    pub async fn cancel_many(&self, cancel: &BulkCancel<'_>) -> worker::Result<Vec<String>> {
        #[derive(Deserialize)]
        struct Id {
            id: String,
        }
        let ids: Vec<Id> = self
            .db
            .statement(
                "UPDATE proposals
                 SET status = 'cancelled', lease_id = NULL, lease_until = NULL, updated_at = ?3
                 WHERE org_id = ?1 AND status = 'writing'
                   AND activity_id IN (SELECT activities.id FROM activities
                                       JOIN leads ON leads.id = activities.lead_id
                                       WHERE activities.org_id = ?1 AND leads.owner_id = ?2)
                   AND (?4 IS NULL OR id IN (SELECT value FROM json_each(?4)))
                 RETURNING id",
                &[
                    D1Type::Text(cancel.org),
                    D1Type::Text(cancel.member),
                    ms(cancel.now),
                    optional(cancel.ids),
                ],
            )?
            .all()
            .await?
            .results()?;
        Ok(ids.into_iter().map(|id| id.id).collect())
    }

    /// Touches `org`'s written proposal `id` at `now`: the last statement of a revision's batch,
    /// which changes one row only while it is written.
    pub fn revised(&self, org: &str, id: &str, now: i64) -> worker::Result<D1PreparedStatement> {
        self.db.statement(
            "UPDATE proposals SET updated_at = ?3
             WHERE org_id = ?1 AND id = ?2 AND status = 'written'",
            &[D1Type::Text(org), D1Type::Text(id), ms(now)],
        )
    }

    /// Replaces what Claude suggests doing with `org`'s written post `id`, at `now`; with the
    /// statement removing its choices first when the suggestion is not to comment, which it no
    /// longer suggests. The last statement changes one row only for a written post.
    ///
    /// | kind      | status    | action             | result                          |
    /// | --------- | --------- | ------------------ | ------------------------------- |
    /// | `comment` | `written` | `comment`          | replaced, choices kept          |
    /// | `comment` | `written` | `none` or `repost` | replaced, choices removed       |
    /// | `comment` | other     | any                | unchanged                       |
    /// | `reply`   | any       | any                | unchanged                       |
    pub fn resuggest(
        &self,
        org: &str,
        id: &str,
        suggestion: &Suggestion,
        now: i64,
    ) -> worker::Result<Vec<D1PreparedStatement>> {
        let mut statements = Vec::with_capacity(2);
        if suggestion.action != Action::Comment {
            statements.push(self.db.statement(
                "DELETE FROM choices WHERE org_id = ?1 AND proposal_id = ?2
                   AND EXISTS (SELECT 1 FROM proposals WHERE org_id = ?1 AND id = ?2
                                 AND status = 'written' AND kind = 'comment')",
                &[D1Type::Text(org), D1Type::Text(id)],
            )?);
        }
        statements.push(self.db.statement(
            "UPDATE proposals
             SET suggested_reaction = ?3, suggested_action = ?4, suggestion_reason = ?5,
                 updated_at = ?6
             WHERE org_id = ?1 AND id = ?2 AND status = 'written' AND kind = 'comment'",
            &[
                D1Type::Text(org),
                D1Type::Text(id),
                D1Type::Text(suggestion.reaction.as_str()),
                D1Type::Text(suggestion.action.as_str()),
                D1Type::Text(&suggestion.reason),
                ms(now),
            ],
        )?);
        Ok(statements)
    }
}

/// The two answers of a batch of two statements, or an error should D1 answer another number.
fn pair(results: Vec<D1Result>) -> worker::Result<[D1Result; 2]> {
    <[D1Result; 2]>::try_from(results).map_err(|results| {
        worker::Error::RustError(format!("a batch of 2 answered {}", results.len()))
    })
}

/// The proposals of `rows` and `choices`, the answers to
/// [`Proposals::for_activities_statements`], each with its own choices, in no order; none for an
/// activity with none.
pub fn for_activities_from(rows: &D1Result, choices: &D1Result) -> worker::Result<Vec<Proposal>> {
    let rows: Vec<Row> = rows.results()?;
    let mut choices: Vec<ChoiceRow> = choices.results()?;
    let mut proposals = Vec::with_capacity(rows.len());
    for row in rows {
        let (its, rest) = choices
            .into_iter()
            .partition(|choice| choice.proposal_id == row.id);
        choices = rest;
        proposals.push(proposal(row, its)?);
    }
    Ok(proposals)
}

/// A proposal from its row and its choices' rows. A suggestion's three columns are all set or
/// all null; any other mix is one the table's CHECKs refuse, so it is an error, not a guess.
fn proposal(row: Row, choices: Vec<ChoiceRow>) -> worker::Result<Proposal> {
    let suggestion = match (
        row.suggested_reaction,
        row.suggested_action,
        row.suggestion_reason,
    ) {
        (None, None, None) => None,
        (Some(reaction), Some(action), Some(reason)) => Some(Suggestion {
            reaction,
            action,
            reason,
        }),
        _ => {
            return Err(worker::Error::RustError(format!(
                "proposal {} has half a suggestion",
                row.id
            )));
        }
    };
    Ok(Proposal {
        id: row.id,
        activity_id: row.activity_id,
        lead_id: row.lead_id,
        owner_id: row.owner_id,
        kind: row.kind,
        status: row.status,
        choices: choices
            .into_iter()
            .map(|choice| Choice {
                id: choice.id,
                position: choice.position,
                text: choice.text,
                reason: choice.reason,
                pick: choice.pick == 1,
            })
            .collect(),
        suggestion,
        error: row.error,
        strategy_id: row.strategy_id,
        member_strategy_id: row.member_strategy_id,
        created_at: row.created_at,
        updated_at: row.updated_at,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guards_a_write_by_the_lease_or_the_proposal_being_written() {
        assert_eq!(
            held(Holding::Lease("l")),
            "EXISTS (SELECT 1 FROM proposals WHERE org_id = ?1 AND id = ?2 \
             AND status = 'writing' AND lease_id = ?3)"
        );
        assert_eq!(
            held(Holding::Written),
            "EXISTS (SELECT 1 FROM proposals WHERE org_id = ?1 AND id = ?2 \
             AND status = 'written' AND ?3 IS NULL)"
        );
    }
}
