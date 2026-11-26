//! A monitor run: checks the leads one by one, in the order src/priority.rs gives them, until the
//! run's budget in US dollars is spent, and reports what each check collects to the org on the
//! API (remote/collection.rs), which stores it deduplicated and opens the proposals. The
//! scheduler (src/scheduler.rs) starts one at 8am and 1pm; the window's "Run now" button starts
//! one on demand.
//!
//! Each lead gets an Apify actor run of its own for each source (its posts; its comments too
//! when turned on in Settings), so a check either reaches its lead or fails on its own, and is
//! capped at what it can cost (sources::Price::most). A few run at once ([`AT_ONCE`]):
//!
//! ```text
//! run ─┬─ order the leads: fresh, active, quiet, dormant; then turn, importance, tags
//!      ├─ claim the run on the API: one at a time per org, and a slot only once, whoever's
//!      │  desktop asks first; note it as under way here (unfinished.rs)
//!      ├─ for each in turn, while the run's budget affords its most: check it (8 at a time)
//!      │    └─ fresh: its latest post of the last 60 days; else what it did since its last check
//!      │  meanwhile, hold the run on the API every minute; stop if the API says it ended
//!      ├─ the leads the budget did not reach wait, untouched, for the next run
//!      └─ end it on the API, trying again for 12 seconds; then forget the note
//! ```
//!
//! Every run, scheduled or manual, starts with the whole run budget set in Settings, whatever the
//! runs before it spent. Its status follows from its scrapes, as the API finishes it: all
//! succeeded, none, or some.
//!
//! The API holds the org's one run by a lease, 5 minutes from when its desktop was last heard
//! from, ending it after (api/src/models/runs.rs). So a run never holds the org for long, however
//! it ends here:
//!
//! | how the run ends here               | what ends it on the API                              |
//! | ----------------------------------- | ---------------------------------------------------- |
//! | its checks are done                 | `finish`, tried again for 12 s                       |
//! | the app quits                       | `abandon`, as it exits (lib.rs)                      |
//! | the app crashes, or the power cuts  | `recover`, at the next launch; else its lease        |
//! | the computer sleeps past its lease  | its lease; on waking, a refused hold stops it here   |

use std::fmt;
use std::sync::Arc;
use std::time::{Duration, Instant};

use chrono::Local;
use serde_json::{Value, json};
use tokio::sync::{Mutex, Notify};
use tokio::task::JoinSet;
use tokio::time::{MissedTickBehavior, interval, sleep};

use crate::account::Account;
use crate::apify::Apify;
use crate::db::now;
use crate::logs::{self, Level};
use crate::models::leads::Lead;
use crate::models::runs::{Run, Status};
use crate::models::scrapes::Source;
use crate::priority::{self, Candidate, Tier, Tiers};
use crate::remote::Remote;
use crate::remote::collection::{MAX_ACTIVITIES, Reported, Results, Seen};
use crate::sources::{self, Ask, Plan, Read};
use crate::state::Error;
use crate::unfinished::Unfinished;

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

/// Runs the monitor, one run at a time on this desktop; the API keeps it to one per org.
pub struct Monitor {
    /// The account whose org's leads are checked, as the user signed in on this desktop.
    account: Arc<Account>,
    /// Held for the length of a run, so a manual run cannot overlap a scheduled one.
    lock: Mutex<()>,
    /// The run under way here, noted until the API ends it, so one cut off by a crash is ended
    /// at the next launch (`recover`).
    unfinished: Unfinished,
    /// Told whenever a run changes what the window shows: a run starting or ending, leads being
    /// checked.
    changed: Box<dyn Fn() + Send + Sync>,
}

/// Why a run did not start.
#[derive(Debug)]
pub enum NotStarted {
    /// The org has no Apify token yet.
    NoToken,
    /// There is nobody to monitor.
    NoLeads,
    /// Another run is in progress on this desktop.
    AlreadyRunning,
    /// The API would not start it, in its words: another member's run is under way, or the slot
    /// is not due (it ran already, or was tried three times, or within the last 15 minutes).
    Refused(String),
    /// The API could not be asked, or failed.
    Api(String),
}

impl fmt::Display for NotStarted {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoToken => write!(f, "add your Apify API token in Settings first"),
            Self::NoLeads => write!(f, "add a lead to monitor first"),
            Self::AlreadyRunning => write!(f, "a run is already in progress"),
            Self::Refused(why) | Self::Api(why) => f.write_str(why),
        }
    }
}

