//! Everything the app can be asked to do, in one place: the window's commands (`commands.rs`)
//! and the MCP server's tools (`mcp.rs`) are both thin wrappers over these methods, so a lead
//! added from Claude and one added in the window go through the same code, and either way the
//! window is told to refresh.

use std::fmt;
use std::path::PathBuf;
use std::sync::Arc;

use chrono::{DateTime, Days, Local, NaiveDate, NaiveTime};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize, Serializer};

use crate::analytics;
use crate::assistant::{Assistant, Busy};
use crate::budget::{self, Day};
use crate::db::{self, Database};
use crate::engagement::{self, Revision};
use crate::extension::{Extension, Versions};
use crate::images::{self, Picture};
use crate::knowledge::{self, Knowledge};
use crate::media::Media;
use crate::models::activities::{Activity, FeedPage, FeedQuery, Kind as ActivityKind};
use crate::models::blocklist::Blocked;
use crate::models::chats::Chat;
use crate::models::engagements::{
    Content, Engagement as Engaged, Made, Source as EngagementSource,
};
use crate::models::leads::{Lead, Seen, canonical_url};
use crate::models::links::Link;
use crate::models::messages::{Message, Role};
use crate::models::notes::Note;
use crate::models::proposals::{
    ByHand, Kind as ProposalKind, Part, Proposal, Reaction, Status as ProposalStatus, Suggestion,
};
use crate::models::runs::Run;
use crate::models::schedules::{Schedule, Status as ScheduleStatus};
use crate::models::scrapes::{Scrape, Source};
use crate::models::settings::{check_apify_token, check_budget, check_daily_limit};
use crate::monitor::{Monitor, NotStarted};
use crate::publisher::{self, Engagement, NotSent};
use crate::publora::{Connection, Publora};
use crate::transcript::{self, Transcript};
use crate::updates::{self, Update, Updates};
use crate::{approval, channel, schedule};

/// Tells the window to fetch again, after anything it shows has changed.
pub type Notify = Arc<dyn Fn() + Send + Sync>;

/// Turns the operating system's login item on or off (`lib.rs` passes the autostart plugin's).
pub type LoginItem = Arc<dyn Fn(bool) -> Result<(), String> + Send + Sync>;

/// What the window and MCP clients act on.
pub struct AppState {
    pub db: Arc<Database>,
    pub monitor: Arc<Monitor>,
    /// What the user keeps about themselves for the AI engine (src/knowledge.rs).
    knowledge: Arc<Knowledge>,
    /// The Xsocial agent, which answers the user's chats (src/assistant.rs).
    assistant: Arc<Assistant>,
    notify: Notify,
    wake: Wake,
    login_item: LoginItem,
    /// The Chrome extension bundled in the app, copied to Downloads on request (src/extension.rs).
    extension: Extension,
    /// The app's version, "1.1.0", as Tauri knows it (src/lib.rs): desktop/package.json's, which
    /// its GitHub release is tagged with.
    version: String,
    /// The app updating itself to each GitHub release (src/updates.rs); off in the dev build.
    updates: Arc<Updates>,
}

/// Wakes the background workers when an action gives them something to do sooner than they
/// would look.
#[derive(Clone)]
pub struct Wake {
    /// The proposal writer (src/writer.rs), after a proposal is sent back to be written.
    pub writer: Notify,
    /// The publisher (src/publisher.rs), after a comment is approved to post now, sent back to
    /// be published, or Publora is set up.
    pub publisher: Notify,
}

impl Wake {
    /// Wakes nobody: for tests, which run no workers.
    #[cfg(test)]
    pub fn none() -> Self {
        Self {
            writer: Arc::new(|| {}),
            publisher: Arc::new(|| {}),
        }
    }
}

/// Why an action failed, in words for the person (or the Claude) who asked; sent to the window
/// and to MCP clients as that message.
#[derive(Debug, Clone, PartialEq)]
pub struct Error(pub String);

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl Serialize for Error {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.0)
    }
}

impl From<rusqlite::Error> for Error {
    fn from(error: rusqlite::Error) -> Self {
        Self(format!("the database failed: {error}"))
    }
}

impl From<Busy> for Error {
    fn from(_: Busy) -> Self {
        Self("Xsocial is still answering your last message".to_string())
    }
}

impl From<knowledge::Error> for Error {
    fn from(error: knowledge::Error) -> Self {
        Self(error.to_string())
    }
}

impl From<updates::Error> for Error {
    fn from(error: updates::Error) -> Self {
        Self(error.to_string())
    }
}

impl From<NotStarted> for Error {
    fn from(reason: NotStarted) -> Self {
        Self(reason.to_string())
    }
}

/// What adding a pasted list did: the leads it put on the list (or found already there), the
/// entries that were not LinkedIn profiles, and the profiles left out for being on the
/// blocklist, each as it was given.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Added {
    pub leads: Vec<Lead>,
    pub rejected: Vec<String>,
    pub blocked: Vec<String>,
}

impl Added {
    /// Why nothing was added because everything given was blocked, for a caller that adds one
    /// profile at a time (the extension, Claude) to fail with; `None` when anything was added,
    /// or nothing was blocked.
    ///
    /// | given                         | refusal                                               |
    /// | ----------------------------- | ----------------------------------------------------- |
    /// | `…/in/jane`, blocked          | "…/in/jane is on your blocklist, so it was not added…" |
    /// | `…/in/jane` blocked, `…/in/john` | none: John was added, Jane is listed in `blocked`  |
    pub fn refusal(&self) -> Option<String> {
        if !self.leads.is_empty() || self.blocked.is_empty() {
            return None;
        }
        Some(format!(
            "{} is on your blocklist, so it was not added: remove it from the blocklist first (the Chrome extension's settings)",
            self.blocked.join(", ")
        ))
    }
}

/// What blocking a pasted list did: the profiles now on the blocklist, the entries that were not
/// LinkedIn profiles, and how many of them were leads, now taken off the list.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct BlockedAdded {
    pub blocked: Vec<Blocked>,
    pub rejected: Vec<String>,
    pub removed_leads: usize,
}

/// Where the monitor stands and how it is set up.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    /// The run in progress, if any.
    pub running: Option<Run>,
    /// The latest runs, newest first.
    pub recent: Vec<Run>,
    /// When the next scheduled run starts, in milliseconds since the epoch; `None` while the
    /// automatic runs are off.
    pub next_run_at: Option<i64>,
    /// The schedule, as local times of day: ["08:00", "13:00"].
    pub schedule: Vec<String>,
    /// Whether the scheduled runs happen on their own; when off, only Run now collects.
    pub auto_run: bool,
    /// The saved Apify token with its middle hidden ("apify_api_4b…NoP6"); null when none is
    /// saved, in which case the monitor cannot run. The token itself is never sent.
    pub apify_token_hint: Option<String>,
    pub launch_at_login: bool,
    /// Whether runs collect the leads' comments as well as their posts.
    pub collect_comments: bool,
    /// The most posts, and comments, one run may collect across every lead (src/budget.rs).
    pub posts_budget: u32,
    pub comments_budget: u32,
    /// The saved Publora API key with its middle hidden; null when none is saved, in which case
    /// approved comments wait in the queue. The key itself is never sent.
    pub publora_key_hint: Option<String>,
    /// The LinkedIn connection comments are published as, its id in Publora
    /// ("linkedin-Tz9W5i6ZYG"); null until the user chooses one, comments waiting until then.
    pub publora_platform: Option<String>,
    /// Whether the app makes things on LinkedIn through Publora (the queue, "Post now"); off,
    /// the user reacts, reposts and comments by hand, and approving is refused.
    pub scheduling: bool,
    /// Whether the app reacts on its own to the posts Xsocial suggests reacting to, and reposts
    /// on its own the ones it suggests reposting; each paced like the comments.
    pub auto_react: bool,
    pub auto_repost: bool,
    /// The most proposals of one lead that go out a day through the queue; null for no limit.
    pub daily_limit: Option<u32>,
    /// Whether the window shows its advanced views, such as a proposal's transcript.
    pub advanced: bool,
    /// How many proposals Claude is writing right now, and how many it failed to write and wait
    /// for the user to retry: the Writing pill's count is their sum.
    pub writing: i64,
    pub failed_writing: i64,
    /// How many schedules wait for their turn in the queue or are being sent, and how many
    /// failed: the Schedules tab's counts.
    pub queued: i64,
    pub failed: i64,
    /// How many leads are being monitored.
    pub leads: usize,
    /// How many activities the user has not seen in the feed yet.
    pub unseen_activities: i64,
    /// How many activities wait for the user's review: the Activity tab's count.
    pub to_review: i64,
    /// This copy's version: the GitHub release's, "1.1.0", for an installed copy.
    pub version: String,
    /// Whether a newer release is out to install, as last checked (src/updates.rs).
    pub update: Update,
}

/// How engagement went, day by day, oldest first: the Analytics screen.
#[derive(Debug, Serialize, JsonSchema)]
pub struct Analytics {
    pub days: Vec<analytics::Day>,
}

/// What the monitor spent on Apify, day by day, per source: the usage chart.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Usage {
    pub posts: SourceUsage,
    pub comments: SourceUsage,
}

/// One source on the usage chart.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SourceUsage {
    /// Whether runs collect it now; comments are off until turned on.
    pub enabled: bool,
    /// The most items one run may collect, across every lead.
    pub budget: u32,
    /// The last days, oldest first, today last.
    pub days: Vec<Day>,
}

/// A chat with the Xsocial agent, its messages oldest first, and whether Claude is answering in
/// it now (the window shows that it is typing, and holds the next message until it is done).
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ChatView {
    pub chat: Chat,
    pub messages: Vec<Message>,
    pub answering: bool,
}

/// A proposal with the activity it answers, for showing them together. `activity` is `None`
/// only if the activity was deleted, which the app never does.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ProposalCard {
    pub proposal: Proposal,
    pub activity: Option<Activity>,
}

/// A lead's activity as the user reviews it: the post or comment, what Claude proposed for it
/// (`None` while it has none), what is scheduled for it, the earliest made first, and what was
/// done on LinkedIn, the earliest first.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ActivityCard {
    pub activity: Activity,
    pub proposal: Option<Proposal>,
    pub schedules: Vec<Schedule>,
    pub engagements: Vec<Engaged>,
}

/// The engagement the user chose for a lead's activity, for the app to send through Publora: the
/// reaction to give the post and whether to repost it (a post only), and the comment, or the
/// reply to a comment, as they left it. In JSON:
///
/// ```json
/// { "reaction": "celebrate", "repost": false, "comment": "Congrats, Jane!" }
/// { "reaction": null, "repost": false, "comment": "Thank you!" }
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Engage {
    /// The reaction to give the lead's post; null for none, and always for a reply.
    pub reaction: Option<Reaction>,
    /// Whether to repost the lead's post, with no text of its own; always false for a reply.
    pub repost: bool,
    /// The comment on the post, or the reply to the comment, to write; null for none.
    pub comment: Option<String>,
}

impl Engage {
    /// What it sends, in the order it goes out (the reaction, the repost, then the comment),
    /// the comment trimmed; or why it cannot be sent, in words for the user.
    ///
    /// | answers  | engage                                        | sends                     |
    /// | -------- | --------------------------------------------- | ------------------------- |
    /// | a post   | like, repost, " Nice! "                       | like, repost, "Nice!"     |
    /// | a post   | celebrate, no repost, no comment              | celebrate                 |
    /// | a reply  | no reaction, no repost, "Thanks!"             | "Thanks!"                 |
    /// | a reply  | like                                          | refused: a comment        |
    /// | any      | "   "                                         | refused: empty            |
    /// | any      | nothing                                       | refused: nothing          |
    pub fn contents(&self, kind: ProposalKind) -> Result<Vec<Content>, &'static str> {
        if kind == ProposalKind::Reply && (self.reaction.is_some() || self.repost) {
            return Err("a lead's comment only gets a reply: it cannot be reacted to or reposted");
        }
        let comment = match self.comment.as_deref().map(str::trim) {
            Some("") => return Err("the comment is empty: write one, or send none"),
            Some(text) => Some(Content::Comment {
                text: text.to_string(),
            }),
            None => None,
        };
        let reaction = self.reaction.map(|reaction| Content::Reaction { reaction });
        let repost = self.repost.then_some(Content::Repost);
        let contents: Vec<Content> = [reaction, repost, comment].into_iter().flatten().collect();
        if contents.is_empty() {
            return Err("there is nothing to send: pick a reaction, a repost or a comment");
        }
        Ok(contents)
    }
}

/// A schedule with the activity it engages with; `None` only if that was deleted, which the app
/// never does.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ScheduleCard {
    pub schedule: Schedule,
    pub activity: Option<Activity>,
}

/// A run with its scrapes: per lead and source, what was found and how much was new, or why it
/// failed.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RunDetails {
    pub run: Run,
    pub scrapes: Vec<Scrape>,
}

/// The entries of a pasted list: one per line, or separated by spaces or commas, as from a
/// spreadsheet; blanks left out. `"a, b\n\nc"` → `["a", "b", "c"]`.
fn entries(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c: char| c.is_whitespace() || c == ',')
        .filter(|entry| !entry.is_empty())
}

