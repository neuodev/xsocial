//! A monitor run: checks the leads one by one, in the order src/priority.rs gives them, until the
//! day's budget in US dollars is spent, and stores what each check collects, deduplicated. The
//! scheduler (src/scheduler.rs) starts one at 8am and 1pm; the window's "Run now" button starts
//! one on demand.
//!
//! Each lead gets an Apify actor run of its own for each source (its posts; its comments too
//! when turned on in Settings), so a check either reaches its lead or fails on its own, and is
//! capped at what it can cost (sources::most_charged). A few run at once ([`AT_ONCE`]):
//!
//! ```text
//! run ─┬─ order the leads: fresh, active, quiet, dormant; then turn, importance, tags
//!      ├─ for each in turn, while the day's budget affords its most: check it (8 at a time)
//!      │    └─ fresh: its latest post, however old; else what it did since its last check
//!      └─ the leads the budget did not reach wait, untouched, for the next run
//! ```
//!
//! The budget is shared, first come first served, by every run of the day: a run spends what is
//! left of it after the day's earlier runs.

use std::fmt;
use std::sync::Arc;
use std::time::{Duration, Instant};

use chrono::{Local, NaiveTime};
use serde_json::Value;
use tokio::sync::Mutex;
use tokio::task::JoinSet;

use crate::apify::Apify;
use crate::db::{Database, now};
use crate::models::leads::Lead;
use crate::models::runs::{Run, Status};
use crate::models::scrapes::{Scrape, Source};
use crate::priority::{self, Candidate, Tier, Tiers};
use crate::schedule;
use crate::sources::{self, Ask, Read};

/// How many leads are checked at once: enough that a run over a thousand leads takes minutes,
/// not hours, and few enough to stay well inside Apify's limit on runs at once (each takes 256
/// MB of an account's memory).
pub const AT_ONCE: usize = 8;

/// How long one lead's actor run may take before Apify stops it: one profile is done in
/// seconds, so a minute's worth is a stuck run, not a slow one.
const CHECK_TIMEOUT: Duration = Duration::from_secs(5 * 60);

/// How often, at most, a run tells the window it changed while it checks leads, so a thousand
/// checks do not make it reload a thousand times.
const TELL_EVERY: Duration = Duration::from_secs(5);

/// Runs the monitor, one run at a time.
pub struct Monitor {
    db: Arc<Database>,
    /// Held for the length of a run, so a manual run cannot overlap a scheduled one.
    lock: Mutex<()>,
    /// Told whenever a run changes what the window shows: a run starting or ending, leads being
    /// checked.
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

