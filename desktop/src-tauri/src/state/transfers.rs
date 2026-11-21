//! The window's uploads to the library: each under an id, its progress reported as it goes,
//! stoppable, ending in the asset or a failure kind the window words itself ([`UploadFailure`]).
//! A picked file is kept under a token, so its path never reaches the window.
//!
//! ```text
//! choose_files       → [{ token: "7c1e…", name: "launch.mp4", bytes: 50331648 }]
//! add_chosen_file    → upload-progress { upload: "7c1e…", sent: 262144, total: 50331648 } …
//!                    → { outcome: "added", asset } | { outcome: "failed", failure: { reason } }
//! cancel_upload 7c1e → the upload stops, answering { outcome: "failed", reason: "cancelled" }
//! ```

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use serde::Serialize;
use tokio::sync::oneshot;
use xsocial_core::assets::{Asset, MAX_BYTES, Purpose, Source, mime_of};

use super::assets::Pasted;
use super::{AppState, Topic};
use crate::cloud::{OnSent, Refused};
use crate::remote::assets::{FileBytes, NewAsset, NotUploaded};

/// The most often progress is reported: ten times a second.
const REPORT_EVERY: Duration = Duration::from_millis(100);

/// One upload's progress, as `upload-progress` carries it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Sent {
    pub upload: String,
    pub sent: u64,
    pub total: u64,
}

/// Emits `upload-progress` (the command's).
pub type Report = Arc<dyn Fn(Sent) + Send + Sync>;

/// One upload: its id (the window's, or a picked file's token), its purpose, and its reporter.
pub struct Upload {
    pub id: String,
    pub purpose: Purpose,
    pub report: Report,
}

/// What came of an upload.
#[derive(Debug, Serialize)]
#[serde(tag = "outcome", rename_all = "kebab-case")]
pub enum Uploaded {
    Added { asset: Box<Asset> },
    Failed { failure: UploadFailure },
}

/// Why an upload failed, for the window to word.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "reason", rename_all = "kebab-case")]
pub enum UploadFailure {
    /// Over 1 GB; never sent.
    TooLarge,
    /// Moved, deleted, or not readable.
    Unreadable,
    /// No connection, or no answer in time.
    Unreachable,
    /// A 5xx.
    ServerFailed,
    /// Refused by the API, in its own words.
    Refused {
        message: String,
    },
    SignedOut,
    Cancelled,
}

impl From<&Refused> for UploadFailure {
    fn from(refused: &Refused) -> Self {
        match refused {
            Refused::SignedOut(_) => UploadFailure::SignedOut,
            Refused::Unreachable(_) => UploadFailure::Unreachable,
            Refused::Unavailable(_) => UploadFailure::ServerFailed,
            Refused::Said(message) | Refused::NotFound(message) | Refused::Conflict(message) => {
                UploadFailure::Refused {
                    message: message.clone(),
                }
            }
        }
    }
}

impl Uploaded {
    fn failed(failure: UploadFailure) -> Self {
        Uploaded::Failed { failure }
    }
}

/// Paces progress reports: the first piece, the last, and one per [`REPORT_EVERY`] between.
#[derive(Debug, Default)]
pub struct Pace {
    last: Option<Instant>,
}

impl Pace {
    /// Whether `sent` of `total` is worth reporting at `now`: 30 ms after the last, no; 100 ms
    /// after, or the last piece, yes.
    pub fn due(&mut self, now: Instant, sent: u64, total: u64) -> bool {
        let finished = sent >= total;
        let waited = self
            .last
            .is_none_or(|last| now.duration_since(last) >= REPORT_EVERY);
        let due = finished || waited;
        if due {
            self.last = Some(now);
        }
        due
    }
}

/// The uploads under way and the files picked for them.
#[derive(Default)]
pub struct Uploads {
    tracked: Mutex<Tracked>,
    /// Picked files by token, until added or dropped.
    chosen: Mutex<HashMap<String, PathBuf>>,
}

/// Stopping, under one lock so a stop and a start never miss each other.
#[derive(Default)]
struct Tracked {
    /// Each upload under way, by id; sending on it stops the upload.
    stoppers: HashMap<String, oneshot::Sender<()>>,
    /// Dropped files stopped before their bytes reached the app; each stops as it starts.
    stopped_early: HashSet<String>,
}

/// One tracked upload; dropping it stops the tracking however the upload ended.
struct Tracking<'a> {
    uploads: &'a Uploads,
    id: String,
    stopped: oneshot::Receiver<()>,
}

