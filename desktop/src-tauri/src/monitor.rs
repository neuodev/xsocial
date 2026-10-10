//! A monitor run: every lead's posts, comments and reactions since the last run (the last day,
//! or three for a new lead: sources::window), collected through Apify, deduplicated into the
//! database. The scheduler (src/scheduler.rs) starts one
//! at 8am and 1pm; the window's "Run now" button starts one on demand.

use std::fmt;
use std::sync::Arc;

use tokio::sync::{Mutex, Semaphore};
use tokio::task::JoinSet;

use crate::apify::Apify;
use crate::db::{Database, now};
use crate::models::leads::Lead;
use crate::models::runs::{Run, Status};
use crate::models::scrapes::{Scrape, Source};
use crate::sources::{self, Read, Window};

/// How many Apify actor runs go at once. Each mostly waits on Apify, so a few in parallel
/// shorten a run over many leads; more would only queue on Apify's side.
const CONCURRENT_SCRAPES: usize = 4;

/// Runs the monitor, one run at a time.
pub struct Monitor {
    db: Arc<Database>,
    /// Held for the length of a run, so a manual run cannot overlap a scheduled one.
    lock: Mutex<()>,
    /// Told whenever a run changes what the window shows: a run starting or ending, a scrape
    /// finishing.
    changed: Box<dyn Fn() + Send + Sync>,
}

/// Why a run did not start.
#[derive(Debug)]
pub enum NotStarted {
    /// No Apify token has been saved yet.
    NoToken,
    /// There is nobody to monitor.
    NoLeads,
    /// Another run is in progress.
    AlreadyRunning,
    Database(rusqlite::Error),
}

impl fmt::Display for NotStarted {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoToken => write!(f, "add your Apify API token in Settings first"),
            Self::NoLeads => write!(f, "add a lead to monitor first"),
            Self::AlreadyRunning => write!(f, "a run is already in progress"),
            Self::Database(error) => write!(f, "the database failed: {error}"),
        }
    }
}

impl From<rusqlite::Error> for NotStarted {
    fn from(error: rusqlite::Error) -> Self {
        Self::Database(error)
    }
}

impl Monitor {
    pub fn new(db: Arc<Database>, changed: impl Fn() + Send + Sync + 'static) -> Self {
        Self {
            db,
            lock: Mutex::new(()),
            changed: Box::new(changed),
        }
    }

    /// Runs the monitor over every lead, at `slot` for a scheduled run or `None` for a manual
    /// one, and returns the finished run. Fails to start, recording nothing, when there is no
    /// token, no lead, or a run already in progress; once started, a failing scrape is recorded
    /// on the run (`partial` or `failed`) instead of ending it.
    pub async fn run(&self, slot: Option<&str>) -> Result<Run, NotStarted> {
        let Ok(_guard) = self.lock.try_lock() else {
            return Err(NotStarted::AlreadyRunning);
        };
        let (token, leads) = self.inputs()?;

        let run = self.db.runs().start(slot)?;
        (self.changed)();
        let succeeded = self.scrape_all(&run, leads, token).await;
        let status = outcome(succeeded);
        self.db.runs().finish(&run.id, status)?;
        (self.changed)();

        let finished = self.db.runs().get(&run.id)?;
        Ok(finished.unwrap_or(run))
    }

    /// Whether a run could start now, for the "Run now" button to answer at once and run in
    /// the background. `run` checks the same again: something can change in between.
    pub fn check(&self) -> Result<(), NotStarted> {
        if self.lock.try_lock().is_err() {
            return Err(NotStarted::AlreadyRunning);
        }
        self.inputs().map(|_| ())
    }

    // What a run needs: the Apify token and at least one lead.
    fn inputs(&self) -> Result<(String, Vec<Lead>), NotStarted> {
        let Some(token) = self.db.settings().apify_token()? else {
            return Err(NotStarted::NoToken);
        };
        let leads = self.db.leads().list()?;
        if leads.is_empty() {
            return Err(NotStarted::NoLeads);
        }
        Ok((token, leads))
    }

