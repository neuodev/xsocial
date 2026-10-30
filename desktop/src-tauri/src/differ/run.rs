//! Builds the diffs this member started, on this desktop, one at a time, for as long as the app
//! runs (docs/pulls.md, §6.1), as the writer writes proposals (src/writer.rs). It leases the next
//! one waiting (remote/diffs.rs), writes its patches into a working folder, has Claude order its
//! files (build.rs), and answers it; or fails it, saying why. It looks when woken (the API says
//! the diffs changed: one was started) and every few minutes ([`LOOK_EVERY`]).
//!
//! While it builds, it says so every [`HEARTBEAT_MS`] beside the work (`tokio::select!`): the
//! lease is fenced, so the API refuses a desktop that lost it (a member started over, its lease
//! ran out and another took over), and the build stops at once, Claude Code with it (src/agent.rs
//! stops it when dropped), its work dropped.
//!
//! ```text
//!   lease ─> patches ─> ┬─ build (Claude, pass by pass) ─> answer ─> built
//!                       └─ heartbeat every 30 s ─────────> 409 ─> stop, drop it
//! ```
//!
//! Nothing is built while no one is signed in, or while the device is held as its data moves
//! to the cloud (backup.rs): what waits is built once it may be, which wakes the differ.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use tokio::sync::Notify;
use xsocial_core::diffs::{File, Group, HEARTBEAT_MS, Leased};

use super::build::{Claude, Material, build};
use super::progress::{Progress, Tracker};
use super::prompt::patch_file;
use crate::account::{Account, Presence};
use crate::remote::Remote;
use crate::remote::diffs::Answered;

/// How often the differ looks for diffs to build without being woken: a "changed" lost while
/// the socket reconnected is caught within this.
const LOOK_EVERY: Duration = Duration::from_secs(5 * 60);

/// Why a build stopped short of an answer.
#[derive(Debug, PartialEq, Eq)]
enum Stopped {
    /// The lease no longer holds, with the API's word for why: nothing is sent.
    Fenced(String),
    /// It couldn't be built, in words for the member: the diff is failed with them.
    Failed(String),
}

pub struct Differ {
    /// The account whose member's diffs this desktop builds.
    account: Arc<Account>,
    /// Where each diff's patches are written while it builds: `<app data>/diffs/<id>/`.
    folder: PathBuf,
    /// Woken when there may be a diff to build.
    wake: Notify,
    /// Whether someone is signed in, and the device not held; nothing is built otherwise.
    presence: Presence,
    /// Told after each diff is built, failed or dropped, so the window shows it.
    changed: Box<dyn Fn() + Send + Sync>,
    /// Told how far the build under way is as it goes (progress.rs), and none once it ends.
    progress: Box<dyn Fn(Option<Progress>) + Send + Sync>,
}

impl Differ {
    /// Starts the differ on Tauri's async runtime, its working folder `folder`. It builds
    /// whatever is already waiting, then sleeps until woken.
    pub fn start(
        account: Arc<Account>,
        folder: PathBuf,
        presence: Presence,
        changed: impl Fn() + Send + Sync + 'static,
        progress: impl Fn(Option<Progress>) + Send + Sync + 'static,
    ) -> Arc<Self> {
        let differ = Arc::new(Self {
            account,
            folder,
            wake: Notify::new(),
            presence,
            changed: Box::new(changed),
            progress: Box::new(progress),
        });
        let running = differ.clone();
        tauri::async_runtime::spawn(async move {
            loop {
                running.build_waiting().await;
                let _ = tokio::time::timeout(LOOK_EVERY, running.wake.notified()).await;
            }
        });
        differ
    }

    /// Asks the differ to look for diffs to build. A wake while it is busy is remembered, so a
    /// diff started mid-build is not missed.
    pub fn wake(&self) {
        self.wake.notify_one();
    }

    // Builds the waiting diffs, oldest first, until none is left, or the API can't be reached
    // (until the next look).
    async fn build_waiting(&self) {
        loop {
            if !self.presence.active() {
                return;
            }
            let Ok(remote) = self.account.remote() else {
                return;
            };
            let Ok(Some(leased)) = remote.lease_diff(self.account.device()).await else {
                return;
            };
            self.build_one(&remote, &leased).await;
            (self.progress)(None);
            (self.changed)();
        }
    }

    // Builds the leased diff beside its heartbeat, whichever ends first, then answers it, fails
    // it, or drops it when fenced; its working folder removed whatever came of it.
    async fn build_one(&self, remote: &Remote, leased: &Leased) {
        let folder = self.folder.join(&leased.diff.id);
        let built = tokio::select! {
            built = self.order(remote, leased, &folder) => built,
            why = heartbeat(remote, leased) => Err(Stopped::Fenced(why)),
        };
        if let Err(error) = tokio::fs::remove_dir_all(&folder).await
            && error.kind() != std::io::ErrorKind::NotFound
        {
            eprintln!("the diff's working folder couldn't be removed: {error}");
        }
        settle(remote, leased, built).await;
    }

