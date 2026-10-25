//! The installed app updating itself to each GitHub release, in the background, through Tauri's
//! updater plugin.
//!
//! Each release uploads its update files and a small manifest, `update.json`, to R2
//! (scripts/release.sh); the endpoint and the public key that every update must be
//! signed with are in tauri.conf.json (`plugins.updater`). The app checks the manifest at launch
//! and every hour. A newer release is downloaded at once and its signature checked, then
//! installed at the first quiet moment, and the app restarts into it, the user's data untouched
//! (it lives outside the app). Nobody has to click anything.
//!
//! A quiet moment is one where a restart cuts nothing short and nobody is using the window: no
//! run collecting, no chat being answered, no comment being sent (`AppState::is_quiet`), and the
//! window not focused. It is looked for every minute. Until then the window's top bar offers
//! the update, to restart into it now; so do Settings and Claude, through MCP.
//!
//! Only the installed app updates itself ([`crate::channel::Channel::updates_itself`]); the dev
//! build and the tests are [`Updates::off`].
//!
//! ```text
//!   unknown ──check──> current
//!      │                  │ (a release comes out)
//!      └────check────> downloading ──> ready ──(quiet, or "Restart to update")──> installing
//!                          │             ↑                                            │
//!                          │             └────────────(install failed)────────────────┘
//!                          └──(download failed)──> unknown, tried again at the next check
//! ```

use std::ffi::OsString;
use std::fmt;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use schemars::JsonSchema;
use serde::Serialize;
use tauri::{AppHandle, Manager};
use tauri_plugin_updater::UpdaterExt;
use tauri_plugin_window_state::AppHandleExt;

use xsocial_core::changes::Topic;

use crate::channel;
use crate::logs::{self, Level};
use crate::state::Notify;

/// How often the running app looks for a new release, besides at launch.
const CHECK_EVERY: Duration = Duration::from_secs(60 * 60);

/// How often a downloaded update looks for a quiet moment to install itself.
const QUIET_EVERY: Duration = Duration::from_secs(60);

/// The argument that starts the app without its window (src/lib.rs), given to the app restarted
/// by an update the user did not ask for while its window was closed.
const HIDDEN: &str = crate::HIDDEN;

/// Where updating stands, as the window and `get_status` show it:
/// `{ "state": "ready", "version": "1.2.0" }`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(tag = "state", rename_all = "kebab-case")]
pub enum Update {
    /// This copy does not update itself: the dev build.
    Off,
    /// Not known yet: not checked since the app started, or the last check failed (offline).
    Unknown,
    /// This copy is the latest release.
    Current,
    /// A newer release is out, being downloaded in the background.
    Downloading { version: String },
    /// Downloaded and its signature checked: it installs itself at the next quiet moment, or now
    /// when the user asks.
    Ready { version: String },
    /// Being installed; the app restarts when it is done.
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

/// Whether the app could restart now without cutting anything short (`AppState::is_quiet`).
pub type Quiet = Box<dyn Fn() -> bool + Send + Sync>;

/// A release downloaded and checked, waiting to be installed.
struct Pending {
    update: tauri_plugin_updater::Update,
    bytes: Vec<u8>,
}

/// The updater of the running app, and where updating stands.
pub struct Updates {
    /// The app, to reach the updater plugin and the window; `None` in a copy that does not update
    /// itself.
    app: Option<AppHandle>,
    state: Mutex<Update>,
    /// The release downloaded, once it is.
    pending: Mutex<Option<Pending>>,
    /// Held while checking and downloading, so the hourly check and one from Settings do not
    /// download the same release twice.
    checking: tokio::sync::Mutex<()>,
    /// Whether the rest of the app is quiet; given once the app's state exists
    /// ([`Self::wait_for`]). Until then an update never installs itself.
    quiet: OnceLock<Quiet>,
    /// The arguments to restart with, once an update is installed and the app asked to exit;
    /// read on the main thread when it does ([`Self::restart_if_installed`]).
    restart: OnceLock<Vec<OsString>>,
    /// Tells the window to fetch again when the state changes on its own (a background check).
    changed: Notify,
}

impl Updates {
    /// Updates that never happen: the dev build's, and the tests'.
    pub fn off() -> Self {
        Self {
            app: None,
            state: Mutex::new(Update::Off),
            pending: Mutex::new(None),
            checking: tokio::sync::Mutex::new(()),
            quiet: OnceLock::new(),
            restart: OnceLock::new(),
            changed: Arc::new(|_| {}),
        }
    }