impl AppState {
    // Built once, in src/lib.rs and the tests' `app()`, from parts that share nothing else, so
    // one struct of them would only rename this list.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        db: Arc<Database>,
        monitor: Arc<Monitor>,
        knowledge: Arc<Knowledge>,
        notify: Notify,
        wake: Wake,
        login_item: LoginItem,
        extension: Extension,
        version: String,
        updates: Arc<Updates>,
    ) -> Self {
        let assistant = Assistant::new(db.clone(), knowledge.clone(), notify.clone());
        Self {
            db,
            monitor,
            knowledge,
            assistant,
            notify,
            wake,
            login_item,
            extension,
            version,
            updates,
        }
    }

    /// This copy's version, "1.1.0": the GitHub release's for an installed copy.
    pub fn version(&self) -> &str {
        &self.version
    }

    /// Asks whether a newer release is out, now, rather than at the next check (src/updates.rs).
    pub async fn check_for_update(&self) -> Result<Update, Error> {
        Ok(self.updates.check().await?)
    }

    /// Installs the newer release and restarts the app into it. Does not return when it
    /// succeeds: the app restarts, ending the window's call and any MCP session.
    pub async fn install_update(&self) -> Result<(), Error> {
        Ok(self.updates.install().await?)
    }

    /// Whether the app could restart now without cutting anything short, for an update to
    /// install itself (src/updates.rs): no run collecting, no chat being answered, no comment
    /// being sent to LinkedIn. A database it cannot read counts as busy. Whether the user is in
    /// the window, the updater asks the window itself.
    ///
    /// A proposal being written is not waited for: one cut short stays `writing`, and is written
    /// again after the restart.
    pub fn is_quiet(&self) -> bool {
        let sending = self.db.schedules().sending().unwrap_or(true);
        !self.monitor.is_running() && !self.assistant.is_answering_any() && !sending
    }

    pub fn leads(&self) -> Result<Vec<Lead>, Error> {
        Ok(self.db.leads().list()?)
    }

    /// Copies the Chrome extension bundled in the app to `~/Downloads/Xsocial Extension`, for
    /// Chrome's "Load unpacked", and returns that folder. Doing it again updates the copy in
    /// place.
    pub fn download_extension(&self) -> Result<PathBuf, Error> {
        self.extension
            .download()
            .map_err(|error| Error(format!("could not save the Chrome extension: {error}")))
    }

    /// The Chrome extension version the app bundles, and the one last seen in Chrome.
    pub fn extension_versions(&self) -> Versions {
        self.extension.versions()
    }

    /// The extension in Chrome reporting its version when its panel connects; says whether it
    /// is the one this app works with. The window refreshes when the version it shows changed.
    pub fn check_extension(&self, version: &str) -> Versions {
        let (versions, changed) = self.extension.report(version);
        if changed {
            (self.notify)();
        }
        versions
    }

    /// The lead on the list for the LinkedIn profile at `url`, in any form; `None` when that
    /// profile is not on the list. The Chrome extension asks this for the profile you are on.
    pub fn find_lead(&self, url: &str) -> Result<Option<Lead>, Error> {
        Ok(self.db.leads().find(url)?)
    }

    /// Adds every profile in `text`: one per line, or separated by spaces or commas, as pasted
    /// from a spreadsheet. A profile already on the list comes back as it is; blank entries are
    /// ignored.
    pub fn add_leads(&self, text: &str) -> Result<Added, Error> {
        let added = self.insert_leads(text)?;
        (self.notify)();
        Ok(added)
    }

    // Puts every profile in `text` on the list, without telling the window, so each public
    // action tells it once.
    fn insert_leads(&self, text: &str) -> Result<Added, Error> {
        let mut added = Added {
            leads: Vec::new(),
            rejected: Vec::new(),
            blocked: Vec::new(),
        };
        for entry in entries(text) {
            if self.db.blocklist().contains(entry)? {
                added.blocked.push(entry.to_string());
                continue;
            }
            match self.db.leads().add(entry)? {
                Some(lead) => added.leads.push(lead),
                None => added.rejected.push(entry.to_string()),
            }
        }
        Ok(added)
    }

    /// The profiles the user never wants as leads, the latest blocked first.
    pub fn blocklist(&self) -> Result<Vec<Blocked>, Error> {
        Ok(self.db.blocklist().list()?)
    }

    /// Puts every profile in `text` (as [`Self::add_leads`] reads it) on the blocklist, so it
    /// cannot be added as a lead, from anywhere, until it is taken off. One that is a lead now is
    /// taken off the list of leads too; its collected activity is kept.
    pub fn block_profiles(&self, text: &str) -> Result<BlockedAdded, Error> {
        let mut result = BlockedAdded {
            blocked: Vec::new(),
            rejected: Vec::new(),
            removed_leads: 0,
        };
        for entry in entries(text) {
            match self.db.blocklist().add(entry)? {
                Some(blocked) => result.blocked.push(blocked),
                None => result.rejected.push(entry.to_string()),
            }
        }
        let urls: Vec<String> = result
            .blocked
            .iter()
            .map(|blocked| blocked.linkedin_url.clone())
            .collect();
        result.removed_leads = self.remove_leads(&urls)?;
        (self.notify)();
        Ok(result)
    }

    /// Takes a profile, in any form, off the blocklist, so it can be added again; it is not added
    /// back by this. False when it was not on it.
    pub fn unblock_profile(&self, profile: &str) -> Result<bool, Error> {
        let removed = self.db.blocklist().remove(profile)?;
        (self.notify)();
        Ok(removed)
    }

    /// Adds the profiles in `text`, as [`Self::add_leads`] does, and remembers what their pages
    /// show about them (`seen`), so their name, headline and picture are there before the next
    /// run. Details only fill what is not known yet (models::leads::Leads::remember_details).
    /// Details for a profile that was not added (not in `text`, or not a profile) are left out.
    pub fn add_seen_leads(&self, text: &str, seen: Vec<Seen>) -> Result<Added, Error> {
        let mut added = self.insert_leads(text)?;
        for (profile, details) in seen.into_iter().map(Seen::into_parts) {
            let Some(url) = canonical_url(&profile) else {
                continue;
            };
            let Some(lead) = added.leads.iter_mut().find(|lead| lead.linkedin_url == url) else {
                continue;
            };
            self.db.leads().remember_details(&lead.id, &details)?;
            if let Some(known) = self.db.leads().find(&url)? {
                *lead = known;
            }
        }
        (self.notify)();
        Ok(added)
    }

    /// Takes a lead off the list, named by its id or by its profile URL in any form. Their
    /// activities are kept, so adding them back restores their history. False when no lead on
    /// the list matches.
    pub fn remove_lead(&self, lead: &str) -> Result<bool, Error> {
        Ok(self.remove_leads(&[lead.to_string()])? == 1)
    }

    /// Takes several leads off the list at once, each named as `remove_lead` takes it, in one
    /// database statement, and tells the window once. Returns how many were removed; names that
    /// match no lead on the list (never added, removed already, named twice) count for nothing.
    ///
    /// `["<jane's id>", "linkedin.com/in/john", "linkedin.com/in/nobody"]` → 2
    pub fn remove_leads(&self, leads: &[String]) -> Result<usize, Error> {
        // Names become ids here, as a profile URL in any form needs canonical_url to match;
        // then the database removes them all together.
        let list = self.db.leads().list()?;
        let ids: Vec<String> = leads
            .iter()
            .filter_map(|lead| {
                let url = canonical_url(lead);
                list.iter().find(|candidate| {
                    candidate.id == *lead || Some(&candidate.linkedin_url) == url.as_ref()
                })
            })
            .map(|found| found.id.clone())
            .collect();
        let removed = self.db.leads().remove_all(&ids)?;
        (self.notify)();
        Ok(removed)
    }

    pub fn feed(&self, query: &FeedQuery, limit: u32) -> Result<FeedPage, Error> {
        Ok(self.db.activities().feed(query, limit)?)
    }

    /// Marks activities as seen by the user, so they no longer count as new. Returns how many
    /// were new; the window is told to refresh only when some were, so its counts follow.
    pub fn mark_seen(&self, ids: &[String]) -> Result<usize, Error> {
        let marked = self.db.activities().mark_seen(ids)?;
        if marked > 0 {
            (self.notify)();
        }
        Ok(marked)
    }

    /// The Apify item an activity came from, parsed; `None` for an unknown id.
    pub fn activity_raw(&self, id: &str) -> Result<Option<serde_json::Value>, Error> {
        let Some(raw) = self.db.activities().raw(id)? else {
            return Ok(None);
        };
        let value = serde_json::from_str(&raw)
            .map_err(|error| Error(format!("the stored item is not JSON: {error}")))?;
        Ok(Some(value))
    }

    /// What an activity's post shows, with its images downloaded for Claude to look at: the
    /// first `limit` of them, each that downloads (src/images.rs). `None` for an unknown id.
    pub async fn activity_pictures(
        &self,
        id: &str,
        limit: usize,
    ) -> Result<Option<(Media, Vec<Picture>)>, Error> {
        let Some(activity) = self.db.activities().get(id)? else {
            return Ok(None);
        };
        let urls: Vec<&str> = activity.media.image_urls().take(limit).collect();
        let pictures = images::fetch(&urls).await;
        Ok(Some((activity.media, pictures)))
    }

    /// Where the monitor stands, with the latest `recent` runs.
    pub fn status(&self, recent: u32) -> Result<Status, Error> {
        let next = schedule::next_slot(Local::now().naive_local());
        let auto_run = self.db.settings().auto_run()?.is_some();
        Ok(Status {
            running: self.db.runs().running()?,
            recent: self.db.runs().recent(recent)?,
            // The next slot is always after now, so after the runs were last turned on: on, it
            // runs; off, there is none.
            next_run_at: schedule::to_epoch_ms(next).filter(|_| auto_run),
            auto_run,
            schedule: schedule::TIMES
                .iter()
                .map(|(hour, minute)| format!("{hour:02}:{minute:02}"))
                .collect(),
            apify_token_hint: self.db.settings().apify_token_hint()?,
            // Off in a copy that never starts at login (the dev build), whatever is saved.
            launch_at_login: channel::CURRENT.starts_at_login()
                && self.db.settings().launch_at_login()?,
            collect_comments: self.db.settings().collect_comments()?,
            scheduling: self.db.settings().scheduling()?,
            auto_react: self.db.settings().auto_react()?,
            auto_repost: self.db.settings().auto_repost()?,
            daily_limit: self.db.settings().daily_limit()?,
            advanced: self.db.settings().advanced()?,
            posts_budget: self.db.settings().budget(Source::Posts)?,
            comments_budget: self.db.settings().budget(Source::Comments)?,
            publora_key_hint: self.db.settings().publora_key_hint()?,
            publora_platform: self.db.settings().publora_platform()?,
            writing: self.db.proposals().count(ProposalStatus::Writing)?,
            failed_writing: self.db.proposals().count(ProposalStatus::Failed)?,
            queued: self
                .db
                .schedules()
                .count(&[ScheduleStatus::Scheduled, ScheduleStatus::Sending])?,
            failed: self.db.schedules().count(&[ScheduleStatus::Failed])?,
            leads: self.db.leads().list()?.len(),
            unseen_activities: self.db.activities().unseen()?,
            to_review: self.db.activities().count_to_review()?,
            version: self.version.clone(),
            update: self.updates.state(),
        })
    }

    pub fn scrapes(&self, run_id: &str) -> Result<Vec<Scrape>, Error> {
        Ok(self.db.scrapes().for_run(run_id)?)
    }

    /// A run and its scrapes; `None` for an unknown id.
    pub fn run_details(&self, run_id: &str) -> Result<Option<RunDetails>, Error> {
        let Some(run) = self.db.runs().get(run_id)? else {
            return Ok(None);
        };
        let scrapes = self.db.scrapes().for_run(run_id)?;
        Ok(Some(RunDetails { run, scrapes }))
    }

    /// Starts a manual run in the background and returns at once. Fails straight away when it
    /// cannot start: no Apify token, no lead, or a run already in progress.
    pub fn run_now(&self) -> Result<(), Error> {
        self.monitor.check()?;
        let monitor = self.monitor.clone();
        tauri::async_runtime::spawn(async move {
            let _ = monitor.run(None).await;
        });
        Ok(())
    }

    /// How engagement went over the last `days` days (today included, the last): for each local
    /// day, the activities collected and what became of their proposals so far
    /// (src/analytics.rs).
    pub fn analytics(&self, days: u32) -> Result<Analytics, Error> {
        let today = Local::now().date_naive();
        let first = today
            .checked_sub_days(Days::new(u64::from(days.saturating_sub(1))))
            .unwrap_or(today);
        let since = schedule::to_epoch_ms(first.and_time(NaiveTime::MIN)).unwrap_or(0);
        let collected = self.db.activities().collected_since(since)?;
        Ok(Analytics {
            days: analytics::days(&collected, first, today, &Local),
        })
    }

    /// What runs spent on Apify over the last `days` days (today included), per source and day,
    /// with each day's budget and estimated demand (src/budget.rs). A day's budget is the
    /// source's budget per run times the scheduled runs a day, or none while it is off.
    pub fn usage(&self, days: u32) -> Result<Usage, Error> {
        let today = Local::now().date_naive();
        let first = today
            .checked_sub_days(Days::new(u64::from(days.saturating_sub(1))))
            .unwrap_or(today);
        let dates: Vec<NaiveDate> = first.iter_days().take_while(|day| *day <= today).collect();
        let since = schedule::to_epoch_ms(first.and_time(NaiveTime::MIN)).unwrap_or(0);
        let rows = self.db.usage().since(since)?;
        let runs_a_day = i64::try_from(schedule::TIMES.len()).unwrap_or(i64::MAX);
        let comments = self.db.settings().collect_comments()?;

        let source = |source: Source, enabled: bool| -> Result<SourceUsage, Error> {
            let budget = self.db.settings().budget(source)?;
            let rows: Vec<_> = rows
                .iter()
                .filter(|row| row.source == source)
                .cloned()
                .collect();
            let budget_per_day = if enabled {
                i64::from(budget) * runs_a_day
            } else {
                0
            };
            Ok(SourceUsage {
                enabled,
                budget,
                days: budget::daily(&rows, &dates, budget_per_day, local_date),
            })
        };
        Ok(Usage {
            posts: source(Source::Posts, true)?,
            comments: source(Source::Comments, comments)?,
        })
    }

    /// Turns collecting the leads' comments on or off, from the next run on.
    pub fn set_collect_comments(&self, enabled: bool) -> Result<(), Error> {
        self.db.settings().set_collect_comments(enabled)?;
        (self.notify)();
        Ok(())
    }

    /// Turns giving every post its reaction on its own, before the user reviews it, on or off,
    /// for the proposals written from now on. Turning it off also drops the reactions planned on
    /// their own, so nothing the user switched off is still done; the approved ones stay.
    pub fn set_auto_react(&self, enabled: bool) -> Result<(), Error> {
        self.db.settings().set_auto_react(enabled)?;
        if !enabled {
            self.db.proposals().unplan_all(Part::Reaction)?;
        }
        (self.notify)();
        Ok(())
    }

    /// Turns reposting on its own the posts Xsocial suggests reposting on or off, as
    /// [`Self::set_auto_react`] does for reactions.
    pub fn set_auto_repost(&self, enabled: bool) -> Result<(), Error> {
        self.db.settings().set_auto_repost(enabled)?;
        if !enabled {
            self.db.proposals().unplan_all(Part::Repost)?;
        }
        (self.notify)();
        Ok(())
    }

    /// Turns making things on LinkedIn through Publora on or off. Off, the queue pauses (what
    /// is approved waits for it to be turned back on), nothing new can be approved or sent at
    /// once, and the reactions and reposts planned on their own are dropped, so the user can
    /// make them by hand without them going out twice. Back on, the queue picks up where it
    /// stopped.
    pub fn set_scheduling(&self, enabled: bool) -> Result<(), Error> {
        self.db.settings().set_scheduling(enabled)?;
        if !enabled {
            self.db.proposals().unplan_all(Part::Reaction)?;
            self.db.proposals().unplan_all(Part::Repost)?;
        }
        (self.notify)();
        (self.wake.publisher)();
        Ok(())
    }

    /// Turns the automatic runs at 8am and 1pm on or off; Run now works either way. Turned
    /// back on, they start with the next slot: one that passed while they were off is skipped.
    pub fn set_auto_run(&self, enabled: bool) -> Result<(), Error> {
        self.db.settings().set_auto_run(enabled, db::now())?;
        (self.notify)();
        Ok(())
    }

    /// Shows or hides the window's advanced views, such as a proposal's transcript. Only what
    /// the window shows changes: transcripts are kept either way.
    pub fn set_advanced(&self, enabled: bool) -> Result<(), Error> {
        self.db.settings().set_advanced(enabled)?;
        (self.notify)();
        Ok(())
    }

    /// Sets the most items one run may collect from `source` across every lead, from the next
    /// run on. Between 1 and 10,000; reactions are not collected, so they have none.
    /// Sets the most proposals of one lead that go out a day, through the queue, or removes the
    /// limit (`None`). From now on: what is approved or planned next is scheduled by it, and the
    /// publisher holds back what was queued before, a day at a time. "Post now" is not held to
    /// it.
    pub fn set_daily_limit(&self, limit: Option<u32>) -> Result<(), Error> {
        if let Some(problem) = limit.and_then(check_daily_limit) {
            return Err(Error(problem));
        }
        self.db.settings().set_daily_limit(limit)?;
        (self.notify)();
        (self.wake.publisher)();
        Ok(())
    }

    pub fn set_budget(&self, source: Source, items: u32) -> Result<(), Error> {
        if source == Source::Reactions {
            return Err(Error("reactions are not collected".to_string()));
        }
        if let Some(problem) = check_budget(items) {
            return Err(Error(problem));
        }
        self.db.settings().set_budget(source, items)?;
        (self.notify)();
        Ok(())
    }

    /// Saves the Apify token; an empty one clears it.
    pub fn set_apify_token(&self, token: &str) -> Result<(), Error> {
        if let Some(problem) = check_apify_token(token) {
            return Err(Error(problem.to_string()));
        }
        self.db.settings().set_apify_token(token)?;
        (self.notify)();
        Ok(())
    }

    /// Saves the Publora API key approved comments are published with; an empty one clears it.
    /// Either way the LinkedIn connection to comment as is cleared too, for the user to choose
    /// it among the new key's connections.
    pub fn set_publora_key(&self, key: &str) -> Result<(), Error> {
        let key = key.trim();
        if key.contains("://") || key.chars().any(char::is_whitespace) {
            return Err(Error(
                "that does not look like a Publora API key: copy it from app.publora.com, under Settings, then API".to_string(),
            ));
        }
        self.db.settings().set_publora_key(key)?;
        (self.notify)();
        Ok(())
    }

    /// The LinkedIn accounts connected to the user's Publora account, to choose which one
    /// comments. Asks Publora, so it needs the key saved first.
    pub async fn publora_connections(&self) -> Result<Vec<Connection>, Error> {
        let Some(key) = self.db.settings().publora_key()? else {
            return Err(Error("save your Publora API key first".to_string()));
        };
        Publora::new(key)
            .linkedin_connections()
            .await
            .map_err(|error| Error(error.to_string()))
    }

    /// Chooses the LinkedIn account to comment as, by its id in Publora ("linkedin-Tz9W5i6ZYG"),
    /// after checking with Publora that the saved key has it. Queued comments that are due go
    /// out from then on.
    pub async fn set_publora_platform(&self, platform_id: &str) -> Result<(), Error> {
        let connections = self.publora_connections().await?;
        if !connections
            .iter()
            .any(|connection| connection.platform_id == platform_id)
        {
            return Err(Error(format!(
                "your Publora account has no LinkedIn connection {platform_id}: connect it on app.publora.com"
            )));
        }
        self.db.settings().set_publora_platform(platform_id)?;
        (self.wake.publisher)();
        (self.notify)();
        Ok(())
    }

    /// Turns starting at login on or off, in the operating system and in the settings. A copy
    /// that never starts at login (the dev build, channel.rs) refuses to turn it on, so the
    /// window and Claude learn why rather than seeing a setting that does nothing.
    pub fn set_launch_at_login(&self, enabled: bool) -> Result<(), Error> {
        if enabled && !channel::CURRENT.starts_at_login() {
            return Err(Error(format!(
                "{} never starts at login; only the installed app does.",
                channel::CURRENT.name()
            )));
        }
        (self.login_item)(enabled).map_err(Error)?;
        self.db.settings().set_launch_at_login(enabled)?;
        (self.notify)();
        Ok(())
    }

    /// Everything the AI engine knows about the user: their instructions, their folders, the
    /// files they uploaded and the links they gave.
    pub fn knowledge(&self) -> Result<knowledge::View, Error> {
        Ok(self.knowledge.view()?)
    }

    /// Saves the user's instructions, which everything written for them follows from the next
    /// proposal or message on; empty ones clear them.
    pub fn set_instructions(&self, text: &str) -> Result<(), Error> {
        self.db.settings().set_instructions(text)?;
        (self.notify)();
        Ok(())
    }

    /// Lets the AI engine read a folder of the user's, where it is: never written to.
    pub fn add_knowledge_folder(&self, path: &str) -> Result<knowledge::Folder, Error> {
        let folder = self.knowledge.add_folder(path)?;
        (self.notify)();
        Ok(folder)
    }

    /// Stops the AI engine reading a folder; nothing in it is touched. False for an unknown id.
    pub fn remove_knowledge_folder(&self, id: &str) -> Result<bool, Error> {
        let removed = self.knowledge.remove_folder(id)?;
        (self.notify)();
        Ok(removed)
    }

    /// Copies files from the user's disk into the app's own knowledge, all or none: a file it
    /// cannot take (a photo, over 10 MB) refuses the lot before any is copied, so trying again
    /// does not copy the rest twice.
    pub fn upload_knowledge_files(&self, paths: &[PathBuf]) -> Result<Vec<knowledge::File>, Error> {
        for path in paths {
            knowledge::check_upload(path)?;
        }
        let files = paths
            .iter()
            .map(|path| self.knowledge.upload(path))
            .collect::<Result<_, _>>();
        (self.notify)();
        Ok(files?)
    }

    /// Saves a text file in the app's own knowledge, under `name`, or "name (2).md" when taken.
    pub fn add_knowledge_file(&self, name: &str, text: &str) -> Result<knowledge::File, Error> {
        let file = self.knowledge.add_file(name, text.as_bytes())?;
        (self.notify)();
        Ok(file)
    }

    /// Deletes an uploaded file from the app's own knowledge; false when there is none of that
    /// name.
    pub fn remove_knowledge_file(&self, name: &str) -> Result<bool, Error> {
        let removed = self.knowledge.remove_file(name)?;
        (self.notify)();
        Ok(removed)
    }

    /// Fetches a page and saves it for the AI engine to read; a link given before is fetched
    /// again.
    pub async fn add_link(&self, url: &str) -> Result<Link, Error> {
        let link = self.knowledge.add_link(url).await?;
        (self.notify)();
        Ok(link)
    }

    /// Fetches a link's page again; what was saved stays when it can no longer be fetched.
    pub async fn refresh_link(&self, id: &str) -> Result<Link, Error> {
        let link = self
            .knowledge
            .refresh_link(id)
            .await?
            .ok_or_else(|| Error(format!("no link {id}")))?;
        (self.notify)();
        Ok(link)
    }

    /// Forgets a link and deletes its saved page; false for an unknown id.
    pub fn remove_link(&self, id: &str) -> Result<bool, Error> {
        let removed = self.knowledge.remove_link(id)?;
        (self.notify)();
        Ok(removed)
    }

    /// The proposals in one status, oldest first, each with the activity it answers.
    pub fn proposals(&self, status: ProposalStatus) -> Result<Vec<ProposalCard>, Error> {
        self.db
            .proposals()
            .in_status(status)?
            .into_iter()
            .map(|proposal| {
                let activity = self.db.activities().get(&proposal.activity_id)?;
                Ok(ProposalCard { proposal, activity })
            })
            .collect()
    }

    /// What Claude was given and did while writing a proposal, read for people
    /// (src/transcript.rs): the system prompt, the question, the schema, its tools, and the
    /// steps and messages of each attempt. `None` when it has none: still being written, or
    /// written before transcripts were kept.
    pub fn proposal_transcript(&self, id: &str) -> Result<Option<Transcript>, Error> {
        let Some(stored) = self.db.transcripts().get(id)? else {
            return Ok(None);
        };
        let Some(transcript) = transcript::read(stored) else {
            return Err(Error(
                "the stored transcript is not in its expected shape".to_string(),
            ));
        };
        Ok(Some(transcript))
    }

    /// The proposal answering an activity, with its choices; `None` when it has none.
    pub fn activity_proposal(&self, activity_id: &str) -> Result<Option<Proposal>, Error> {
        Ok(self.db.proposals().for_activity(activity_id)?)
    }

    /// One proposal with the activity it answers, e.g. for its card in a chat; `None` for an
    /// unknown id.
    pub fn proposal_card(&self, id: &str) -> Result<Option<ProposalCard>, Error> {
        let Some(proposal) = self.db.proposals().get(id)? else {
            return Ok(None);
        };
        let activity = self.db.activities().get(&proposal.activity_id)?;
        Ok(Some(ProposalCard { proposal, activity }))
    }

    /// Approves a proposal: everything it will do goes in the paced queue (src/approval.rs), its
    /// reaction, its repost and its comment (`text`, a choice as the user left it; none for a
    /// post without comments), each a random gap after the one before, in working hours
    /// (src/pacing.rs).
    ///
    /// With `now` ("Post now") every part skips the queue, the gap and working hours, and goes
    /// out on LinkedIn before this returns. That needs Publora set up, which is checked first,
    /// so a proposal is not approved to post now when it cannot be. If Publora or LinkedIn
    /// refuses a part, the proposal is marked failed with the reason, which is also the error
    /// returned.
    ///
    /// Refused either way while scheduling is off (Settings), as is every action that goes out
    /// through Publora: then the user reacts, reposts and comments on LinkedIn themselves.
    pub async fn approve_proposal(
        &self,
        id: &str,
        text: Option<&str>,
        now: bool,
    ) -> Result<Proposal, Error> {
        self.check_scheduling()?;
        if now {
            self.check_publishing()?;
        }
        let proposal = self.proposal(id)?;
        let approval = if now {
            approval::approval(&proposal, text, db::now)
        } else {
            // A slot for each part it could have (reaction, repost, comment), on the first day
            // its lead is under the daily limit; approving takes the first ones in order.
            let limit = self.db.settings().daily_limit()?;
            let mut slots = self
                .db
                .proposals()
                .slots(id, 3, limit, db::now())?
                .into_iter();
            approval::approval(&proposal, text, move || {
                slots.next().unwrap_or_else(db::now)
            })
        }
        .map_err(Error)?;
        if !self.db.proposals().approve(id, &approval)? {
            return Err(Error(
                "only a proposal waiting for you can be approved".to_string(),
            ));
        }
        self.seen_by_acting(id)?;
        (self.notify)();
        if now {
            self.send_now(id).await?;
        }
        (self.wake.publisher)();
        self.proposal(id)
    }

    // Refused, with what to do, while scheduling is off (Settings): then nothing is made through
    // Publora, neither approved into the queue nor sent at once, and the user engages by hand.
    fn check_scheduling(&self) -> Result<(), Error> {
        if !self.db.settings().scheduling()? {
            return Err(Error(
                "scheduling is off: react, repost and comment on LinkedIn yourself, or turn scheduling on in Settings".to_string(),
            ));
        }
        Ok(())
    }

    // Refused, with what to do, until Publora is set up: "Post now" needs it at once.
    fn check_publishing(&self) -> Result<(), Error> {
        let settings = self.db.settings();
        if settings.publora_key()?.is_none() || settings.publora_platform()?.is_none() {
            return Err(Error(
                "set up publishing first: in Settings, save your Publora API key and choose the LinkedIn account".to_string(),
            ));
        }
        Ok(())
    }

    // Sends every part of an approved proposal still to go out at once, as `send_parts` does.
    async fn send_now(&self, id: &str) -> Result<(), Error> {
        let pending = self.proposal(id)?.pending();
        self.send_parts(id, &pending).await
    }

    // Sends these parts of a proposal at once, in order, through their schedules
    // (publisher::send), stopping at the first that fails. A part the publisher claimed first,
    // being due, is on its way anyway; Publora set up since the check but cleared since leaves
    // the rest in the queue for later.
    async fn send_parts(&self, id: &str, parts: &[Part]) -> Result<(), Error> {
        for part in parts.iter().copied() {
            // Read again for each part: the one before may have changed it.
            let proposal = self.proposal(id)?;
            let sent = publisher::send(&self.db, &proposal, part).await;
            (self.notify)();
            match sent {
                Ok(()) | Err(NotSent::Taken | NotSent::NotSetUp) => {}
                Err(NotSent::Failed(reason)) => {
                    return Err(Error(format!("could not publish it: {reason}")));
                }
                Err(NotSent::Database(error)) => return Err(error.into()),
            }
        }
        Ok(())
    }

    /// Takes a queued comment out of the queue, back to the user's review. Refused once it is on
    /// its way to LinkedIn, or when it is not queued.
    pub fn cancel_proposal(&self, id: &str) -> Result<Proposal, Error> {
        if !self.db.proposals().unqueue(id)? {
            return Err(Error(
                "only a queued comment that is not already being published can be cancelled"
                    .to_string(),
            ));
        }
        self.seen_by_acting(id)?;
        (self.notify)();
        self.proposal(id)
    }

    /// Sends every part of a queued proposal still to go out on LinkedIn now, before its time and
    /// whatever the working hours, as "Post now" does for one being approved. Needs Publora set
    /// up.
    pub async fn publish_proposal_now(&self, id: &str) -> Result<Proposal, Error> {
        self.check_scheduling()?;
        self.check_publishing()?;
        if self.proposal(id)?.status != ProposalStatus::Queued {
            return Err(Error(
                "only a queued proposal can be posted now".to_string(),
            ));
        }
        self.seen_by_acting(id)?;
        self.send_now(id).await?;
        self.proposal(id)
    }

    /// The reaction the lead's post gets. In review, it changes the reaction the proposal will
    /// give once approved, nothing more. On a post already settled (published or declined), it
    /// reacts on LinkedIn at once, in place of any reaction given before. Refused while approved
    /// and in the queue (cancel it first), and for a reply, which answers a comment.
    pub async fn react_proposal(&self, id: &str, reaction: Reaction) -> Result<Proposal, Error> {
        let proposal = self.post(id)?;
        if proposal.status == ProposalStatus::Proposed {
            self.db.proposals().plan_reaction(id, reaction)?;
            return self.changed(id);
        }
        self.engage(proposal, Engagement::React(reaction)).await
    }

    /// Takes back the reaction given to a settled post, on LinkedIn at once. A post in review
    /// always gets a reaction: [`Self::react_proposal`] picks another.
    pub async fn unreact_proposal(&self, id: &str) -> Result<Proposal, Error> {
        let proposal = self.post(id)?;
        if proposal.status == ProposalStatus::Proposed {
            return Err(Error(
                "a post in review always gets a reaction: choose another one instead".to_string(),
            ));
        }
        if proposal.reaction.is_none() {
            return Err(Error("you have not reacted to this post".to_string()));
        }
        self.engage(proposal, Engagement::Unreact).await
    }

    /// Reposts the lead's post. In review, the proposal will repost it once approved (or on its
    /// own, with auto-reposting on); on a post already settled, it reposts at once. Refused once
    /// reposted, while approved and in the queue, and for a reply.
    pub async fn repost_proposal(&self, id: &str) -> Result<Proposal, Error> {
        let proposal = self.post(id)?;
        if proposal.reposted_at.is_some() {
            return Err(Error("you have reposted this post already".to_string()));
        }
        if proposal.status == ProposalStatus::Proposed {
            self.db.proposals().plan_repost(id, true)?;
            if engagement::Auto::from_settings(&self.db)?.repost {
                engagement::plan_on_its_own(&self.db, id, &[Part::Repost])?;
            }
            return self.changed(id);
        }
        self.engage(proposal, Engagement::Repost).await
    }

    /// Takes the repost out of a post in review: approving it no longer reposts it. A repost
    /// made cannot be taken back.
    pub fn unrepost_proposal(&self, id: &str) -> Result<Proposal, Error> {
        if !self.db.proposals().plan_repost(id, false)? {
            return Err(Error(
                "only a post in review can drop its repost: one made stays".to_string(),
            ));
        }
        self.changed(id)
    }

    /// Removes the comments of a post in review: approving it sends only its reaction, and its
    /// repost if it has one. To comment after all, revise it with Xsocial, which writes new
    /// ones.
    pub fn remove_comment(&self, id: &str) -> Result<Proposal, Error> {
        if !self.db.proposals().remove_choices(id)? {
            return Err(Error(
                "only a post in review can drop its comment: a reply is only its comment, so decline it instead".to_string(),
            ));
        }
        self.changed(id)
    }

    // A proposal for a lead's post; refused, with why, for a reply or an unknown id.
    fn post(&self, id: &str) -> Result<Proposal, Error> {
        let proposal = self.proposal(id)?;
        if proposal.kind != ProposalKind::Comment {
            return Err(Error(
                "only a post can be liked or reposted, not a comment".to_string(),
            ));
        }
        Ok(proposal)
    }

    // After the user changed a proposal: its activity is seen, the window refreshes, and the
    // publisher looks again, in case it can now be published.
    fn changed(&self, id: &str) -> Result<Proposal, Error> {
        self.seen_by_acting(id)?;
        (self.notify)();
        (self.wake.publisher)();
        self.proposal(id)
    }

    // Reacts to, unreacts to or reposts a settled post at once; refused for a post not settled
    // yet, whose engagement goes through the queue.
    async fn engage(&self, proposal: Proposal, engagement: Engagement) -> Result<Proposal, Error> {
        if !matches!(
            proposal.status,
            ProposalStatus::Published | ProposalStatus::Declined
        ) {
            return Err(Error(
                "it is approved and in the queue: cancel it to change what it does".to_string(),
            ));
        }
        self.check_scheduling()?;
        self.seen_by_acting(&proposal.id)?;
        let result = publisher::engage(&self.db, &proposal, engagement).await;
        (self.notify)();
        result.map_err(|reason| Error(format!("could not do it: {reason}")))?;
        self.proposal(&proposal.id)
    }

    /// Records what the user made by hand on LinkedIn for a proposal: a reaction, a repost or a
    /// comment, as an engagement on its activity, told by `source` (Claude, or the user in the
    /// window or panel). It becomes what the proposal does, leaves the queue so it never goes out
    /// twice, and publishes the proposal once nothing is left (models::proposals' hand.rs).
    /// Works whether scheduling is on or off. Refused, with why, for an unknown id, an empty
    /// comment, a reaction or repost on a reply, or what was recorded already (the reaction
    /// standing, the repost).
    pub fn record_by_hand(
        &self,
        id: &str,
        made: ByHand,
        source: EngagementSource,
    ) -> Result<Proposal, Error> {
        let proposal = self.proposal(id)?;
        let made = trimmed(made)?;
        if !self.db.proposals().by_hand(id, &made, source, db::now())? {
            return Err(Error(by_hand_refusal(&proposal, &made).to_string()));
        }
        self.changed(id)
    }

    /// Records what the user made by hand on a lead's post or comment, named by its LinkedIn id
    /// (models::activities' `with_linkedin_id`), as the Chrome extension saw it in LinkedIn's own
    /// requests: an engagement on each lead activity with that id, and on the proposal answering
    /// it, as [`Self::record_by_hand`] does; a reply to a comment is its proposal's comment. An
    /// activity with no proposal (found before proposals existed, or still unanswered) gets its
    /// engagement all the same. Returns the proposals it changed: none for an activity no lead
    /// wrote, or one without a proposal, and none when it was recorded already (a repost seen
    /// twice), as the extension reports every time it sees one and only a change matters.
    pub fn record_by_hand_on_activity(
        &self,
        kind: ActivityKind,
        linkedin_id: &str,
        made: ByHand,
    ) -> Result<Vec<Proposal>, Error> {
        let made = trimmed(made)?;
        let at = db::now();
        let mut recorded = Vec::new();
        let mut changed = false;
        for activity_id in self.db.activities().with_linkedin_id(kind, linkedin_id)? {
            let Some(proposal) = self.db.proposals().for_activity(&activity_id)? else {
                changed |= self.engage_activity(&activity_id, &made, at)?;
                continue;
            };
            if self
                .db
                .proposals()
                .by_hand(&proposal.id, &made, EngagementSource::Extension, at)?
            {
                self.seen_by_acting(&proposal.id)?;
                recorded.push(self.proposal(&proposal.id)?);
                changed = true;
            }
        }
        if changed {
            (self.notify)();
            (self.wake.publisher)();
        }
        Ok(recorded)
    }

    // Records what the extension saw the user make on an activity with no proposal, as an
    // engagement alone; true when it was new.
    fn engage_activity(&self, activity_id: &str, made: &ByHand, at: i64) -> Result<bool, Error> {
        let Some((content, linkedin_urn)) = made.engagement() else {
            return Ok(self.db.engagements().undo_reaction(activity_id, at)?);
        };
        let made = Made {
            activity_id: activity_id.to_string(),
            content,
            linkedin_urn,
            source: EngagementSource::Extension,
            made_at: at,
        };
        Ok(self.db.engagements().record(&made)?.is_some())
    }

    /// What was done on LinkedIn on an activity (a lead's post or comment), the earliest first:
    /// its reactions (one taken back is marked `undoneAt`), repost and comments, each with who
    /// made it. Empty for an activity nothing was done on, or an unknown id.
    pub fn engagements(&self, activity_id: &str) -> Result<Vec<Engaged>, Error> {
        Ok(self.db.engagements().for_activity(activity_id)?)
    }

    /// Deletes an engagement recorded by mistake, e.g. one the user says they never made; its
    /// proposal reads what is left, and keeps its status. Refused, with why, for an unknown id,
    /// and for one the app made through Publora, which is on LinkedIn for sure.
    pub fn delete_engagement(&self, id: &str) -> Result<(), Error> {
        if self.db.engagements().get(id)?.is_none() {
            return Err(Error("no such engagement".to_string()));
        }
        if !self.db.engagements().delete(id)? {
            return Err(Error(
                "the app made this one through Publora: it is on LinkedIn".to_string(),
            ));
        }
        (self.notify)();
        Ok(())
    }

    /// The lead activities waiting for the user's review, newest first, each with what Claude
    /// proposed for it, what is scheduled and what was done on LinkedIn ([`ActivityCard`]). An
    /// activity leaves the list once marked done ([`Self::mark_activity_done`]).
    pub fn review(&self) -> Result<Vec<ActivityCard>, Error> {
        self.db
            .activities()
            .to_review()?
            .into_iter()
            .map(|activity| self.card(activity))
            .collect()
    }

    /// One activity as the review shows it ([`ActivityCard`]); refused for an unknown id.
    pub fn activity_card(&self, activity_id: &str) -> Result<ActivityCard, Error> {
        let Some(activity) = self.db.activities().get(activity_id)? else {
            return Err(Error("no such activity".to_string()));
        };
        self.card(activity)
    }

    // An activity with its proposal, the proposal's schedules and the activity's engagements.
    fn card(&self, activity: Activity) -> Result<ActivityCard, Error> {
        let proposal = self.db.proposals().for_activity(&activity.id)?;
        let schedules = match &proposal {
            Some(proposal) => self.db.schedules().for_proposal(&proposal.id)?,
            None => Vec::new(),
        };
        let engagements = self.db.engagements().for_activity(&activity.id)?;
        Ok(ActivityCard {
            activity,
            proposal,
            schedules,
            engagements,
        })
    }

    /// Marks an activity done: the user engaged with it, or chose not to, and it leaves their
    /// review. What is still scheduled for it goes out all the same. Also marks it seen. Returns
    /// it as the review shows it; refused for an unknown id.
    pub fn mark_activity_done(&self, activity_id: &str) -> Result<ActivityCard, Error> {
        let card = self.activity_card(activity_id)?;
        self.db.activities().mark_done(activity_id, db::now())?;
        self.db.activities().mark_seen(&[activity_id.to_string()])?;
        (self.notify)();
        self.activity_card(&card.activity.id)
    }

    /// Schedules the engagement the user chose for an activity ([`Engage`]): each part in its own
    /// slot of the paced queue, in the order they go out, on the first day its lead is under
    /// the daily limit (Settings), a random gap after the one before, in working hours
    /// (src/pacing.rs). Nothing is written on its proposal, which stays what Claude proposed.
    /// A part already scheduled keeps its time.
    ///
    /// With `now` ("Post now") every part skips the queue, the gap and working hours, and goes
    /// out on LinkedIn before this returns; that needs Publora set up, which is checked first.
    /// A part Publora refuses fails its schedule, and its reason is the error returned.
    ///
    /// Refused, with why: while scheduling is off (Settings), for an activity Claude has
    /// proposed nothing for yet, for a reaction or repost on a lead's comment, an empty comment,
    /// nothing chosen, or only what is scheduled already. Returns the activity as the review
    /// shows it.
    pub async fn schedule_engagement(
        &self,
        activity_id: &str,
        engage: &Engage,
        now: bool,
    ) -> Result<ActivityCard, Error> {
        self.check_scheduling()?;
        if now {
            self.check_publishing()?;
        }
        let Some(proposal) = self.db.proposals().for_activity(activity_id)? else {
            return Err(Error(
                "Xsocial has not proposed anything for it yet".to_string(),
            ));
        };
        let contents = engage
            .contents(proposal.kind)
            .map_err(|reason| Error(reason.to_string()))?;
        let times = if now {
            vec![db::now(); contents.len()]
        } else {
            let limit = self.db.settings().daily_limit()?;
            self.db
                .proposals()
                .slots(&proposal.id, contents.len(), limit, db::now())?
        };
        let parts: Vec<(Content, i64)> = contents.into_iter().zip(times).collect();
        let scheduled = self.db.schedules().add_all(&proposal.id, &parts)?;
        if scheduled.is_empty() {
            return Err(Error("all of it is scheduled already".to_string()));
        }
        self.db.activities().mark_seen(&[activity_id.to_string()])?;
        (self.notify)();
        if now {
            self.send_parts(&proposal.id, &scheduled).await?;
        }
        (self.wake.publisher)();
        self.activity_card(activity_id)
    }

    /// The schedules in any of `statuses`, each with the activity it engages with, those still
    /// to go out soonest first, the others latest first.
    pub fn schedules(&self, statuses: &[ScheduleStatus]) -> Result<Vec<ScheduleCard>, Error> {
        self.db
            .schedules()
            .with_status(statuses)?
            .into_iter()
            .map(|schedule| {
                let activity = match self.db.proposals().get(&schedule.proposal_id)? {
                    Some(proposal) => self.db.activities().get(&proposal.activity_id)?,
                    None => None,
                };
                Ok(ScheduleCard { schedule, activity })
            })
            .collect()
    }

    /// Sends a failed schedule again: what it held is scheduled anew, due now, so it goes out
    /// next (paced as everything is). An approved proposal that failed with it goes back to the
    /// queue (`retry`, models::proposals). Refused, with why, for an unknown id, one that did not
    /// fail, or a part made since.
    pub fn retry_schedule(&self, id: &str) -> Result<(), Error> {
        let schedule = self.schedule(id)?;
        if schedule.status != ScheduleStatus::Failed {
            return Err(Error(
                "only a schedule that failed can be retried".to_string(),
            ));
        }
        let retried = match self.db.proposals().get(&schedule.proposal_id)? {
            Some(proposal) if proposal.status == ProposalStatus::Failed => {
                self.db.proposals().retry(&proposal.id)?
            }
            _ => self.db.schedules().retry(id, db::now())?,
        };
        if !retried {
            return Err(Error(
                "it is scheduled again already, or was made since".to_string(),
            ));
        }
        (self.notify)();
        (self.wake.publisher)();
        Ok(())
    }

    /// Cancels a schedule still waiting: it will not go out. Refused, with why, for an unknown
    /// id, or one being sent or finished.
    pub fn cancel_schedule(&self, id: &str) -> Result<(), Error> {
        self.schedule(id)?;
        if !self.db.schedules().cancel(id)? {
            return Err(Error(
                "only a schedule still waiting can be cancelled".to_string(),
            ));
        }
        (self.notify)();
        Ok(())
    }

    // The schedule with this id; refused for an unknown id.
    fn schedule(&self, id: &str) -> Result<Schedule, Error> {
        self.db
            .schedules()
            .get(id)?
            .ok_or_else(|| Error("no such schedule".to_string()))
    }

    /// Turns a proposal down. False when it was not waiting for the user.
    pub fn decline_proposal(&self, id: &str) -> Result<bool, Error> {
        let declined = self.db.proposals().decline(id)?;
        if declined {
            self.seen_by_acting(id)?;
            // Turning it down is being done with its activity: it leaves the review.
            if let Some(proposal) = self.db.proposals().get(id)? {
                self.db
                    .activities()
                    .mark_done(&proposal.activity_id, db::now())?;
            }
        }
        (self.notify)();
        Ok(declined)
    }

    /// Tries a failed proposal again from the step that failed. False when it had not failed.
    pub fn retry_proposal(&self, id: &str) -> Result<bool, Error> {
        let retried = self.db.proposals().retry(id)?;
        if retried {
            self.seen_by_acting(id)?;
        }
        // Back to writing or to the queue, depending on where it failed: wake whichever.
        (self.wake.writer)();
        (self.wake.publisher)();
        (self.notify)();
        Ok(retried)
    }

    /// What the user taught Claude about a lead, oldest first.
    pub fn lead_notes(&self, lead_id: &str) -> Result<Vec<Note>, Error> {
        Ok(self.db.notes().for_lead(lead_id)?)
    }

    /// Teaches Claude something about engaging with a lead, used for every proposal for them
    /// from now on.
    pub fn add_note(&self, lead_id: &str, text: &str) -> Result<Note, Error> {
        let Some(note) = self.db.notes().add(lead_id, text)? else {
            return Err(Error("a note needs some text".to_string()));
        };
        (self.notify)();
        Ok(note)
    }

    /// Forgets a note about a lead. False for an unknown id.
    pub fn remove_note(&self, id: &str) -> Result<bool, Error> {
        let removed = self.db.notes().remove(id)?;
        (self.notify)();
        Ok(removed)
    }

    /// Rewrites a note about a lead, by hand in the window or by Claude.
    pub fn update_note(&self, id: &str, text: &str) -> Result<Note, Error> {
        let Some(note) = self.db.notes().update(id, text)? else {
            return Err(Error(
                "no note with this id, or no text: to forget a note, remove it".to_string(),
            ));
        };
        (self.notify)();
        Ok(note)
    }

    /// Replaces the choices of a proposal waiting for the user with three Claude rewrote at their
    /// request in a chat, its pick marked. Refused, with why, when the choices break the shape
    /// rules (three, a pick among them, none empty or too long) or the proposal is no longer
    /// waiting for the user.
    pub fn revise_proposal(&self, id: &str, revision: Revision) -> Result<Proposal, Error> {
        let choices = engagement::revise(revision).map_err(Error)?;
        if !self.db.proposals().revise(id, &choices)? {
            return Err(Error(
                "only a proposal waiting for the user's review can be revised".to_string(),
            ));
        }
        (self.notify)();
        self.proposal(id)
    }

    /// Replaces what Claude suggests doing with a post waiting for the user's review (react with
    /// which reaction, repost, or comment, and why), as the user asked in a chat, e.g. a like
    /// for every job post. Refused, with why, for a blank reason, or a proposal that is no
    /// longer waiting for the user or answers a comment.
    pub fn suggest_proposal(&self, id: &str, suggestion: Suggestion) -> Result<Proposal, Error> {
        // Trimmed as a written one is; for a post it fails only on a blank reason.
        let Ok(Some(suggestion)) = engagement::suggestion(Some(suggestion), true) else {
            return Err(Error("the suggestion needs a reason".to_string()));
        };
        if !self.db.proposals().resuggest(id, &suggestion)? {
            return Err(Error(
                "only a proposal for a post, waiting for the user's review, takes a suggestion"
                    .to_string(),
            ));
        }
        (self.notify)();
        self.proposal(id)
    }

    /// The chats with the Xsocial agent, the latest written in first.
    pub fn chats(&self) -> Result<Vec<Chat>, Error> {
        Ok(self.db.chats().list()?)
    }

    /// Starts a new, empty chat with the Xsocial agent.
    pub fn start_chat(&self) -> Result<Chat, Error> {
        let chat = self.db.chats().start()?;
        (self.notify)();
        Ok(chat)
    }

    /// A chat with its messages, and whether Claude is answering in it now; `None` for an
    /// unknown id.
    pub fn chat(&self, id: &str) -> Result<Option<ChatView>, Error> {
        let Some(chat) = self.db.chats().get(id)? else {
            return Ok(None);
        };
        Ok(Some(ChatView {
            messages: self.db.messages().for_chat(id)?,
            answering: self.assistant.is_answering(id),
            chat,
        }))
    }

    /// Writes in a chat, and has the Xsocial agent answer in the background; the window is told
    /// of each tool it calls and of its answer as they come. With a proposal (the user asked to
    /// revise it), the message carries it, shown as its card, and the agent is given all of it:
    /// the proposal, the activity it answers and the lead's notes. Refused while the agent is
    /// still answering the message before.
    pub fn send(
        &self,
        chat_id: &str,
        text: &str,
        proposal_id: Option<&str>,
    ) -> Result<Message, Error> {
        if self.db.chats().get(chat_id)?.is_none() {
            return Err(Error(format!("no chat with id {chat_id}")));
        }
        if self.assistant.is_answering(chat_id) {
            return Err(Busy.into());
        }
        let context = proposal_id
            .map(|id| self.proposal_context(id))
            .transpose()?;
        let Some(message) = self
            .db
            .messages()
            .add_with(chat_id, Role::User, text, proposal_id)?
        else {
            return Err(Error("write something to send".to_string()));
        };
        let prompt = match context {
            Some(context) => format!("{}\n\n{context}", message.text),
            None => message.text.clone(),
        };
        self.assistant
            .answer(chat_id, &prompt)
            .map_err(Error::from)?;
        (self.notify)();
        Ok(message)
    }

    // Everything about a proposal the agent needs to revise it without looking it up: the
    // proposal with its choices, the activity it answers (with the post it was on) and every
    // note about the lead, as JSON under a line saying which proposal the user means.
    fn proposal_context(&self, proposal_id: &str) -> Result<String, Error> {
        let proposal = self.proposal(proposal_id)?;
        let activity = self.db.activities().get(&proposal.activity_id)?;
        let notes = match &activity {
            Some(activity) => self.db.notes().for_lead(&activity.lead_id)?,
            None => Vec::new(),
        };
        let context = serde_json::json!({
            "proposal": proposal,
            "activity": activity,
            "leadNotes": notes,
        });
        let json = serde_json::to_string_pretty(&context)
            .map_err(|error| Error(format!("could not describe the proposal: {error}")))?;
        Ok(format!(
            "The proposal I mean (id {proposal_id}), with the activity it answers and my notes \
             about the lead:\n```json\n{json}\n```"
        ))
    }

    /// Deletes a chat and its messages. False for an unknown id.
    pub fn delete_chat(&self, id: &str) -> Result<bool, Error> {
        let deleted = self.db.chats().delete(id)?;
        (self.notify)();
        Ok(deleted)
    }

    fn proposal(&self, id: &str) -> Result<Proposal, Error> {
        self.db
            .proposals()
            .get(id)?
            .ok_or_else(|| Error(format!("no proposal with id {id}")))
    }

    // Marks the activity a proposal answers as seen, because the user acted on the proposal
    // (approved, declined, reacted…): they have seen the post, so the feed stops calling it
    // "New" and the Activity tab stops counting it. The window is told by the action itself. An
    // unknown proposal marks nothing.
    fn seen_by_acting(&self, proposal_id: &str) -> Result<(), Error> {
        let Some(proposal) = self.db.proposals().get(proposal_id)? else {
            return Ok(());
        };
        self.db.activities().mark_seen(&[proposal.activity_id])?;
        Ok(())
    }
}

