//! Apify's API, as the monitor uses it: start an actor, wait for it to finish, read what it
//! collected. https://docs.apify.com/api/v2
//!
//! An actor run can take minutes, longer than one HTTP request should stay open, so it is
//! started, then polled with Apify's long-poll (`waitForFinish`, up to 60 seconds a request)
//! until it ends, and only then are its items read from its dataset.

use std::fmt;
use std::time::Duration;

use serde::Deserialize;
use serde_json::Value;

const API: &str = "https://api.apify.com/v2";

/// How long each poll asks Apify to hold the request open while the run is still going: the
/// most it allows.
const POLL_WAIT_SECS: u64 = 60;

/// A client for one Apify account.
pub struct Apify {
    http: reqwest::Client,
    token: String,
    /// How long each of its actor runs may take before Apify stops it.
    run_timeout: Duration,
}

/// Why talking to Apify failed.
#[derive(Debug)]
pub enum Error {
    /// The request never got an answer: no network, DNS, TLS, a dropped connection.
    Network(reqwest::Error),
    /// Apify answered with an error status, e.g. 401 for a wrong token or 402 for no credit.
    Status { code: u16, body: String },
    /// The actor run ended without succeeding: `FAILED`, `ABORTED` or `TIMED-OUT`.
    RunEnded(String),
    /// The run was still going past the client's run timeout plus one poll.
    StillRunning,
}

impl fmt::Display for Error {
    // The text a failed scrape records, so it should say what to do about it.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Network(error) => write!(f, "could not reach Apify: {error}"),
            Self::Status { code: 401, .. } => write!(f, "Apify rejected the API token (401)"),
            Self::Status { code: 402, .. } => {
                write!(f, "the Apify account is out of credit (402)")
            }
            Self::Status { code, body } => write!(f, "Apify answered {code}: {}", excerpt(body)),
            Self::RunEnded(status) => write!(f, "the actor run ended as {status}"),
            Self::StillRunning => write!(f, "the actor run did not finish in time"),
        }
    }
}

impl std::error::Error for Error {}

impl From<reqwest::Error> for Error {
    fn from(error: reqwest::Error) -> Self {
        Self::Network(error)
    }
}

// The start of an error body, enough to recognise it without filling the scrape's row.
fn excerpt(body: &str) -> String {
    body.chars().take(200).collect()
}

/// Apify wraps every object it returns in `{ "data": … }`.
#[derive(Debug, Deserialize)]
struct Envelope<T> {
    data: T,
}

/// An actor run, as much of it as the monitor reads.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ActorRun {
    pub id: String,
    /// Apify's own upper-case status: READY, RUNNING, SUCCEEDED, FAILED, TIMING-OUT, TIMED-OUT,
    /// ABORTING or ABORTED.
    pub status: String,
    pub default_dataset_id: String,
    /// What the run cost the account, in US dollars: for a pay-per-event actor like HarvestAPI's,
    /// the items it was charged for. Apify leaves it out until it has counted, and counts behind:
    /// as the run ends it holds the start but not yet the items, added a few seconds later
    /// (sources::Price::charged prices a run without relying on it).
    pub usage_total_usd: Option<f64>,
}

/// What a finished actor run collected, and what Apify charged for it.
#[derive(Debug, Clone, PartialEq)]
pub struct Finished {
    pub items: Vec<Value>,
    pub cost_usd: Option<f64>,
}

impl ActorRun {
    /// Whether the run has stopped, one way or another. TIMING-OUT and ABORTING are still on
    /// their way to an end.
    fn ended(&self) -> bool {
        matches!(
            self.status.as_str(),
            "SUCCEEDED" | "FAILED" | "TIMED-OUT" | "ABORTED"
        )
    }
}

impl Apify {
    /// A client whose runs Apify stops after `run_timeout`, so a stuck actor cannot keep
    /// billing: one lead's check (src/monitor.rs) or a research of one profile
    /// (src/research.rs) is done in a minute or two.
    pub fn with_timeout(token: String, run_timeout: Duration) -> Self {
        Self {
            http: reqwest::Client::new(),
            token,
            run_timeout,
        }
    }

    /// Runs an actor to the end and returns the items it collected with what it cost.
    /// `max_items` caps how many it may produce across the whole run. `max_charge_usd` caps what
    /// a pay-per-event actor may charge, in US dollars: without it, Apify derives a cap from
    /// `max_items` at the price of an item alone, which the actor's other charges (HarvestAPI's
    /// $0.001 for each profile with no result) use up before the items do, stopping the run early
    /// while it still reports SUCCEEDED. `started` is told the run's id as soon as Apify has
    /// accepted it, before the wait.
    pub async fn run(
        &self,
        actor: &str,
        input: &Value,
        max_items: u32,
        max_charge_usd: Option<f64>,
        started: impl FnOnce(&str),
    ) -> Result<Finished, Error> {
        let run = self.start(actor, input, max_items, max_charge_usd).await?;
        started(&run.id);
        let run = self.wait(run).await?;
        if run.status != "SUCCEEDED" {
            return Err(Error::RunEnded(run.status));
        }
        let items = self.items(&run.default_dataset_id).await?;
        Ok(Finished {
            items,
            cost_usd: run.usage_total_usd,
        })
    }

