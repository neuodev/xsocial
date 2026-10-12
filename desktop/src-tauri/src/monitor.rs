//! A monitor run: every lead's posts, and their comments when turned on in Settings, since the
//! last run (or the last three days for a new lead: sources::window), collected through Apify,
//! deduplicated into the database. The scheduler (src/scheduler.rs) starts one at 8am and 1pm;
//! the window's "Run now" button starts one on demand.
//!
//! Each source is one Apify actor run for every lead at once, capped at the source's budget
//! (src/budget.rs), so what a run costs is known before it starts, however many leads there are:
//!
//! ```text
//! run ─┬─ posts:    leads not collected for a day (oldest first) ─▶ the rest, with what is left
//! │    └─ comments: the same, if turned on, at the same time
//! └─ one scrape row per lead and source, and one usage row per source
//! ```

use std::collections::HashMap;
use std::fmt;
use std::sync::Arc;

use serde_json::Value;
use tokio::sync::Mutex;
use tokio::task::JoinSet;

use crate::apify::Apify;
use crate::db::{Database, now};
use crate::models::leads::Lead;
use crate::models::runs::{Run, Status};
use crate::models::scrapes::{Scrape, Source};
use crate::models::usage::Spent;
use crate::sources::{self, Read, Window};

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
        let inputs = self.inputs()?;

        let run = self.db.runs().start(slot)?;
        (self.changed)();
        let succeeded = self.scrape_all(&run, inputs).await;
        let status = outcome(succeeded);
        self.db.runs().finish(&run.id, status)?;
        (self.changed)();

        let finished = self.db.runs().get(&run.id)?;
        Ok(finished.unwrap_or(run))
    }

    /// Whether a run is in progress now, so an update waits rather than cutting it short (its
    /// scrapes would stay "running").
    pub fn is_running(&self) -> bool {
        self.lock.try_lock().is_err()
    }

    /// Whether a run could start now, for the "Run now" button to answer at once and run in
    /// the background. `run` checks the same again: something can change in between.
    pub fn check(&self) -> Result<(), NotStarted> {
        if self.lock.try_lock().is_err() {
            return Err(NotStarted::AlreadyRunning);
        }
        self.inputs().map(|_| ())
    }

    // What a run needs: the Apify token, at least one lead, and each source to collect with its
    // budget: posts always, comments when turned on in Settings.
    fn inputs(&self) -> Result<Inputs, NotStarted> {
        let Some(token) = self.db.settings().apify_token()? else {
            return Err(NotStarted::NoToken);
        };
        let leads = self.db.leads().list()?;
        if leads.is_empty() {
            return Err(NotStarted::NoLeads);
        }
        let comments = self.db.settings().collect_comments()?;
        let sources = Source::ALL
            .into_iter()
            .filter(|source| *source != Source::Comments || comments)
            .map(|source| Ok((source, self.db.settings().budget(source)?)))
            .collect::<rusqlite::Result<_>>()?;
        Ok(Inputs {
            token,
            leads,
            sources,
        })
    }

    // Collects every source at once, each in its own task, and returns whether each lead's
    // scrape succeeded.
    async fn scrape_all(&self, run: &Run, inputs: Inputs) -> Vec<bool> {
        let apify = Arc::new(Apify::new(inputs.token));
        let leads = Arc::new(inputs.leads);
        let mut tasks = JoinSet::new();

        for (source, budget) in inputs.sources {
            let (db, apify, leads, run_id) = (
                self.db.clone(),
                apify.clone(),
                leads.clone(),
                run.id.clone(),
            );
            tasks.spawn(async move {
                let source = Collect {
                    db: &db,
                    apify: &apify,
                    run_id: &run_id,
                    source,
                    budget,
                };
                source.all(&leads).await
            });
        }

        let mut succeeded = Vec::new();
        while let Some(result) = tasks.join_next().await {
            // A task that panicked counts as one failed scrape; its rows stay "running" until the
            // next launch fails them.
            succeeded.extend(result.unwrap_or_else(|_| vec![false]));
            (self.changed)();
        }
        succeeded
    }
}

// What `Monitor::inputs` gathers for a run.
struct Inputs {
    token: String,
    leads: Vec<Lead>,
    /// Each source to collect, with its budget in items.
    sources: Vec<(Source, u32)>,
}

