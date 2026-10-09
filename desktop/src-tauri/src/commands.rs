//! What the window can ask of the app. The window only renders: every read and write goes
//! through one of these, and the app tells it to refresh with the `monitor-changed` event.
//!
//! From TypeScript: `invoke("add_leads", { text })`. Arguments arrive camelCase and are
//! renamed to snake_case by Tauri; results go back as the models' camelCase JSON.
//!
//! Every command is `async`, even with nothing to await: Tauri runs a plain `fn` command on the
//! main thread, where anything slow (a query waiting on the database lock) freezes the window.
//! An `async` one runs on Tauri's worker threads instead.

use std::sync::Arc;

use chrono::Local;
use serde::{Serialize, Serializer};
use tauri::{AppHandle, State};
use tauri_plugin_autostart::ManagerExt;
use tauri_plugin_opener::OpenerExt;

use crate::db::Database;
use crate::models::activities::{FeedPage, FeedQuery};
use crate::models::leads::Lead;
use crate::models::runs::Run;
use crate::models::scrapes::Scrape;
use crate::monitor::{Monitor, NotStarted};
use crate::schedule;

/// What every command can reach.
pub struct AppState {
    pub db: Arc<Database>,
    pub monitor: Arc<Monitor>,
}

/// A command's failure, sent to the window as its message.
#[derive(Debug)]
pub struct Error(String);

impl Serialize for Error {
    fn serialize<S: Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.0)
    }
}

impl From<rusqlite::Error> for Error {
    fn from(error: rusqlite::Error) -> Self {
        Self(format!("the database failed: {error}"))
    }
}

impl From<NotStarted> for Error {
    fn from(reason: NotStarted) -> Self {
        Self(reason.to_string())
    }
}

type Result<T> = std::result::Result<T, Error>;

/// How many activities a page of the feed holds.
const FEED_PAGE: u32 = 50;

/// How many past runs the window shows.
const RECENT_RUNS: u32 = 20;

#[tauri::command]
pub async fn leads(state: State<'_, AppState>) -> Result<Vec<Lead>> {
    Ok(state.db.leads().list()?)
}

/// What adding a pasted list did: the leads it put on the list, and the lines that were not
/// LinkedIn profiles, so the window can show them back.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Added {
    pub leads: Vec<Lead>,
    pub rejected: Vec<String>,
}

/// Adds every profile in `text`: one per line, or separated by spaces or commas, as pasted
/// from a spreadsheet. A profile already on the list is returned again; blank entries are
/// ignored.
#[tauri::command]
pub async fn add_leads(state: State<'_, AppState>, text: String) -> Result<Added> {
    let mut added = Added {
        leads: Vec::new(),
        rejected: Vec::new(),
    };
    let entries = text
        .split(|c: char| c.is_whitespace() || c == ',')
        .filter(|entry| !entry.is_empty());
    for entry in entries {
        match state.db.leads().add(entry)? {
            Some(lead) => added.leads.push(lead),
            None => added.rejected.push(entry.to_string()),
        }
    }
    Ok(added)
}

#[tauri::command]
pub async fn remove_lead(state: State<'_, AppState>, id: String) -> Result<bool> {
    Ok(state.db.leads().remove(&id)?)
}

#[tauri::command]
pub async fn feed(state: State<'_, AppState>, query: FeedQuery) -> Result<FeedPage> {
    Ok(state.db.activities().feed(&query, FEED_PAGE)?)
}

/// Where the monitor stands, for the header and the runs list.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    /// The run in progress, if any.
    pub running: Option<Run>,
    /// The latest runs, newest first.
    pub recent: Vec<Run>,
    /// When the next scheduled run is, in milliseconds.
    pub next_run_at: Option<i64>,
    pub has_token: bool,
    pub launch_at_login: bool,
}

