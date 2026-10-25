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

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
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

    // Writes the waiting proposals, oldest first, until none is left. A proposal that cannot be
    // written is failed with the reason, on the API, for the user to retry or decline, so it is
    // not tried again and again. Stops early if the API cannot be reached, until the next look.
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
            let written = engagement::write(&remote, &self.knowledge, &self.skills, &leased).await;
            self.writing.store(false, Ordering::SeqCst);
            (self.changed)();
            if written.is_err() {
                return;
            }
        }
    }
}