    // Scrapes every source of every lead, a few at a time, and returns whether each succeeded.
    async fn scrape_all(&self, run: &Run, leads: Vec<Lead>, token: String) -> Vec<bool> {
        let apify = Arc::new(Apify::new(token));
        let permits = Arc::new(Semaphore::new(CONCURRENT_SCRAPES));
        let started = now();
        let mut tasks = JoinSet::new();

        for lead in leads {
            for source in Source::ALL {
                // A day for a source collected before, three for a new one (sources::window). If
                // the last success cannot be read, the wide window is the safe side.
                let last = self.db.scrapes().last_success(&lead.id, source);
                let window = sources::window(last.ok().flatten(), started);
                let Ok(scrape) = self.db.scrapes().start(&run.id, &lead.id, source) else {
                    continue;
                };
                let (db, apify, permits, lead) = (
                    self.db.clone(),
                    apify.clone(),
                    permits.clone(),
                    lead.clone(),
                );
                tasks.spawn(async move {
                    // The semaphore is never closed, so acquiring only ever waits.
                    let _permit = permits.acquire_owned().await;
                    collect(&db, &apify, &scrape, &lead, window).await
                });
            }
        }

        let mut succeeded = Vec::new();
        while let Some(result) = tasks.join_next().await {
            // A task that panicked counts as a failed scrape; its row stays "running" until the
            // next launch fails it.
            succeeded.push(result.unwrap_or(false));
            (self.changed)();
        }
        succeeded
    }
}

// One scrape: runs its actor on Apify, stores what it found, and records the outcome on the
// scrape. Returns whether it succeeded.
async fn collect(
    db: &Database,
    apify: &Apify,
    scrape: &Scrape,
    lead: &Lead,
    window: Window,
) -> bool {
    let input = sources::input(scrape.source, &lead.linkedin_url, window);
    let since = window.since;
    let items = apify
        .run(
            sources::actor(scrape.source),
            &input,
            sources::max_items(scrape.source, window),
            |apify_run_id| {
                // Only for looking the run up later; losing it loses nothing else.
                let _ = db.scrapes().started_on_apify(&scrape.id, apify_run_id);
            },
        )
        .await;

    let result = match items {
        Ok(items) => store(db, scrape, lead, &items, since).map_err(|error| error.to_string()),
        Err(error) => Err(error.to_string()),
    };
    let recorded = match &result {
        Ok((found, added)) => db.scrapes().succeed(&scrape.id, *found, *added),
        Err(error) => db.scrapes().fail(&scrape.id, error),
    };
    result.is_ok() && recorded.is_ok()
}

/// Stores the items one scrape returned: reads each, keeps those inside the window, records
/// them (deduplicated), learns the lead's name and picture if an item gives them, and opens a
/// proposal for each new post and comment, for the writer to write. Returns how many were
/// inside the window and how many of those were new.
///
/// For example, five items of which one is a week old and one unreadable: `found` is 3, and
/// `added` is 3 on the first run and 0 on the next, which finds the same three again.
pub fn store(
    db: &Database,
    scrape: &Scrape,
    lead: &Lead,
    items: &[serde_json::Value],
    since: i64,
) -> rusqlite::Result<(i64, i64)> {
    let inside: Vec<sources::Item> = items
        .iter()
        .filter_map(
            |item| match sources::read(scrape.source, item, &lead.linkedin_url, since) {
                Read::Inside(item) => Some(*item),
                Read::Outside | Read::Unreadable => None,
            },
        )
        .collect();

    if let Some(name) = inside.iter().find_map(|item| item.lead_name.as_deref()) {
        db.leads().remember_name(&lead.id, name)?;
    }
    if let Some(picture) = inside.iter().find_map(|item| item.lead_picture.as_deref()) {
        db.leads().remember_picture(&lead.id, picture)?;
    }

    let found: Vec<_> = inside.into_iter().map(|item| item.activity).collect();
    let added = db.activities().record(&lead.id, &scrape.id, &found)?;
    // Claude proposes how to answer each new post and comment (src/writer.rs).
    db.proposals().open_for_scrape(&scrape.id)?;
    Ok((count(found.len()), count(added)))
}

// Counts are stored as SQLite INTEGERs (i64); a run never finds anywhere near i64::MAX.
fn count(n: usize) -> i64 {
    i64::try_from(n).unwrap_or(i64::MAX)
}