// What the user made, with a comment's text trimmed; refused when the comment is empty.
//
//   Comment " Thanks! " → Comment "Thanks!"
//   Comment "   "       → "the comment is empty"
//   Reaction like       → Reaction like
fn trimmed(made: ByHand) -> Result<ByHand, Error> {
    let ByHand::Comment { text, urn } = made else {
        return Ok(made);
    };
    let text = text.trim();
    if text.is_empty() {
        return Err(Error("the comment is empty".to_string()));
    }
    Ok(ByHand::Comment {
        text: text.to_string(),
        urn,
    })
}

// Why recording `made` by hand changed nothing on `proposal`, which exists.
//
// | made              | proposal          | why                                  |
// | ----------------- | ----------------- | ------------------------------------ |
// | reaction, repost  | a reply                 | only a post is reacted to, reposted  |
// | reaction          | that reaction standing  | it is recorded already               |
// | repost            | reposted already        | a post is reposted once              |
// | comment           | that comment's URN seen | it is recorded already               |
fn by_hand_refusal(proposal: &Proposal, made: &ByHand) -> &'static str {
    match made {
        ByHand::Reaction { .. } | ByHand::Unreaction | ByHand::Repost { .. }
            if proposal.kind == ProposalKind::Reply =>
        {
            "only a post can be reacted to or reposted, not a comment"
        }
        ByHand::Reaction { .. } => "this reaction is recorded already",
        ByHand::Unreaction => "there is no reaction to take back",
        ByHand::Repost { .. } => "this post is reposted already",
        ByHand::Comment { .. } => "this comment is recorded already",
    }
}

