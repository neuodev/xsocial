//! Applies the schedule (src/schedule.rs): once a minute, starts the latest slot's run if it is
//! due, unless the org turned the automatic runs off or no one is signed in. Runs in the
//! background for as long as the app does, window open or not.
//!
//! Every member's desktop does the same, and the API starts a slot's run for whichever asks
//! first (remote/collection.rs, `start_run`): the others find it under way or done, and leave it.
//! Slots are named in each desktop's local time, so the members of one org share a slot when they
//! share a time zone.

use std::sync::Arc;
use std::time::Duration;

use chrono::Local;
use tokio::time::{MissedTickBehavior, interval};

use crate::account::{Account, Presence};
use crate::db::now;
use crate::monitor::Monitor;
use crate::schedule;

/// How often the scheduler checks for a due slot. A run starts within this long of 8am or 1pm,
/// or of the computer waking up after one.
const CHECK_EVERY: Duration = Duration::from_secs(60);

/// Starts the scheduler on Tauri's async runtime. While no one is signed in, or the device is
/// held while its data moves to the cloud (`presence`, `active`), it starts nothing; the slot it
/// skipped runs at the next check after, if it is still the latest.
pub fn start_scheduler(account: Arc<Account>, monitor: Arc<Monitor>, presence: Presence) {
    tauri::async_runtime::spawn(async move {
        let mut check_ticks = interval(CHECK_EVERY);
        // After a sleep, check once on waking rather than once per minute slept.
        check_ticks.set_missed_tick_behavior(MissedTickBehavior::Skip);
        // Whether a run this desktop left unfinished (it crashed mid-run) was ended: first thing
        // once signed in, then each minute until the API is reached (monitor.rs, `recover`).
        let mut is_recovered = false;
        loop {
            check_ticks.tick().await;
            if presence.active() {
                if !is_recovered {
                    is_recovered = monitor.recover().await;
                }
                run_due_slot(&account, &monitor).await;
            }
        }
    });
}

/// How many of the org's latest runs are looked at for the slot's: twice as many as a slot is
/// ever tried, and more than the manual runs a day sees between two slots.
const RUNS_LOOKED_AT: u32 = 20;

// Runs the latest slot if the org's automatic runs cover it (they are on, and were on by its
// time: schedule::covers) and it is due as the org's latest runs tell (an API that knows better,
// as another member's desktop just started it, refuses the run). A run that cannot start (no
// token or no lead yet, a run in progress, the API out of reach) records nothing, so the next
// check tries again.
async fn run_due_slot(account: &Arc<Account>, monitor: &Monitor) {
    let latest_slot = schedule::latest_slot(Local::now().naive_local());
    let (Ok(remote), Some(latest_slot_ms)) = (account.remote(), schedule::to_epoch_ms(latest_slot))
    else {
        return;
    };
    let Ok(org_settings) = remote.org_settings().await else {
        return;
    };
    if !schedule::covers(org_settings.auto_run_since, latest_slot_ms) {
        return;
    }
    let slot_name = schedule::slot_name(latest_slot);
    let Ok(runs_page) = remote.runs(None, RUNS_LOOKED_AT).await else {
        return;
    };
    let slot_runs: Vec<_> = runs_page
        .runs
        .into_iter()
        .filter(|run| run.slot.as_deref() == Some(slot_name.as_str()))
        .collect();
    if schedule::is_due(&slot_runs, now()) {
        let _ = monitor.run_collection(Some(&slot_name)).await;
    }
}