    /// Runs the monitor, at `slot` for a scheduled run or `None` for a manual one, and returns
    /// the finished run. Fails to start, recording nothing, when there is no token, no lead, or
    /// a run already in progress; once started, a failing check is recorded on the run
    /// (`partial` or `failed`) instead of ending it. Leads the budget did not reach are not
    /// failures: the run's `planned` says how many it set out to check.
    pub async fn run(&self, slot: Option<&str>) -> Result<Run, NotStarted> {
        let Ok(_guard) = self.lock.try_lock() else {
            return Err(NotStarted::AlreadyRunning);
        };
        let inputs = self.inputs()?;
        // Ordered before the run starts: once started, a run must reach its end, or it would
        // stay "running" until the next launch.
        let started = now();
        let ordered = priority::order(
            self.db.leads().candidates(started)?,
            &self.ranked_tags()?,
            started,
            &Local,
        );

        let run = self.db.runs().start(slot)?;
        (self.changed)();
        let checked = self.check_all(&run, inputs, ordered, started).await;
        self.db.runs().finish(&run.id, outcome(checked))?;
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

    // What a run needs: the Apify token, at least one lead, the sources to collect (posts
    // always, comments when turned on in Settings) and the day's budget.
    fn inputs(&self) -> Result<Inputs, NotStarted> {
        let Some(token) = self.db.settings().apify_token()? else {
            return Err(NotStarted::NoToken);
        };
        let leads = self.db.leads().list()?;
        if leads.is_empty() {
            return Err(NotStarted::NoLeads);
        }
        let mut sources = vec![Source::Posts];
        if self.db.settings().collect_comments()? {
            sources.push(Source::Comments);
        }
        let budget_usd = f64::from(self.db.settings().daily_budget_cents()?) / 100.0;
        Ok(Inputs {
            token,
            leads,
            sources,
            budget_usd,
        })
    }

    // Checks the `ordered` leads while the day's budget affords each one's most, AT_ONCE at a
    // time, and returns whether each check succeeded.
    async fn check_all(
        &self,
        run: &Run,
        inputs: Inputs,
        ordered: Vec<Candidate>,
        started: i64,
    ) -> Vec<bool> {
        // Only the run's report loses it if it cannot be written.
        let tiers = Tiers::count(
            ordered
                .iter()
                .map(|candidate| priority::tier(candidate, started)),
        );
        let _ = self.db.runs().set_planned(&run.id, tiers);

        let apify = Arc::new(Apify::with_timeout(inputs.token, CHECK_TIMEOUT));
        // If what the day spent cannot be read, the budget counts as spent: the safe side.
        let spent = self
            .db
            .scrapes()
            .spent_since(day_start())
            .unwrap_or(inputs.budget_usd);
        let mut purse = Purse {
            budget: inputs.budget_usd,
            spent,
            held: 0.0,
        };
        let mut tasks: JoinSet<Checked> = JoinSet::new();
        let mut succeeded = Vec::new();
        let mut told = Instant::now();

        for candidate in ordered {
            let Some(lead) = inputs
                .leads
                .iter()
                .find(|lead| lead.id == candidate.lead_id)
            else {
                continue;
            };
            let plans = plan(&candidate, &inputs.sources, started);
            let most: f64 = plans.iter().map(|plan| plan.most).sum();
            // Waits for a free place, then for checks under way to settle while the budget
            // cannot afford this one: what they hold is their most, and they usually cost far
            // less.
            while tasks.len() >= AT_ONCE || (!purse.affords(most) && !tasks.is_empty()) {
                let Some(done) = tasks.join_next().await else {
                    break;
                };
                succeeded.extend(purse.settle(done));
                self.tell(&mut told);
            }
            if !purse.affords(most) {
                break;
            }
            purse.held += most;
            let check = Check {
                db: self.db.clone(),
                apify: apify.clone(),
                run_id: run.id.clone(),
                lead: lead.clone(),
                tier: priority::tier(&candidate, started),
                plans,
                now: started,
            };
            tasks.spawn(check.run());
        }
        while let Some(done) = tasks.join_next().await {
            succeeded.extend(purse.settle(done));
            self.tell(&mut told);
        }
        succeeded
    }

    // The ids of the tags the user ranked, the highest first.
    fn ranked_tags(&self) -> rusqlite::Result<Vec<String>> {
        let mut ranked: Vec<(u32, String)> = self
            .db
            .tags()
            .list()?
            .into_iter()
            .filter_map(|tag| Some((tag.priority?, tag.id)))
            .collect();
        ranked.sort();
        Ok(ranked.into_iter().map(|(_, id)| id).collect())
    }

    // Tells the window the run changed, at most every TELL_EVERY.
    fn tell(&self, told: &mut Instant) {
        if told.elapsed() < TELL_EVERY {
            return;
        }
        (self.changed)();
        *told = Instant::now();
    }
}

// What `Monitor::inputs` gathers for a run.
struct Inputs {
    token: String,
    /// The leads on the list, to find each one the order names.
    leads: Vec<Lead>,
    sources: Vec<Source>,
    /// What all runs may spend a day, in US dollars.
    budget_usd: f64,
}

/// What a run may still spend of the day's budget, in US dollars: what the day's checks cost so
/// far, and what the checks under way hold, each its most until Apify says what it charged.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Purse {
    budget: f64,
    spent: f64,
    held: f64,
}

impl Purse {
    /// Whether a check costing at most `most` fits in what is left.
    ///
    /// | budget | spent | held  | most  | affords |
    /// | ------ | ----- | ----- | ----- | ------- |
    /// | 2.00   | 1.50  | 0.24  | 0.03  | yes     |
    /// | 2.00   | 1.98  | 0.00  | 0.03  | no      |
    /// | 2.00   | 1.97  | 0.00  | 0.03  | yes     |
    fn affords(&self, most: f64) -> bool {
        // A hair of tolerance, so $1.97 + $0.03 is not refused for floating-point dust.
        self.spent + self.held + most <= self.budget + 1e-9
    }

    /// Frees what a finished check held and counts what it was charged; returns whether each of
    /// its scrapes succeeded.
    fn settle(&mut self, done: Result<Checked, tokio::task::JoinError>) -> Vec<bool> {
        let Ok(checked) = done else {
            // A check that panicked: its hold stays counted as spent, the safe side, and it is
            // one failed scrape. Its rows stay "running" until the next launch fails them.
            return vec![false];
        };
        self.held -= checked.held;
        self.spent += checked.charged;
        checked.succeeded
    }
}

/// One scrape of a check: a source, what to ask of it, at most how many items, and at most what
/// it can cost.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Plan {
    source: Source,
    ask: Ask,
    max_items: u32,
    most: f64,
}

