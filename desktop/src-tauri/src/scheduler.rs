//! Applies the schedule (src/schedule.rs): once a minute, starts the latest slot's run if it is
//! due, unless the user turned the automatic runs off or no one is signed in. Runs in the
//! background for as long as the app does, window open or not.

use std::sync::Arc;
use std::time::Duration;

use chrono::Local;
use tokio::time::{MissedTickBehavior, interval};

use crate::account::Presence;
use crate::db::{Database, now};
use crate::monitor::Monitor;
use crate::schedule;

/// How often the scheduler checks for a due slot. A run starts within this long of 8am or 1pm,
/// or of the computer waking up after one.
const CHECK_EVERY: Duration = Duration::from_secs(60);

/// Starts the scheduler on Tauri's async runtime. While no one is signed in, or the device is
/// held while its data moves to the cloud (`presence`, `active`), it starts nothing; the slot it
/// skipped runs at the next check after, if it is still the latest.
pub fn start(db: Arc<Database>, monitor: Arc<Monitor>, presence: Presence) {
    tauri::async_runtime::spawn(async move {
        let mut ticks = interval(CHECK_EVERY);
        // After a sleep, check once on waking rather than once per minute slept.
        ticks.set_missed_tick_behavior(MissedTickBehavior::Skip);
        loop {
            ticks.tick().await;
            if presence.active() {
                check(&db, &monitor).await;
            }
        }
    });
}

// Runs the latest slot if the automatic runs cover it (they are on, and were on by its time:
// schedule::covers) and it is due. A run that cannot start (no token or no lead yet, or a manual
// run in progress) records nothing, so the next check tries again.
async fn check(db: &Database, monitor: &Monitor) {
    let latest = schedule::latest_slot(Local::now().naive_local());
    let (Ok(on_since), Some(latest_ms)) = (db.settings().auto_run(), schedule::to_epoch_ms(latest))
    else {
        return;
    };
    if !schedule::covers(on_since, latest_ms) {
        return;
    }
    let slot = schedule::slot_name(latest);
    let Ok(runs) = db.runs().for_slot(&slot) else {
        return;
    };
    if schedule::is_due(&runs, now()) {
        let _ = monitor.run(Some(&slot)).await;
    }
}