    /// The updater of the installed app, which checks (and downloads) at launch and every
    /// [`CHECK_EVERY`] after, and every [`QUIET_EVERY`] in between installs a downloaded release
    /// if the app is quiet; off in a copy that does not update itself.
    pub fn start(app: AppHandle, changed: Notify) -> Arc<Self> {
        if !channel::CURRENT.updates_itself() {
            return Arc::new(Self::off());
        }
        let updates = Arc::new(Self {
            app: Some(app),
            state: Mutex::new(Update::Unknown),
            pending: Mutex::new(None),
            checking: tokio::sync::Mutex::new(()),
            quiet: OnceLock::new(),
            restart: OnceLock::new(),
            changed,
        });
        let running = updates.clone();
        tauri::async_runtime::spawn(async move {
            let rounds = CHECK_EVERY.as_secs() / QUIET_EVERY.as_secs();
            loop {
                // A failed check (offline at login) leaves the state unknown until the next.
                let _ = running.check().await;
                for _ in 0..rounds {
                    tokio::time::sleep(QUIET_EVERY).await;
                    running.install_if_quiet();
                }
            }
        });
        updates
    }

    /// Gives the updater the question it asks before installing on its own: whether the rest of
    /// the app is quiet. Asked once the app's state exists, which holds the updater; set once,
    /// a second call is ignored.
    pub fn wait_for(&self, quiet: Quiet) {
        let _ = self.quiet.set(quiet);
    }

    /// Where updating stands now, without checking.
    pub fn state(&self) -> Update {
        self.lock().clone()
    }

    /// Asks the release manifest whether a newer version is out, and if so downloads it and
    /// checks its signature, so it is ready to install. A release being downloaded, ready or
    /// being installed stays so. A failed check or download leaves the state unknown.
    pub async fn check(&self) -> Result<Update, Error> {
        let Some(app) = &self.app else {
            return Ok(Update::Off);
        };
        let _checking = self.checking.lock().await;
        if let Update::Downloading { .. } | Update::Ready { .. } | Update::Installing { .. } =
            self.state()
        {
            return Ok(self.state());
        }
        let found = match updater(app)?.check().await {
            Ok(found) => found,
            Err(error) => {
                failed("the check", &error);
                self.set(Update::Unknown);
                return Err(error.into());
            }
        };
        let Some(update) = found else {
            self.set(Update::Current);
            return Ok(Update::Current);
        };
        let version = update.version.clone();
        self.set(Update::Downloading {
            version: version.clone(),
        });
        match update.download(|_, _| {}, || {}).await {
            Ok(bytes) => {
                *self.pending() = Some(Pending { update, bytes });
                self.set(Update::Ready { version });
                Ok(self.state())
            }
            Err(error) => {
                failed("the download", &error);
                self.set(Update::Unknown);
                Err(error.into())
            }
        }
    }

    /// Installs the newer release now and restarts the app into it, the window open: "Restart to
    /// update" in the top bar, Settings, or Claude. Downloads it first when it is not ready yet.
    /// On success the app exits and restarts into the new version right after this returns (on
    /// Windows, the installer closes it and opens it again before it returns). On failure the
    /// update stays ready, to try again.
    pub async fn install(&self) -> Result<(), Error> {
        if self.app.is_none() {
            return Err(Error::Off);
        }
        if let Update::Installing { .. } = self.state() {
            return Err(Error::Installing);
        }
        if !matches!(self.state(), Update::Ready { .. }) {
            self.check().await?;
        }
        if !matches!(self.state(), Update::Ready { .. }) {
            return Err(Error::UpToDate);
        }
        self.install_pending(false)
    }

    // Installs the downloaded release if the app is quiet and the user is not in its window, and
    // restarts into it, the window as it was: hidden when it was closed. Nothing happens
    // otherwise, or when nothing is ready.
    fn install_if_quiet(&self) {
        let (Some(app), Some(quiet)) = (&self.app, self.quiet.get()) else {
            return;
        };
        if !matches!(self.state(), Update::Ready { .. }) || !quiet() {
            return;
        }
        let window = app.get_webview_window("main");
        let focused = window
            .as_ref()
            .is_some_and(|window| window.is_focused().unwrap_or(true));
        if focused {
            return;
        }
        let visible = window
            .as_ref()
            .is_some_and(|window| window.is_visible().unwrap_or(true));
        // A failure leaves it ready, for the next quiet moment or the user's click.
        let _ = self.install_pending(!visible);
    }

    // Installs the release downloaded and restarts into it, `hidden` without the window. On
    // success the app is on its way out (see [`Self::exit_to_restart`]). On failure the release
    // stays ready.
    fn install_pending(&self, hidden: bool) -> Result<(), Error> {
        let Some(app) = &self.app else {
            return Err(Error::Off);
        };
        let Some(pending) = self.pending().take() else {
            return Err(Error::UpToDate);
        };
        let version = pending.update.version.clone();
        self.set(Update::Installing {
            version: version.clone(),
        });
        if let Err(error) = pending.update.install(&pending.bytes) {
            *self.pending() = Some(pending);
            self.set(Update::Ready { version });
            return Err(error.into());
        }
        self.exit_to_restart(app, hidden);
        Ok(())
    }

    // Asks the app to exit, to restart into the version just installed once it has
    // ([`Self::restart_if_installed`]), `hidden` without its window. Not a restart on the spot:
    // this runs on a background thread, and a process ended there, while the main thread still
    // runs the window, is ended under macOS's feet, which then says the app "quit unexpectedly".
    // Exiting through the event loop shuts everything down in order first, the window's place
    // saved (window-state plugin) and the tray icon removed.
    fn exit_to_restart(&self, app: &AppHandle, hidden: bool) {
        // Set once: a second install cannot happen, the first being on its way out.
        let _ = self.restart.set(launch_args(app.env().args_os, hidden));
        app.exit(0);
    }