/// What to ask about a lead at `now`: a fresh one, its latest post alone (its comments wait
/// until it is known); any other, each source since its last check (sources::window). The
/// comments look back as far as the posts: a lead's check is one moment for both.
///
/// | tier  | sources          | plans                                            |
/// | ----- | ---------------- | ------------------------------------------------ |
/// | fresh | posts, comments  | posts: latest (1 item)                            |
/// | other | posts            | posts: since the last check (15 or 30 items)     |
/// | other | posts, comments  | posts and comments: since the last check         |
fn plan(candidate: &Candidate, sources: &[Source], now: i64) -> Vec<Plan> {
    let with = |source: Source, ask: Ask| {
        let max_items = sources::max_items(source, ask);
        Plan {
            source,
            ask,
            max_items,
            most: sources::most_charged(max_items),
        }
    };
    if priority::tier(candidate, now) == Tier::Fresh {
        return vec![with(Source::Posts, Ask::Latest)];
    }
    let window = sources::window(candidate.checked_at, candidate.posted_at, now);
    sources
        .iter()
        .map(|source| with(*source, Ask::Since(window)))
        .collect()
}

/// What a finished check returns to the run: whether each of its scrapes succeeded, what it
/// held of the budget, and what Apify charged for it.
struct Checked {
    succeeded: Vec<bool>,
    held: f64,
    charged: f64,
}

/// One lead's check, run as a task of its own.
struct Check {
    db: Arc<Database>,
    apify: Arc<Apify>,
    run_id: String,
    lead: Lead,
    /// The lead's tier as the run ordered it, recorded on each scrape for the run's report.
    tier: Tier,
    plans: Vec<Plan>,
    now: i64,
}

impl Check {
    async fn run(self) -> Checked {
        let held = self.plans.iter().map(|plan| plan.most).sum();
        let mut succeeded = Vec::new();
        let mut charged = 0.0;
        for plan in &self.plans {
            let (ok, cost) = self.scrape(plan).await;
            succeeded.push(ok);
            charged += cost;
        }
        Checked {
            succeeded,
            held,
            charged,
        }
    }

    // One source of the lead: an actor run capped at the plan's items and cost, its items
    // stored. Returns whether it succeeded and what it cost, in US dollars: what Apify said, or
    // its most when Apify did not say or the run failed, the safe side for the budget.
    async fn scrape(&self, plan: &Plan) -> (bool, f64) {
        let scrapes = self.db.scrapes();
        let started = scrapes.start_check(&self.run_id, &self.lead.id, plan.source, self.tier);
        let Ok(scrape) = started else {
            return (false, 0.0);
        };
        let input = sources::input(plan.source, &self.lead.linkedin_url, plan.ask, self.now);
        let finished = self
            .apify
            .run(
                sources::actor(plan.source),
                &input,
                plan.max_items,
                Some(plan.most),
                |apify_run_id| {
                    // Only for looking the run up later; losing it loses nothing else.
                    let _ = scrapes.started_on_apify(&scrape.id, apify_run_id);
                },
            )
            .await;
        let finished = match finished {
            Ok(finished) => finished,
            Err(error) => {
                let _ = scrapes.fail(&scrape.id, &error.to_string());
                return (false, plan.most);
            }
        };
        let cost = finished.cost_usd.unwrap_or(plan.most);
        let _ = scrapes.charge(&scrape.id, cost);

        let since = match plan.ask {
            Ask::Latest => i64::MIN,
            Ask::Since(window) => window.since,
        };
        let items = own_items(plan.source, &self.lead, finished.items);
        let stored = store(&self.db, &scrape, &self.lead, &items, since);
        let done = match &stored {
            Ok((found, added)) => scrapes.succeed(&scrape.id, *found, *added),
            Err(error) => scrapes.fail(&scrape.id, &error.to_string()),
        };
        let ok = stored.is_ok() && done.is_ok();
        if ok && plan.ask == Ask::Latest {
            let _ = self.db.leads().looked_up(&self.lead.id, self.now);
        }
        (ok, cost)
    }
}

/// The items of a lead's actor run that are its own: the run asked about it alone, so all of
/// them, but an item saying it is for another profile (sources::profile) is dropped rather than
/// stored as this lead's. An item that does not say is kept.
///
/// For a run about jane: items for jane, for john and with no `query` keep jane's and the
/// unsaid one.
fn own_items(source: Source, lead: &Lead, items: Vec<Value>) -> Vec<Value> {
    items
        .into_iter()
        .filter(|item| {
            sources::profile(source, item).is_none_or(|profile| profile == lead.linkedin_url)
        })
        .collect()
}