    async fn start(
        &self,
        actor: &str,
        input: &Value,
        max_items: u32,
        max_charge_usd: Option<f64>,
    ) -> Result<ActorRun, Error> {
        // Actor IDs are written "user/name" but addressed "user~name" in URLs.
        let url = format!("{API}/acts/{}/runs", actor.replace('/', "~"));
        let mut request = self.http.post(url).query(&[
            ("timeout", self.run_timeout.as_secs()),
            ("maxItems", u64::from(max_items)),
        ]);
        if let Some(usd) = max_charge_usd {
            request = request.query(&[("maxTotalChargeUsd", usd)]);
        }
        let request = request.json(input);
        let envelope: Envelope<ActorRun> = self.send(request).await?;
        Ok(envelope.data)
    }

    // Polls the run until it ends. Each poll is held open by Apify until the run ends or the
    // wait runs out, so this makes one request a minute at most, not a busy loop.
    async fn wait(&self, mut run: ActorRun) -> Result<ActorRun, Error> {
        let polls = self.run_timeout.as_secs() / POLL_WAIT_SECS + 1;
        for _ in 0..polls {
            if run.ended() {
                return Ok(run);
            }
            let request = self
                .http
                .get(format!("{API}/actor-runs/{}", run.id))
                .query(&[("waitForFinish", POLL_WAIT_SECS)]);
            let envelope: Envelope<ActorRun> = self.send(request).await?;
            run = envelope.data;
        }
        if run.ended() {
            return Ok(run);
        }
        Err(Error::StillRunning)
    }

    async fn items(&self, dataset_id: &str) -> Result<Vec<Value>, Error> {
        let request = self
            .http
            .get(format!("{API}/datasets/{dataset_id}/items"))
            .query(&[("clean", "true"), ("format", "json")]);
        self.send(request).await
    }

    // Sends a request with the account's token and reads a JSON answer, turning an error
    // status into `Error::Status` with Apify's explanation.
    async fn send<T: for<'de> Deserialize<'de>>(
        &self,
        request: reqwest::RequestBuilder,
    ) -> Result<T, Error> {
        // A poll can be held open for a minute; anything well past that is a dead connection.
        let timeout = Duration::from_secs(POLL_WAIT_SECS + 30);
        let response = request
            .bearer_auth(&self.token)
            .timeout(timeout)
            .send()
            .await?;
        let status = response.status();
        if !status.is_success() {
            let body = response.text().await.unwrap_or_default();
            return Err(Error::Status {
                code: status.as_u16(),
                body,
            });
        }
        Ok(response.json().await?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(status: &str) -> ActorRun {
        ActorRun {
            id: "run-1".to_string(),
            status: status.to_string(),
            default_dataset_id: "dataset-1".to_string(),
            usage_total_usd: None,
        }
    }

    #[test]
    fn reads_an_actor_run_from_apifys_envelope() {
        let json = r#"{"data":{"id":"HG7ML7M8z78YcAPEB","actId":"x","status":"RUNNING",
            "defaultDatasetId":"wmKPijuyDnPZAPRMk","stats":{}}}"#;

        let envelope: Envelope<ActorRun> = serde_json::from_str(json).unwrap();

        assert_eq!(envelope.data.id, "HG7ML7M8z78YcAPEB");
        assert_eq!(envelope.data.default_dataset_id, "wmKPijuyDnPZAPRMk");
        assert_eq!(envelope.data.usage_total_usd, None);
        assert!(!envelope.data.ended());
    }

    #[test]
    fn reads_what_a_finished_run_cost() {
        let json = r#"{"data":{"id":"HG7ML7M8z78YcAPEB","status":"SUCCEEDED",
            "defaultDatasetId":"wmKPijuyDnPZAPRMk","usageTotalUsd":0.042}}"#;

        let envelope: Envelope<ActorRun> = serde_json::from_str(json).unwrap();

        assert_eq!(envelope.data.usage_total_usd, Some(0.042));
    }

    #[test]
    fn knows_when_a_run_has_ended() {
        for status in ["SUCCEEDED", "FAILED", "TIMED-OUT", "ABORTED"] {
            assert!(run(status).ended(), "{status}");
        }
        for status in ["READY", "RUNNING", "TIMING-OUT", "ABORTING"] {
            assert!(!run(status).ended(), "{status}");
        }
    }

    #[test]
    fn explains_failures_in_words_a_user_can_act_on() {
        let status = |code| Error::Status {
            code,
            body: "x".repeat(500),
        };

        assert_eq!(
            status(401).to_string(),
            "Apify rejected the API token (401)"
        );
        assert_eq!(
            status(402).to_string(),
            "the Apify account is out of credit (402)"
        );
        assert_eq!(
            status(500).to_string(),
            format!("Apify answered 500: {}", "x".repeat(200))
        );
        assert_eq!(
            Error::RunEnded("FAILED".to_string()).to_string(),
            "the actor run ended as FAILED"
        );
    }
}
