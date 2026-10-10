//! The installed app updating itself to each GitHub release, through Tauri's updater plugin.
//!
//! Each release uploads its update files and a small manifest, `update.json`, to R2
//! (.github/workflows/release.yml); the endpoint and the public key that every update must be
//! signed with are in tauri.conf.json (`plugins.updater`). The app checks the manifest at launch
//! and every six hours, and Settings (or Claude, through MCP) checks again on demand. An update
//! newer than this copy shows in Settings; installing it downloads it, checks its signature,
//! replaces the app and restarts it, the user's data untouched (it lives outside the app).
//!
//! Only the installed app updates itself ([`crate::channel::Channel::updates_itself`]); the dev
//! build and the tests are [`Updates::off`].
//!
//! ```text
//!   unknown ──check──> current
//!      │                  │ (a release comes out)
//!      └────check────> available ──install──> installing ──> the app restarts, updated
//!                          ↑                      │
//!                          └──(install failed)────┘
//! ```

use std::fmt;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use schemars::JsonSchema;
use serde::Serialize;
use tauri::AppHandle;
use tauri_plugin_updater::UpdaterExt;

use crate::channel;
use crate::state::Notify;

/// How often the running app looks for a new release, besides at launch.
const EVERY: Duration = Duration::from_secs(6 * 60 * 60);

/// Where updating stands, as Settings and `get_status` show it:
/// `{ "state": "available", "version": "1.2.0" }`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(tag = "state", rename_all = "kebab-case")]
pub enum Update {
    /// This copy does not update itself: the dev build.
    Off,
    /// Not known yet: not checked since the app started, or the last check failed (offline).
    Unknown,
    /// This copy is the latest release.
    Current,
    /// A newer release is out, waiting for the user to install it.
    Available { version: String },
    /// Being downloaded and installed; the app restarts when it is done.
    Installing { version: String },
}

/// Why checking or installing did not happen.
#[derive(Debug)]
pub enum Error {
    /// This copy does not update itself (the dev build).
    Off,
    /// There is nothing newer to install.
    UpToDate,
    /// An update is being installed already.
    Installing,
    /// The updater failed: offline, the manifest unreadable, or a signature that does not match.
    Updater(tauri_plugin_updater::Error),
}

impl fmt::Display for Error {
    // Shown to the user as a toast, and to Claude as the tool's error.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Off => write!(f, "this development copy does not update itself"),
            Self::UpToDate => write!(f, "Xsocial is up to date"),
            Self::Installing => write!(f, "the update is being installed already"),
            Self::Updater(error) => write!(f, "could not update Xsocial: {error}"),
        }
    }
}

impl From<tauri_plugin_updater::Error> for Error {
    fn from(error: tauri_plugin_updater::Error) -> Self {
        Self::Updater(error)
    }
}

/// The updater of the running app, and where updating stands.
pub struct Updates {
    /// The app, to reach the updater plugin; `None` in a copy that does not update itself.
    app: Option<AppHandle>,
    state: Mutex<Update>,
    /// Tells the window to fetch again when the state changes on its own (a background check).
    changed: Notify,
}

impl Updates {
    /// Updates that never happen: the dev build's, and the tests'.
    pub fn off() -> Self {
        Self {
            app: None,
            state: Mutex::new(Update::Off),
            changed: Arc::new(|| {}),
        }
    }

    /// The updater of the installed app, which checks at launch and every [`EVERY`] after; off
    /// in a copy that does not update itself.
    pub fn start(app: AppHandle, changed: Notify) -> Arc<Self> {
        if !channel::CURRENT.updates_itself() {
            return Arc::new(Self::off());
        }
        let updates = Arc::new(Self {
            app: Some(app),
            state: Mutex::new(Update::Unknown),
            changed,
        });
        let checking = updates.clone();
        tauri::async_runtime::spawn(async move {
            loop {
                // A failed check (offline at login) leaves the state unknown until the next.
                let _ = checking.check().await;
                tokio::time::sleep(EVERY).await;
            }
        });
        updates
    }

    /// Where updating stands now, without checking.
    pub fn state(&self) -> Update {
        self.lock().clone()
    }

    /// Asks the release manifest whether a newer version is out, and records the answer. An
    /// update being installed stays so. A failed check leaves the state unknown.
    pub async fn check(&self) -> Result<Update, Error> {
        let Some(app) = &self.app else {
            return Ok(Update::Off);
        };
        if let Update::Installing { .. } = self.state() {
            return Ok(self.state());
        }
        let found = match app.updater()?.check().await {
            Ok(found) => found,
            Err(error) => {
                self.set(Update::Unknown);
                return Err(error.into());
            }
        };
        let state = checked(found.map(|update| update.version));
        self.set(state.clone());
        Ok(state)
    }

    /// Downloads the newer version, checks its signature, installs it and restarts the app. On
    /// success it does not return: the app restarts (on Windows, the installer closes it and
    /// opens it again). On failure the update stays available, to try again.
    pub async fn install(&self) -> Result<(), Error> {
        let Some(app) = &self.app else {
            return Err(Error::Off);
        };
        if let Update::Installing { .. } = self.state() {
            return Err(Error::Installing);
        }
        // Checked again rather than trusting the last answer: a newer release may be out since.
        let Some(update) = app.updater()?.check().await? else {
            self.set(Update::Current);
            return Err(Error::UpToDate);
        };
        let version = update.version.clone();
        self.set(Update::Installing {
            version: version.clone(),
        });
        if let Err(error) = update.download_and_install(|_, _| {}, || {}).await {
            self.set(Update::Available { version });
            return Err(error.into());
        }
        app.restart()
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Update> {
        self.state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    // Records the state, telling the window when it changed.
    fn set(&self, state: Update) {
        let changed = {
            let mut current = self.lock();
            let changed = *current != state;
            *current = state;
            changed
        };
        if changed {
            (self.changed)();
        }
    }
}

/// The state after a check that found `newer`, the version of a newer release, if any. The
/// plugin only reports a release newer than this copy, so `None` means this is the latest.
///
/// | newer           | state                                  |
/// | --------------- | -------------------------------------- |
/// | `Some("1.2.0")` | `Available { version: "1.2.0" }`       |
/// | `None`          | `Current`                              |
fn checked(newer: Option<String>) -> Update {
    match newer {
        Some(version) => Update::Available { version },
        None => Update::Current,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_check_as_available_or_current() {
        assert_eq!(
            checked(Some("1.2.0".to_string())),
            Update::Available {
                version: "1.2.0".to_string()
            }
        );
        assert_eq!(checked(None), Update::Current);
    }

    #[test]
    fn says_each_state_in_kebab_case_with_its_version() {
        let available = Update::Available {
            version: "1.2.0".to_string(),
        };

        assert_eq!(
            serde_json::to_value(available).unwrap(),
            serde_json::json!({ "state": "available", "version": "1.2.0" })
        );
        assert_eq!(
            serde_json::to_value(Update::Off).unwrap(),
            serde_json::json!({ "state": "off" })
        );
    }

    #[tokio::test]
    async fn never_checks_or_installs_when_off() {
        let updates = Updates::off();

        assert_eq!(updates.check().await.unwrap(), Update::Off);
        assert!(matches!(updates.install().await, Err(Error::Off)));
        assert_eq!(updates.state(), Update::Off);
    }
}