#[tauri::command]
pub async fn status(state: State<'_, AppState>) -> Result<Status> {
    let next = schedule::next_slot(Local::now().naive_local());
    Ok(Status {
        running: state.db.runs().running()?,
        recent: state.db.runs().recent(RECENT_RUNS)?,
        next_run_at: schedule::to_epoch_ms(next),
        has_token: state.db.settings().apify_token()?.is_some(),
        launch_at_login: state.db.settings().launch_at_login()?,
    })
}

/// A run's scrapes, to see which lead or source failed and why.
#[tauri::command]
pub async fn scrapes(state: State<'_, AppState>, run_id: String) -> Result<Vec<Scrape>> {
    Ok(state.db.scrapes().for_run(&run_id)?)
}

/// Starts a manual run in the background and returns at once; the window follows it through
/// `monitor-changed`. Fails straight away when it cannot start (no token, no lead, a run in
/// progress).
#[tauri::command]
pub async fn run_now(state: State<'_, AppState>) -> Result<()> {
    start_manual_run(&state.monitor)
}

/// Starts a manual run in the background, for the "Run now" button and the tray's menu item.
pub fn start_manual_run(monitor: &Arc<Monitor>) -> Result<()> {
    monitor.check()?;
    let monitor = monitor.clone();
    tauri::async_runtime::spawn(async move {
        let _ = monitor.run(None).await;
    });
    Ok(())
}

#[tauri::command]
pub async fn set_apify_token(state: State<'_, AppState>, token: String) -> Result<()> {
    Ok(state.db.settings().set_apify_token(&token)?)
}

/// Turns starting at login on or off, both in the operating system (a Launch Agent on macOS,
/// a Run registry entry on Windows) and in the settings.
#[tauri::command]
pub async fn set_launch_at_login(
    app: AppHandle,
    state: State<'_, AppState>,
    enabled: bool,
) -> Result<()> {
    apply_launch_at_login(&app, enabled)?;
    Ok(state.db.settings().set_launch_at_login(enabled)?)
}

/// Makes the operating system's login item match `enabled`. A dev build (`pnpm desktop dev`)
/// only ever removes it: it runs from target/debug and changes with every rebuild, so logging in
/// would start a stale development copy next to the real app.
pub fn apply_launch_at_login(app: &AppHandle, enabled: bool) -> Result<()> {
    let enabled = enabled && !cfg!(debug_assertions);
    let autolaunch = app.autolaunch();
    let applied = if enabled {
        autolaunch.enable()
    } else {
        autolaunch.disable()
    };
    applied.map_err(|error| Error(format!("could not change the login item: {error}")))
}

/// Opens a LinkedIn page in the default browser. Only LinkedIn links: the window has no reason
/// to open anything else, so nothing else gets through even if it asked.
#[tauri::command]
pub async fn open_linkedin(app: AppHandle, url: String) -> Result<()> {
    if !is_linkedin_link(&url) {
        return Err(Error(format!("not a LinkedIn link: {url}")));
    }
    app.opener()
        .open_url(url, None::<&str>)
        .map_err(|error| Error(format!("could not open the browser: {error}")))
}

// A link to LinkedIn over https: a profile, a post or a comment. Every link we store has this
// form (profiles are canonical, and Apify returns posts and comments on www.linkedin.com).
fn is_linkedin_link(url: &str) -> bool {
    url.starts_with("https://www.linkedin.com/")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opens_only_linkedin_links() {
        assert!(is_linkedin_link(
            "https://www.linkedin.com/posts/acme_launch"
        ));
        assert!(is_linkedin_link("https://www.linkedin.com/in/jane-doe"));
        assert!(!is_linkedin_link("https://evil.example/www.linkedin.com/"));
        assert!(!is_linkedin_link(
            "https://www.linkedin.com.evil.io/in/jane"
        ));
        assert!(!is_linkedin_link("linkedin.com/in/jane-doe"));
        assert!(!is_linkedin_link("file:///etc/passwd"));
        assert!(!is_linkedin_link("javascript:alert(1)"));
    }
}
