//! Writes the waiting proposals in the background, one at a time, for as long as the app runs.
//! A run, on any member's desktop, has the API open a proposal for each new post and comment;
//! this desktop's writer leases the next one waiting on the leads its member owns
//! (remote/proposals.rs) and asks Claude for it (src/engagement.rs), in turn, until none waits.
//! It looks when woken (a run here stored something, a proposal was sent back to be written) and
//! every few minutes ([`LOOK_EVERY`]), for what another member's run opened.
//!
//! One at a time, because each runs Claude Code on the user's own plan: a run that found twenty
//! posts should not start twenty Claude sessions at once. A proposal left leased when the app quit
//! is written again once its lease runs out, here or on another of the member's desktops.
//!
//! Nothing is written while no one is signed in, or while the device is held as its data moves
//! to the cloud (backup.rs): what waits is written once it may be, which wakes the writer
//! (state.rs). A proposal being written when the device is held is finished first, and the
//! backup waits for it ([`Writer::is_writing`]).
//!
//! A proposal the user cancels while it is being written stops at once ([`Writer::stop`]):
//! Claude is killed, nothing is answered, and the writer goes on to the next.

use std::future::Future;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use tokio::sync::Notify;

use crate::account::{Account, Presence};
use crate::engagement;
use crate::knowledge::Knowledge;
use crate::skills::mirror::Mirror;

/// How often the writer looks for proposals to write without being woken: another member's run
/// opens the proposals of their leads, which this desktop learns of only by asking.
const LOOK_EVERY: Duration = Duration::from_secs(5 * 60);

pub struct Writer {
    /// The account whose member's proposals this desktop writes.
    account: Arc<Account>,
    /// What the user keeps about themselves, which every proposal is written with.
    knowledge: Arc<Knowledge>,
    /// The org's skills, which every proposal is written knowing.
    skills: Arc<Mirror>,
    /// Woken when there may be something new to write.
    wake: Notify,
    /// Whether someone is signed in, and the device not held; nothing is written otherwise.
    presence: Presence,
    /// Whether a proposal is being written now.
    writing: AtomicBool,
    /// The proposal being written, to stop when it is cancelled.
    underway: Underway,
    /// Told after each proposal is written or fails, so the window shows it.
    changed: Box<dyn Fn() + Send + Sync>,
}

impl Writer {
    /// Starts the writer on Tauri's async runtime. It writes whatever is already waiting, then
    /// sleeps until woken.
    pub fn start(
        account: Arc<Account>,
        knowledge: Arc<Knowledge>,
        skills: Arc<Mirror>,
        presence: Presence,
        changed: impl Fn() + Send + Sync + 'static,
    ) -> Arc<Self> {
        let writer = Arc::new(Self {
            account,
            knowledge,
            skills,
            wake: Notify::new(),
            presence,
            writing: AtomicBool::new(false),
            underway: Underway::default(),
            changed: Box::new(changed),
        });
        let running = writer.clone();
        tauri::async_runtime::spawn(async move {
            loop {
                running.write_waiting().await;
                let _ = tokio::time::timeout(LOOK_EVERY, running.wake.notified()).await;
            }
        });
        writer
    }

    /// Asks the writer to look for proposals to write. A wake while it is busy is remembered,
    /// so a proposal opened mid-write is not missed.
    pub fn wake(&self) {
        self.wake.notify_one();
    }

    /// Whether Claude is writing a proposal now, for the backup to wait until it is done.
    pub fn is_writing(&self) -> bool {
        self.writing.load(Ordering::SeqCst)
    }

    /// Stops writing the proposal under way when `cancelled` names it.
    pub fn stop(&self, cancelled: &[String]) {
        self.underway.stop(cancelled);
    }

    // Writes the waiting proposals, oldest first, until none is left. A proposal that cannot be
    // written is failed with the reason, on the API, for the user to retry or decline, so it is
    // not tried again and again; one cancelled is let go. Stops early if the API cannot be
    // reached, until the next look.
    async fn write_waiting(&self) {
        loop {
            // Marked writing before looking whether it may: the backup holds the device, then
            // waits while one is being written, so whichever comes second sees the other (both
            // in one order: `SeqCst`), and none slips in between.
            self.writing.store(true, Ordering::SeqCst);
            let leased = match (self.presence.active(), self.account.remote()) {
                (true, Ok(remote)) => match remote.lease_proposal().await {
                    Ok(Some(leased)) => Some((remote, leased)),
                    _ => None,
                },
                _ => None,
            };
            let Some((remote, leased)) = leased else {
                self.writing.store(false, Ordering::SeqCst);
                return;
            };
            let write = engagement::write(&remote, &self.knowledge, &self.skills, &leased);
            let written = self.underway.run(&leased.proposal.id, write).await;
            self.writing.store(false, Ordering::SeqCst);
            (self.changed)();
            if matches!(written, Some(Err(_))) {
                return;
            }
        }
    }
}

/// The proposal being written, if any, and what stops it: a signal of its own, so a stop that
/// comes as one ends never stops the next.
#[derive(Default)]
struct Underway {
    writing: Mutex<Option<Stoppable>>,
}

/// A proposal being written, by id, and the signal that stops it.
struct Stoppable {
    id: String,
    stop: Arc<Notify>,
}

impl Underway {
    /// Runs `write`, the writing of proposal `id`, until it ends (`Some` of what it returned) or
    /// [`Self::stop`] names `id` (`None`). Stopping drops `write`, which kills Claude
    /// (agent.rs, `kill_on_drop`).
    async fn run<T>(&self, id: &str, write: impl Future<Output = T>) -> Option<T> {
        let stop = Arc::new(Notify::new());
        *self.lock() = Some(Stoppable {
            id: id.to_string(),
            stop: stop.clone(),
        });
        let written = tokio::select! {
            written = write => Some(written),
            () = stop.notified() => None,
        };
        *self.lock() = None;
        written
    }

    /// Stops the proposal being written when `cancelled` names it; nothing otherwise.
    fn stop(&self, cancelled: &[String]) {
        if let Some(writing) = self.lock().as_ref()
            && cancelled.contains(&writing.id)
        {
            writing.stop.notify_one();
        }
    }

    /// The proposal being written, its lock taken back from a panic that poisoned it: a value
    /// replaced whole, never left half-changed.
    fn lock(&self) -> MutexGuard<'_, Option<Stoppable>> {
        self.writing
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

#[cfg(test)]
mod tests {
    use std::future::pending;

    use super::*;

    #[tokio::test]
    async fn stops_only_the_proposal_cancelled() {
        let underway = Underway::default();

        // Written to the end when nothing stops it.
        assert_eq!(underway.run("p1", async { 1 }).await, Some(1));

        // Another proposal's cancel leaves it; its own stops it, however long it would take.
        let stopped = async {
            tokio::task::yield_now().await;
            underway.stop(&["p9".to_string()]);
            underway.stop(&["p2".to_string(), "p3".to_string()]);
        };
        let (written, ()) = tokio::join!(underway.run("p2", pending::<i32>()), stopped);
        assert_eq!(written, None);

        // A stop between proposals stops neither the last nor the next.
        underway.stop(&["p2".to_string()]);
        assert_eq!(underway.run("p3", async { 3 }).await, Some(3));
    }
}