// One lead in one source of a run: its scrape row and the period to collect.
struct Planned {
    lead: Lead,
    scrape: Scrape,
    window: Window,
    /// When this source last succeeded for the lead; `None` for a new lead.
    last: Option<i64>,
}

// What one actor run over a group of leads returned.
struct Batch {
    returned: i64,
    active: i64,
    cost_usd: Option<f64>,
}

// Collecting one source of one run, for every lead, within its budget.
struct Collect<'a> {
    db: &'a Database,
    apify: &'a Apify,
    run_id: &'a str,
    source: Source,
    budget: u32,
}

impl Collect<'_> {
    // Plans each lead's window, asks Apify for the leads not collected for a day first (oldest
    // first, so leads a budget did not reach go first next time), then for the rest with what
    // is left of the budget, and records the usage. Returns whether each lead's scrape succeeded.
    //
    // For example, a budget of 100 over 990 leads collected this morning and 10 new ones: the
    // 10 new ones go first, with the last 72 hours; if they return 30 items, the 990 others share
    // the 70 left, with the hours since the morning run.
    async fn all(&self, leads: &[Lead]) -> Vec<bool> {
        let (wide, recent): (Vec<Planned>, Vec<Planned>) = self
            .plan(leads)
            .into_iter()
            .partition(|planned| planned.window.wide);

        let mut succeeded = Vec::new();
        let mut batches = Vec::new();
        for group in [wide, recent] {
            if group.is_empty() {
                continue;
            }
            let returned: i64 = batches.iter().map(|batch: &Batch| batch.returned).sum();
            let left = u32::try_from(i64::from(self.budget) - returned).unwrap_or(0);
            if left == 0 {
                succeeded.extend(group.iter().map(|planned| self.not_reached(planned)));
                continue;
            }
            let (outcomes, batch) = self.batch(&group, left).await;
            succeeded.extend(outcomes);
            batches.extend(batch);
        }

        self.record(leads.len(), &batches);
        succeeded
    }

    // Each lead's scrape row and window, the leads collected longest ago first. A lead whose
    // row cannot be written is left out of the run; if its last success cannot be read, the
    // wide window is the safe side.
    fn plan(&self, leads: &[Lead]) -> Vec<Planned> {
        let started = now();
        let mut planned: Vec<Planned> = leads
            .iter()
            .filter_map(|lead| {
                let last = self
                    .db
                    .scrapes()
                    .last_success(&lead.id, self.source)
                    .ok()
                    .flatten();
                let scrape = self
                    .db
                    .scrapes()
                    .start(self.run_id, &lead.id, self.source)
                    .ok()?;
                Some(Planned {
                    lead: lead.clone(),
                    scrape,
                    window: sources::window(last, started),
                    last,
                })
            })
            .collect();
        // `None` sorts before any `Some`: new leads first, then the longest since collected.
        planned.sort_by_key(|planned| planned.last);
        planned
    }

    // One actor run over `group`, at most `max` items, its items stored lead by lead. Returns
    // whether each lead's scrape succeeded, and what the run returned (`None` when it failed).
    async fn batch(&self, group: &[Planned], max: u32) -> (Vec<bool>, Option<Batch>) {
        // The group shares one window, from its earliest lead's start; each lead's items are
        // still kept from its own start only (`store`).
        let window = Window {
            since: group
                .iter()
                .map(|planned| planned.window.since)
                .min()
                .unwrap_or_else(now),
            wide: group.iter().any(|planned| planned.window.wide),
        };
        let profiles: Vec<&str> = group
            .iter()
            .map(|planned| planned.lead.linkedin_url.as_str())
            .collect();
        let input = sources::input(self.source, &profiles, window);
        let finished = self
            .apify
            .run(sources::actor(self.source), &input, max, |apify_run_id| {
                for planned in group {
                    // Only for looking the run up later; losing it loses nothing else.
                    let _ = self
                        .db
                        .scrapes()
                        .started_on_apify(&planned.scrape.id, apify_run_id);
                }
            })
            .await;

        let finished = match finished {
            Ok(finished) => finished,
            Err(error) => {
                let error = error.to_string();
                let outcomes = group
                    .iter()
                    .map(|planned| self.db.scrapes().fail(&planned.scrape.id, &error))
                    .map(|_| false)
                    .collect();
                return (outcomes, None);
            }
        };

        let returned = count(finished.items.len());
        let capped = returned >= i64::from(max);
        let by_lead = by_lead(self.source, finished.items);
        let outcomes = group
            .iter()
            .map(|planned| {
                let items = by_lead.get(&planned.lead.linkedin_url);
                self.finish(planned, items.map(Vec::as_slice), capped)
            })
            .collect();
        let batch = Batch {
            returned,
            active: count(by_lead.len()),
            cost_usd: finished.cost_usd,
        };
        (outcomes, Some(batch))
    }

    // Records one lead's scrape from the items the actor returned for them. A lead with none in
    // a run the budget cut short may not have been reached at all, so it fails instead of
    // succeeding with nothing, and its next window reaches back to its last success.
    fn finish(&self, planned: &Planned, items: Option<&[Value]>, capped: bool) -> bool {
        let scrapes = self.db.scrapes();
        let recorded = match items {
            None if capped => return self.not_reached(planned),
            None => store(
                self.db,
                &planned.scrape,
                &planned.lead,
                &[],
                planned.window.since,
            ),
            Some(items) => store(
                self.db,
                &planned.scrape,
                &planned.lead,
                items,
                planned.window.since,
            ),
        };
        let done = match &recorded {
            Ok((found, added)) => scrapes.succeed(&planned.scrape.id, *found, *added),
            Err(error) => scrapes.fail(&planned.scrape.id, &error.to_string()),
        };
        recorded.is_ok() && done.is_ok()
    }

    // Fails a lead's scrape the budget did not reach. Always false, for the run's outcome.
    fn not_reached(&self, planned: &Planned) -> bool {
        let error = format!(
            "not reached: the run's budget of {} {} was used up first",
            self.budget,
            self.source.as_str()
        );
        let _ = self.db.scrapes().fail(&planned.scrape.id, &error);
        false
    }

    // Records what the source spent, if any actor run of it finished; a run that failed outright
    // says nothing about the leads, so it would only skew the usage chart's estimates.
    fn record(&self, leads: usize, batches: &[Batch]) {
        if batches.is_empty() {
            return;
        }
        let costs: Vec<f64> = batches.iter().filter_map(|batch| batch.cost_usd).collect();
        let spent = Spent {
            leads: count(leads),
            active: batches.iter().map(|batch| batch.active).sum(),
            budget: i64::from(self.budget),
            returned: batches.iter().map(|batch| batch.returned).sum(),
            cost_usd: (!costs.is_empty()).then(|| costs.iter().sum()),
        };
        // The chart loses this run if it cannot be written; the activities are already stored.
        let _ = self.db.usage().record(self.run_id, self.source, spent);
    }
}