impl From<Error> for NotStarted {
    fn from(error: Error) -> Self {
        Self::Api(error.0)
    }
}

impl Monitor {
    pub fn new(
        account: Arc<Account>,
        unfinished: Unfinished,
        changed: impl Fn() + Send + Sync + 'static,
    ) -> Self {
        Self {
            account,
            lock: Mutex::new(()),
            unfinished,
            changed: Box::new(changed),
        }
    }

    /// Runs the monitor, at `slot` for a scheduled run or `None` for a manual one, and returns
    /// the finished run. Fails to start, recording nothing, when there is no token, no lead, or
    /// a run already in progress (here, or on another member's desktop), or the slot is not due;
    /// once started, a failing check is recorded on the run (`partial` or `failed`) instead of
    /// ending it. Leads the budget did not reach are not failures: the run's `planned` says how
    /// many it set out to check.
    pub async fn run_collection(&self, slot: Option<&str>) -> Result<Run, NotStarted> {
        let Ok(_run_lock) = self.lock.try_lock() else {
            return Err(NotStarted::AlreadyRunning);
        };
        let remote = self.account.remote()?;
        // What it runs with, and the leads as it orders them, asked at once.
        let (run_inputs, candidates, ranked_tags) = tokio::try_join!(
            inputs(&remote),
            async { Ok::<_, NotStarted>(remote.candidates().await?) },
            async { Ok::<_, NotStarted>(remote.ranked_tags().await?) },
        )?;
        let started_at = now();
        let run_moment = priority::LocalMoment {
            now: started_at,
            zone: Local,
        };
        let ordered_candidates = priority::order_candidates(candidates, &ranked_tags, &run_moment);
        let planned_tiers = Tiers::count(
            ordered_candidates
                .iter()
                .map(|candidate| priority::tier(candidate, started_at)),
        );

        let started_run = remote
            .start_run(slot, &planned_tiers)
            .await?
            .map_err(NotStarted::Refused)?;
        // Noted until it ends, so a crash mid-run ends it at the next launch (`recover`).
        let _ = self.unfinished.mark(&started_run.id);
        let log_context = json!({
            "run": started_run.id,
            "slot": started_run.slot,
            "planned": started_run.planned,
        });
        logs::record(Level::Info, "run-started", "A run started", log_context);
        (self.changed)();
        self.check_held(
            &remote,
            &started_run,
            run_inputs,
            ordered_candidates,
            started_at,
        )
        .await;
        let finished_run = self.finish(&remote, started_run).await;
        ended(&finished_run, started_at);
        (self.changed)();
        Ok(finished_run)
    }

    /// Ends the run this desktop noted as under way but no longer runs (the app crashed or was
    /// forced to quit mid-run: unfinished.rs), so the org can run again at once rather than once
    /// its lease runs out. Returns whether nothing is left to end; `false` while the API can't be
    /// reached, for the scheduler to try again a minute later (scheduler.rs).
    pub async fn recover(&self) -> bool {
        // Held throughout, so no run starts here, noting itself, while the old one is ended.
        let Ok(_guard) = self.lock.try_lock() else {
            return true;
        };
        let Some(id) = self.unfinished.get() else {
            return true;
        };
        let Ok(remote) = self.account.remote() else {
            return false;
        };
        // Ended now, or already (its lease ran out); or no run of this org's (one noted in
        // another org the user since left): nothing left either way.
        let gone = match remote.finish_run(&id).await {
            Ok(_) => true,
            Err(_) => matches!(remote.run(&id).await, Ok(None)),
        };
        if gone {
            let _ = self.unfinished.clear();
        }
        gone
    }

    /// Ends the run under way here as the app quits, so the org's next run need not wait out
    /// its lease. One attempt, which the caller bounds in time (lib.rs, `RunEvent::Exit`); not
    /// reached, the note stays for the next launch (`recover`).
    pub async fn abandon(&self) {
        if !self.is_running() {
            return;
        }
        let (Some(id), Ok(remote)) = (self.unfinished.get(), self.account.remote()) else {
            return;
        };
        if remote.finish_run(&id).await.is_ok() {
            let _ = self.unfinished.clear();
        }
    }

    /// Whether a run is in progress on this desktop now, so an update waits rather than cutting
    /// it short.
    pub fn is_running(&self) -> bool {
        self.lock.try_lock().is_err()
    }

