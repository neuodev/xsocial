//! Writes the waiting proposals in the background, one at a time, for as long as the app runs.
//! A monitor run opens a proposal for each new post and comment (models::proposals::
//! open_for_scrape) and wakes the writer, which asks Claude for each in turn
//! (src/engagement.rs).
//!
//! One at a time, because each runs Claude Code on the user's own plan: a run that found twenty
//! posts should not start twenty Claude sessions at once. Proposals left being written when the
//! app quit are simply written at the next launch.
//!
//! Nothing is written while no one is signed in, or while the device is held as its data moves
//! to the cloud (backup.rs): what waits is written once it may be, which wakes the writer
//! (state.rs). A proposal being written when the device is held is finished first, and the
//! backup waits for it ([`Writer::is_writing`]).

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use tokio::sync::Notify;

use crate::account::Presence;
use crate::db::Database;
use crate::engagement;
use crate::knowledge::Knowledge;
use crate::models::proposals::Status;

pub struct Writer {
    db: Arc<Database>,
    /// What the user keeps about themselves, which every proposal is written with.
    knowledge: Arc<Knowledge>,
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
        db: Arc<Database>,
        knowledge: Arc<Knowledge>,
        presence: Presence,
        changed: impl Fn() + Send + Sync + 'static,
    ) -> Arc<Self> {
        let writer = Arc::new(Self {
            db,
            knowledge,
            wake: Notify::new(),
            presence,
            writing: AtomicBool::new(false),
            changed: Box::new(changed),
        });
        let running = writer.clone();
        tauri::async_runtime::spawn(async move {
            loop {
                running.write_waiting().await;
                running.wake.notified().await;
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
    // written is marked failed with the reason, for the user to retry or decline, so it is not
    // tried again and again. Stops early if the database fails, until the next wake.
    async fn write_waiting(&self) {
        loop {
            // Marked writing before looking whether it may: the backup holds the device, then
            // waits while one is being written, so whichever comes second sees the other (both
            // in one order: `SeqCst`), and none slips in between.
            self.writing.store(true, Ordering::SeqCst);
            let next = match self.presence.active() {
                true => self.db.proposals().in_status(Status::Writing),
                false => Ok(Vec::new()),
            };
            let Some(next) = next.ok().and_then(|waiting| waiting.into_iter().next()) else {
                self.writing.store(false, Ordering::SeqCst);
                return;
            };
            let written = engagement::write(&self.db, &self.knowledge, &next.id).await;
            self.writing.store(false, Ordering::SeqCst);
            let failure = match written {
                Ok(true) => None,
                Ok(false) => Some("its activity is no longer collected".to_string()),
                Err(error) => Some(error.to_string()),
            };
            // `fail` only touches a proposal still being written, so a proposal the user
            // declined meanwhile stays declined.
            if let Some(reason) = failure
                && self.db.proposals().fail(&next.id, &reason).is_err()
            {
                return;
            }
            (self.changed)();
        }
    }
}
