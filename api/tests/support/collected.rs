//! Collection as a test needs it done (tests/proposals.rs, tests/review.rs): a lead, a run that
//! stores what it found of them, and the writer's lease and answer on the proposals it opened,
//! each through the routes, as a desktop does it.

use reqwest::StatusCode;
use serde_json::{Value, json};

use super::Answer;
use super::people::{As, Person, Test, text};

impl As<'_> {
    /// Collects Jane Doe, a new lead of the user in `org`: one scrape that finds a post (`p1`),
    /// a comment (`c1`) and a reaction (`r1`) of hers. Her id.
    pub fn collect(&self, org: &str) -> String {
        let lead = self.add_lead(org, "jane-doe");
        self.scraped(org, &lead, &["p1", "c1", "r1"]);
        lead
    }

    /// Adds the profile `linkedin.com/in/<slug>` to `org`'s leads, the user's own, and its id.
    pub fn add_lead(&self, org: &str, slug: &str) -> String {
        let lead = self.post(
            &format!("/v1/orgs/{org}/leads"),
            json!({ "text": format!("https://www.linkedin.com/in/{slug}") }),
        );
        assert_eq!(lead.status, StatusCode::OK, "{lead:?}");
        text(&lead.body["leads"][0]["id"])
    }

    /// Runs a scrape of `lead` in `org` that finds the activities `found`, each a post, a
    /// comment or a reaction by its id's first letter ([`activity`]).
    pub fn scraped(&self, org: &str, lead: &str, found: &[&str]) {
        self.scraped_items(org, lead, found.iter().map(|id| activity(id)).collect());
    }

    /// Runs a scrape of `lead` in `org` that finds `activities`, as the desktop sends them.
    pub fn scraped_items(&self, org: &str, lead: &str, activities: Vec<Value>) {
        let run = self.post(&format!("/v1/orgs/{org}/runs"), json!({}));
        assert_eq!(run.status, StatusCode::CREATED, "{run:?}");
        let run = text(&run.body["id"]);
        let scrape = self.post(
            &format!("/v1/orgs/{org}/runs/{run}/scrapes"),
            json!({ "leadId": lead, "source": "posts" }),
        );
        assert_eq!(scrape.status, StatusCode::CREATED, "{scrape:?}");
        let scrape = text(&scrape.body["id"]);
        let results = self.post(
            &format!("/v1/orgs/{org}/scrapes/{scrape}/results"),
            json!({ "costUsd": 0.001, "activities": activities }),
        );
        assert_eq!(results.status, StatusCode::OK, "{results:?}");
        let finished = self.post(&format!("/v1/orgs/{org}/runs/{run}/finish"), json!({}));
        assert_eq!(finished.status, StatusCode::OK, "{finished:?}");
    }

    /// Leases the next proposal the user's writer should write in `org`: the proposal, its
    /// activity and the lease; `None` when none waits.
    pub fn lease(&self, org: &str) -> Option<Value> {
        let answer = self.post(&format!("/v1/orgs/{org}/proposals/lease"), json!({}));
        match answer.status {
            StatusCode::NO_CONTENT => None,
            StatusCode::OK => Some(answer.body),
            _ => panic!("{answer:?}"),
        }
    }

    /// Leases the proposal of `kind` ("comment" for the post, "reply" for the comment), leasing
    /// past the other.
    pub fn lease_kind(&self, org: &str, kind: &str) -> Value {
        let first = self.lease(org).expect("a proposal waits");
        if first["proposal"]["kind"] == kind {
            return first;
        }
        let second = self.lease(org).expect("a second proposal waits");
        assert_eq!(second["proposal"]["kind"], kind);
        second
    }

    /// Leases both proposals [`As::collect`] opens, which come in either order (opened in one
    /// batch, at one moment): the post's, then the comment's.
    pub fn lease_both(&self, org: &str) -> (Value, Value) {
        let first = self.lease(org).expect("a proposal waits");
        let second = self.lease(org).expect("a second proposal waits");
        if first["proposal"]["kind"] == "comment" {
            (first, second)
        } else {
            (second, first)
        }
    }

    /// Answers the proposal `leased` with `body`.
    pub fn answer(&self, org: &str, leased: &Value, body: Value) -> Answer {
        let id = text(&leased["proposal"]["id"]);
        self.post(&format!("/v1/orgs/{org}/proposals/{id}/answer"), body)
    }

    /// Writes every proposal waiting for the user's writer in `org`, each as [`written`] with
    /// the importance `importance` gives its activity's LinkedIn link (`None` for unranked).
    pub fn write_all(&self, org: &str, importance: impl Fn(&str) -> Option<&'static str>) {
        while let Some(leased) = self.lease(org) {
            let mut body = written(&leased);
            if let Some(level) = importance(&text(&leased["activity"]["url"])) {
                body["importance"] = json!(level);
            }
            let answered = self.answer(org, &leased, body);
            assert_eq!(answered.status, StatusCode::OK, "{answered:?}");
        }
    }
}

/// The link of activity `id`: `https://www.linkedin.com/feed/update/urn:li:activity:p1`.
pub fn url(id: &str) -> String {
    format!("https://www.linkedin.com/feed/update/urn:li:activity:{id}")
}

/// An activity of a lead, as the desktop sends it: `p…` a post, `c…` a comment, `r…` a
/// reaction. Each later number is a later time: `p2` was posted after `p1`.
pub fn activity(id: &str) -> Value {
    let target = json!({ "url": "https://www.linkedin.com/feed/update/urn:li:activity:9" });
    let number: i64 = id[1..].parse().unwrap_or(0);
    let at = 1_791_000_000_000_i64 + number * 60_000;
    match &id[..1] {
        "p" => json!({ "kind": "post", "externalId": id, "url": url(id), "text": "We're hiring!",
                       "occurredAt": at, "raw": { "id": id } }),
        "c" => json!({ "kind": "comment", "externalId": id, "url": url(id), "text": "Congrats!",
                       "occurredAt": at, "target": target, "raw": { "id": id } }),
        _ => json!({ "kind": "reaction", "externalId": id, "url": url(id), "target": target,
                     "raw": { "id": id } }),
    }
}

/// What a writer sends for the proposal `leased`, under its lease: a post's with a summary and
/// a suggestion to comment, a reply's without; three choices, the second its pick.
pub fn written(leased: &Value) -> Value {
    let mut body = json!({
        "lease": leased["lease"],
        "choices": [
            { "text": " Which roles? ", "reason": "Asks." },
            { "text": "Congrats!", "reason": "Cheers." },
            { "text": "Remote too?", "reason": "Asks more." },
        ],
        "pick": 2,
        "transcript": { "system": "You are…", "attempts": [{ "outcome": "read" }] },
    });
    if leased["proposal"]["kind"] == "comment" {
        body["summary"] = json!(" منشور عن التوظيف. ");
        body["suggestion"] = json!({ "reaction": "like", "action": "comment", "reason": " Why " });
    }
    body
}

/// Jane, in her org with her lead collected ([`As::collect`]): her, the org and the lead.
pub fn jane_collected(test: &Test) -> (Person, String, String) {
    let jane = test.person("jane");
    let org = test.by(&jane).org("Acme");
    let lead = test.by(&jane).collect(&org);
    (jane, org, lead)
}