// The local date of a moment in milliseconds, for grouping usage by day. A moment out of
// chrono's range (none the database holds) reads as 1970-01-01.
fn local_date(ms: i64) -> NaiveDate {
    DateTime::from_timestamp_millis(ms)
        .map(|moment| moment.with_timezone(&Local).date_naive())
        .unwrap_or_default()
}

#[cfg(test)]
pub mod tests {
    use std::sync::Mutex;

    use super::*;

    /// An app over a fresh in-memory database, counting how often the window was told to
    /// refresh, with a login item that only records what it was set to.
    pub fn app() -> (AppState, Arc<Mutex<usize>>) {
        let db = Arc::new(Database::open_in_memory().unwrap());
        let monitor = Arc::new(Monitor::new(db.clone(), || {}));
        let refreshes = Arc::new(Mutex::new(0));
        let counter = refreshes.clone();
        let notify: Notify = Arc::new(move || *counter.lock().unwrap() += 1);
        let login_item: LoginItem = Arc::new(|_| Ok(()));
        let app = AppState::new(
            db.clone(),
            monitor,
            knowledge(db),
            notify,
            Wake::none(),
            login_item,
            extension(),
            "1.1.0".to_string(),
            Arc::new(Updates::off()),
        );
        (app, refreshes)
    }