/// The start of today, local, in milliseconds: what the day's budget counts from.
fn day_start() -> i64 {
    let midnight = Local::now().date_naive().and_time(NaiveTime::MIN);
    schedule::to_epoch_ms(midnight).unwrap_or_else(now)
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
/// them `failed`, some `partial`. A run with no scrapes (the day's budget already spent, or
/// every lead removed as it started) succeeded at nothing.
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
    use crate::sources::Window;
    use serde_json::json;

    const HOUR_MS: i64 = 60 * 60 * 1000;
    const NOW: i64 = 1_000_000 * HOUR_MS;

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
    fn stores_the_latest_post_however_old() {
        let db = Database::open_in_memory().unwrap();
        let (lead, scrape) = setup(&db, Source::Comments);

        // As a fresh lead's latest-post check stores it: nothing is too old.
        assert_eq!(
            store(&db, &scrape, &lead, &[comment("old", 500)], i64::MIN).unwrap(),
            (1, 1)
        );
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
    fn keeps_only_the_items_of_the_lead_asked_about() {
        let db = Database::open_in_memory().unwrap();
        let (jane, _) = setup(&db, Source::Comments);
        let items = vec![
            json!({ "id": "1", "query": { "profile": "linkedin.com/in/Jane-Doe/" } }),
            json!({ "id": "2", "query": { "profile": "linkedin.com/in/john-roe" } }),
            json!({ "id": "3" }),
        ];

        let kept: Vec<Value> = own_items(Source::Comments, &jane, items);

        let ids: Vec<&str> = kept.iter().filter_map(|item| item["id"].as_str()).collect();
        assert_eq!(ids, ["1", "3"]);
    }

    #[test]
    fn asks_a_fresh_lead_for_its_latest_post_alone() {
        let fresh = Candidate {
            lead_id: "fresh".to_string(),
            ..Candidate::default()
        };

        let plans = plan(&fresh, &[Source::Posts, Source::Comments], NOW);

        assert_eq!(
            plans,
            [Plan {
                source: Source::Posts,
                ask: Ask::Latest,
                max_items: 1,
                most: sources::most_charged(1),
            }]
        );
    }

    #[test]
    fn asks_a_known_lead_for_each_source_since_its_last_check() {
        let known = Candidate {
            lead_id: "known".to_string(),
            checked_at: Some(NOW - 5 * HOUR_MS),
            posted_at: Some(NOW - 48 * HOUR_MS),
            ..Candidate::default()
        };
        let window = Window {
            since: NOW - 6 * HOUR_MS,
            wide: false,
        };

        let plans = plan(&known, &[Source::Posts, Source::Comments], NOW);

        let asked: Vec<(Source, Ask, u32)> = plans
            .iter()
            .map(|plan| (plan.source, plan.ask, plan.max_items))
            .collect();
        assert_eq!(
            asked,
            [
                (Source::Posts, Ask::Since(window), 15),
                (Source::Comments, Ask::Since(window), 10),
            ]
        );
    }

    #[test]
    fn affords_a_check_only_within_what_is_left_of_the_day() {
        let purse = |spent, held| Purse {
            budget: 2.0,
            spent,
            held,
        };

        assert!(purse(1.50, 0.24).affords(0.03));
        assert!(!purse(1.98, 0.0).affords(0.03));
        assert!(purse(1.97, 0.0).affords(0.03));
        // What checks under way hold counts until they settle.
        assert!(!purse(1.90, 0.08).affords(0.03));
    }

    #[test]
    fn settles_a_check_at_what_it_was_charged() {
        let mut purse = Purse {
            budget: 2.0,
            spent: 1.0,
            held: 0.06,
        };
        let checked = Checked {
            succeeded: vec![true, true],
            held: 0.06,
            charged: 0.002,
        };

        let succeeded = purse.settle(Ok(checked));

        assert_eq!(succeeded, [true, true]);
        assert!((purse.held - 0.0).abs() < 1e-9);
        assert!((purse.spent - 1.002).abs() < 1e-9);
    }

    #[test]
    fn collects_comments_only_once_turned_on() {
        let db = Arc::new(Database::open_in_memory().unwrap());
        db.settings().set_apify_token("apify_api_123").unwrap();
        db.leads().add("linkedin.com/in/jane-doe").unwrap();
        db.settings().set_daily_budget_cents(350).unwrap();
        let monitor = Monitor::new(db.clone(), || {});

        let inputs = monitor.inputs().unwrap();
        assert_eq!(inputs.sources, [Source::Posts]);
        assert!((inputs.budget_usd - 3.5).abs() < 1e-9);

        db.settings().set_collect_comments(true).unwrap();
        assert_eq!(
            monitor.inputs().unwrap().sources,
            [Source::Posts, Source::Comments]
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