    /// Whether a run could start now, for the "Run now" button to answer at once and run in
    /// the background. `run_collection` checks the same again: something can change in between, and only
    /// the API knows whether another member's run is under way.
    pub async fn check(&self) -> Result<(), NotStarted> {
        if self.lock.try_lock().is_err() {
            return Err(NotStarted::AlreadyRunning);
        }
        inputs(&self.account.remote()?).await.map(|_| ())
    }

    // Checks the leads (`check_all`) while holding the run on the API every minute (`hold`),
    // until they are all done or the API says the run ended under it, refusing a hold or a
    // scrape (its lease ran out while the computer slept or was offline): then the checks under
    // way are dropped, which aborts them, and the run stops where it got to.
    async fn check_held(
        &self,
        remote: &Remote,
        run: &Run,
        inputs: Inputs,
        ordered: Vec<Candidate>,
        started: i64,
    ) {
        let stopped = Arc::new(Notify::new());
        tokio::select! {
            () = self.check_all(remote, run, inputs, ordered, started, &stopped) => {}
            () = hold(remote, &run.id) => {}
            () = stopped.notified() => {}
        }
    }

    // Ends `run` on the API, trying again (FINISH_AFTER) while the API can't be reached, and
    // returns it as it ended. Once ended, here or by its lease running out, its note is cleared;
    // never reached, the note stays for the next launch to end it (`recover`), and the run is
    // returned as it started.
    async fn finish(&self, remote: &Remote, run: Run) -> Run {
        for wait in FINISH_AFTER {
            sleep(wait).await;
            let ended = match remote.finish_run(&run.id).await {
                Ok(Ok(finished)) => Some(finished),
                // It ended already, its lease having run out: as the API has it.
                Ok(Err(_)) => remote.run(&run.id).await.ok().flatten(),
                Err(_) => continue,
            };
            let _ = self.unfinished.clear();
            return ended.unwrap_or(run);
        }
        run
    }