    // No extension bundled, and a Downloads folder of its own under the system's temporary
    // folder; src/extension.rs tests the copying itself.
    fn extension() -> Extension {
        let root = std::env::temp_dir().join(format!("xsocial-app-{}", crate::db::new_id()));
        Extension::new(root.join("bundled"), root.join("Downloads"))
    }

    // A knowledge folder of its own under the system's temporary folder.
    fn knowledge(db: Arc<Database>) -> Arc<Knowledge> {
        let root = std::env::temp_dir()
            .join(format!("xsocial-app-{}", crate::db::new_id()))
            .join("knowledge");
        Arc::new(Knowledge::open(db, root).unwrap())
    }

    #[test]
    fn adds_a_pasted_list_and_says_which_entries_were_not_profiles() {
        let (app, refreshes) = app();

        let added = app
            .add_leads("linkedin.com/in/jane,\nhttps://www.linkedin.com/in/john  acme.com")
            .unwrap();

        let urls: Vec<&str> = added
            .leads
            .iter()
            .map(|l| l.linkedin_url.as_str())
            .collect();
        assert_eq!(
            urls,
            [
                "https://www.linkedin.com/in/jane",
                "https://www.linkedin.com/in/john"
            ]
        );
        assert_eq!(added.rejected, ["acme.com"]);
        assert_eq!(*refreshes.lock().unwrap(), 1);
    }