/// A run's status from whether each of its scrapes succeeded: all of them `succeeded`, none of
/// them `failed`, some `partial`. A run with no scrapes (every lead removed as it started)
/// succeeded at nothing.
pub fn outcome(succeeded: Vec<bool>) -> Status {
    let ok = succeeded.iter().filter(|&&ok| ok).count();
    match (ok, succeeded.len()) {
        (ok, total) if ok == total => Status::Succeeded,
        (0, _) => Status::Failed,
        _ => Status::Partial,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::proposals::{Kind, Status as ProposalStatus};
    use serde_json::json;

    fn setup(db: &Database, source: Source) -> (Lead, Scrape) {
        let run = db.runs().start(None).unwrap();
        let lead = db.leads().add("linkedin.com/in/jane-doe").unwrap().unwrap();
        let scrape = db.scrapes().start(&run.id, &lead.id, source).unwrap();
        (lead, scrape)
    }

    fn comment(id: &str, created_at: i64) -> serde_json::Value {
        json!({
            "id": id,
            "linkedinUrl": format!("https://www.linkedin.com/feed/update/{id}"),
            "commentary": "Congrats!",
            "createdAtTimestamp": created_at,
            "actor": { "name": "Jane Doe" },
            "post": { "linkedinUrl": "https://www.linkedin.com/posts/acme_launch" }
        })
    }

    #[test]
    fn stores_what_is_inside_the_window_once() {
        let db = Database::open_in_memory().unwrap();
        let (lead, scrape) = setup(&db, Source::Comments);
        let since = 1_000;
        let items = [
            comment("a", 2_000),
            comment("b", 3_000),
            comment("c", 4_000),
            comment("old", 500),
            json!({ "error": "rate limited" }),
        ];

        assert_eq!(store(&db, &scrape, &lead, &items, since).unwrap(), (3, 3));
        assert_eq!(store(&db, &scrape, &lead, &items, since).unwrap(), (3, 0));
    }

    #[test]
    fn opens_a_proposal_for_each_new_comment_once() {
        let db = Database::open_in_memory().unwrap();
        let (lead, scrape) = setup(&db, Source::Comments);
        let items = [comment("a", 2_000), comment("b", 3_000)];

        store(&db, &scrape, &lead, &items, 1_000).unwrap();
        store(&db, &scrape, &lead, &items, 1_000).unwrap();

        let writing = db.proposals().in_status(ProposalStatus::Writing).unwrap();
        assert_eq!(writing.len(), 2);
        assert!(writing.iter().all(|proposal| proposal.kind == Kind::Reply));
    }

    #[test]
    fn learns_the_leads_name() {
        let db = Database::open_in_memory().unwrap();
        let (lead, scrape) = setup(&db, Source::Comments);

        store(&db, &scrape, &lead, &[comment("a", 2_000)], 1_000).unwrap();

        let name = db.leads().get(&lead.id).unwrap().unwrap().name;
        assert_eq!(name.as_deref(), Some("Jane Doe"));
    }

    #[test]
    fn stores_nothing_from_an_empty_scrape() {
        let db = Database::open_in_memory().unwrap();
        let (lead, scrape) = setup(&db, Source::Posts);

        assert_eq!(store(&db, &scrape, &lead, &[], 0).unwrap(), (0, 0));
    }

    #[test]
    fn sums_up_a_run_from_its_scrapes() {
        assert_eq!(outcome(vec![true, true, true]), Status::Succeeded);
        assert_eq!(outcome(vec![true, false, true]), Status::Partial);
        assert_eq!(outcome(vec![false, false]), Status::Failed);
        assert_eq!(outcome(vec![]), Status::Succeeded);
    }

    #[tokio::test]
    async fn does_not_start_without_a_token_or_leads() {
        let db = Arc::new(Database::open_in_memory().unwrap());
        let monitor = Monitor::new(db.clone(), || {});

        assert!(matches!(monitor.run(None).await, Err(NotStarted::NoToken)));
        assert!(matches!(monitor.check(), Err(NotStarted::NoToken)));

        db.settings().set_apify_token("apify_api_123").unwrap();
        assert!(matches!(monitor.run(None).await, Err(NotStarted::NoLeads)));

        db.leads().add("linkedin.com/in/jane-doe").unwrap();
        assert!(monitor.check().is_ok());

        assert!(db.runs().recent(1).unwrap().is_empty());
    }

    #[tokio::test]
    async fn runs_one_at_a_time() {
        let db = Arc::new(Database::open_in_memory().unwrap());
        let monitor = Monitor::new(db, || {});
        let _running = monitor.lock.try_lock().unwrap();

        assert!(matches!(
            monitor.run(None).await,
            Err(NotStarted::AlreadyRunning)
        ));
        assert!(matches!(monitor.check(), Err(NotStarted::AlreadyRunning)));
    }
}