    // Checks the `ordered` leads while the run's budget affords each one's most, AT_ONCE at a
    // time, each reporting what it found; any of them finding the run ended tells `stopped`.
    async fn check_all(
        &self,
        remote: &Remote,
        run: &Run,
        inputs: Inputs,
        ordered: Vec<Candidate>,
        started: i64,
        stopped: &Arc<Notify>,
    ) {
        let apify = Arc::new(Apify::with_timeout(inputs.token, CHECK_TIMEOUT));
        let mut purse = Purse {
            budget: inputs.budget_usd,
            spent: 0.0,
            held: 0.0,
        };
        let mut tasks: JoinSet<Checked> = JoinSet::new();
        let mut told = Instant::now();

        for candidate in ordered {
            let Some(lead) = inputs
                .leads
                .iter()
                .find(|lead| lead.id == candidate.lead_id)
            else {
                continue;
            };
            let plans = plan(&candidate, &inputs.per_lead, started);
            let most: f64 = plans.iter().map(|plan| plan.most).sum();
            // Waits for a free place, then for checks under way to settle while the budget
            // cannot afford this one: what they hold is their most, and they usually cost far
            // less.
            while tasks.len() >= AT_ONCE || (!purse.affords(most) && !tasks.is_empty()) {
                let Some(done) = tasks.join_next().await else {
                    break;
                };
                purse.settle(done);
                self.tell(&mut told);
            }
            if !purse.affords(most) {
                break;
            }
            purse.held += most;
            let check = Check {
                remote: remote.clone(),
                apify: apify.clone(),
                run_id: run.id.clone(),
                lead: lead.clone(),
                tier: priority::tier(&candidate, started),
                plans,
                now: started,
                stopped: stopped.clone(),
            };
            tasks.spawn(check.run());
        }
        while let Some(done) = tasks.join_next().await {
            purse.settle(done);
            self.tell(&mut told);
        }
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

/// How often a run's desktop holds it on the API between its reports: well inside the run's
/// 5-minute lease (api/src/models/runs.rs, `LEASE_MS`), which outlasts four holds lost on the way.
const HOLD_EVERY: Duration = Duration::from_secs(60);

/// How long to wait before each attempt to end a run: at once, then after 2 and 10 seconds,
/// should the API not be reached (a network blip just as the run ends). 12 seconds in all.
const FINISH_AFTER: [Duration; 3] = [
    Duration::ZERO,
    Duration::from_secs(2),
    Duration::from_secs(10),
];

// Holds the run `id` on the API every HOLD_EVERY for as long as it goes on: returns only once
// the API says it ended (its lease ran out while the computer slept), which stops it. A hold
// that does not get through is tried again at the next tick; after a sleep, one tick comes on
// waking, not one per minute slept.
async fn hold(remote: &Remote, id: &str) {
    let mut ticks = interval(HOLD_EVERY);
    ticks.set_missed_tick_behavior(MissedTickBehavior::Skip);
    // The first tick is at once, as the run just started: held already.
    ticks.tick().await;
    loop {
        ticks.tick().await;
        if let Ok(Err(_)) = remote.hold_run(id).await {
            return;
        }
    }
}

/// Records in the log that `run`, begun at `started` (milliseconds), ended, and how: a failed
/// run is a warning, any other info.
///
///   {"event":"run-ended","message":"A run ended partial","context":{"run":"r1","status":
///    "partial","ms":312000}}
fn ended(run: &Run, started: i64) {
    let level = match run.status {
        Status::Failed => Level::Warn,
        _ => Level::Info,
    };
    let message = format!("A run ended {}", run.status.as_str());
    let context = json!({ "run": run.id, "status": run.status, "ms": now() - started });
    logs::record(level, "run-ended", &message, context);
}

// What a run needs, from the org's settings on the API: its Apify token, at least one lead, the
// sources to collect (posts always, comments when turned on in Settings) and the run's budget.
async fn inputs(remote: &Remote) -> Result<Inputs, NotStarted> {
    // The three asked at once: one round trip's wait before "Run now" answers, not three.
    let (token, leads, settings) =
        tokio::try_join!(remote.apify_token(), remote.leads(), remote.org_settings())?;
    let Some(token) = token else {
        return Err(NotStarted::NoToken);
    };
    if leads.is_empty() {
        return Err(NotStarted::NoLeads);
    }
    let mut sources = vec![Source::Posts];
    if settings.collect_comments {
        sources.push(Source::Comments);
    }
    Ok(Inputs {
        token,
        leads,
        per_lead: PerLead {
            sources,
            posts: settings.posts_per_lead,
        },
        budget_usd: f64::from(settings.run_budget_cents) / 100.0,
    })
}

// What `inputs` gathers for a run.
struct Inputs {
    token: String,
    /// The leads on the list, to find each one the order names.
    leads: Vec<Lead>,
    per_lead: PerLead,
    /// What this run may spend, in US dollars.
    budget_usd: f64,
}

/// What a run collects of each lead: its sources, and at most how many of its latest posts.
#[derive(Debug, PartialEq)]
struct PerLead {
    sources: Vec<Source>,
    posts: u32,
}

/// What a run may still spend of its budget, in US dollars: what its checks cost so far, and
/// what the checks under way hold, each its most until Apify says what it charged.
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

    /// Frees what a finished check held and counts what it was charged.
    fn settle(&mut self, done: Result<Checked, tokio::task::JoinError>) {
        let Ok(checked) = done else {
            // A check that panicked: its hold stays counted as spent, the safe side. Its scrape
            // stays "running" until the run finishes, which fails it.
            return;
        };
        self.held -= checked.held;
        self.spent += checked.charged;
    }
}

/// What to ask about a lead at `now`: a fresh one, its latest post of the last 60 days alone
/// (sources::Ask::Latest; its comments wait until it is known); any other, each source since its
/// last check (sources::window), at most `per_lead`'s posts. The comments look back as far as the
/// posts: a lead's check is one moment for both.
///
/// | tier  | sources          | plans                                                    |
/// | ----- | ---------------- | -------------------------------------------------------- |
/// | fresh | posts, comments  | posts: latest (1 item)                                   |
/// | other | posts            | posts: since the last check (2 posts per lead: 2 items)  |
/// | other | posts, comments  | posts and comments: since the last check                 |
fn plan(candidate: &Candidate, per_lead: &PerLead, now: i64) -> Vec<Plan> {
    if priority::tier(candidate, now) == Tier::Fresh {
        return vec![Plan::new(Source::Posts, Ask::Latest, per_lead.posts)];
    }
    let window = sources::window(candidate.checked_at, candidate.posted_at, now);
    per_lead
        .sources
        .iter()
        .map(|source| Plan::new(*source, Ask::Since(window), per_lead.posts))
        .collect()
}

/// What a finished check returns to the run: what it held of the budget, and what Apify charged
/// for it.
struct Checked {
    held: f64,
    charged: f64,
}

/// One lead's check, run as a task of its own.
struct Check {
    remote: Remote,
    apify: Arc<Apify>,
    run_id: String,
    lead: Lead,
    /// The lead's tier as the run ordered it, recorded on each scrape for the run's report.
    tier: Tier,
    plans: Vec<Plan>,
    now: i64,
    /// Told when the API refuses a scrape as the run ended, which stops the run.
    stopped: Arc<Notify>,
}

impl Check {
    async fn run(self) -> Checked {
        let held = self.plans.iter().map(|plan| plan.most).sum();
        let mut charged = 0.0;
        for plan in &self.plans {
            charged += self.scrape(plan).await;
        }
        Checked { held, charged }
    }