    #[test]
    fn adds_leads_with_what_their_pages_show() {
        let (app, _) = app();
        let seen = |profile: &str, name: &str| Seen {
            profile: profile.to_string(),
            name: Some(name.to_string()),
            headline: Some("SR HR at Estarta Solutions".to_string()),
            location: Some("Egypt".to_string()),
            picture_url: None,
        };

        let added = app
            .add_seen_leads(
                "linkedin.com/in/nada acme.com",
                vec![
                    // Matched in another form than in the text.
                    seen("https://eg.linkedin.com/in/NADA/", "Nada Moussa"),
                    // Not among the profiles added: left out.
                    seen("linkedin.com/in/someone-else", "Someone"),
                ],
            )
            .unwrap();

        let nada = added.leads.first().unwrap();
        assert_eq!(nada.name.as_deref(), Some("Nada Moussa"));
        assert_eq!(nada.headline.as_deref(), Some("SR HR at Estarta Solutions"));
        assert_eq!(nada.location.as_deref(), Some("Egypt"));
        assert_eq!(added.leads.len(), 1);
        assert_eq!(added.rejected, ["acme.com"]);
        assert!(
            app.find_lead("linkedin.com/in/someone-else")
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn removes_a_lead_by_id_or_by_profile_url() {
        let (app, _) = app();
        let added = app
            .add_leads("linkedin.com/in/jane linkedin.com/in/john")
            .unwrap();
        let jane = added.leads.first().unwrap();

        assert!(app.remove_lead(&jane.id).unwrap());
        assert!(app.remove_lead("https://eg.linkedin.com/in/JOHN/").unwrap());
        assert!(!app.remove_lead("linkedin.com/in/nobody").unwrap());
        assert!(app.leads().unwrap().is_empty());
    }

    // Several at once, by id or URL, the window told once: unknown names and a lead named twice
    // count for nothing, and the rest of the list stays.
    #[test]
    fn removes_several_leads_at_once() {
        let (app, refreshes) = app();
        let added = app
            .add_leads("linkedin.com/in/jane linkedin.com/in/john linkedin.com/in/sam")
            .unwrap();
        let jane = added.leads.first().unwrap().id.clone();
        let told = *refreshes.lock().unwrap();

        let removed = app
            .remove_leads(&[
                jane.clone(),
                "https://www.linkedin.com/in/john".to_string(),
                jane,
                "linkedin.com/in/nobody".to_string(),
            ])
            .unwrap();

        assert_eq!(removed, 2);
        let left: Vec<String> = app
            .leads()
            .unwrap()
            .into_iter()
            .map(|l| l.linkedin_url)
            .collect();
        assert_eq!(left, ["https://www.linkedin.com/in/sam"]);
        assert_eq!(*refreshes.lock().unwrap(), told + 1);
    }

    #[test]
    fn reports_status_without_the_token() {
        let (app, _) = app();
        app.set_apify_token("apify_api_4bWnbAWuXzYqZfC1aBcD2eFgH3iJkL5mNoP6")
            .unwrap();
        app.add_leads("linkedin.com/in/jane").unwrap();

        let status = app.status(5).unwrap();

        assert_eq!(
            status.apify_token_hint.as_deref(),
            Some("apify_api_4b…NoP6")
        );
        assert_eq!(status.schedule, ["08:00", "13:00"]);
        assert_eq!(status.leads, 1);
        assert!(status.next_run_at.is_some());
        let json = serde_json::to_string(&status).unwrap();
        assert!(!json.contains("mNoP6x") && !json.contains("AWuXzYq"));
    }

    #[test]
    fn counts_the_queued_and_failed_schedules() {
        let (app, ids) = with_proposals();
        assert_eq!(app.status(5).unwrap().failed, 0);

        // Approved: its comment waits in the queue.
        let approved = ids.first().unwrap();
        let approval = crate::models::proposals::Approval {
            comment: Some(("Well said.".to_string(), 0)),
            reaction_at: None,
            repost_at: None,
        };
        app.db.proposals().approve(approved, &approval).unwrap();
        let status = app.status(5).unwrap();
        assert_eq!((status.queued, status.failed), (1, 0));

        // Then failed to publish.
        let comment = app
            .db
            .schedules()
            .claim(approved, Part::Comment)
            .unwrap()
            .unwrap();
        app.db
            .schedules()
            .fail(&comment.id, "Publora is down")
            .unwrap();

        let status = app.status(5).unwrap();
        assert_eq!((status.queued, status.failed), (0, 1));
    }

    #[test]
    fn has_no_next_run_while_the_automatic_runs_are_off() {
        let (app, _) = app();
        assert!(app.status(5).unwrap().auto_run);

        app.set_auto_run(false).unwrap();
        let off = app.status(5).unwrap();
        assert!(!off.auto_run);
        assert_eq!(off.next_run_at, None);

        app.set_auto_run(true).unwrap();
        assert!(app.status(5).unwrap().next_run_at.is_some());
    }

    #[test]
    fn reports_the_version_it_was_given() {
        // `app()` gives "1.1.0", as Tauri would for a copy built from the v1.1.0 release.
        let (app, _) = app();

        let status = serde_json::to_value(app.status(1).unwrap()).unwrap();

        assert_eq!(status["version"], "1.1.0");
        // `app()` updates nothing, as the dev build.
        assert_eq!(status["update"], serde_json::json!({ "state": "off" }));
    }

    #[test]
    fn refuses_a_link_pasted_as_the_apify_token() {
        let (app, _) = app();

        let error = app.set_apify_token("https://www.linkedin.com/in/jane-doe");

        assert_eq!(
            error.unwrap_err().0,
            "that looks like a link, not an Apify API token"
        );
        assert_eq!(app.db.settings().apify_token().unwrap(), None);
    }

    #[test]
    fn says_why_a_run_cannot_start() {
        let (app, _) = app();

        assert_eq!(
            app.run_now().unwrap_err().0,
            "add your Apify API token in Settings first"
        );
    }

    #[test]
    fn details_a_run_with_its_scrapes() {
        let (app, _) = app();
        let run = app.db.runs().start(None).unwrap();

        let details = app.run_details(&run.id).unwrap().unwrap();

        assert_eq!(details.run.id, run.id);
        assert!(details.scrapes.is_empty());
        assert!(app.run_details("nope").unwrap().is_none());
    }

    #[test]
    fn uploads_all_the_files_or_none() {
        let (app, _) = app();
        let disk = std::env::temp_dir().join(format!("xsocial-disk-{}", crate::db::new_id()));
        std::fs::create_dir_all(&disk).unwrap();
        for name in ["bio.md", "photo.png"] {
            std::fs::write(disk.join(name), "…").unwrap();
        }

        let refused = app.upload_knowledge_files(&[disk.join("bio.md"), disk.join("photo.png")]);
        let uploaded = app.upload_knowledge_files(&[disk.join("bio.md")]).unwrap();

        assert!(refused.unwrap_err().0.contains("not photo.png"));
        assert_eq!(uploaded.len(), 1);
        assert_eq!(app.knowledge().unwrap().files, uploaded);
    }

    #[test]
    fn saves_the_users_instructions() {
        let (app, refreshes) = app();

        app.set_instructions("Write as me, in first person.")
            .unwrap();

        let knowledge = app.knowledge().unwrap();
        assert_eq!(
            knowledge.instructions.as_deref(),
            Some("Write as me, in first person.")
        );
        assert_eq!(*refreshes.lock().unwrap(), 1);
    }

    #[test]
    fn checks_a_budget_before_saving_it() {
        let (app, refreshes) = app();

        assert!(app.set_budget(Source::Posts, 0).is_err());
        assert!(app.set_budget(Source::Reactions, 10).is_err());
        assert_eq!(*refreshes.lock().unwrap(), 0);

        app.set_budget(Source::Comments, 40).unwrap();
        app.set_collect_comments(true).unwrap();

        let status = app.status(1).unwrap();
        assert_eq!((status.posts_budget, status.comments_budget), (100, 40));
        assert!(status.collect_comments);
        assert_eq!(*refreshes.lock().unwrap(), 2);
    }

    #[test]
    fn charts_usage_day_by_day_against_the_budget() {
        let (app, _) = app();
        let run = app.db.runs().start(None).unwrap();
        let spent = crate::models::usage::Spent {
            leads: 20,
            active: 4,
            budget: 100,
            returned: 7,
            cost_usd: Some(0.014),
        };
        app.db
            .usage()
            .record(&run.id, Source::Posts, spent)
            .unwrap();

        let usage = app.usage(7).unwrap();

        assert_eq!(usage.posts.days.len(), 7);
        let today = usage.posts.days.last().unwrap();
        assert_eq!((today.used, today.demand, today.budget), (7, 7, 200));
        assert!(!usage.comments.enabled);
        assert!(usage.comments.days.iter().all(|day| day.budget == 0));
    }

    #[test]
    fn applies_launch_at_login_to_the_system_before_saving_it() {
        let db = Arc::new(Database::open_in_memory().unwrap());
        let monitor = Arc::new(Monitor::new(db.clone(), || {}));
        let refused: LoginItem = Arc::new(|_| Err("not allowed".to_string()));
        let app = AppState::new(
            db.clone(),
            monitor,
            knowledge(db),
            Arc::new(|| {}),
            Wake::none(),
            refused,
            extension(),
            "1.1.0".to_string(),
            Arc::new(Updates::off()),
        );

        assert_eq!(app.set_launch_at_login(false).unwrap_err().0, "not allowed");
        assert!(app.db.settings().launch_at_login().unwrap());
    }

    // `cargo test` builds the dev channel, which never starts at login: the saved setting (on
    // by default) reads as off, turning it on is refused without touching the system, and
    // turning it off still works.
    #[test]
    fn keeps_the_dev_build_from_starting_at_login() {
        let (app, _) = app();

        assert!(app.db.settings().launch_at_login().unwrap());
        assert!(!app.status(1).unwrap().launch_at_login);
        assert_eq!(
            app.set_launch_at_login(true).unwrap_err().0,
            "Xsocial Dev never starts at login; only the installed app does."
        );
        assert!(app.set_launch_at_login(false).is_ok());
    }

    // The extension saw the user like the lead's post 7515 on LinkedIn: its proposal, which
    // suggested only a like, is done. Seeing it again changes nothing, and a like on a post no
    // lead wrote is no error.
    #[test]
    fn records_a_like_the_extension_saw_on_a_leads_post() {
        use crate::models::activities::{Found, Kind as ActivityKind};
        use crate::models::proposals::{Action, Suggestion};

        let (app, _) = app();
        let lead = app.db.leads().add("linkedin.com/in/jane").unwrap().unwrap();
        let run = app.db.runs().start(None).unwrap();
        let scrape = app
            .db
            .scrapes()
            .start(&run.id, &lead.id, Source::Posts)
            .unwrap();
        let post = Found {
            kind: ActivityKind::Post,
            external_id: "7515".to_string(),
            url: "https://www.linkedin.com/feed/update/urn:li:activity:7515".to_string(),
            text: Some("We're hiring!".to_string()),
            occurred_at: Some(1),
            target: None,
            engagement: None,
            raw: "{}".to_string(),
        };
        app.db
            .activities()
            .record(&lead.id, &scrape.id, &[post])
            .unwrap();
        let activity = app
            .db
            .activities()
            .with_linkedin_id(ActivityKind::Post, "7515")
            .unwrap();
        let id = app
            .db
            .proposals()
            .open(&activity[0], ProposalKind::Comment)
            .unwrap()
            .unwrap()
            .id;
        let suggestion = Suggestion {
            reaction: Reaction::Like,
            action: Action::None,
            reason: "A milestone.".to_string(),
        };
        app.db.proposals().suggest(&id, &suggestion).unwrap();
        app.db.proposals().propose(&id, &[]).unwrap();
        let like = ByHand::Reaction {
            reaction: Reaction::Like,
        };

        let on_post = |id: &str, made: ByHand| {
            app.record_by_hand_on_activity(ActivityKind::Post, id, made)
                .unwrap()
        };

        let recorded = on_post("7515", like.clone());

        assert_eq!(recorded.len(), 1);
        assert_eq!(recorded[0].status, ProposalStatus::Published);
        assert_eq!(recorded[0].reaction, Some(Reaction::Like));
        // The same like seen again is recorded once: nothing new to report.
        assert!(on_post("7515", like.clone()).is_empty());
        assert_eq!(app.engagements(&activity[0]).unwrap().len(), 1);
        assert!(on_post("elsewhere", like).is_empty());
        // The same id names no lead's comment.
        let reply = ByHand::Comment {
            text: "Thanks!".to_string(),
            urn: None,
        };
        assert!(
            app.record_by_hand_on_activity(ActivityKind::Comment, "7515", reply)
                .unwrap()
                .is_empty()
        );
    }

    // A lead's post with no proposal (found before proposals existed, or still unanswered) gets
    // the engagement all the same, with no proposal to report.
    #[test]
    fn records_what_the_extension_saw_on_a_post_with_no_proposal() {
        use crate::models::activities::{Found, Kind as ActivityKind};

        let (app, _) = app();
        let lead = app.db.leads().add("linkedin.com/in/jane").unwrap().unwrap();
        let run = app.db.runs().start(None).unwrap();
        let scrape = app
            .db
            .scrapes()
            .start(&run.id, &lead.id, Source::Posts)
            .unwrap();
        let post = Found {
            kind: ActivityKind::Post,
            external_id: "7515".to_string(),
            url: "https://www.linkedin.com/feed/update/urn:li:activity:7515".to_string(),
            text: None,
            occurred_at: Some(1),
            target: None,
            engagement: None,
            raw: "{}".to_string(),
        };
        app.db
            .activities()
            .record(&lead.id, &scrape.id, &[post])
            .unwrap();
        let activity = app
            .db
            .activities()
            .with_linkedin_id(ActivityKind::Post, "7515")
            .unwrap();

        let repost = ByHand::Repost { urn: None };
        let recorded = app
            .record_by_hand_on_activity(ActivityKind::Post, "7515", repost)
            .unwrap();

        assert!(recorded.is_empty());
        let engagements = app.engagements(&activity[0]).unwrap();
        assert_eq!(engagements.len(), 1);
        assert_eq!(engagements[0].source, EngagementSource::Extension);
    }

    // An app with two of a lead's comments, each with a proposal waiting for the user.
    fn with_proposals() -> (AppState, Vec<String>) {
        use crate::models::proposals::Written;

        let (app, ids) = being_written();
        let choice = Written {
            text: "Well said.".to_string(),
            reason: "Agrees.".to_string(),
            pick: true,
        };
        for id in &ids {
            app.db
                .proposals()
                .propose(id, std::slice::from_ref(&choice))
                .unwrap();
        }
        (app, ids)
    }

    /// An app with two new comments of a lead, each with a proposal Claude is still writing.
    fn being_written() -> (AppState, Vec<String>) {
        let (app, _) = app();
        let lead = app.db.leads().add("linkedin.com/in/jane").unwrap().unwrap();
        let run = app.db.runs().start(None).unwrap();
        let scrape = app
            .db
            .scrapes()
            .start(&run.id, &lead.id, crate::models::scrapes::Source::Comments)
            .unwrap();
        let comment = |id: &str| {
            serde_json::json!({
                "id": id,
                "linkedinUrl": format!("https://www.linkedin.com/feed/update/{id}"),
                "commentary": "Congrats!",
                "createdAtTimestamp": 2_000,
                "post": { "linkedinUrl": "https://www.linkedin.com/posts/acme" }
            })
        };
        crate::monitor::store(&app.db, &scrape, &lead, &[comment("a"), comment("b")], 0).unwrap();
        let ids: Vec<String> = app
            .proposals(ProposalStatus::Writing)
            .unwrap()
            .into_iter()
            .map(|card| card.proposal.id)
            .collect();
        (app, ids)
    }

    #[test]
    fn counts_the_proposals_being_written() {
        let (app, ids) = being_written();
        assert_eq!(app.status(5).unwrap().writing, 2);

        // One fails while being written: it leaves the count for the failed ones.
        app.db.proposals().fail(&ids[0], "Claude is down").unwrap();

        let status = app.status(5).unwrap();
        assert_eq!((status.writing, status.failed_writing), (1, 1));
    }

    #[tokio::test]
    async fn queues_an_approved_proposal_a_random_gap_later() {
        let (app, ids) = with_proposals();
        let before = db::now();

        let queued = app
            .approve_proposal(&ids[0], Some("Well said!"), false)
            .await
            .unwrap();

        // At least the shortest gap later; how much later depends on the hour the test runs at
        // (after 21:00 it is the next morning), which pacing's own tests cover.
        let queued_at = queued.scheduled_at.unwrap();
        assert!(queued_at >= before + crate::pacing::MIN_GAP);
        assert_eq!(queued.text.as_deref(), Some("Well said!"));
        assert!(
            app.approve_proposal(&ids[0], Some("Again"), false)
                .await
                .is_err()
        );
    }

    #[tokio::test]
    async fn queues_a_leads_proposals_past_the_daily_limit_on_a_later_day() {
        use crate::pacing::day_of;

        let (app, ids) = with_proposals();
        assert!(app.set_daily_limit(Some(0)).is_err());
        app.set_daily_limit(Some(1)).unwrap();
        assert_eq!(app.status(5).unwrap().daily_limit, Some(1));

        // Both are the same lead's: the second goes the day after the first, at the earliest.
        let mut due = Vec::new();
        for id in &ids {
            let queued = app
                .approve_proposal(id, Some("Agreed."), false)
                .await
                .unwrap();
            due.push(queued.scheduled_at.unwrap());
        }
        let [first, second] = due[..] else {
            panic!("two were approved");
        };
        assert!(day_of(second, &Local).start >= day_of(first, &Local).end);

        app.set_daily_limit(None).unwrap();
        assert_eq!(app.status(5).unwrap().daily_limit, None);
    }

    // With scheduling off nothing is approved, to the queue or to post now: the proposal stays
    // in review for the user to engage with by hand. Turned back on, approving works again.
    #[tokio::test]
    async fn refuses_to_approve_while_scheduling_is_off() {
        let (app, ids) = with_proposals();
        app.set_scheduling(false).unwrap();
        assert!(!app.status(5).unwrap().scheduling);

        for now in [false, true] {
            let error = app
                .approve_proposal(&ids[0], Some("Agreed."), now)
                .await
                .unwrap_err();
            assert!(error.0.starts_with("scheduling is off"));
        }
        let proposal = app.db.proposals().get(&ids[0]).unwrap().unwrap();
        assert_eq!(proposal.status, ProposalStatus::Proposed);

        app.set_scheduling(true).unwrap();
        let queued = app
            .approve_proposal(&ids[0], Some("Agreed."), false)
            .await
            .unwrap();
        assert_eq!(queued.status, ProposalStatus::Queued);
    }

    // Posting now needs Publora; without it the proposal is left waiting for the user, not
    // approved into a queue it would not leave. (Publishing itself talks to Publora, so it is
    // not run in tests.)
    #[tokio::test]
    async fn refuses_to_post_now_until_publishing_is_set_up() {
        let (app, ids) = with_proposals();

        let error = app
            .approve_proposal(&ids[1], Some("Agreed."), true)
            .await
            .unwrap_err();

        assert!(error.0.starts_with("set up publishing first"));
        let proposal = app.db.proposals().get(&ids[1]).unwrap().unwrap();
        assert_eq!(proposal.status, ProposalStatus::Proposed);
    }

    // With scheduling off, a reply the user wrote on LinkedIn themselves is recorded, trimmed,
    // and publishes its proposal; a reaction to the lead's comment, or an empty reply, is not.
    // These proposals answer the lead's comments.
    #[test]
    fn records_a_reply_made_by_hand() {
        let (app, ids) = with_proposals();
        app.set_scheduling(false).unwrap();

        let like = ByHand::Reaction {
            reaction: Reaction::Like,
        };
        let manual = EngagementSource::Manual;
        let error = app.record_by_hand(&ids[0], like, manual).unwrap_err();
        assert!(error.0.starts_with("only a post can be reacted to"));
        let empty = ByHand::Comment {
            text: "  ".to_string(),
            urn: None,
        };
        assert!(app.record_by_hand(&ids[0], empty, manual).is_err());

        let reply = ByHand::Comment {
            text: " Thank you! ".to_string(),
            urn: Some("urn:li:comment:1".to_string()),
        };
        let recorded = app.record_by_hand(&ids[0], reply.clone(), manual).unwrap();
        assert_eq!(recorded.status, ProposalStatus::Published);
        assert_eq!(recorded.text.as_deref(), Some("Thank you!"));
        let engagements = app.engagements(&recorded.activity_id).unwrap();
        assert_eq!(engagements.len(), 1);
        assert_eq!(engagements[0].source, manual);

        let error = app.record_by_hand(&ids[0], reply, manual).unwrap_err();
        assert_eq!(error.0, "this comment is recorded already");
    }

    // The review lists each activity whose proposal is written, with what was done on it, until
    // the user marks it done; one still being written waits in Writing instead.
    #[test]
    fn reviews_each_written_activity_until_it_is_marked_done() {
        let (app, ids) = being_written();
        assert!(app.review().unwrap().is_empty());
        let choice = crate::models::proposals::Written {
            text: "Well said.".to_string(),
            reason: "Agrees.".to_string(),
            pick: true,
        };
        app.db.proposals().propose(&ids[0], &[choice]).unwrap();
        let reply = ByHand::Comment {
            text: "Thanks!".to_string(),
            urn: None,
        };
        app.record_by_hand(&ids[0], reply, EngagementSource::Manual)
            .unwrap();

        let review = app.review().unwrap();
        assert_eq!(review.len(), 1);
        let card = &review[0];
        assert_eq!(
            card.proposal.as_ref().map(|p| p.id.as_str()),
            Some(ids[0].as_str())
        );
        assert_eq!(card.engagements.len(), 1);
        assert!(card.schedules.is_empty());

        let done = app.mark_activity_done(&card.activity.id).unwrap();
        assert!(done.activity.done_at.is_some());
        assert!(done.activity.seen_at.is_some());
        assert!(app.review().unwrap().is_empty());
    }

    fn engage(reaction: Option<Reaction>, repost: bool, comment: Option<&str>) -> Engage {
        Engage {
            reaction,
            repost,
            comment: comment.map(str::to_string),
        }
    }

    #[test]
    fn sends_what_the_user_chose_in_the_order_it_goes_out() {
        let like = Content::Reaction {
            reaction: Reaction::Like,
        };
        let nice = Content::Comment {
            text: "Nice!".to_string(),
        };
        let all = engage(Some(Reaction::Like), true, Some(" Nice! "));

        assert_eq!(
            all.contents(ProposalKind::Comment).unwrap(),
            [like, Content::Repost, nice]
        );
        let reply = engage(None, false, Some("Thanks!"));
        assert_eq!(reply.contents(ProposalKind::Reply).unwrap().len(), 1);
        assert!(all.contents(ProposalKind::Reply).is_err());
        assert!(
            engage(None, false, Some("  "))
                .contents(ProposalKind::Comment)
                .is_err()
        );
        assert!(
            engage(None, false, None)
                .contents(ProposalKind::Comment)
                .is_err()
        );
    }

    // What the user chose for an activity is scheduled, paced, with nothing written on its
    // proposal; choosing it again schedules nothing new.
    #[tokio::test]
    async fn schedules_the_engagement_the_user_chose() {
        let (app, ids) = with_proposals();
        let before = app.db.proposals().get(&ids[0]).unwrap().unwrap();
        let reply = engage(None, false, Some(" Thank you! "));

        let card = app
            .schedule_engagement(&before.activity_id, &reply, false)
            .await
            .unwrap();

        assert_eq!(card.schedules.len(), 1);
        assert_eq!(
            card.schedules[0].content,
            Content::Comment {
                text: "Thank you!".to_string()
            }
        );
        assert_eq!(card.schedules[0].status, ScheduleStatus::Scheduled);
        let after = app.db.proposals().get(&ids[0]).unwrap().unwrap();
        assert_eq!(after.status, before.status);
        let error = app
            .schedule_engagement(&before.activity_id, &reply, false)
            .await
            .unwrap_err();
        assert_eq!(error.0, "all of it is scheduled already");
        // A lead's comment only gets a reply.
        let like = engage(Some(Reaction::Like), false, None);
        assert!(
            app.schedule_engagement(&before.activity_id, &like, false)
                .await
                .is_err()
        );
    }

    // The schedules list, filtered by status, each with its activity; a waiting one can be
    // cancelled, a failed one retried, each only then.
    #[tokio::test]
    async fn lists_cancels_and_retries_schedules() {
        let (app, ids) = with_proposals();
        app.approve_proposal(&ids[0], Some("Well said!"), false)
            .await
            .unwrap();
        let queue = [ScheduleStatus::Scheduled, ScheduleStatus::Sending];

        let waiting = app.schedules(&queue).unwrap();
        assert_eq!(waiting.len(), 1);
        assert!(waiting[0].activity.is_some());
        let comment = waiting[0].schedule.id.clone();
        assert!(app.retry_schedule(&comment).is_err());

        app.cancel_schedule(&comment).unwrap();
        assert!(app.schedules(&queue).unwrap().is_empty());
        assert_eq!(
            app.schedules(&[ScheduleStatus::Cancelled]).unwrap().len(),
            1
        );
        let error = app.cancel_schedule(&comment).unwrap_err();
        assert_eq!(error.0, "only a schedule still waiting can be cancelled");

        // Publora refused the second's comment: retrying it schedules it again, due now.
        app.approve_proposal(&ids[1], Some("Agreed."), false)
            .await
            .unwrap();
        let claimed = app
            .db
            .schedules()
            .claim(&ids[1], Part::Comment)
            .unwrap()
            .unwrap();
        app.db
            .schedules()
            .fail(&claimed.id, "Publora is down")
            .unwrap();
        app.db.proposals().fail(&ids[1], "Publora is down").unwrap();
        app.retry_schedule(&claimed.id).unwrap();
        let again = app.schedules(&queue).unwrap();
        assert_eq!(again.len(), 1);
        assert_eq!(
            app.db.proposals().get(&ids[1]).unwrap().unwrap().status,
            ProposalStatus::Queued
        );
        assert!(app.retry_schedule(&claimed.id).is_err());
    }

    // An engagement recorded by mistake can be deleted, but not one Publora made.
    #[test]
    fn deletes_an_engagement_recorded_by_mistake() {
        let (app, ids) = with_proposals();
        let reply = ByHand::Comment {
            text: "Thank you!".to_string(),
            urn: None,
        };
        let recorded = app
            .record_by_hand(&ids[0], reply, EngagementSource::Claude)
            .unwrap();
        let engagement = app.engagements(&recorded.activity_id).unwrap().remove(0);

        app.delete_engagement(&engagement.id).unwrap();

        assert!(app.engagements(&recorded.activity_id).unwrap().is_empty());
        let error = app.delete_engagement(&engagement.id).unwrap_err();
        assert_eq!(error.0, "no such engagement");
    }

    // Liking talks to Publora, so only the refusals before it are tested here; the model's
    // tests cover what a like records. These proposals answer the lead's comments.
    #[tokio::test]
    async fn refuses_to_react_to_or_repost_a_comment() {
        let (app, ids) = with_proposals();

        let error = app
            .react_proposal(&ids[0], Reaction::Celebrate)
            .await
            .unwrap_err();
        assert!(error.0.starts_with("only a post"));
        assert!(app.repost_proposal(&ids[0]).await.is_err());
        // Nothing to take back either.
        assert!(app.unreact_proposal(&ids[0]).await.is_err());

        let proposal = app.db.proposals().get(&ids[0]).unwrap().unwrap();
        assert_eq!(proposal.status, ProposalStatus::Proposed);
        assert_eq!(proposal.reaction, None);
    }

    #[tokio::test]
    async fn cancels_a_queued_comment_back_to_review() {
        let (app, ids) = with_proposals();
        app.approve_proposal(&ids[0], Some("Well said!"), false)
            .await
            .unwrap();

        let back = app.cancel_proposal(&ids[0]).unwrap();

        assert_eq!(back.status, ProposalStatus::Proposed);
        assert!(app.cancel_proposal(&ids[0]).is_err());
    }

    // Like approving with "Post now": without Publora the queued comment stays queued.
    #[tokio::test]
    async fn refuses_to_publish_a_queued_comment_now_until_publishing_is_set_up() {
        let (app, ids) = with_proposals();
        app.approve_proposal(&ids[0], Some("Well said!"), false)
            .await
            .unwrap();

        let error = app.publish_proposal_now(&ids[0]).await.unwrap_err();

        assert!(error.0.starts_with("set up publishing first"));
        let proposal = app.db.proposals().get(&ids[0]).unwrap().unwrap();
        assert_eq!(proposal.status, ProposalStatus::Queued);
    }

    #[test]
    fn counts_unseen_activities_and_proposals_to_review_for_the_tabs() {
        let (app, ids) = with_proposals();
        let status = app.status(5).unwrap();
        assert_eq!((status.unseen_activities, status.to_review), (2, 2));

        let activities: Vec<String> = app
            .proposals(ProposalStatus::Proposed)
            .unwrap()
            .into_iter()
            .map(|card| card.proposal.activity_id)
            .collect();
        assert_eq!(app.mark_seen(&activities).unwrap(), 2);
        assert_eq!(app.mark_seen(&activities).unwrap(), 0);
        app.decline_proposal(&ids[0]).unwrap();

        let status = app.status(5).unwrap();
        assert_eq!((status.unseen_activities, status.to_review), (0, 1));
    }

    #[test]
    fn refreshes_the_window_only_when_something_was_new() {
        let (app, refreshes) = app();

        app.mark_seen(&["nope".to_string()]).unwrap();

        assert_eq!(*refreshes.lock().unwrap(), 0);
    }

    #[test]
    fn shows_each_proposal_with_the_activity_it_answers() {
        let (app, _) = with_proposals();

        let cards = app.proposals(ProposalStatus::Proposed).unwrap();

        assert_eq!(cards.len(), 2);
        let activity = cards[0].activity.as_ref().unwrap();
        assert_eq!(activity.text.as_deref(), Some("Congrats!"));
    }

    #[test]
    fn shows_in_the_feed_whether_an_activity_has_a_proposal_and_reads_it_on_demand() {
        let (app, ids) = with_proposals();
        app.decline_proposal(&ids[1]).unwrap();

        let feed = app.feed(&FeedQuery::default(), 10).unwrap();

        let mut statuses: Vec<Option<ProposalStatus>> = feed
            .activities
            .iter()
            .map(|activity| activity.proposal_status)
            .collect();
        statuses.sort_by_key(|status| status.map(ProposalStatus::as_str));
        assert_eq!(
            statuses,
            [
                Some(ProposalStatus::Declined),
                Some(ProposalStatus::Proposed)
            ]
        );
        let activity = feed.activities.first().unwrap();
        let proposal = app.activity_proposal(&activity.id).unwrap().unwrap();
        assert_eq!(proposal.activity_id, activity.id);
        assert_eq!(proposal.choices.len(), 1);
        assert_eq!(app.activity_proposal("nope").unwrap(), None);
    }

    #[test]
    fn revises_a_proposal_under_review_and_refuses_a_bad_revision() {
        use crate::engagement::Revised;

        let (app, ids) = with_proposals();
        let revision = |texts: [&str; 3]| Revision {
            choices: texts
                .map(|text| Revised {
                    text: text.to_string(),
                    reason: "Asks.".to_string(),
                })
                .into(),
            pick: 2,
        };

        let revised = app
            .revise_proposal(&ids[0], revision(["Which roles?", "Remote?", "Congrats!"]))
            .unwrap();

        let texts: Vec<&str> = revised.choices.iter().map(|c| c.text.as_str()).collect();
        assert_eq!(texts, ["Which roles?", "Remote?", "Congrats!"]);
        assert!(revised.choices[1].pick);
        let empty = app.revise_proposal(&ids[0], revision(["a", " ", "c"]));
        assert_eq!(empty.unwrap_err().0, "choice 2 has no text");
        app.decline_proposal(&ids[1]).unwrap();
        assert!(
            app.revise_proposal(&ids[1], revision(["a", "b", "c"]))
                .is_err()
        );
    }

    #[test]
    fn refuses_a_suggestion_for_a_reply_or_without_a_reason() {
        // with_proposals' proposals answer comments: replies, which take no suggestion.
        let (app, ids) = with_proposals();
        let like = |reason: &str| Suggestion {
            reaction: Reaction::Like,
            action: crate::models::proposals::Action::None,
            reason: reason.to_string(),
        };

        let blank = app.suggest_proposal(&ids[0], like("  "));
        assert_eq!(blank.unwrap_err().0, "the suggestion needs a reason");
        assert!(app.suggest_proposal(&ids[0], like("A job post.")).is_err());
    }

    #[test]
    fn edits_a_note_by_hand() {
        let (app, _) = app();
        let lead = app.db.leads().add("linkedin.com/in/jane").unwrap().unwrap();
        let note = app.add_note(&lead.id, "Short.").unwrap();

        let edited = app.update_note(&note.id, "Two lines at most.").unwrap();

        assert_eq!(edited.text, "Two lines at most.");
        assert!(app.update_note(&note.id, "   ").is_err());
    }

    #[test]
    fn opens_an_empty_chat_and_refuses_what_cannot_be_sent() {
        let (app, _) = app();
        let chat = app.start_chat().unwrap();

        let view = app.chat(&chat.id).unwrap().unwrap();

        assert!(view.messages.is_empty());
        assert!(!view.answering);
        assert_eq!(app.chats().unwrap().len(), 1);
        assert_eq!(
            app.send(&chat.id, "   ", None).unwrap_err().0,
            "write something to send"
        );
        assert!(app.send("nope", "Hi", None).is_err());
        assert!(app.send(&chat.id, "Revise it", Some("nope")).is_err());
        assert!(app.delete_chat(&chat.id).unwrap());
        assert_eq!(app.chat(&chat.id).unwrap().map(|view| view.chat), None);
    }

    #[test]
    fn describes_a_proposal_in_full_for_the_agent() {
        let (app, ids) = with_proposals();

        let context = app.proposal_context(&ids[0]).unwrap();

        assert!(context.starts_with(&format!("The proposal I mean (id {})", ids[0])));
        assert!(context.contains("\"choices\""));
        assert!(context.contains("\"activity\""));
        assert!(context.contains("Congrats!"));
        assert!(context.contains("\"leadNotes\": []"));
    }

    // Approving or declining a proposal marks its activity seen, and only its own; a refused
    // action (declining one already declined) marks nothing more.
    #[tokio::test]
    async fn acting_on_a_proposal_marks_its_activity_seen() {
        let (app, ids) = with_proposals();
        assert_eq!(app.db.activities().unseen().unwrap(), 2);

        app.approve_proposal(&ids[0], Some("Well said!"), false)
            .await
            .unwrap();
        assert_eq!(app.db.activities().unseen().unwrap(), 1);

        assert!(app.decline_proposal(&ids[1]).unwrap());
        assert_eq!(app.db.activities().unseen().unwrap(), 0);
        assert!(!app.decline_proposal(&ids[1]).unwrap());
    }

    // Quiet until a comment is on its way to LinkedIn, and again once it is published.
    #[tokio::test]
    async fn is_quiet_unless_a_comment_is_being_sent() {
        let (app, ids) = with_proposals();
        assert!(app.is_quiet());

        app.approve_proposal(&ids[0], Some("Well said!"), false)
            .await
            .unwrap();
        let comment = app
            .db
            .schedules()
            .claim(&ids[0], Part::Comment)
            .unwrap()
            .unwrap();
        assert!(!app.is_quiet());

        app.db
            .proposals()
            .sent(&comment, Some("urn"), 6_000)
            .unwrap();
        assert!(app.is_quiet());
    }
}