    /// Restarts the app into the version just installed, when it exits after one: called on the
    /// main thread from `RunEvent::Exit` (src/lib.rs), once everything is shut down. Does nothing
    /// for any other exit (Quit in the tray menu). Restarts as Tauri's own restart does: the same
    /// executable, or on macOS the same app through LaunchServices, with the arguments this copy
    /// was started with, plus `--hidden` when the update came while the window was closed.
    pub fn restart_if_installed(&self, app: &AppHandle) {
        let Some(args) = self.restart.get() else {
            return;
        };
        // A copy of this process's environment, changed in place: `Env` cannot be built anew.
        let mut env = app.env();
        env.args_os = args.clone();
        tauri::process::restart(&env)
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Update> {
        self.state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn pending(&self) -> std::sync::MutexGuard<'_, Option<Pending>> {
        self.pending
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    // Records the state, telling the window and the log when it changed:
    // {"event":"update","message":"ready","context":{"state":"ready","version":"2.3.0"}}.
    fn set(&self, state: Update) {
        let context = serde_json::to_value(&state).unwrap_or_default();
        let changed = {
            let mut current = self.lock();
            let changed = *current != state;
            *current = state;
            changed
        };
        if changed {
            let named = context["state"].as_str().unwrap_or("unknown").to_string();
            logs::record(Level::Info, "update", &named, context);
            (self.changed)(&[Topic::Update]);
        }
    }
}

// Records in the log that `step` of an update failed, and why: "the check: error sending
// request …", which the state, back to unknown, doesn't say.
fn failed(step: &str, error: &tauri_plugin_updater::Error) {
    let message = format!("{step}: {}", logs::cause(error));
    logs::record(
        Level::Warn,
        "update-failed",
        &message,
        serde_json::json!({}),
    );
}

// The updater plugin, told how to leave on Windows. There, installing runs the installer and
// ends the process at once from the plugin (`std::process::exit`), skipping the event loop's
// orderly exit ([`Updates::exit_to_restart`]); so first the window's place is saved, as the
// window-state plugin would on a normal exit, and the tray icon and windows are released, as
// Tauri's exit would. Unused on macOS, where installing returns and the app exits on its own.
fn updater(app: &AppHandle) -> tauri_plugin_updater::Result<tauri_plugin_updater::Updater> {
    let leaving = app.clone();
    app.updater_builder()
        .on_before_exit(move || {
            let _ = leaving.save_window_state(crate::WINDOW_STATE);
            leaving.cleanup_before_exit();
        })
        .build()
}

/// The arguments to start the updated app with: the ones this copy was started with, plus
/// [`HIDDEN`] when it should come back without its window (so an app updated while its window was
/// closed comes back to the menu bar only) and does not have it already. On Windows the installer
/// closes the app and opens it again itself, with the arguments it was started with.
///
/// | started with            | hidden | restarted with          |
/// | ----------------------- | ------ | ----------------------- |
/// | `xsocial`               | false  | `xsocial`               |
/// | `xsocial`               | true   | `xsocial --hidden`      |
/// | `xsocial --hidden`      | true   | `xsocial --hidden`      |
fn launch_args(mut args: Vec<OsString>, hidden: bool) -> Vec<OsString> {
    if hidden && !args.iter().any(|arg| arg == HIDDEN) {
        args.push(HIDDEN.into());
    }
    args
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn says_each_state_in_kebab_case_with_its_version() {
        let ready = Update::Ready {
            version: "1.2.0".to_string(),
        };

        assert_eq!(
            serde_json::to_value(ready).unwrap(),
            serde_json::json!({ "state": "ready", "version": "1.2.0" })
        );
        assert_eq!(
            serde_json::to_value(Update::Off).unwrap(),
            serde_json::json!({ "state": "off" })
        );
    }

    #[test]
    fn restarts_hidden_only_when_asked_and_once() {
        let args = |list: &[&str]| -> Vec<std::ffi::OsString> {
            list.iter().map(|arg| arg.into()).collect()
        };

        assert_eq!(launch_args(args(&["xsocial"]), false), args(&["xsocial"]));
        assert_eq!(
            launch_args(args(&["xsocial"]), true),
            args(&["xsocial", "--hidden"])
        );
        assert_eq!(
            launch_args(args(&["xsocial", "--hidden"]), true),
            args(&["xsocial", "--hidden"])
        );
    }

    #[tokio::test]
    async fn never_checks_or_installs_when_off() {
        let updates = Updates::off();
        updates.wait_for(Box::new(|| true));

        assert_eq!(updates.check().await.unwrap(), Update::Off);
        assert!(matches!(updates.install().await, Err(Error::Off)));
        updates.install_if_quiet();
        assert_eq!(updates.state(), Update::Off);
    }
}