    // One source of the lead: an actor run capped at the plan's items and cost, what it found
    // reported. Returns what it cost, in US dollars: priced from the items it returned
    // (sources::Price::charged), as Apify's own figure lags behind as the run ends; its most when
    // the run failed, the safe side for the budget.
    async fn scrape(&self, plan: &Plan) -> f64 {
        let remote = &self.remote;
        let scrape = match remote
            .start_scrape(&self.run_id, &self.lead.id, plan.source, self.tier)
            .await
        {
            Ok(Ok(scrape)) => scrape,
            // The run ended under it (its lease ran out): no use checking any further lead.
            Ok(Err(_)) => {
                self.stopped.notify_one();
                return 0.0;
            }
            Err(_) => return 0.0,
        };
        let input = sources::input(&self.lead.linkedin_url, plan, self.now);
        let finished = self
            .apify
            .run(
                sources::actor(plan.source),
                &input,
                plan.max_items,
                Some(plan.most),
                |apify_run_id| {
                    // Only for looking the run up later; losing it loses nothing else.
                    let (remote, id) = (remote.clone(), scrape.id.clone());
                    let apify_run_id = apify_run_id.to_string();
                    tokio::spawn(async move {
                        let _ = remote.scrape_on_apify(&id, &apify_run_id).await;
                    });
                },
            )
            .await;
        let finished = match finished {
            Ok(finished) => finished,
            Err(error) => {
                let _ = remote.fail_scrape(&scrape.id, &error.to_string()).await;
                return plan.most;
            }
        };
        let cost = sources::price(plan.source).charged(finished.items.len(), finished.cost_usd);
        let items = own_items(plan.source, &self.lead, finished.items);
        let results = results(Returned {
            source: plan.source,
            lead: &self.lead,
            items: &items,
            since: plan.ask.since(self.now),
            cost_usd: cost,
            looked_up: plan.ask == Ask::Latest,
        });
        if let Err(error) = remote.scrape_results(&scrape.id, &results).await {
            let _ = remote.fail_scrape(&scrape.id, &error.0).await;
        }
        cost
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

/// What one scrape returned, to report: its items, from `source`, of `lead`, the window starting
/// at `since`, what it cost, and whether it was the lead's first look.
pub struct Returned<'a> {
    pub source: Source,
    pub lead: &'a Lead,
    pub items: &'a [Value],
    pub since: i64,
    pub cost_usd: f64,
    pub looked_up: bool,
}

/// What a scrape reports to the API: its items read (sources::read), those inside the window
/// kept, each with its item; and what the items show of the lead (their name and picture, the
/// first given; their latest headline), which fill what the API does not know yet, or update.
/// At most [`MAX_ACTIVITIES`]: a scrape asks for 30 items at most.
///
/// For example, five items of which one is a week old and one unreadable report 3 activities;
/// the API stores those it has not stored before.
pub fn results(returned: Returned<'_>) -> Results {
    let inside: Vec<sources::Item> = returned
        .items
        .iter()
        .filter_map(|item| {
            match sources::read(
                returned.source,
                item,
                &returned.lead.linkedin_url,
                returned.since,
            ) {
                Read::Inside(item) => Some(*item),
                Read::Outside | Read::OwnPost | Read::Unreadable => None,
            }
        })
        .collect();
    let lead = Seen {
        name: inside.iter().find_map(|item| item.lead_name.clone()),
        picture_url: inside.iter().find_map(|item| item.lead_picture.clone()),
        headline: latest_headline(&inside).map(str::to_string),
    };
    Results {
        cost_usd: returned.cost_usd,
        lead,
        looked_up: returned.looked_up,
        activities: inside
            .into_iter()
            .take(MAX_ACTIVITIES)
            .map(|item| Reported::from(item.activity))
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::remote::tests::Test;
    use crate::sources::Window;
    use serde_json::json;

    const HOUR_MS: i64 = 60 * 60 * 1000;
    const NOW: i64 = 1_000_000 * HOUR_MS;

    fn jane() -> Lead {
        Lead {
            id: "jane".to_string(),
            owner_id: "omar".to_string(),
            linkedin_url: "https://www.linkedin.com/in/jane-doe".to_string(),
            name: None,
            picture_url: None,
            headline: None,
            location: None,
            created_at: 0,
            removed_at: None,
            archived_at: None,
            tag_ids: Vec::new(),
            company_tag_ids: Vec::new(),
            stage: None,
        }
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

    // What `results` reports of `items`, comments, from `since`.
    fn reported(items: &[Value], since: i64) -> Results {
        results(Returned {
            source: Source::Comments,
            lead: &jane(),
            items,
            since,
            cost_usd: 0.01,
            looked_up: false,
        })
    }

    #[test]
    fn reports_what_is_inside_the_window_with_its_item() {
        let items = [
            comment("a", 2_000),
            comment("b", 3_000),
            comment("c", 4_000),
            comment("old", 500),
            json!({ "error": "rate limited" }),
        ];

        let results = reported(&items, 1_000);

        let sent = serde_json::to_value(&results).unwrap();
        let ids: Vec<&str> = sent["activities"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|activity| activity["externalId"].as_str())
            .collect();
        assert_eq!(ids.len(), 3);
        assert_eq!(sent["activities"][0]["raw"]["commentary"], "Congrats!");
        assert_eq!(sent["costUsd"], 0.01);
    }

    #[test]
    fn keeps_a_fresh_leads_latest_post_only_from_the_last_60_days() {
        let now = 100 * 24 * 60 * 60 * 1000;
        let day = 24 * 60 * 60 * 1000;

        // 59 days old is kept; 61 days old, should an actor return it, is not.
        let results = reported(
            &[
                comment("recent", now - 59 * day),
                comment("stale", now - 61 * day),
            ],
            Ask::Latest.since(now),
        );

        assert_eq!(results.activities.len(), 1);
    }

    #[test]
    fn learns_the_leads_name_from_the_items() {
        let results = reported(&[comment("a", 2_000)], 1_000);

        assert_eq!(results.lead.name.as_deref(), Some("Jane Doe"));
        assert!(reported(&[], 0).activities.is_empty());
    }

    #[test]
    fn keeps_only_the_items_of_the_lead_asked_about() {
        let items = vec![
            json!({ "id": "1", "query": { "profile": "linkedin.com/in/Jane-Doe/" } }),
            json!({ "id": "2", "query": { "profile": "linkedin.com/in/john-roe" } }),
            json!({ "id": "3" }),
        ];

        let kept: Vec<Value> = own_items(Source::Comments, &jane(), items);

        let ids: Vec<&str> = kept.iter().filter_map(|item| item["id"].as_str()).collect();
        assert_eq!(ids, ["1", "3"]);
    }
    #[test]
    fn asks_a_fresh_lead_for_its_latest_post_alone() {
        let fresh = Candidate {
            lead_id: "fresh".to_string(),
            ..Candidate::default()
        };

        let plans = plan(&fresh, &both(2), NOW);

        assert_eq!(
            plans,
            [Plan {
                source: Source::Posts,
                ask: Ask::Latest,
                max_items: 1,
                most: sources::POSTS_PRICE.most(1),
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

        let asked = |posts: u32| -> Vec<(Source, Ask, u32)> {
            plan(&known, &both(posts), NOW)
                .iter()
                .map(|plan| (plan.source, plan.ask, plan.max_items))
                .collect()
        };

        assert_eq!(
            asked(30),
            [
                (Source::Posts, Ask::Since(window), 15),
                (Source::Comments, Ask::Since(window), 10),
            ]
        );
        assert_eq!(
            asked(2),
            [
                (Source::Posts, Ask::Since(window), 2),
                (Source::Comments, Ask::Since(window), 10),
            ],
            "posts per lead caps the posts alone"
        );
    }

    // A run collecting posts and comments, at most `posts` of each lead's posts.
    fn both(posts: u32) -> PerLead {
        PerLead {
            sources: vec![Source::Posts, Source::Comments],
            posts,
        }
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
            held: 0.06,
            charged: 0.002,
        };

        purse.settle(Ok(checked));

        assert!((purse.held - 0.0).abs() < 1e-9);
        assert!((purse.spent - 1.002).abs() < 1e-9);
    }

    // An org with no Apify token, then no leads, starts no run; then one could start. Only an
    // admin sets the token; the members' desktops read it.
    #[tokio::test]
    async fn does_not_start_without_a_token_or_leads() {
        let test = Test::new();
        let jane = test.admin("jane").await;
        let monitor = Monitor::new(jane.clone(), Unfinished::temporary(), || {});
        let remote = jane.remote().unwrap();

        assert!(matches!(
            monitor.run_collection(None).await,
            Err(NotStarted::NoToken)
        ));
        assert!(matches!(monitor.check().await, Err(NotStarted::NoToken)));

        remote
            .set_secret("apify-token", "apify_api_1234567890")
            .await
            .unwrap();
        assert!(matches!(
            monitor.run_collection(None).await,
            Err(NotStarted::NoLeads)
        ));

        remote
            .add_leads("linkedin.com/in/jane-doe", &[])
            .await
            .unwrap();
        assert!(monitor.check().await.is_ok());
        assert!(remote.runs(None, 1).await.unwrap().runs.is_empty());
    }

    // The org's settings say what a run collects and spends.
    #[tokio::test]
    async fn collects_what_the_orgs_settings_say() {
        let test = Test::new();
        let jane = test.admin("jane").await;
        let remote = jane.remote().unwrap();
        remote
            .set_secret("apify-token", "apify_api_1234567890")
            .await
            .unwrap();
        remote
            .add_leads("linkedin.com/in/jane-doe", &[])
            .await
            .unwrap();
        remote
            .change_org_settings(json!({ "runBudgetCents": 350 }))
            .await
            .unwrap();

        let before = inputs(&remote).await.unwrap();
        remote
            .change_org_settings(json!({ "collectComments": true, "postsPerLead": 5 }))
            .await
            .unwrap();
        let after = inputs(&remote).await.unwrap();

        assert_eq!(
            before.per_lead,
            PerLead {
                sources: vec![Source::Posts],
                posts: 2,
            }
        );
        assert!((before.budget_usd - 3.5).abs() < 1e-9);
        assert_eq!(after.per_lead, both(5));
    }

    #[tokio::test]
    async fn runs_one_at_a_time() {
        let test = Test::new();
        let monitor = Monitor::new(test.admin("jane").await, Unfinished::temporary(), || {});
        let _running = monitor.lock.try_lock().unwrap();

        assert!(matches!(
            monitor.run_collection(None).await,
            Err(NotStarted::AlreadyRunning)
        ));
        assert!(matches!(
            monitor.check().await,
            Err(NotStarted::AlreadyRunning)
        ));
    }

    // A run this desktop noted as under way, and left so (it crashed mid-run), is ended once
    // the app is back and signed in: the org's next run need not wait out its lease.
    #[tokio::test]
    async fn ends_the_run_it_left_unfinished() {
        let test = Test::new();
        let jane = test.admin("jane").await;
        let remote = jane.remote().unwrap();
        let tiers = Tiers::count([Tier::Active]);
        let left = remote.start_run(None, &tiers).await.unwrap().unwrap();
        let unfinished = Unfinished::temporary();
        unfinished.mark(&left.id).unwrap();
        let monitor = Monitor::new(jane.clone(), unfinished, || {});

        assert!(monitor.recover().await);

        let ended = remote.run(&left.id).await.unwrap().unwrap();
        assert_eq!(ended.status, Status::Succeeded, "no scrape failed");
        assert_eq!(monitor.unfinished.get(), None, "forgotten");
        assert!(monitor.recover().await, "nothing left");
    }

    // A noted run the org has none of (one of an org the user since left) is just forgotten.
    #[tokio::test]
    async fn forgets_a_run_the_org_has_none_of() {
        let test = Test::new();
        let unfinished = Unfinished::temporary();
        unfinished.mark("gone").unwrap();
        let monitor = Monitor::new(test.admin("jane").await, unfinished, || {});

        assert!(monitor.recover().await);
        assert_eq!(monitor.unfinished.get(), None);
    }
}