    // The leased diff's groups: its files and repository read, its patches written into
    // `folder`, then ordered by Claude with the member's engine.
    async fn order(
        &self,
        remote: &Remote,
        leased: &Leased,
        folder: &Path,
    ) -> Result<Vec<Group>, Stopped> {
        let failed = |error: crate::state::Error| Stopped::Failed(error.0);
        let diff = &leased.diff;
        let snapshot = remote
            .diff_files(&diff.id)
            .await
            .map_err(failed)?
            .ok_or_else(|| Stopped::Fenced("the diff is gone".to_string()))?;
        let repository = remote
            .repositories()
            .await
            .map_err(failed)?
            .into_iter()
            .find(|repository| repository.id == diff.repository_id)
            .ok_or_else(|| Stopped::Fenced("its repository is gone".to_string()))?;
        let engine = remote.member_settings().await.map_err(failed)?.engine();

        write_patches(folder, &snapshot.files)
            .await
            .map_err(|error| {
                Stopped::Failed(format!("its patches couldn't be written: {error}"))
            })?;
        let material = Material {
            repository: &repository,
            layers: &diff.layers,
            files: &snapshot.files,
        };

        // How far it is, told as it goes: of the patches written, those Claude has read.
        let send = |progress: Progress| (self.progress)(Some(progress));
        let patches = snapshot
            .files
            .iter()
            .filter(|file| file.patch.is_some())
            .count();
        let tracker = Tracker::new(&diff.id, patches, &send);
        let claude = Claude {
            engine,
            folder,
            tracker: &tracker,
        };
        build(&claude, &material, &tracker)
            .await
            .map_err(Stopped::Failed)
    }
}

/// Says this desktop still builds the leased diff every [`HEARTBEAT_MS`], until the API says it
/// no longer does: why. One that can't reach the API tries again at the next beat, its lease
/// running out meanwhile if it never can.
async fn heartbeat(remote: &Remote, leased: &Leased) -> String {
    let every = Duration::from_millis(HEARTBEAT_MS.unsigned_abs());
    loop {
        tokio::time::sleep(every).await;
        if let Ok(Err(why)) = remote.renew_diff(&leased.diff.id, &leased.lease).await {
            return why;
        }
    }
}

/// Sends what came of the build: the groups, as the answer; why it couldn't be, as its failure;
/// nothing when fenced. One the API refuses (it found a problem the differ didn't) fails it with
/// that problem; a write refused as fenced, or not sent at all, is left to the lease running
/// out, after which it is built again. Why it was fenced is logged, for the member to read why
/// a build stopped.
async fn settle(remote: &Remote, leased: &Leased, built: Result<Vec<Group>, Stopped>) {
    let (id, lease) = (&leased.diff.id, &leased.lease);
    let fenced = |why: &str| eprintln!("the diff {id} stopped: {why}");
    let error = match built {
        Ok(groups) => match remote.answer_diff(id, lease, &groups).await {
            Ok(Answered::Refused(problem)) => format!("The API refused its order: {problem}"),
            Ok(Answered::Fenced(why)) => return fenced(&why),
            Ok(Answered::Built) | Err(_) => return,
        },
        Err(Stopped::Failed(error)) => error,
        Err(Stopped::Fenced(why)) => return fenced(&why),
    };
    let _ = remote.fail_diff(id, lease, &error).await;
}

/// Writes each of `files`' patches into `folder`, where the index points Claude to them
/// (prompt.rs, `patch_file`): `<folder>/patches/0007.diff` for the 8th file. A file without a
/// patch has none written.
async fn write_patches(folder: &Path, files: &[File]) -> std::io::Result<()> {
    tokio::fs::create_dir_all(folder.join("patches")).await?;
    for (n, file) in files.iter().enumerate() {
        if let Some(patch) = &file.patch {
            tokio::fs::write(folder.join(patch_file(n)), patch).await?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(path: &str, patch: Option<&str>) -> File {
        File {
            path: path.to_string(),
            status: "modified".to_string(),
            additions: 1,
            deletions: 0,
            patch: patch.map(str::to_string),
            previous: None,
        }
    }

    #[tokio::test]
    async fn writes_each_patch_where_the_index_points() {
        let folder = std::env::temp_dir().join(format!("xsocial-differ-{}", std::process::id()));
        let files = [
            file("a.rs", Some("@@ a")),
            file("logo.png", None),
            file("c.rs", Some("@@ c")),
        ];

        write_patches(&folder, &files).await.unwrap();

        let read = |name: &str| std::fs::read_to_string(folder.join(name)).ok();
        assert_eq!(read("patches/0000.diff").as_deref(), Some("@@ a"));
        assert_eq!(read("patches/0001.diff"), None, "no patch, none written");
        assert_eq!(read("patches/0002.diff").as_deref(), Some("@@ c"));
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