/// The items of one actor run, by the lead each is for (sources::profile). Items that do not
/// say which lead they are for are dropped: they were still billed, and count in `returned`.
///
/// For example, items for jane, john, jane and one with no `query` give
/// `{ jane: [1st, 3rd], john: [2nd] }`.
fn by_lead(source: Source, items: Vec<Value>) -> HashMap<String, Vec<Value>> {
    items
        .into_iter()
        .filter_map(|item| Some((sources::profile(source, &item)?, item)))
        .fold(HashMap::new(), |mut by_lead, (profile, item)| {
            by_lead.entry(profile).or_default().push(item);
            by_lead
        })
}

/// The lead's headline as their most recent item gives it: the one of their latest post or
/// comment, so a headline they changed this week wins over last week's. Items without a date
/// count as the oldest. `None` when no item gives one.
///
/// | items (when, headline)                         | latest            |
/// | ---------------------------------------------- | ----------------- |
/// | (Oct 10, "CTO @ Aguru"), (Oct 12, "CAIO @ URCA") | "CAIO @ URCA"   |
/// | (Oct 12, none), (Oct 10, "CTO @ Aguru")         | "CTO @ Aguru"    |
/// | (no date, "Founder"), (Oct 10, "CTO @ Aguru")   | "CTO @ Aguru"    |
/// | none with a headline                            | none             |
pub fn latest_headline(items: &[sources::Item]) -> Option<&str> {
    items
        .iter()
        .filter_map(|item| Some((item.activity.occurred_at, item.lead_headline.as_deref()?)))
        .max_by_key(|(at, _)| *at)
        .map(|(_, headline)| headline)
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
                Read::Outside | Read::OwnPost | Read::Unreadable => None,
            },
        )
        .collect();

    if let Some(name) = inside.iter().find_map(|item| item.lead_name.as_deref()) {
        db.leads().remember_name(&lead.id, name)?;
    }
    if let Some(picture) = inside.iter().find_map(|item| item.lead_picture.as_deref()) {
        db.leads().remember_picture(&lead.id, picture)?;
    }
    if let Some(headline) = latest_headline(&inside) {
        db.leads().remember_headline(&lead.id, headline)?;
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

    // An item from `at` (None: no date) whose lead's headline is `headline`.
    fn item(at: Option<i64>, headline: Option<&str>) -> sources::Item {
        sources::Item {
            activity: crate::models::activities::Found {
                kind: crate::models::activities::Kind::Comment,
                external_id: "1".to_string(),
                url: "https://www.linkedin.com/feed/update/1".to_string(),
                text: None,
                occurred_at: at,
                target: None,
                engagement: None,
                raw: "{}".to_string(),
            },
            lead_name: None,
            lead_picture: None,
            lead_headline: headline.map(str::to_string),
        }
    }

    #[test]
    fn takes_the_headline_of_the_latest_item() {
        let changed = [
            item(Some(10), Some("CTO @ Aguru")),
            item(Some(12), Some("CAIO @ URCA")),
        ];
        let latest_has_none = [item(Some(12), None), item(Some(10), Some("CTO @ Aguru"))];
        let undated = [
            item(None, Some("Founder")),
            item(Some(10), Some("CTO @ Aguru")),
        ];

        assert_eq!(latest_headline(&changed), Some("CAIO @ URCA"));
        assert_eq!(latest_headline(&latest_has_none), Some("CTO @ Aguru"));
        assert_eq!(latest_headline(&undated), Some("CTO @ Aguru"));
        assert_eq!(latest_headline(&[item(Some(1), None)]), None);
    }

    #[test]
    fn writes_a_headline_only_when_it_differs() {
        let db = Database::open_in_memory().unwrap();
        let (lead, _) = setup(&db, Source::Comments);

        assert!(
            db.leads()
                .remember_headline(&lead.id, "CTO @ Aguru")
                .unwrap()
        );
        assert!(
            !db.leads()
                .remember_headline(&lead.id, "CTO @ Aguru")
                .unwrap()
        );
        assert!(
            db.leads()
                .remember_headline(&lead.id, "CAIO @ URCA")
                .unwrap()
        );
        let stored = db.leads().list().unwrap();
        assert_eq!(
            stored.first().and_then(|lead| lead.headline.as_deref()),
            Some("CAIO @ URCA")
        );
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
    fn sorts_items_by_the_lead_they_are_for() {
        let jane = "https://www.linkedin.com/in/jane-doe";
        let items = vec![
            json!({ "id": "1", "query": { "profile": jane } }),
            json!({ "id": "2", "query": { "profile": "linkedin.com/in/john-roe/" } }),
            json!({ "id": "3", "query": { "profile": jane } }),
            json!({ "id": "4" }),
        ];

        let sorted = by_lead(Source::Comments, items);

        assert_eq!(sorted.len(), 2);
        assert_eq!(sorted[jane].len(), 2);
        assert_eq!(sorted["https://www.linkedin.com/in/john-roe"].len(), 1);
    }

    #[test]
    fn collects_comments_only_once_turned_on() {
        let db = Arc::new(Database::open_in_memory().unwrap());
        db.settings().set_apify_token("apify_api_123").unwrap();
        db.leads().add("linkedin.com/in/jane-doe").unwrap();
        db.settings().set_budget(Source::Posts, 50).unwrap();
        let monitor = Monitor::new(db.clone(), || {});

        let sources = |monitor: &Monitor| monitor.inputs().unwrap().sources;
        assert_eq!(sources(&monitor), [(Source::Posts, 50)]);

        db.settings().set_collect_comments(true).unwrap();
        assert_eq!(
            sources(&monitor),
            [(Source::Posts, 50), (Source::Comments, 100)]
        );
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