impl Tracking<'_> {
    fn was_stopped(&mut self) -> bool {
        self.stopped.try_recv().is_ok()
    }
}

impl Drop for Tracking<'_> {
    fn drop(&mut self) {
        locked(&self.uploads.tracked).stoppers.remove(&self.id);
    }
}

impl Uploads {
    /// Keeps a picked file; the token the window uploads it by.
    pub fn choose(&self, path: PathBuf) -> String {
        let token = uuid::Uuid::new_v4().to_string();
        locked(&self.chosen).insert(token.clone(), path);
        token
    }

    /// A picked file, kept after a failed upload for a retry.
    fn chosen(&self, token: &str) -> Option<PathBuf> {
        locked(&self.chosen).get(token).cloned()
    }

    fn forget_chosen(&self, token: &str) -> bool {
        locked(&self.chosen).remove(token).is_some()
    }

    /// Tracks the upload `id`, already stopped if it was cancelled before it began.
    fn start(&self, id: &str) -> Tracking<'_> {
        let (stopper, stopped) = oneshot::channel();
        let mut tracked = locked(&self.tracked);
        if tracked.stopped_early.remove(id) {
            let _ = stopper.send(());
        } else {
            tracked.stoppers.insert(id.to_string(), stopper);
        }
        Tracking {
            uploads: self,
            id: id.to_string(),
            stopped,
        }
    }

    /// Stops the upload `id` if under way. Else forgets a picked file, or remembers a dropped one
    /// to stop as it starts. Whether one was under way or picked.
    pub fn cancel(&self, id: &str) -> bool {
        let dropped = self.forget_chosen(id);
        let mut tracked = locked(&self.tracked);
        if let Some(stopper) = tracked.stoppers.remove(id) {
            let _ = stopper.send(());
            return true;
        }
        if !dropped {
            tracked.stopped_early.insert(id.to_string());
        }
        dropped
    }
}

/// Recovers a poisoned lock: these maps are only inserted into and removed from, so stay whole.
fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl AppState {
    /// Uploads the picked file whose token is `upload.id`.
    pub async fn upload_chosen(&self, upload: Upload) -> Uploaded {
        // Tracked first, so a stop while the file is read isn't missed.
        let mut tracking = self.transfers.start(&upload.id);
        let path = self.transfers.chosen(&upload.id);
        if tracking.was_stopped() {
            return Uploaded::failed(UploadFailure::Cancelled);
        }
        let Some(path) = path else {
            return Uploaded::failed(UploadFailure::Unreadable);
        };
        // Its size first, so an oversized file is never read.
        let size = match tokio::fs::metadata(&path).await {
            Ok(metadata) => metadata.len(),
            Err(_) => return Uploaded::failed(UploadFailure::Unreadable),
        };
        if size > MAX_BYTES {
            return Uploaded::failed(UploadFailure::TooLarge);
        }
        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        // Read as it is sent, a part at a time past 100 MB, never whole into memory.
        let asset = NewAsset {
            mime: mime_of(&name).to_string(),
            name,
            purpose: upload.purpose,
            source: Source::Upload,
            source_url: None,
            bytes: FileBytes::Disk { path, size },
        };
        let token = upload.id.clone();
        let uploaded = self.upload_asset(asset, upload, tracking).await;
        // Kept after a failure, for a retry.
        if matches!(uploaded, Uploaded::Added { .. }) {
            self.transfers.forget_chosen(&token);
        }
        uploaded
    }

    /// Uploads a file the window sent as bytes (dropped or pasted).
    pub async fn upload_pasted(&self, pasted: Pasted, upload: Upload) -> Uploaded {
        let tracking = self.transfers.start(&upload.id);
        if pasted.bytes.len() as u64 > MAX_BYTES {
            return Uploaded::failed(UploadFailure::TooLarge);
        }
        let asset = NewAsset {
            name: pasted.name,
            mime: pasted.mime,
            purpose: upload.purpose,
            source: Source::Upload,
            source_url: None,
            bytes: FileBytes::Held(pasted.bytes),
        };
        self.upload_asset(asset, upload, tracking).await
    }

    pub fn cancel_upload(&self, id: &str) -> bool {
        self.transfers.cancel(id)
    }

    pub fn choose_upload(&self, path: PathBuf) -> String {
        self.transfers.choose(path)
    }

    /// Sends `asset` to the library until it is added, refused, or stopped.
    async fn upload_asset(
        &self,
        asset: NewAsset,
        upload: Upload,
        mut tracking: Tracking<'_>,
    ) -> Uploaded {
        if tracking.was_stopped() {
            return Uploaded::failed(UploadFailure::Cancelled);
        }
        // No session or no org: the account's error says which.
        let remote = match self.account.remote() {
            Ok(remote) => remote,
            Err(error) => return Uploaded::failed(UploadFailure::Refused { message: error.0 }),
        };
        // Told of the whole file, a part after another past 100 MB, so the bar fills once.
        let on_sent = progress_of(&upload, asset.bytes.size());
        // A stop drops the request, closing its connection.
        tokio::select! {
            added = remote.upload_asset(asset, on_sent) => match added {
                Ok(asset) => {
                    (self.notify)(&[Topic::Assets]);
                    Uploaded::Added { asset: Box::new(asset) }
                }
                Err(NotUploaded::Refused(refused)) => {
                    Uploaded::failed(UploadFailure::from(&refused))
                }
                Err(NotUploaded::Unreadable(_)) => Uploaded::failed(UploadFailure::Unreadable),
            },
            _ = &mut tracking.stopped => Uploaded::failed(UploadFailure::Cancelled),
        }
    }
}

