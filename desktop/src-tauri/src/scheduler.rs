//! Applies the schedule (src/schedule.rs): once a minute, starts the latest slot's run if it is
//! due. Runs in the background for as long as the app does, window open or not.

use std::sync::Arc;
use std::time::Duration;

use chrono::Local;
use tokio::time::{MissedTickBehavior, interval};

use crate::db::{Database, now};
use crate::monitor::Monitor;
use crate::schedule;

/// How often the scheduler checks for a due slot. A run starts within this long of 8am or 1pm,
/// or of the computer waking up after one.
const CHECK_EVERY: Duration = Duration::from_secs(60);

/// Starts the scheduler on Tauri's async runtime.
pub fn start(db: Arc<Database>, monitor: Arc<Monitor>) {
    tauri::async_runtime::spawn(async move {
        let mut ticks = interval(CHECK_EVERY);
        // After a sleep, check once on waking rather than once per minute slept.
        ticks.set_missed_tick_behavior(MissedTickBehavior::Skip);
        loop {
            ticks.tick().await;
            check(&db, &monitor).await;
        }
    });
}

// Runs the latest slot if it is due. A run that cannot start (no token or no lead yet, or a
// manual run in progress) records nothing, so the next check tries again.
async fn check(db: &Database, monitor: &Monitor) {
    let slot = schedule::slot_name(schedule::latest_slot(Local::now().naive_local()));
    let Ok(runs) = db.runs().for_slot(&slot) else {
        return;
    };
    if schedule::is_due(&runs, now()) {
        let _ = monitor.run(Some(&slot)).await;
    }
}