/// Reports `upload`'s progress, paced.
fn progress_of(upload: &Upload, total: u64) -> OnSent {
    let id = upload.id.clone();
    let report = Arc::clone(&upload.report);
    let mut pace = Pace::default();
    Box::new(move |sent| {
        if pace.due(Instant::now(), sent, total) {
            report(Sent {
                upload: id.clone(),
                sent,
                total,
            });
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tells_the_first_piece_the_last_and_one_each_tenth_of_a_second_between() {
        let start = Instant::now();
        let mut pace = Pace::default();
        assert!(pace.due(start, 1, 100), "the first piece");
        assert!(!pace.due(start + Duration::from_millis(30), 2, 100));
        assert!(pace.due(start + Duration::from_millis(100), 60, 100));
        assert!(
            pace.due(start + Duration::from_millis(110), 100, 100),
            "the last piece"
        );
    }

    #[test]
    fn says_what_an_api_refusal_means_for_an_upload() {
        let refusal = |refused: Refused| UploadFailure::from(&refused);
        assert_eq!(
            refusal(Refused::SignedOut("".into())),
            UploadFailure::SignedOut
        );
        assert_eq!(
            refusal(Refused::Unreachable("".into())),
            UploadFailure::Unreachable
        );
        assert_eq!(
            refusal(Refused::Unavailable("".into())),
            UploadFailure::ServerFailed
        );
        assert_eq!(
            refusal(Refused::Said("A file is at most 100 MB.".into())),
            UploadFailure::Refused {
                message: "A file is at most 100 MB.".into()
            }
        );
    }

    #[test]
    fn keeps_a_picked_file_for_a_retry_until_added_or_cancelled() {
        let uploads = Uploads::default();
        let token = uploads.choose(PathBuf::from("/tmp/launch.mp4"));
        let path = Some(PathBuf::from("/tmp/launch.mp4"));
        assert_eq!(uploads.chosen(&token), path);
        assert_eq!(uploads.chosen(&token), path, "still there to try again");
        assert!(uploads.forget_chosen(&token), "added");
        assert_eq!(uploads.chosen(&token), None);
        let dropped = uploads.choose(PathBuf::from("/tmp/team.png"));
        assert!(uploads.cancel(&dropped));
        assert_eq!(uploads.chosen(&dropped), None);
        assert!(
            locked(&uploads.tracked).stopped_early.is_empty(),
            "a picked file forgotten needs no stop remembered"
        );
    }

    #[tokio::test]
    async fn stops_an_upload_under_way() {
        let uploads = Uploads::default();
        let mut tracking = uploads.start("u1");
        assert!(uploads.cancel("u1"));
        assert!(
            (&mut tracking.stopped).await.is_ok(),
            "the upload hears it was stopped"
        );
    }

    #[test]
    fn stops_an_upload_stopped_before_it_began_the_moment_it_starts() {
        let uploads = Uploads::default();
        assert!(!uploads.cancel("u2"), "nothing under way yet");
        let mut tracking = uploads.start("u2");
        assert!(tracking.was_stopped());
    }

    #[test]
    fn stops_tracking_an_upload_once_it_ends() {
        let uploads = Uploads::default();
        drop(uploads.start("u3"));
        assert!(locked(&uploads.tracked).stoppers.is_empty());
    }
}
