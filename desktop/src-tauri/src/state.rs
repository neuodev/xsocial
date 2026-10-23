//! Everything the app can be asked to do, in one place: the window's commands (`commands.rs`)
//! and the MCP server's tools (`mcp.rs`) are both thin wrappers over these methods, so a lead
//! added from Claude and one added in the window go through the same code, and either way the
//! window is told to refresh.

use std::collections::BTreeSet;
use std::fmt;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use chrono::{DateTime, Days, Local, NaiveDate, NaiveTime};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize, Serializer};
use serde_json::json;

use crate::account::{Account, Signed, Standing};
// A member's role in an org, renamed apart from a chat message's `Role` below.
use crate::analytics;
use crate::analytics::costs::{self, Costs};
use crate::apify::Apify;
use crate::assistant::{Assistant, Busy};
use crate::backup::{self, Backup};
use crate::budget::{self, ResearchDay, RunSpend};
use crate::cloud::{Invitation, Invited, Made, Member, Role as OrgRole, Session};
use crate::coverage::{self, BudgetCoverage};
use crate::db::{self, Database};
use crate::engagement::{self, Revision};
use crate::extension::{Extension, Versions};
use crate::images::{self, Picture, Sent};
use crate::knowledge::{self, Knowledge};
use crate::media::Media;
use crate::models::activities::{
    Activity, FeedPage, FeedQuery, Importance, ImportanceCounts, Kind as ActivityKind, Shelf,
};
use crate::models::blocklist::Blocked;
use crate::models::chats::Chat;
use crate::models::engagements::{
    ByHand, Content, Engagement as Engaged, Source as EngagementSource, comment_id_of, post_id_of,
};
use crate::models::images::Image;
use crate::models::leads::{Lead, Seen, canonical_url};
// The entries of a pasted list of profiles, split as the API splits them (packages/core).
use crate::models::links::Link;
use crate::models::messages::{Message, PageRef, Role};
use crate::models::notes::Note;
use crate::models::proposals::{Part, Proposal, Status as ProposalStatus, Suggestion};
use crate::models::refs::{Post, Ref};
use crate::models::researches::Research;
use crate::models::responses::{
    Content as ResponseContent, Made as ResponseMade, Person, Response,
};
use crate::models::runs::{Run, Status as RunStatus};
use crate::models::schedules::{Schedule, Status as ScheduleStatus};
use crate::models::scrapes::{Charge, Scrape};
use crate::models::settings::{
    Effort, ImportanceLevels, Model, check_apify_token, check_daily_limit, check_run_budget,
};
use crate::models::tags::{self, Tag};
use crate::models::viewings::{ProfileView, Viewed};
use crate::monitor::{Monitor, NotStarted};
use crate::page::{self, Kept, Page, Pages};
use crate::publisher::{self, NotSent};
use crate::publora::{Connection, Publora};
use crate::report::{self, Report};
use crate::research::{self, Plan, Researched};
use crate::search;
use crate::transcript::{self, Transcript};
use crate::updates::{self, Update, Updates};
use crate::writer::Writer;
use crate::{channel, schedule};
use crate::{priority, profile};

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
    /// The pages the extension's panel sent with chat messages, for the agent to read
    /// (src/page.rs).
    pages: Pages,
    /// The user's account with our API: who is signed in on this device and the org they work
    /// in (src/account.rs), shared with the background work that calls the API.
    account: Arc<Account>,
    /// This device's move to the cloud (src/backup.rs), and the writer it waits for; `None` in
    /// tests, which have nothing to move.
    moving: Option<Moving>,
    /// The leads on the list as `list_leads` and `count_leads` last read them from the API.
    listing: Mutex<Option<Arc<Listing>>>,
}

/// The leads on the org's list, and their places in the order a run checks them, as read from
/// the API at `read_at`, for searching and counting them (src/search.rs).
struct Listing {
    leads: Vec<Lead>,
    ranked: Vec<priority::Ranked>,
    read_at: Instant,
}

/// How long the leads read for searching serve before they are read again: long enough for a
/// page and its counts, asked together, to share one read; short enough that another member's
/// change shows within a moment.
const LISTING_FOR: Duration = Duration::from_secs(20);

/// The backup, and the proposal writer it lets finish before it copies.
pub struct Moving {
    pub backup: Arc<Backup>,
    pub writer: Arc<Writer>,
}

/// The move of this device's data to the cloud, as the window shows it: whether it is still
/// needed (the window shows nothing else until it is done), and where it is.
#[derive(Debug, Clone, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct BackupView {
    pub needed: bool,
    #[serde(flatten)]
    pub report: backup::Report,
}

/// Wakes the background workers when an action gives them something to do sooner than they
/// would look.
#[derive(Clone)]
pub struct Wake {
    /// The proposal writer (src/writer.rs), after a proposal is sent back to be written.
    pub writer: Notify,
    /// The publisher (src/publisher.rs), after an engagement is scheduled, a schedule retried, or
    /// Publora is set up.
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
    /// What one run may spend on Apify, in US cents: 100 for $1.00.
    pub run_budget_cents: u32,
    /// The saved Publora API key with its middle hidden; null when none is saved, in which case
    /// what is scheduled waits in the queue. The key itself is never sent.
    pub publora_key_hint: Option<String>,
    /// The LinkedIn connection comments are published as, its id in Publora
    /// ("linkedin-Tz9W5i6ZYG"); null until the user chooses one, comments waiting until then.
    pub publora_platform: Option<String>,
    /// Whether the app makes things on LinkedIn through Publora (the queue, "Post now"); off,
    /// the user reacts, reposts and comments by hand, and scheduling is refused.
    pub scheduling: bool,
    /// Whether the app reacts on its own to the posts Xsocial suggests reacting to, and reposts
    /// on its own the ones it suggests reposting; each paced like the comments.
    pub auto_react: bool,
    pub auto_repost: bool,
    /// The most proposals of one lead that go out a day through the queue; null for no limit.
    pub daily_limit: Option<u32>,
    /// Whether the window shows its advanced views, such as a proposal's transcript.
    pub advanced: bool,
    /// The Claude model the AI engine answers with, and how hard it thinks: Sonnet 5.5 and
    /// "high" until the user picks others.
    pub model: Model,
    pub effort: Effort,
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
    /// How many activities wait for the user's review, in all and at each level of importance.
    pub to_review: ToReview,
    /// This copy's version: the GitHub release's, "1.1.0", for an installed copy.
    pub version: String,
    /// Whether a newer release is out to install, as last checked (src/updates.rs).
    pub update: Update,
}

/// How many activities wait for the user's review: `total`, the Activity tab's count and To
/// review's pill's, and `by_importance`, the counts of its sub-tabs, the unranked ones with
/// medium, which add up to it; and `snoozed`, those the user snoozed out of it until later, the
/// Snoozed sub-tab's count, in none of the others:
/// `{ "total": 8, "byImportance": { "high": 2, "medium": 5, "low": 1 }, "snoozed": 3 }`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ToReview {
    pub total: i64,
    pub by_importance: ImportanceCounts,
    pub snoozed: i64,
}

/// The Analytics screen: how engagement went, day by day, oldest first, and how the list of
/// leads is doing over the same days (src/analytics/leads.rs).
#[derive(Debug, Serialize, JsonSchema)]
pub struct Analytics {
    pub days: Vec<analytics::Day>,
    pub leads: analytics::leads::Leads,
    /// The leads on the list now in each tier, as a run would order them now (src/priority.rs):
    /// the same tiers as the Runs screen and the Leads screen's tabs.
    pub tiers: priority::Tiers,
}

/// What each run spent on Apify, against the run budget, and the research the agent ran, day by
/// day, which the budget does not cover: the usage chart (src/budget.rs).
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Usage {
    /// What one run may spend, in US dollars, as set now.
    pub budget_usd: f64,
    /// What each run's checks were charged, the runs of the last days, oldest first.
    pub runs: Vec<RunSpend>,
    /// The research the agent ran on profiles (src/research.rs), day by day over the same days,
    /// today last.
    pub research: Vec<ResearchDay>,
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

/// What the user writes in a chat, with what it carries besides its text.
#[derive(Debug, Default)]
pub struct Writing {
    pub text: String,
    /// The proposal they asked to revise, given to the agent in full.
    pub proposal_id: Option<String>,
    /// The page open in Chrome, sent by the extension's panel for "@page" (src/page.rs).
    pub page: Option<Page>,
    /// The images they sent, as they arrived (src/images.rs, `receive`).
    pub images: Vec<Sent>,
}

/// An image sent with a chat message, with its bytes, for the chat to show.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct MessageImage {
    /// "image/jpeg", "image/png", "image/gif" or "image/webp".
    pub media_type: String,
    /// Its bytes, in base64: `data:{mediaType};base64,{data}` shows it.
    pub data: String,
}

/// A proposal with the activity it answers, for showing them together. `activity` is `None`
/// only if the activity was deleted, which the app never does.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ProposalCard {
    pub proposal: Proposal,
    pub activity: Option<Activity>,
}

/// A page of activities as the review shows them ([`ActivityCard`]), those to review or one
/// lead's, and the activity the next page starts at (its id, to pass back as where to start);
/// `None` after the last page.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct CardPage {
    pub activities: Vec<ActivityCard>,
    pub next: Option<String>,
}

/// A page of the proposals in one status, and the proposal the next page starts at (its id,
/// to pass back as where to start); `None` after the last page.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ProposalPage {
    pub proposals: Vec<ProposalCard>,
    pub next: Option<String>,
}

/// A lead's activity as the user reviews it: the post or comment, what Claude proposed for it
/// (`None` while it has none), what is scheduled for it, the earliest made first, what was
/// done on LinkedIn, the earliest first, and what people did in answer to the user's comments
/// among it, the earliest first.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ActivityCard {
    pub activity: Activity,
    pub proposal: Option<Proposal>,
    pub schedules: Vec<Schedule>,
    pub engagements: Vec<Engaged>,
    pub responses: Vec<Response>,
}

// The engagement the user chose for a lead's activity, and what it sends; shared with the API
// (packages/core).
pub use xsocial_core::schedules::Engage;

/// Someone who viewed the user's LinkedIn profile, as the "Who's viewed your profile" page shows
/// them, as the Chrome extension reads it there. About when is reckoned back from when the page
/// was read, to the unit LinkedIn rounds to ("Viewed 3d ago": a day). In JSON:
///
/// ```json
/// { "profile": "https://www.linkedin.com/in/ziad-khattab",
///   "headline": "EBU Solutions Architect & Business Analyst @ e&",
///   "viewedAt": 1790740800000, "precision": 86400000 }
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Viewer {
    /// Their LinkedIn profile, in any form a lead's is found by.
    pub profile: String,
    /// What they do, as the page shows it; null when it shows none.
    pub headline: Option<String>,
    /// About when they viewed it, in milliseconds.
    pub viewed_at: i64,
    /// The unit LinkedIn rounded the time to, in milliseconds: 60000 for "48m", 86400000 for "3d".
    pub precision: i64,
}

/// A lead who viewed the user's profile, with their views of it, the latest first.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct LeadViews {
    pub lead: Lead,
    pub views: Vec<ProfileView>,
}

/// A reply someone else wrote, as a post's page shows it, whole, its lines kept, as the Chrome
/// extension reads it there. In JSON:
///
/// ```json
/// { "urn": "urn:li:comment:(activity:7517479559219392512,7517935479871406081)",
///   "text": "Ahmed Ghait\nI respect your perspective, and I can see your point." }
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ShownReply {
    /// The reply, as its URN on LinkedIn.
    pub urn: String,
    /// Its text as the page shows it.
    pub text: String,
}

/// What a LinkedIn notification tells of a response to one of the user's comments, as the Chrome
/// extension reads it on the notifications page ("Jane Doe liked your comment."). In JSON:
///
/// ```json
/// { "commentUrn": "urn:li:comment:(ugcPost:7516386688269733891,7516610787713548288)",
///   "commentText": "Well said, Jane! See you…",
///   "response": { "part": "reaction", "reaction": "like" },
///   "by": { "name": "Jane Doe", "url": "https://www.linkedin.com/in/jane-doe" },
///   "madeAt": 1791000000000 }
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Notified {
    /// The user's comment answered, as LinkedIn names it, with the post it is on.
    pub comment_urn: String,
    /// The comment's text as the notification shows it, perhaps cut short ("…"); null when it
    /// shows none.
    pub comment_text: Option<String>,
    /// What was made in answer to it.
    pub response: ResponseContent,
    /// Who made it.
    pub by: Person,
    /// About when, in milliseconds, as the notification tells it ("12m" ago).
    pub made_at: i64,
}

impl Notified {
    // Its texts trimmed, a comment text left empty read as none; refused, with why, for a URN
    // that names no comment, nobody's name, or an empty reply.
    //
    //   comment_text "  "        → None
    //   by.name " Jane Doe "     → "Jane Doe"
    //   reply text "   "         → refused: the reply is empty
    fn trimmed(self) -> Result<Self, Error> {
        let Self {
            comment_urn,
            comment_text,
            response,
            by,
            made_at,
        } = self;
        if comment_id_of(&comment_urn).is_none() {
            return Err(Error(format!("{comment_urn} names no comment")));
        }
        let name = by.name.trim();
        if name.is_empty() {
            return Err(Error("who answered has no name".to_string()));
        }
        let response = match response {
            ResponseContent::Reply { text, urn } => {
                if comment_id_of(&urn).is_none() {
                    return Err(Error(format!("the reply's {urn} names no comment")));
                }
                let text = text.trim();
                if text.is_empty() {
                    return Err(Error("the reply is empty".to_string()));
                }
                ResponseContent::Reply {
                    text: text.to_string(),
                    urn,
                }
            }
            reaction @ ResponseContent::Reaction { .. } => reaction,
        };
        Ok(Self {
            comment_urn,
            comment_text: comment_text
                .map(|text| text.trim().to_string())
                .filter(|text| !text.is_empty()),
            response,
            by: Person {
                name: name.to_string(),
                url: by.url,
            },
            made_at,
        })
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

/// A page of the schedules in some statuses, and the schedule the next page starts at (its id,
/// to pass back as where to start); `None` after the last page.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SchedulePage {
    pub schedules: Vec<ScheduleCard>,
    pub next: Option<String>,
}

/// A run with its report (src/report.rs: how far its budget went, by tier, and what it found)
/// and how many scrapes it made, listed by run_checks: per lead and source, what was found and
/// how much was new, or why it failed.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RunDetails {
    pub run: Run,
    pub report: Report,
    /// How many scrapes it made, each listed by run_checks a page at a time.
    pub checks: u32,
}

/// A page of the runs, the latest first, and the run the next page starts at (its id, to pass
/// back as where to start); `None` after the last page.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RunPage {
    pub runs: Vec<Run>,
    pub next: Option<String>,
}

/// A page of a run's scrapes, and the scrape the next page starts at (its id, to pass back as
/// where to start); `None` after the last page.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct CheckPage {
    pub scrapes: Vec<Scrape>,
    pub next: Option<String>,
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
        account: Arc<Account>,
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
            pages: Pages::default(),
            account,
            moving: None,
            listing: Mutex::new(None),
        }
    }

    /// The state with this device's move to the cloud (src/lib.rs, `setup`).
    pub fn moving(self, moving: Moving) -> Self {
        Self {
            moving: Some(moving),
            ..self
        }
    }

    /// This copy's version, "1.1.0": the GitHub release's for an installed copy.
    pub fn version(&self) -> &str {
        &self.version
    }

    // --- The account (src/account.rs) -----------------------------------------------------------
    //
    // Who is signed in on this device, their orgs, and the org they work in. Every change tells
    // the window to fetch again. The session's token never leaves the native side; an org's
    // invitation code is answered once, to the admin who made it, to pass on.

    /// Where this device stands: signed out, signed in (as whom), or unreachable.
    pub async fn account(&self) -> Result<Standing, Error> {
        self.account.standing().await
    }

    /// Whether someone is signed in on this device, asking no server: MCP refuses its tools
    /// otherwise (mcp.rs).
    pub fn is_signed_in(&self) -> bool {
        self.account.presence().signed_in()
    }

    /// Whether the device is held while its data moves to the cloud (backup.rs): MCP refuses its
    /// tools then too, and the window shows only the backup.
    pub fn is_held(&self) -> bool {
        self.account.presence().held()
    }

    /// Signs in with `email` and `password`.
    pub async fn sign_in(&self, email: &str, password: &str) -> Result<Signed, Error> {
        let signed = self.account.sign_in(email, password).await?;
        self.after_sign_in();
        Ok(signed)
    }

    /// What the invitation `code` is for: whom, and which org, if any.
    pub async fn look_up_invitation(&self, code: &str) -> Result<Invited, Error> {
        self.account.look_up_invitation(code).await
    }

    /// Accepts the invitation `code` with `password`, signed in: creates the account it is made
    /// out to, or signs in to it, and joins its org, if it has one.
    pub async fn accept_invitation(&self, code: &str, password: &str) -> Result<Signed, Error> {
        let signed = self.account.accept_invitation(code, password).await?;
        self.after_sign_in();
        Ok(signed)
    }

    // Someone just signed in: the window fetches again, and the writer and the publisher, which
    // waited while no one was, take up what waits (the scheduler looks again within a minute).
    fn after_sign_in(&self) {
        (self.notify)();
        (self.wake.writer)();
        (self.wake.publisher)();
    }

    // --- The move to the cloud (src/backup.rs) --------------------------------------------------
    //
    // Once, after the update that brings the cloud: until this device's data is in the cloud,
    // the window shows only the backup, the background work holds still and MCP refuses.

    /// Whether this device's data has still to move to the cloud, and where its backup is.
    pub fn backup(&self) -> BackupView {
        match &self.moving {
            Some(moving) => BackupView {
                needed: moving.backup.needed(),
                report: moving.backup.report(),
            },
            None => BackupView {
                needed: false,
                report: backup::Report {
                    status: backup::Status::Done,
                    tables: Vec::new(),
                },
            },
        }
    }

    /// Moves this device's data into the org it works in: waits for the work under way, copies
    /// the database, sends the copy and verifies it, as src/backup.rs says, reporting as it goes
    /// (`backup`); resumes where a run before stopped. Once done, the background work takes up
    /// what waits. Refused while signed out or before an org is chosen.
    pub async fn back_up(&self) -> Result<(), Error> {
        self.check_back_up()?;
        let (Some(moving), Some(to)) = (&self.moving, self.account.importing()) else {
            return Ok(());
        };
        moving.backup.run(|| self.busy(moving), &to).await;
        if !moving.backup.needed() {
            self.after_sign_in();
        }
        Ok(())
    }

    /// Whether the backup can start: refused, with what to do, while signed out or before an org
    /// is chosen, for the window to say so at once.
    pub fn check_back_up(&self) -> Result<(), Error> {
        if self.account.importing().is_none() {
            return Err(Error(
                "Sign in, and choose the org your data goes to, first.".to_string(),
            ));
        }
        Ok(())
    }

    /// The work under way that the backup lets finish first.
    fn busy(&self, moving: &Moving) -> Vec<backup::Busy> {
        [
            (backup::Busy::Run, self.monitor.is_running()),
            (backup::Busy::Writer, moving.writer.is_writing()),
            (
                backup::Busy::Publisher,
                self.db.schedules().sending().unwrap_or(true),
            ),
            (backup::Busy::Chat, self.assistant.is_answering_any()),
        ]
        .into_iter()
        .filter_map(|(busy, under_way)| under_way.then_some(busy))
        .collect()
    }

    /// Signs this device out.
    pub async fn sign_out(&self) -> Result<(), Error> {
        self.account.sign_out().await?;
        (self.notify)();
        Ok(())
    }

    /// Works in `org` from now on, on this device.
    pub async fn switch_org(&self, org: &str) -> Result<Signed, Error> {
        let signed = self.account.switch_org(org).await?;
        (self.notify)();
        Ok(signed)
    }

    /// Creates the org `name`, which the user runs, and works in it.
    pub async fn create_org(&self, name: &str) -> Result<Signed, Error> {
        let signed = self.account.create_org(name).await?;
        (self.notify)();
        Ok(signed)
    }

    /// Joins an org with its invitation `code`, and works in it.
    pub async fn join_org(&self, code: &str) -> Result<Signed, Error> {
        let signed = self.account.join_org(code).await?;
        (self.notify)();
        Ok(signed)
    }

    /// The members of `org`, which the user is a member of.
    pub async fn org_members(&self, org: &str) -> Result<Vec<Member>, Error> {
        self.account.members(org).await
    }

    /// Gives `user` the role `role` in `org`; admins only.
    pub async fn set_member_role(&self, org: &str, user: &str, role: OrgRole) -> Result<(), Error> {
        self.account.set_role(org, user, role).await?;
        (self.notify)();
        Ok(())
    }

    /// Removes `user` from `org`, or leaves it when `user` is the user.
    pub async fn remove_member(&self, org: &str, user: &str) -> Result<(), Error> {
        self.account.remove_member(org, user).await?;
        (self.notify)();
        Ok(())
    }

    /// Makes an invitation to `org` for `email` with `role`, and its code, for the admin to pass
    /// on.
    pub async fn invite(&self, org: &str, email: &str, role: OrgRole) -> Result<Made, Error> {
        let made = self.account.invite(org, email, role).await?;
        (self.notify)();
        Ok(made)
    }

    /// `org`'s open invitations, without their codes; admins only.
    pub async fn org_invitations(&self, org: &str) -> Result<Vec<Invitation>, Error> {
        self.account.invitations(org).await
    }

    /// Takes back `org`'s invitation `id`; admins only.
    pub async fn revoke_invitation(&self, org: &str, id: &str) -> Result<(), Error> {
        self.account.revoke(org, id).await?;
        (self.notify)();
        Ok(())
    }

    /// The user's sessions, this device's marked current.
    pub async fn sessions(&self) -> Result<Vec<Session>, Error> {
        self.account.sessions().await
    }

    /// Ends one of the user's sessions.
    pub async fn end_session(&self, id: &str) -> Result<(), Error> {
        self.account.end_session(id).await?;
        (self.notify)();
        Ok(())
    }

    /// Changes the password, given the current one; every other device is signed out.
    pub async fn change_password(&self, current: &str, password: &str) -> Result<(), Error> {
        self.account.change_password(current, password).await?;
        (self.notify)();
        Ok(())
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

    /// Every lead on the org's list, oldest first.
    pub async fn leads(&self) -> Result<Vec<Lead>, Error> {
        self.account.remote()?.leads().await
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
    pub async fn find_lead(&self, url: &str) -> Result<Option<Lead>, Error> {
        self.account.remote()?.find_lead(url).await
    }

    /// A page of the leads on the list that match `query`, oldest first or in the order a run
    /// checks them (src/search.rs): only some profiles, words, a regular expression, a tier or a
    /// band of importance, a page at a time. Refused, saying why, for a regular expression that
    /// does not parse.
    pub async fn list_leads(&self, query: &search::Query) -> Result<search::Page, Error> {
        let listing = self.listing().await?;
        search::select(listing.leads.clone(), &listing.ranked, query).map_err(Error)
    }

    /// How many leads match `query` in each tier and band of importance, its own tier and
    /// importance left aside (src/search.rs): the Leads screen's tabs.
    pub async fn count_leads(&self, query: &search::Query) -> Result<search::Counts, Error> {
        let listing = self.listing().await?;
        search::counts(&listing.leads, &listing.ranked, query).map_err(Error)
    }

    // The leads on the list, and the order a run would check them in now, with their tiers and
    // bands (src/priority.rs), as `list_leads` and `count_leads` search them: read from the API
    // (every lead, the candidates, the tags) at most once every LISTING_FOR, as the Leads screen
    // asks for a page and its counts together, and afresh after any change made here.
    async fn listing(&self) -> Result<Arc<Listing>, Error> {
        if let Some(listing) = self.lock_listing().as_ref()
            && listing.read_at.elapsed() < LISTING_FOR
        {
            return Ok(listing.clone());
        }
        let remote = self.account.remote()?;
        let leads = remote.leads().await?;
        let candidates = remote.candidates().await?;
        let ranked_tags = remote.ranked_tags().await?;
        let now = db::now();
        let listing = Arc::new(Listing {
            leads,
            ranked: priority::ranked(candidates, &ranked_tags, now, &Local),
            read_at: Instant::now(),
        });
        *self.lock_listing() = Some(listing.clone());
        Ok(listing)
    }

    // Forgets the leads read for searching, after a change to them, their tags or the tags'
    // ranks, so the next search reads them again.
    fn changed_leads(&self) {
        *self.lock_listing() = None;
        (self.notify)();
    }

    fn lock_listing(&self) -> std::sync::MutexGuard<'_, Option<Arc<Listing>>> {
        // A poisoned lock still holds a whole value: it is only ever replaced.
        self.listing
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// A lead's profile (src/profile.rs): where it stands in the order a run checks leads, what
    /// it did and what the user did with it, how it answered, its activity over a year and by
    /// importance, what checking it cost, and its latest activities, each as the review shows
    /// it. Refused for an unknown id; a lead off the list has a profile, with no standing.
    pub fn lead_profile(&self, id: &str) -> Result<profile::Profile, Error> {
        let Some(lead) = self.db.leads().get(id)? else {
            return Err(Error("no such lead".to_string()));
        };
        let cards = self
            .db
            .activities()
            .for_lead(id)?
            .into_iter()
            .map(|activity| self.card(activity))
            .collect::<Result<Vec<_>, _>>()?;
        let now = db::now();
        let candidates = self.db.leads().candidates(now)?;
        let candidate = candidates
            .iter()
            .find(|candidate| candidate.lead_id == id)
            .cloned();
        let ranked_tags = self.db.tags().ranked()?;
        let ranked = priority::ranked(candidates, &ranked_tags, now, &Local);
        // Every check's charge, this lead's kept: the even shares of the runs that asked about
        // every lead at once are worked out over all their leads.
        let charges: Vec<Charge> = self
            .db
            .scrapes()
            .lead_charges_since(0)?
            .into_iter()
            .filter(|charge| charge.lead_id == id)
            .collect();
        let facts = profile::Facts {
            ranked: &ranked,
            candidate: candidate.as_ref(),
            charges: &charges,
        };
        let today = Local::now().date_naive();
        Ok(profile::profile(lead, &cards, &facts, today, &Local))
    }

    /// A page of a lead's activities, the latest done first, each as the review shows it: up to
    /// `limit`, from the activity `from` on (the latest when `None`), with the one the next page
    /// starts at (models::activities::Activities::for_lead_page). Whether or not the lead is
    /// still on the list.
    pub fn lead_activities(
        &self,
        lead_id: &str,
        from: Option<&str>,
        limit: u32,
    ) -> Result<CardPage, Error> {
        let (activities, next) = self.db.activities().for_lead_page(lead_id, from, limit)?;
        let activities = activities
            .into_iter()
            .map(|activity| self.card(activity))
            .collect::<Result<_, Error>>()?;
        Ok(CardPage { activities, next })
    }

    /// Adds every profile in `text`: one per line, or separated by spaces or commas, as pasted
    /// from a spreadsheet. A profile already on the list comes back as it is; blank entries are
    /// ignored.
    pub async fn add_leads(&self, text: &str) -> Result<Added, Error> {
        self.add_seen_leads(text, Vec::new()).await
    }

    /// The profiles the user never wants as leads, the latest blocked first.
    pub async fn blocklist(&self) -> Result<Vec<Blocked>, Error> {
        self.account.remote()?.blocklist().await
    }

    /// Puts every profile in `text` (as [`Self::add_leads`] reads it) on the blocklist, so it
    /// cannot be added as a lead, from anywhere, until it is taken off. One that is a lead now is
    /// taken off the list of leads too; its collected activity is kept.
    pub async fn block_profiles(&self, text: &str) -> Result<BlockedAdded, Error> {
        let result = self.account.remote()?.block(text).await?;
        self.changed_leads();
        Ok(result)
    }

    /// Takes a profile, in any form, off the blocklist, so it can be added again; it is not added
    /// back by this. False when it was not on it.
    pub async fn unblock_profile(&self, profile: &str) -> Result<bool, Error> {
        let removed = self.account.remote()?.unblock(profile).await?;
        (self.notify)();
        Ok(removed)
    }

    /// Adds the profiles in `text`, as [`Self::add_leads`] does, and remembers what their pages
    /// show about them (`seen`), so their name, headline and picture are there before the next
    /// run. Details only fill what is not known yet. Details for a profile that was not added
    /// (not in `text`, or not a profile) are left out.
    pub async fn add_seen_leads(&self, text: &str, seen: Vec<Seen>) -> Result<Added, Error> {
        let added = self.account.remote()?.add_leads(text, &seen).await?;
        self.changed_leads();
        Ok(added)
    }

    /// Takes a lead off the list, named by its id or by its profile URL in any form. Their
    /// activities are kept, so adding them back restores their history. False when no lead on
    /// the list matches.
    pub async fn remove_lead(&self, lead: &str) -> Result<bool, Error> {
        Ok(self.remove_leads(&[lead.to_string()]).await? == 1)
    }

    /// Takes several leads off the list at once, each named as `remove_lead` takes it, and tells
    /// the window once. Returns how many were removed; names that match no lead on the list
    /// (never added, removed already, named twice) count for nothing. A member removes only
    /// their own leads; an admin, anyone's.
    ///
    /// `["<jane's id>", "linkedin.com/in/john", "linkedin.com/in/nobody"]` → 2
    pub async fn remove_leads(&self, leads: &[String]) -> Result<usize, Error> {
        let removed = self.account.remote()?.remove_leads(leads).await?;
        self.changed_leads();
        Ok(removed)
    }

    pub fn feed(&self, query: &FeedQuery, limit: u32) -> Result<FeedPage, Error> {
        Ok(self.db.activities().feed(query, limit)?)
    }

    /// How many activities the feed holds at each level of importance, the unranked ones with
    /// medium, for a kind (every kind when `None`) and some leads (every lead when empty)
    /// (models::activities::Activities::count_feed_by_importance).
    pub fn count_feed(
        &self,
        kind: Option<ActivityKind>,
        lead_ids: &[String],
    ) -> Result<ImportanceCounts, Error> {
        Ok(self
            .db
            .activities()
            .count_feed_by_importance(kind, lead_ids)?)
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
    pub async fn status(&self, recent: u32) -> Result<Status, Error> {
        let next = schedule::next_slot(Local::now().naive_local());
        let remote = self.account.remote()?;
        let org = remote.org_settings().await?;
        let runs = remote.runs(None, recent.max(1)).await?.runs;
        let auto_run = org.auto_run_since.is_some();
        let engine = remote.member_settings().await?.engine();
        Ok(Status {
            // A run under way is the latest: the org runs one at a time.
            running: runs
                .first()
                .filter(|run| run.status == RunStatus::Running)
                .cloned(),
            recent: runs.into_iter().take(recent as usize).collect(),
            // The next slot is always after now, so after the runs were last turned on: on, it
            // runs; off, there is none.
            next_run_at: schedule::to_epoch_ms(next).filter(|_| auto_run),
            auto_run,
            schedule: schedule::TIMES
                .iter()
                .map(|(hour, minute)| format!("{hour:02}:{minute:02}"))
                .collect(),
            apify_token_hint: org.secrets.apify_token,
            // Off in a copy that never starts at login (the dev build), whatever is saved.
            launch_at_login: channel::CURRENT.starts_at_login()
                && self.db.settings().launch_at_login()?,
            collect_comments: org.collect_comments,
            scheduling: self.db.settings().scheduling()?,
            auto_react: self.db.settings().auto_react()?,
            auto_repost: self.db.settings().auto_repost()?,
            daily_limit: self.db.settings().daily_limit()?,
            advanced: self.db.settings().advanced()?,
            model: engine.model,
            effort: engine.effort,
            run_budget_cents: org.run_budget_cents,
            publora_key_hint: org.secrets.publora_key,
            publora_platform: self.db.settings().publora_platform()?,
            writing: remote.count_proposals(ProposalStatus::Writing).await?,
            failed_writing: remote.count_proposals(ProposalStatus::Failed).await?,
            queued: self
                .db
                .schedules()
                .count(&[ScheduleStatus::Scheduled, ScheduleStatus::Sending])?,
            failed: self.db.schedules().count(&[ScheduleStatus::Failed])?,
            leads: self.listing().await?.leads.len(),
            to_review: self.to_review()?,
            version: self.version.clone(),
            update: self.updates.state(),
        })
    }

    /// A page of the runs, the latest first: up to `limit`, from the run `from` on (the latest
    /// when `None`), with the one the next page starts at (models::runs::Runs::page).
    pub async fn runs(&self, from: Option<&str>, limit: u32) -> Result<RunPage, Error> {
        let page = self.account.remote()?.runs(from, limit).await?;
        Ok(RunPage {
            runs: page.runs,
            next: page.next,
        })
    }

    /// A run, its report and how many scrapes it made; `None` for an unknown id. The scrapes
    /// themselves come a page at a time ([`Self::run_checks`]).
    pub async fn run_details(&self, run_id: &str) -> Result<Option<RunDetails>, Error> {
        let remote = self.account.remote()?;
        let Some(run) = remote.run(run_id).await? else {
            return Ok(None);
        };
        let scrapes = remote.all_scrapes(run_id).await?;
        Ok(Some(RunDetails {
            report: report::report(&run, &scrapes),
            run,
            checks: u32::try_from(scrapes.len()).unwrap_or(u32::MAX),
        }))
    }

    /// A page of a run's scrapes, in the order they started: up to `limit`, from the scrape
    /// `from` on (the first when `None`), with the one the next page starts at
    /// (models::scrapes::Scrapes::page_for_run).
    pub async fn run_checks(
        &self,
        run_id: &str,
        from: Option<&str>,
        limit: u32,
    ) -> Result<CheckPage, Error> {
        let page = self.account.remote()?.scrapes(run_id, from, limit).await?;
        Ok(CheckPage {
            scrapes: page.scrapes,
            next: page.next,
        })
    }

    /// Starts a manual run in the background and returns at once. Fails straight away when it
    /// cannot start: no Apify token, no lead, or a run already in progress.
    pub async fn run_now(&self) -> Result<(), Error> {
        self.monitor.check().await?;
        let monitor = self.monitor.clone();
        tauri::async_runtime::spawn(async move {
            let _ = monitor.run(None).await;
        });
        Ok(())
    }

    /// How engagement went over the last `days` days (today included, the last): for each local
    /// day, the activities collected and what became of their proposals so far
    /// (src/analytics.rs); and the list of leads over the same days: how much of it was active,
    /// was engaged with and responded, and its growth week by week (src/analytics/leads.rs); and
    /// how many of the leads are in each tier now (src/priority.rs).
    pub async fn analytics(&self, days: u32) -> Result<Analytics, Error> {
        let today = Local::now().date_naive();
        let first = today
            .checked_sub_days(Days::new(u64::from(days.saturating_sub(1))))
            .unwrap_or(today);
        let since = schedule::to_epoch_ms(first.and_time(NaiveTime::MIN)).unwrap_or(0);
        let collected = self.db.activities().collected_since(since)?;
        let standings = self.db.leads().standings(since)?;
        Ok(Analytics {
            days: analytics::days(&collected, first, today, &Local),
            leads: analytics::leads::leads(&standings, today, &Local),
            tiers: priority::Tiers::count(
                self.listing().await?.ranked.iter().map(|lead| lead.tier),
            ),
        })
    }

    /// What checking the leads cost on Apify against what it brought, by day, week and month
    /// (src/analytics/costs.rs): read from the oldest period the costs can show, the first of the
    /// month eleven months back.
    pub fn costs(&self) -> Result<Costs, Error> {
        let today = Local::now().date_naive();
        let first = costs::first_day(today).and_time(NaiveTime::MIN);
        let since = schedule::to_epoch_ms(first).unwrap_or(0);
        let charges = self.db.scrapes().lead_charges_since(since)?;
        let posted = self.db.activities().posted_since(since)?;
        let responded = self.db.responses().by_leads_since(since)?;
        let facts = costs::Facts {
            charges: &charges,
            posted: &posted,
            responded: &responded,
        };
        Ok(costs::costs(&facts, today, &Local))
    }

    /// How far the run budget went in the runs of the last `days` days (today included): each
    /// tier's leads a run checked against those it planned, run by run, and what run budget would
    /// check each tier in full, from what checks cost over those days, with how much of each the
    /// budget as set now covers (src/coverage.rs).
    pub fn coverage(&self, days: u32) -> Result<BudgetCoverage, Error> {
        let since = days_ago_ms(days);
        let runs = self.db.runs().planned_since(since)?;
        let scrapes = self.db.scrapes().tiered_since(since)?;
        let budget_usd = f64::from(self.db.settings().run_budget_cents()?) / 100.0;
        Ok(coverage::coverage(&runs, &scrapes, budget_usd))
    }

    /// What each run of the last `days` days (today included) spent on Apify, against the run
    /// budget, and the research the agent ran, day by day (src/budget.rs). A run's spending is
    /// what Apify charged for each of its leads' checks, and for the runs before runs checked
    /// leads one by one, for each of their sources.
    pub fn usage(&self, days: u32) -> Result<Usage, Error> {
        let today = Local::now().date_naive();
        let first = today
            .checked_sub_days(Days::new(u64::from(days.saturating_sub(1))))
            .unwrap_or(today);
        let dates: Vec<NaiveDate> = first.iter_days().take_while(|day| *day <= today).collect();
        let since = days_ago_ms(days);
        let mut charges = self.db.scrapes().charges_since(since)?;
        charges.extend(self.db.usage().charges_since(since)?);
        let research = self.db.researches().since(since)?;
        Ok(Usage {
            budget_usd: f64::from(self.db.settings().run_budget_cents()?) / 100.0,
            runs: budget::run_spend(&self.db.runs().since(since)?, &charges),
            research: budget::research_daily(&research, &dates, local_date),
        })
    }

    /// Researches a LinkedIn profile, a lead or anyone, through Apify on the user's account
    /// (src/research.rs): its details, recent posts and recent comments, as asked, each at most
    /// [`research::MAX_ITEMS`]. Records what it asked and cost, for the usage chart, and returns
    /// what it found; a part that failed is named in it, beside the others. Refused without an
    /// Apify token, for what is not a profile, and for nothing asked.
    pub async fn research_profile(&self, plan: Plan) -> Result<Researched, Error> {
        let remote = self.account.remote()?;
        let Some(token) = remote.apify_token().await? else {
            return Err(Error(
                "add your Apify API token in Settings first".to_string(),
            ));
        };
        let Some(profile_url) = canonical_url(&plan.profile_url) else {
            return Err(Error(format!(
                "not a LinkedIn profile: {}",
                plan.profile_url
            )));
        };
        let plan = Plan {
            profile_url,
            posts: plan.posts.min(research::MAX_ITEMS),
            comments: plan.comments.min(research::MAX_ITEMS),
            ..plan
        };
        if !plan.details && plan.posts == 0 && plan.comments == 0 {
            return Err(Error(
                "ask for the profile's details, its posts or its comments".to_string(),
            ));
        }
        let apify = Apify::with_timeout(token, research::RUN_TIMEOUT);
        let found = research::research(&apify, &plan, db::now()).await;
        remote
            .record_research(&Research {
                profile_url: plan.profile_url,
                details: plan.details,
                posts: plan.posts,
                comments: plan.comments,
                returned: found.returned,
                cost_usd: found.cost_usd,
                created_at: 0,
            })
            .await?;
        (self.notify)();
        Ok(found)
    }

    /// Turns collecting the leads' comments on or off, from the next run on.
    pub async fn set_collect_comments(&self, enabled: bool) -> Result<(), Error> {
        self.change_org_settings(json!({ "collectComments": enabled }))
            .await
    }

    /// Turns giving every post its suggested reaction on its own, before the user reviews it, on
    /// or off, for the proposals written from now on. Those scheduled already stay in the queue,
    /// to cancel there (Schedules) if the user no longer wants them.
    pub fn set_auto_react(&self, enabled: bool) -> Result<(), Error> {
        self.db.settings().set_auto_react(enabled)?;
        (self.notify)();
        Ok(())
    }

    /// Turns reposting on its own the posts Xsocial suggests reposting on or off, as
    /// [`Self::set_auto_react`] does for reactions.
    pub fn set_auto_repost(&self, enabled: bool) -> Result<(), Error> {
        self.db.settings().set_auto_repost(enabled)?;
        (self.notify)();
        Ok(())
    }

    /// Picks the Claude model the AI engine answers with, from the next proposal it writes and
    /// the next message of a chat on; one under way finishes with the model it started with.
    pub async fn set_model(&self, model: Model) -> Result<(), Error> {
        self.change_member_settings(json!({ "model": model })).await
    }

    /// Picks how hard the AI engine thinks, as [`Self::set_model`] picks its model.
    pub async fn set_effort(&self, effort: Effort) -> Result<(), Error> {
        self.change_member_settings(json!({ "effort": effort }))
            .await
    }

    // Changes the user's own settings in the org named in `change`, and tells the window.
    async fn change_member_settings(&self, change: serde_json::Value) -> Result<(), Error> {
        self.account
            .remote()?
            .change_member_settings(change)
            .await?;
        (self.notify)();
        Ok(())
    }

    /// Turns making things on LinkedIn through Publora on or off. Off, the queue pauses (what is
    /// scheduled waits for it to be turned back on), nothing new can be scheduled or sent at once,
    /// and nothing is planned on its own; what the user makes by hand meanwhile cancels the same
    /// part waiting, so it never goes out twice. Back on, the queue picks up where it stopped.
    pub fn set_scheduling(&self, enabled: bool) -> Result<(), Error> {
        self.db.settings().set_scheduling(enabled)?;
        (self.notify)();
        (self.wake.publisher)();
        Ok(())
    }

    /// Turns the automatic runs at 8am and 1pm on or off; Run now works either way. Turned
    /// back on, they start with the next slot: one that passed while they were off is skipped.
    pub async fn set_auto_run(&self, enabled: bool) -> Result<(), Error> {
        self.change_org_settings(json!({ "autoRun": enabled }))
            .await
    }

    // Changes the org's settings named in `change` (admins only), and tells the window.
    async fn change_org_settings(&self, change: serde_json::Value) -> Result<(), Error> {
        self.account.remote()?.change_org_settings(change).await?;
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
    /// limit (`None`). From now on: what is scheduled or planned next is paced by it, and the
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

    /// Sets what one run may spend on Apify, in US cents (100 for $1.00), from the next run on.
    /// Refused, with why, below $0.10 or above $50.00.
    pub async fn set_run_budget(&self, cents: u32) -> Result<(), Error> {
        if let Some(problem) = check_run_budget(cents) {
            return Err(Error(problem));
        }
        self.change_org_settings(json!({ "runBudgetCents": cents }))
            .await
    }

    /// Saves the org's Apify token (admins only); an empty one clears it.
    pub async fn set_apify_token(&self, token: &str) -> Result<(), Error> {
        if let Some(problem) = check_apify_token(token) {
            return Err(Error(problem.to_string()));
        }
        self.set_secret("apify-token", token.trim()).await
    }

    // Sets the org's secret `name` to `value` (admins only), or clears it when empty, and tells
    // the window.
    async fn set_secret(&self, name: &str, value: &str) -> Result<(), Error> {
        let remote = self.account.remote()?;
        if value.is_empty() {
            remote.clear_secret(name).await?;
        } else {
            remote.set_secret(name, value).await?;
        }
        (self.notify)();
        Ok(())
    }

    /// Saves the Publora API key schedules are sent with; an empty one clears it.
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
    pub async fn knowledge(&self) -> Result<knowledge::View, Error> {
        let instructions = self.account.remote()?.member_settings().await?.instructions;
        Ok(knowledge::View {
            instructions,
            ..self.knowledge.view()?
        })
    }

    /// Saves the user's instructions, which everything written for them follows from the next
    /// proposal or message on; empty ones clear them.
    pub async fn set_instructions(&self, text: &str) -> Result<(), Error> {
        let text = text.trim();
        let instructions = (!text.is_empty()).then_some(text);
        self.change_member_settings(json!({ "instructions": instructions }))
            .await
    }

    /// What the user said each level of importance means, which Claude ranks every activity by.
    pub fn importance_levels(&self) -> Result<ImportanceLevels, Error> {
        Ok(self.db.settings().importance_levels()?)
    }

    /// Saves what each level of importance means, all three at once, followed from the next
    /// proposal on; a blank level clears it. Activities ranked before keep their level.
    pub fn set_importance_levels(&self, levels: &ImportanceLevels) -> Result<(), Error> {
        self.db.settings().set_importance_levels(levels)?;
        (self.notify)();
        Ok(())
    }

    /// The org's tags, in the order they were added.
    pub async fn tags(&self) -> Result<Vec<Tag>, Error> {
        self.account.remote()?.tags().await
    }

    /// Defines a tag, which Claude attaches from the next proposal on to the activities its
    /// description fits. Refused, with why, without a name or a description, with a name too
    /// long, or one another tag has.
    pub async fn add_tag(&self, name: &str, description: &str) -> Result<Tag, Error> {
        if let Some(problem) = tags::check(name, description) {
            return Err(Error(problem));
        }
        let tag = self.account.remote()?.add_tag(name, description).await?;
        (self.notify)();
        Ok(tag)
    }

    /// Renames a tag or rewrites its description; the activities that have it keep it. Refused as
    /// [`Self::add_tag`] is, and for an unknown id.
    pub async fn update_tag(&self, id: &str, name: &str, description: &str) -> Result<Tag, Error> {
        if let Some(problem) = tags::check(name, description) {
            return Err(Error(problem));
        }
        let tag = self
            .account
            .remote()?
            .update_tag(id, name, description)
            .await?;
        (self.notify)();
        Ok(tag)
    }

    /// Removes a tag, and takes it off every activity that has it. False for an unknown id.
    pub async fn remove_tag(&self, id: &str) -> Result<bool, Error> {
        let removed = self.account.remote()?.remove_tag(id).await?;
        self.changed_leads();
        Ok(removed)
    }

    /// Ranks the tags by the user's interest, the first of `ids` highest, so runs check first
    /// the leads whose posts carry it (src/priority.rs); every tag left out is unranked, and an
    /// empty list unranks them all. Returns the tags as they stand. Refused, changing nothing,
    /// for an unknown id or one given twice.
    pub async fn set_priority_tags(&self, ids: &[String]) -> Result<Vec<Tag>, Error> {
        let tags = self.account.remote()?.rank_tags(ids).await?;
        self.changed_leads();
        Ok(tags)
    }

    /// Sets how much an activity matters, over what Claude judged with its proposal, as the
    /// user asked; the review lists it by its new level. Returns it as the review shows it;
    /// refused for an unknown id.
    pub fn set_activity_importance(
        &self,
        activity_id: &str,
        importance: Importance,
    ) -> Result<ActivityCard, Error> {
        if !self.db.activities().rank(activity_id, importance)? {
            return Err(Error(format!("no activity with id {activity_id}")));
        }
        (self.notify)();
        self.activity_card(activity_id)
    }

    /// Sets an activity's tags to exactly these, by name, whatever their case, replacing those
    /// Claude attached with its proposal; none takes every tag off. Returns it as the review
    /// shows it; refused for an unknown id, or a name no tag has (naming the tags there are).
    ///
    /// With the tags "Job post" and "Funding", an activity tagged "Job post" and the names
    /// `["job post", "funding"]` is tagged with both; with `[]`, with neither.
    pub fn set_activity_tags(
        &self,
        activity_id: &str,
        names: &[String],
    ) -> Result<ActivityCard, Error> {
        let card = self.activity_card(activity_id)?;
        let tag_ids = tags::resolve(&self.db.tags().list()?, names).map_err(Error)?;
        self.db.tags().attach(&card.activity.id, &tag_ids)?;
        (self.notify)();
        self.activity_card(activity_id)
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

    /// A page of the proposals in one status, oldest first, each with the activity it answers:
    /// up to `limit`, from the proposal `from` on (the oldest when `None`), with the one the next
    /// page starts at (models::proposals::Proposals::page).
    pub async fn proposals(
        &self,
        status: ProposalStatus,
        from: Option<&str>,
        limit: u32,
    ) -> Result<ProposalPage, Error> {
        let page = self
            .account
            .remote()?
            .proposals(status, from, limit)
            .await?;
        let proposals = page
            .proposals
            .into_iter()
            .map(|proposal| {
                let activity = page
                    .activities
                    .iter()
                    .find(|activity| activity.id == proposal.activity_id)
                    .cloned();
                ProposalCard { proposal, activity }
            })
            .collect();
        Ok(ProposalPage {
            proposals,
            next: page.next,
        })
    }

    /// What Claude was given and did while writing a proposal, read for people
    /// (src/transcript.rs): the system prompt, the question, the schema, its tools, and the
    /// steps and messages of each attempt. `None` when it has none: still being written, or
    /// written before transcripts were kept.
    pub async fn proposal_transcript(&self, id: &str) -> Result<Option<Transcript>, Error> {
        let Some(stored) = self.account.remote()?.transcript(id).await? else {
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
    pub async fn activity_proposal(&self, activity_id: &str) -> Result<Option<Proposal>, Error> {
        let remote = self.account.remote()?;
        let Some(activity) = remote.activity(activity_id).await? else {
            return Ok(None);
        };
        let Some(proposal_id) = activity.proposal_id else {
            return Ok(None);
        };
        remote.proposal(&proposal_id).await
    }

    /// One proposal with the activity it answers, e.g. for its card in a chat; `None` for an
    /// unknown id.
    pub async fn proposal_card(&self, id: &str) -> Result<Option<ProposalCard>, Error> {
        let remote = self.account.remote()?;
        let Some(proposal) = remote.proposal(id).await? else {
            return Ok(None);
        };
        let activity = remote.activity(&proposal.activity_id).await?;
        Ok(Some(ProposalCard { proposal, activity }))
    }

    // Refused, with what to do, while scheduling is off (Settings): then nothing is made through
    // Publora, neither scheduled nor sent at once, and the user engages by hand.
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

    /// Records what the user made by hand on LinkedIn on an activity: a reaction, a repost or a
    /// comment, as an engagement, told by `source` (Claude, or the user in the window or panel).
    /// That part's schedule still waiting is cancelled, so it never goes out twice. Works whether
    /// scheduling is on or off. Refused, with why, for an unknown activity, an empty comment, a
    /// reaction or repost on a lead's comment, or what was recorded already (the reaction
    /// standing, the repost). Returns the activity as the review shows it.
    pub fn record_engagement(
        &self,
        activity_id: &str,
        made: ByHand,
        source: EngagementSource,
    ) -> Result<ActivityCard, Error> {
        let card = self.activity_card(activity_id)?;
        let made = trimmed(made)?;
        let on_comment = card.activity.kind == ActivityKind::Comment;
        if on_comment && !matches!(made, ByHand::Comment { .. }) {
            return Err(Error(
                "a lead's comment only gets a reply: it cannot be reacted to or reposted"
                    .to_string(),
            ));
        }
        if !self
            .db
            .engagements()
            .record_by_hand(activity_id, &made, source, db::now())?
        {
            return Err(Error(by_hand_refusal(&made).to_string()));
        }
        (self.notify)();
        (self.wake.publisher)();
        self.activity_card(activity_id)
    }

    /// Records what the user made by hand on a lead's post or comment, named by its LinkedIn id
    /// (models::activities' `with_linkedin_id`), as the Chrome extension saw it in LinkedIn's own
    /// requests: an engagement on each lead activity with that id, as
    /// [`Self::record_engagement`] does (a reply to a comment is a comment on it). Returns the
    /// activities it changed: none for an activity no lead wrote, and none when it was recorded
    /// already (a repost seen twice), as the extension reports every time it sees one and only a
    /// change matters.
    pub fn record_by_hand_on_activity(
        &self,
        kind: ActivityKind,
        linkedin_id: &str,
        made: ByHand,
    ) -> Result<Vec<ActivityCard>, Error> {
        let made = trimmed(made)?;
        let at = db::now();
        let mut recorded = Vec::new();
        for activity_id in self.db.activities().with_linkedin_id(kind, linkedin_id)? {
            if self.db.engagements().record_by_hand(
                &activity_id,
                &made,
                EngagementSource::Extension,
                at,
            )? {
                recorded.push(self.activity_card(&activity_id)?);
            }
        }
        if !recorded.is_empty() {
            (self.notify)();
            (self.wake.publisher)();
        }
        Ok(recorded)
    }

    /// What was done on LinkedIn on an activity (a lead's post or comment), the earliest first:
    /// its reactions (one taken back is marked `undoneAt`), repost and comments, each with who
    /// made it. Empty for an activity nothing was done on, or an unknown id.
    pub fn engagements(&self, activity_id: &str) -> Result<Vec<Engaged>, Error> {
        Ok(self.db.engagements().for_activity(activity_id)?)
    }

    /// Records a response to one of the user's comments (a reaction to it or a reply), as a
    /// LinkedIn notification tells it ([`Notified`]), on each comment engagement it answers. The
    /// comment is found
    ///
    /// 1. by its id on LinkedIn, among the comments recorded with their URN, whichever post
    ///    namespace they are named in (`activity:…` or `ugcPost:…`);
    /// 2. else, when the notification shows its text, by its words among the comments the
    ///    extension saw made on that post but could not name, and named by the URN from then on;
    /// 3. else, again by its text, recorded as a comment the extension saw on the lead's post the
    ///    URN names: made by hand before the extension watched, at the latest when answered.
    ///
    /// A comment on no lead's post (or a reply to a lead's comment never seen made) stays unknown.
    /// A comment's text cut short is completed by a fuller one the notification shows. Returns
    /// the activities it changed: none for a response recorded already, as the notifications
    /// page shows the same ones each time it opens, and none for an unknown comment. Refused,
    /// with why, for a URN that names no comment, nobody's name or an empty reply.
    pub fn record_response(&self, notified: Notified) -> Result<Vec<ActivityCard>, Error> {
        let notified = notified.trimmed()?;
        let urn = notified.comment_urn.as_str();
        let (Some(post_id), Some(comment_id)) = (post_id_of(urn), comment_id_of(urn)) else {
            return Err(Error(format!("{urn} names no comment")));
        };
        let engagements = self.db.engagements();
        let mut changed = BTreeSet::new();
        let mut comments = engagements.comments_with_id(comment_id)?;
        if comments.is_empty()
            && let Some(text) = &notified.comment_text
        {
            changed.extend(self.name_or_record_comment(urn, post_id, text, notified.made_at)?);
            comments = engagements.comments_with_id(comment_id)?;
        }
        for comment in comments {
            let completed = match &notified.comment_text {
                Some(text) => engagements.complete_comment(&comment.id, text)?,
                None => false,
            };
            let made = ResponseMade {
                engagement_id: comment.id,
                content: notified.response.clone(),
                by: notified.by.clone(),
                made_at: notified.made_at,
            };
            if self.db.responses().record(&made)? || completed {
                changed.insert(comment.activity_id);
            }
        }
        if changed.is_empty() {
            return Ok(Vec::new());
        }
        (self.notify)();
        (self.wake.publisher)();
        changed.iter().map(|id| self.activity_card(id)).collect()
    }

    // The user's comment `urn`, with `text`, on the post `post_id`, when no recorded comment
    // carries its id: named by `urn` if the extension recorded it on that post unnamed, else
    // recorded on the leads' posts with that id, made by hand at `at`. Returns the activities
    // it is on now; none for a comment on no lead's post.
    fn name_or_record_comment(
        &self,
        urn: &str,
        post_id: &str,
        text: &str,
        at: i64,
    ) -> Result<Vec<String>, Error> {
        let engagements = self.db.engagements();
        let on_post = self.db.activities().on_post(post_id)?;
        let unnamed = engagements.unnamed_comments(text)?;
        if let Some(comment) = unnamed
            .iter()
            .find(|comment| on_post.contains(&comment.activity_id))
        {
            engagements.name_comment(&comment.id, urn)?;
            return Ok(vec![comment.activity_id.clone()]);
        }
        let made = ByHand::Comment {
            text: text.to_string(),
            urn: Some(urn.to_string()),
        };
        let mut recorded = Vec::new();
        for activity_id in self
            .db
            .activities()
            .with_linkedin_id(ActivityKind::Post, post_id)?
        {
            if engagements.record_by_hand(&activity_id, &made, EngagementSource::Extension, at)? {
                recorded.push(activity_id);
            }
        }
        Ok(recorded)
    }

    /// The lead activities the user's comments `comment_urns` are on, as the review shows them,
    /// in the order of the comments, each once: what the Chrome extension's panel shows beside
    /// LinkedIn's notifications page, for the comments its notifications answer. A comment not
    /// recorded (none on a lead's activity), or a URN that names no comment, is passed over.
    ///
    ///   [comment on jane's post, a comment on a stranger's, another on jane's post] → [jane's post]
    pub fn activities_for_comments(
        &self,
        comment_urns: &[String],
    ) -> Result<Vec<ActivityCard>, Error> {
        let mut activities: Vec<String> = Vec::new();
        for comment_id in comment_urns.iter().filter_map(|urn| comment_id_of(urn)) {
            for comment in self.db.engagements().comments_with_id(comment_id)? {
                if !activities.contains(&comment.activity_id) {
                    activities.push(comment.activity_id);
                }
            }
        }
        activities.iter().map(|id| self.activity_card(id)).collect()
    }

    /// Completes the replies a post's page shows ([`ShownReply`]), as the Chrome extension reads
    /// it, that are recorded from LinkedIn's notifications: each takes the page's text when it
    /// says more, or the same with its lines (models::responses' `complete_reply`). Returns the
    /// activities it changed, once each: none when the page shows no reply recorded, or each as
    /// recorded already. A reply with no text, or a URN that names no comment, is passed over.
    pub fn complete_replies(&self, shown: &[ShownReply]) -> Result<Vec<ActivityCard>, Error> {
        let mut changed: Vec<String> = Vec::new();
        for reply in shown {
            let text = reply.text.trim();
            if text.is_empty() {
                continue;
            }
            for activity_id in self.db.responses().complete_reply(&reply.urn, text)? {
                if !changed.contains(&activity_id) {
                    changed.push(activity_id);
                }
            }
        }
        if changed.is_empty() {
            return Ok(Vec::new());
        }
        (self.notify)();
        changed.iter().map(|id| self.activity_card(id)).collect()
    }

    /// What people did in answer to the user's comments on an activity, the earliest first:
    /// their reactions and replies, each with who made it and whether the lead did. Empty for
    /// none, or an unknown id.
    pub fn responses(&self, activity_id: &str) -> Result<Vec<Response>, Error> {
        Ok(self.db.responses().for_activity(activity_id)?)
    }

    /// Records the views of the user's profile that LinkedIn's "Who's viewed your profile" page
    /// shows ([`Viewer`]) by the leads among the viewers; anyone else is passed over. A view
    /// read again on a later visit is the same view (models::viewings' `record`). Returns the
    /// leads whose views changed, with all their views, in the page's order, once each: none
    /// when the page shows nothing new. Refused, with why, for a time not rounded to a positive
    /// unit.
    pub fn record_profile_views(&self, viewers: &[Viewer]) -> Result<Vec<LeadViews>, Error> {
        if let Some(viewer) = viewers.iter().find(|viewer| viewer.precision <= 0) {
            return Err(Error(format!(
                "the view by {} has no precision: give the unit its time is rounded to",
                viewer.profile
            )));
        }
        let mut changed: Vec<Lead> = Vec::new();
        for viewer in viewers {
            let Some(lead) = self.db.leads().find(&viewer.profile)? else {
                continue;
            };
            let viewed = Viewed {
                lead_id: lead.id.clone(),
                viewed_at: viewer.viewed_at,
                precision: viewer.precision,
                headline: viewer
                    .headline
                    .as_deref()
                    .map(str::trim)
                    .filter(|headline| !headline.is_empty())
                    .map(str::to_string),
            };
            if self.db.viewings().record(&viewed)? && !changed.contains(&lead) {
                changed.push(lead);
            }
        }
        if changed.is_empty() {
            return Ok(Vec::new());
        }
        (self.notify)();
        changed
            .into_iter()
            .map(|lead| self.lead_views(lead))
            .collect()
    }

    /// The leads among `profiles` (in any form a lead's is found by), in their order, once each,
    /// with their views of the user's profile, the latest first: what the Chrome extension's
    /// panel shows beside the "Who's viewed your profile" page, for the viewers it lists. A
    /// profile that is no lead's is passed over; a lead with no view recorded comes with none.
    pub fn profile_viewers(&self, profiles: &[String]) -> Result<Vec<LeadViews>, Error> {
        let mut leads: Vec<Lead> = Vec::new();
        for profile in profiles {
            if let Some(lead) = self.db.leads().find(profile)?
                && !leads.contains(&lead)
            {
                leads.push(lead);
            }
        }
        leads
            .into_iter()
            .map(|lead| self.lead_views(lead))
            .collect()
    }

    /// The leads who viewed the user's profile since `since`, the latest viewer first, each with
    /// all their views, the latest first.
    pub fn profile_views(&self, since: i64) -> Result<Vec<LeadViews>, Error> {
        let mut leads: Vec<String> = Vec::new();
        for view in self.db.viewings().since(since)? {
            if !leads.contains(&view.lead_id) {
                leads.push(view.lead_id);
            }
        }
        let mut found = Vec::new();
        for id in leads {
            // A lead removed since is left out, as from every list of leads.
            if let Some(lead) = self.db.leads().get(&id)?
                && lead.removed_at.is_none()
            {
                found.push(self.lead_views(lead)?);
            }
        }
        Ok(found)
    }

    // A lead with their views of the user's profile.
    fn lead_views(&self, lead: Lead) -> Result<LeadViews, Error> {
        let views = self.db.viewings().for_lead(&lead.id)?;
        Ok(LeadViews { lead, views })
    }

    /// Saves a post a LinkedIn page shows as a ref, a reference for the user's own posts, from
    /// any author; one saved already is brought up to date with what the page shows now
    /// (models::refs' `save`). Its words are trimmed, and a blank one is none. Refused, with
    /// why, for a URN that is not a LinkedIn post's and a time not rounded to a positive unit.
    ///
    /// `urn:li:activity:7517177661505503232` → saved; `7517177661505503232` → refused
    pub fn save_ref(&self, post: Post) -> Result<Ref, Error> {
        if let Some(problem) = post.problem() {
            return Err(Error(problem));
        }
        let saved = self.db.refs().save(&post.tidy())?;
        (self.notify)();
        Ok(saved)
    }

    /// Every ref, the latest saved first.
    pub fn refs(&self) -> Result<Vec<Ref>, Error> {
        Ok(self.db.refs().list()?)
    }

    /// The refs among the posts a page shows, by their URNs, in the page's order; none for posts
    /// never saved. What the extension's panel marks "Saved".
    pub fn refs_among(&self, urns: &[String]) -> Result<Vec<Ref>, Error> {
        let mut found = self.db.refs().among(urns)?;
        found.sort_by_key(|saved| urns.iter().position(|urn| *urn == saved.post.urn));
        Ok(found)
    }

    /// Writes the user's note on a ref, by its id: why they saved it, what to take from it. The
    /// note is trimmed; a blank one, or none, takes it off. Refused, with why, for an unknown id.
    ///
    /// `" Open with a question. "` → "Open with a question."; `"  "` → no note
    pub fn set_ref_note(&self, id: &str, note: Option<String>) -> Result<Ref, Error> {
        let note = xsocial_core::refs::filled(note);
        let Some(noted) = self.db.refs().set_note(id, note.as_deref())? else {
            return Err(Error("no such ref".to_string()));
        };
        (self.notify)();
        Ok(noted)
    }

    /// Forgets a ref, by its id; false when there was none.
    pub fn remove_ref(&self, id: &str) -> Result<bool, Error> {
        let removed = self.db.refs().remove(id)?;
        if removed {
            (self.notify)();
        }
        Ok(removed)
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

    /// How many activities wait for the user's review, in all and at each level of importance,
    /// the unranked ones with medium ([`ToReview`]): To review's tabs' counts, in the window
    /// (through the status) and in the extension's panel; and how many are snoozed.
    pub fn to_review(&self) -> Result<ToReview, Error> {
        let now = db::now();
        let activities = self.db.activities();
        let by_importance = activities.count_to_review_by_importance(Shelf::Waiting, now)?;
        let snoozed = activities.count_to_review_by_importance(Shelf::Snoozed, now)?;
        Ok(ToReview {
            total: by_importance.total(),
            by_importance,
            snoozed: snoozed.total(),
        })
    }

    /// The lead activities waiting for the user's review, newest first, each with what Claude
    /// proposed for it, what is scheduled and what was done on LinkedIn ([`ActivityCard`]). An
    /// activity leaves the list once settled ([`Self::settle_activity`]). `importance` keeps those
    /// of one level only, the unranked ones with medium; `None` keeps them all. A page at a time:
    /// up to `limit`, from the activity `from` on (the first when `None`), with the one the next
    /// page starts at (models::activities::Activities::to_review_page). `shelf` lists those
    /// waiting, or those the user snoozed until later ([`Self::snooze_activity`]).
    pub fn review(
        &self,
        shelf: Shelf,
        importance: Option<Importance>,
        from: Option<&str>,
        limit: u32,
    ) -> Result<CardPage, Error> {
        let (activities, next) =
            self.db
                .activities()
                .to_review_page(shelf, importance, from, limit, db::now())?;
        let activities = activities
            .into_iter()
            .map(|activity| self.card(activity))
            .collect::<Result<_, Error>>()?;
        Ok(CardPage { activities, next })
    }

    /// Snoozes an activity out of the review until tomorrow, the start of the next local day,
    /// when it is back in the review on its own; snoozing it again then moves it to the day after.
    /// Returns it as the review shows it; refused for an unknown id or one settled.
    pub fn snooze_activity(&self, activity_id: &str) -> Result<ActivityCard, Error> {
        let until = Local::now()
            .date_naive()
            .succ_opt()
            .and_then(|tomorrow| schedule::to_epoch_ms(tomorrow.and_time(NaiveTime::MIN)))
            .ok_or_else(|| Error("no tomorrow to snooze until".to_string()))?;
        if !self.db.activities().snooze(activity_id, until)? {
            return Err(Error(
                "only an activity still in the review can be snoozed".to_string(),
            ));
        }
        (self.notify)();
        self.activity_card(activity_id)
    }

    /// Wakes a snoozed activity: back in the review now rather than tomorrow. Returns it as the
    /// review shows it; refused for an unknown id or one not snoozed.
    pub fn wake_activity(&self, activity_id: &str) -> Result<ActivityCard, Error> {
        if !self.db.activities().wake(activity_id)? {
            return Err(Error("only a snoozed activity can be woken".to_string()));
        }
        (self.notify)();
        self.activity_card(activity_id)
    }

    /// One activity as the review shows it ([`ActivityCard`]); refused for an unknown id.
    pub fn activity_card(&self, activity_id: &str) -> Result<ActivityCard, Error> {
        let Some(activity) = self.db.activities().get(activity_id)? else {
            return Err(Error("no such activity".to_string()));
        };
        self.card(activity)
    }

    // An activity with its proposal, the proposal's schedules, the activity's engagements and
    // the responses to them.
    fn card(&self, activity: Activity) -> Result<ActivityCard, Error> {
        let proposal = self.db.proposals().for_activity(&activity.id)?;
        let schedules = match &proposal {
            Some(proposal) => self.db.schedules().for_proposal(&proposal.id)?,
            None => Vec::new(),
        };
        let engagements = self.db.engagements().for_activity(&activity.id)?;
        let responses = self.db.responses().for_activity(&activity.id)?;
        Ok(ActivityCard {
            activity,
            proposal,
            schedules,
            engagements,
            responses,
        })
    }

    /// Settles an activity: the user engaged with it, or chose not to, and it leaves their
    /// review. What is still scheduled for it goes out all the same. Returns it as the review
    /// shows it; refused for an unknown id.
    pub fn settle_activity(&self, activity_id: &str) -> Result<ActivityCard, Error> {
        let card = self.activity_card(activity_id)?;
        self.db.activities().settle(activity_id, db::now())?;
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
        (self.notify)();
        if now {
            self.send_parts(&proposal.id, &scheduled).await?;
        }
        (self.wake.publisher)();
        self.activity_card(activity_id)
    }

    /// The schedules in any of `statuses`, each with the activity it engages with, those still
    /// to go out soonest first, the others latest first. A page at a time: up to `limit`, from
    /// the schedule `from` on (the first when `None`), with the one the next page starts at
    /// (models::schedules::Schedules::page).
    pub fn schedules(
        &self,
        statuses: &[ScheduleStatus],
        from: Option<&str>,
        limit: u32,
    ) -> Result<SchedulePage, Error> {
        let (schedules, next) = self.db.schedules().page(statuses, from, limit)?;
        let schedules = schedules
            .into_iter()
            .map(|schedule| {
                let activity = match self.db.proposals().get(&schedule.proposal_id)? {
                    Some(proposal) => self.db.activities().get(&proposal.activity_id)?,
                    None => None,
                };
                Ok(ScheduleCard { schedule, activity })
            })
            .collect::<Result<_, Error>>()?;
        Ok(SchedulePage { schedules, next })
    }

    /// Sends a failed schedule again: what it held is scheduled anew, due now, so it goes out
    /// next (paced as everything is). Refused, with why, for an unknown id, one that did not
    /// fail, or a part made since.
    pub fn retry_schedule(&self, id: &str) -> Result<(), Error> {
        let schedule = self.schedule(id)?;
        if schedule.status != ScheduleStatus::Failed {
            return Err(Error(
                "only a schedule that failed can be retried".to_string(),
            ));
        }
        if !self.db.schedules().retry(id, db::now())? {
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

    /// Tries writing a failed proposal again. False when it had not failed.
    pub async fn retry_proposal(&self, id: &str) -> Result<bool, Error> {
        let retried = self.account.remote()?.retry_proposal(id).await?;
        (self.wake.writer)();
        (self.notify)();
        Ok(retried)
    }

    /// What the user taught Claude about a lead, oldest first.
    pub async fn lead_notes(&self, lead_id: &str) -> Result<Vec<Note>, Error> {
        self.account.remote()?.notes(lead_id).await
    }

    /// Teaches Claude something about engaging with a lead, used for every proposal for them
    /// from now on.
    pub async fn add_note(&self, lead_id: &str, text: &str) -> Result<Note, Error> {
        let note = self.account.remote()?.add_note(lead_id, text).await?;
        (self.notify)();
        Ok(note)
    }

    /// Forgets a note about a lead, one's own. False for an unknown id.
    pub async fn remove_note(&self, id: &str) -> Result<bool, Error> {
        let removed = self.account.remote()?.remove_note(id).await?;
        (self.notify)();
        Ok(removed)
    }

    /// Rewrites a note about a lead, one's own, by hand in the window or by Claude.
    pub async fn update_note(&self, id: &str, text: &str) -> Result<Note, Error> {
        let note = self.account.remote()?.update_note(id, text).await?;
        (self.notify)();
        Ok(note)
    }

    /// Replaces the choices of a proposal waiting for the user with three Claude rewrote at their
    /// request in a chat, its pick marked. Refused, with why, when the choices break the shape
    /// rules (three, a pick among them, none empty or too long) or the proposal is no longer
    /// waiting for the user.
    pub async fn revise_proposal(&self, id: &str, revision: Revision) -> Result<Proposal, Error> {
        let choices = engagement::revise(revision).map_err(Error)?;
        let proposal = self.account.remote()?.revise_proposal(id, &choices).await?;
        (self.notify)();
        Ok(proposal)
    }

    /// Replaces what Claude suggests doing with a post waiting for the user's review (react with
    /// which reaction, repost, or comment, and why), as the user asked in a chat, e.g. a like
    /// for every job post. Refused, with why, for a blank reason, or a proposal that is no
    /// longer waiting for the user or answers a comment.
    pub async fn suggest_proposal(
        &self,
        id: &str,
        suggestion: Suggestion,
    ) -> Result<Proposal, Error> {
        // Trimmed as a written one is; for a post it fails only on a blank reason.
        let Ok(Some(suggestion)) = xsocial_core::proposals::suggestion(Some(suggestion), true)
        else {
            return Err(Error("the suggestion needs a reason".to_string()));
        };
        let proposal = self
            .account
            .remote()?
            .suggest_proposal(id, &suggestion)
            .await?;
        (self.notify)();
        Ok(proposal)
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
    /// the proposal, the activity it answers and the lead's notes. With a page (the extension's
    /// panel sends the one open in Chrome), the page is kept and the agent told it can read it
    /// ([`Self::page`]). With images, they are kept with the message, for the chat to show, and
    /// the agent sees them. Refused while the agent is still answering the message before, and
    /// for images Claude cannot take (src/images.rs, `receive`), before anything is kept.
    pub fn send(&self, chat_id: &str, writing: Writing) -> Result<Message, Error> {
        if self.db.chats().get(chat_id)?.is_none() {
            return Err(Error(format!("no chat with id {chat_id}")));
        }
        if self.assistant.is_answering(chat_id) {
            return Err(Busy.into());
        }
        let context = writing
            .proposal_id
            .as_deref()
            .map(|id| self.proposal_context(id))
            .transpose()?;
        let (pictures, kept): (Vec<Picture>, Vec<Image>) = images::receive(writing.images)
            .map_err(Error)?
            .into_iter()
            .unzip();
        let Some(mut message) = self.db.messages().add_with(
            chat_id,
            Role::User,
            &writing.text,
            writing.proposal_id.as_deref(),
        )?
        else {
            return Err(Error("write something to send".to_string()));
        };
        message.images = self.db.images().add(&message.id, &kept)?;
        let mention = match writing.page {
            Some(page) => {
                let kept = self.pages.keep(page);
                let named = PageRef {
                    title: kept.title.clone(),
                    url: kept.url.clone(),
                };
                self.db.messages().refer(&message.id, &named)?;
                message.page = Some(named);
                Some(page::mention(&kept))
            }
            None => None,
        };
        let prompt = [Some(message.text.clone()), context, mention]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join("\n\n");
        self.assistant
            .answer(chat_id, &prompt, pictures)
            .map_err(Error::from)?;
        (self.notify)();
        Ok(message)
    }

    /// An image the user sent with a chat message, for the chat to show: its type and its bytes
    /// in base64. Refused for an unknown id.
    pub fn message_image(&self, id: &str) -> Result<MessageImage, Error> {
        let image = self
            .db
            .images()
            .get(id)?
            .ok_or_else(|| Error(format!("no image with id {id}")))?;
        Ok(MessageImage {
            data: images::encode(&image),
            media_type: image.media_type,
        })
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

    /// A page sent with a chat message, by the id the agent was told; refused when there is none,
    /// or it is no longer kept, saying what to do.
    pub fn page(&self, id: &str) -> Result<Arc<Kept>, Error> {
        self.pages.get(id).ok_or_else(|| {
            Error(format!(
                "no page with id {id}: only the pages of the latest messages are kept; ask the \
                 user to send their message again with the page open"
            ))
        })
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

// Why recording `made` by hand on an activity changed nothing.
//
// | made        | already                 | why                                  |
// | ----------- | ----------------------- | ------------------------------------ |
// | reaction    | that reaction standing  | it is recorded already               |
// | unreaction  | no reaction standing    | there is none to take back           |
// | repost      | reposted already        | a post is reposted once              |
// | comment     | that comment's URN seen | it is recorded already               |
fn by_hand_refusal(made: &ByHand) -> &'static str {
    match made {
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

// The start of the last `days` local days, today included, in milliseconds: on Oct 21, 7 days
// start at Oct 15's midnight; 1 day at today's. 0 (the epoch) if no such moment exists.
fn days_ago_ms(days: u32) -> i64 {
    let today = Local::now().date_naive();
    let first = today
        .checked_sub_days(Days::new(u64::from(days.saturating_sub(1))))
        .unwrap_or(today);
    schedule::to_epoch_ms(first.and_time(NaiveTime::MIN)).unwrap_or(0)
}

#[cfg(test)]
pub mod tests {
    use std::sync::Mutex;

    use super::*;
    use crate::models::proposals::{Kind as ProposalKind, Reaction};
    use crate::models::scrapes::Source;
    use crate::vault::Saved;

    /// An app over a fresh in-memory database, counting how often the window was told to
    /// refresh, with a login item that only records what it was set to; someone is signed in.
    pub fn app() -> (AppState, Arc<Mutex<usize>>) {
        app_of(account(Some(Saved {
            token: "q3Z".into(),
            org: None,
        })))
    }

    /// The same app with no one signed in.
    pub fn signed_out_app() -> AppState {
        app_of(account(None)).0
    }

    /// An app signed in to the API every test shares (packages/testing) as jane, admin of an
    /// org of her own, which it works in; what is still kept locally is in a fresh in-memory
    /// database, as in [`app`].
    pub async fn cloud_app() -> (AppState, Arc<Mutex<usize>>) {
        let test = crate::remote::tests::Test::new();
        app_of(test.admin("jane").await)
    }

    pub(crate) fn app_of(account: Arc<Account>) -> (AppState, Arc<Mutex<usize>>) {
        let db = Arc::new(Database::open_in_memory().unwrap());
        let monitor = Arc::new(Monitor::new(account.clone(), || {}));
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
            account,
        );
        (app, refreshes)
    }

    // An account holding `saved`, or signed out without it, its vault in memory, its API at an
    // address nothing listens on (port 9, "discard"), so no test reaches a real one;
    // src/account.rs tests its own rules.
    fn account(saved: Option<Saved>) -> Arc<Account> {
        let cloud = crate::cloud::Cloud::at("http://127.0.0.1:9");
        let vault = match saved {
            Some(saved) => crate::vault::Memory::holding(saved),
            None => crate::vault::Memory::default(),
        };
        Arc::new(Account::new(cloud, Box::new(vault)))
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

    #[tokio::test]
    async fn adds_a_pasted_list_and_says_which_entries_were_not_profiles() {
        let (app, refreshes) = cloud_app().await;

        let added = app
            .add_leads("linkedin.com/in/jane,\nhttps://www.linkedin.com/in/john  acme.com")
            .await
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

    #[tokio::test]
    async fn adds_leads_with_what_their_pages_show() {
        let (app, _) = cloud_app().await;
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
            .await
            .unwrap();

        let nada = added.leads.first().unwrap();
        assert_eq!(nada.name.as_deref(), Some("Nada Moussa"));
        assert_eq!(nada.headline.as_deref(), Some("SR HR at Estarta Solutions"));
        assert_eq!(nada.location.as_deref(), Some("Egypt"));
        assert_eq!(added.leads.len(), 1);
        assert_eq!(added.rejected, ["acme.com"]);
        assert!(
            app.find_lead("linkedin.com/in/someone-else")
                .await
                .unwrap()
                .is_none()
        );
    }

    #[tokio::test]
    async fn lists_a_page_of_the_leads_a_query_matches() {
        let (app, _) = cloud_app().await;
        app.add_leads("linkedin.com/in/jane-doe linkedin.com/in/john-roe")
            .await
            .unwrap();
        let only_jane = search::Query {
            profiles: Some(vec!["https://www.linkedin.com/in/Jane-Doe/".to_string()]),
            ..search::Query::default()
        };

        let page = app.list_leads(&only_jane).await.unwrap();
        assert_eq!(
            page.leads.first().map(|lead| lead.linkedin_url.as_str()),
            Some("https://www.linkedin.com/in/jane-doe")
        );
        assert_eq!((page.total, page.next), (1, None));

        let broken = search::Query {
            regex: Some("(".to_string()),
            ..search::Query::default()
        };
        assert!(app.list_leads(&broken).await.is_err());
    }

    #[tokio::test]
    async fn removes_a_lead_by_id_or_by_profile_url() {
        let (app, _) = cloud_app().await;
        let added = app
            .add_leads("linkedin.com/in/jane linkedin.com/in/john")
            .await
            .unwrap();
        let jane = added.leads.first().unwrap();

        assert!(app.remove_lead(&jane.id).await.unwrap());
        assert!(
            app.remove_lead("https://eg.linkedin.com/in/JOHN/")
                .await
                .unwrap()
        );
        assert!(!app.remove_lead("linkedin.com/in/nobody").await.unwrap());
        assert!(app.leads().await.unwrap().is_empty());
    }

    // Several at once, by id or URL, the window told once: unknown names and a lead named twice
    // count for nothing, and the rest of the list stays.
    #[tokio::test]
    async fn removes_several_leads_at_once() {
        let (app, refreshes) = cloud_app().await;
        let added = app
            .add_leads("linkedin.com/in/jane linkedin.com/in/john linkedin.com/in/sam")
            .await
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
            .await
            .unwrap();

        assert_eq!(removed, 2);
        let left: Vec<String> = app
            .leads()
            .await
            .unwrap()
            .into_iter()
            .map(|l| l.linkedin_url)
            .collect();
        assert_eq!(left, ["https://www.linkedin.com/in/sam"]);
        assert_eq!(*refreshes.lock().unwrap(), told + 1);
    }

    #[tokio::test]
    async fn reports_status_without_the_token() {
        let (app, _) = cloud_app().await;
        app.set_apify_token("apify_api_4bWnbAWuXzYqZfC1aBcD2eFgH3iJkL5mNoP6")
            .await
            .unwrap();
        app.add_leads("linkedin.com/in/jane").await.unwrap();

        let status = app.status(5).await.unwrap();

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
        let counts = || {
            let schedules = app.db.schedules();
            (
                schedules
                    .count(&[ScheduleStatus::Scheduled, ScheduleStatus::Sending])
                    .unwrap(),
                schedules.count(&[ScheduleStatus::Failed]).unwrap(),
            )
        };
        assert_eq!(counts().1, 0);

        // Scheduled: its reply waits in the queue.
        let approved = ids.first().unwrap();
        reply_due(&app, approved, "Well said.", 0);
        assert_eq!(counts(), (1, 0));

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

        assert_eq!(counts(), (0, 1));
    }

    #[tokio::test]
    async fn has_no_next_run_while_the_automatic_runs_are_off() {
        let (app, _) = cloud_app().await;
        assert!(app.status(5).await.unwrap().auto_run);

        app.set_auto_run(false).await.unwrap();
        let off = app.status(5).await.unwrap();
        assert!(!off.auto_run);
        assert_eq!(off.next_run_at, None);

        app.set_auto_run(true).await.unwrap();
        assert!(app.status(5).await.unwrap().next_run_at.is_some());
    }

    #[tokio::test]
    async fn reports_the_version_it_was_given() {
        // `app()` gives "1.1.0", as Tauri would for a copy built from the v1.1.0 release.
        let (app, _) = cloud_app().await;

        let status = serde_json::to_value(app.status(1).await.unwrap()).unwrap();

        assert_eq!(status["version"], "1.1.0");
        // `app()` updates nothing, as the dev build.
        assert_eq!(status["update"], serde_json::json!({ "state": "off" }));
    }

    #[tokio::test]
    async fn refuses_a_link_pasted_as_the_apify_token() {
        let (app, _) = app();

        let error = app.set_apify_token("https://www.linkedin.com/in/jane-doe");

        assert_eq!(
            error.await.unwrap_err().0,
            "that looks like a link, not an Apify API token"
        );
    }

    #[tokio::test]
    async fn says_why_a_run_cannot_start() {
        let (app, _) = cloud_app().await;

        assert_eq!(
            app.run_now().await.unwrap_err().0,
            "add your Apify API token in Settings first"
        );
    }

    #[tokio::test]
    async fn details_a_run_with_its_scrapes() {
        let (app, _) = cloud_app().await;
        let remote = app.account.remote().unwrap();
        let run = remote
            .start_run(None, &crate::priority::Tiers::default())
            .await
            .unwrap()
            .unwrap();

        let details = app.run_details(&run.id).await.unwrap().unwrap();

        assert_eq!(details.run.id, run.id);
        assert_eq!(details.checks, 0);
        let checks = app.run_checks(&run.id, None, 50).await.unwrap();
        assert!(checks.scrapes.is_empty());
        assert_eq!(checks.next, None);
        assert!(app.run_details("nope").await.unwrap().is_none());
    }

    #[tokio::test]
    async fn uploads_all_the_files_or_none() {
        let (app, _) = cloud_app().await;
        let disk = std::env::temp_dir().join(format!("xsocial-disk-{}", crate::db::new_id()));
        std::fs::create_dir_all(&disk).unwrap();
        for name in ["bio.md", "photo.png"] {
            std::fs::write(disk.join(name), "…").unwrap();
        }

        let refused = app.upload_knowledge_files(&[disk.join("bio.md"), disk.join("photo.png")]);
        let uploaded = app.upload_knowledge_files(&[disk.join("bio.md")]).unwrap();

        assert!(refused.unwrap_err().0.contains("not photo.png"));
        assert_eq!(uploaded.len(), 1);
        assert_eq!(app.knowledge().await.unwrap().files, uploaded);
    }

    #[tokio::test]
    async fn saves_the_users_instructions() {
        let (app, refreshes) = cloud_app().await;

        app.set_instructions("Write as me, in first person.")
            .await
            .unwrap();

        let knowledge = app.knowledge().await.unwrap();
        assert_eq!(
            knowledge.instructions.as_deref(),
            Some("Write as me, in first person.")
        );
        assert_eq!(*refreshes.lock().unwrap(), 1);
    }

    #[test]
    fn saves_what_each_level_of_importance_means() {
        let (app, refreshes) = app();
        let levels = ImportanceLevels {
            high: Some("A lead's launch.".to_string()),
            medium: None,
            low: Some("Job posts.".to_string()),
        };

        app.set_importance_levels(&levels).unwrap();

        assert_eq!(app.importance_levels().unwrap(), levels);
        assert_eq!(*refreshes.lock().unwrap(), 1);
    }

    // Defined, renamed and removed, the window told each time; a blank description, or a name
    // another tag has, is refused with why.
    #[tokio::test]
    async fn defines_tags_and_refuses_unclear_ones() {
        let (app, refreshes) = cloud_app().await;

        let job = app.add_tag("Job post", "A job they share.").await.unwrap();
        let funding = app.add_tag("Funding", "A round raised.").await.unwrap();
        let blank = app.add_tag("Hiring", "  ").await.unwrap_err();
        let taken = app.add_tag("job post", "Again.").await.unwrap_err();
        let clash = app
            .update_tag(&funding.id, "JOB POST", "A round.")
            .await
            .unwrap_err();
        let renamed = app
            .update_tag(&job.id, "Hiring", "A job they share.")
            .await
            .unwrap();
        assert!(app.remove_tag(&funding.id).await.unwrap());

        assert!(blank.0.contains("description"));
        assert_eq!(taken.0, "A tag named \"job post\" exists already.");
        assert!(clash.0.contains("JOB POST"));
        assert_eq!(renamed.name, "Hiring");
        let names: Vec<String> = app
            .tags()
            .await
            .unwrap()
            .into_iter()
            .map(|tag| tag.name)
            .collect();
        assert_eq!(names, ["Hiring"]);
        assert_eq!(*refreshes.lock().unwrap(), 4);
    }

    // Refused, before anything is billed: without a token, for what is not a profile, and for
    // nothing asked; nothing is recorded.
    #[tokio::test]
    async fn refuses_research_it_cannot_or_need_not_run() {
        let (app, _) = cloud_app().await;
        let plan = |profile: &str, details: bool| Plan {
            profile_url: profile.to_string(),
            details,
            posts: 0,
            comments: 0,
            within: research::Within::Month,
        };

        let no_token = app
            .research_profile(plan("linkedin.com/in/jane-doe", true))
            .await;
        app.set_apify_token("apify_api_1234567890").await.unwrap();
        let no_profile = app.research_profile(plan("jane doe", true)).await;
        let nothing = app
            .research_profile(plan("linkedin.com/in/jane-doe", false))
            .await;

        assert_eq!(
            no_token.unwrap_err().0,
            "add your Apify API token in Settings first"
        );
        assert_eq!(
            no_profile.unwrap_err().0,
            "not a LinkedIn profile: jane doe"
        );
        assert!(nothing.unwrap_err().0.starts_with("ask for"));
    }

    // The user overrides what Claude judged: a new level, then new tags by name, then none; an
    // unknown activity or tag is refused, and the window is told of each change.
    #[test]
    fn sets_an_activitys_importance_and_tags() {
        let (app, refreshes) = app();
        let post = crate::models::proposals::fixtures::with_post(&app.db);
        app.db.tags().add("Job post", "A job they share.").unwrap();
        app.db.tags().add("Funding", "A round raised.").unwrap();
        let names = |names: &[&str]| {
            names
                .iter()
                .map(|name| name.to_string())
                .collect::<Vec<_>>()
        };

        let ranked = app
            .set_activity_importance(&post, Importance::High)
            .unwrap();
        let tagged = app
            .set_activity_tags(&post, &names(&["funding", "JOB POST"]))
            .unwrap();
        let untagged = app.set_activity_tags(&post, &[]).unwrap();

        assert_eq!(ranked.activity.importance, Some(Importance::High));
        assert_eq!(tagged.activity.tags, ["Job post", "Funding"]);
        assert!(untagged.activity.tags.is_empty());
        assert!(
            app.set_activity_importance("nope", Importance::Low)
                .is_err()
        );
        assert!(app.set_activity_tags("nope", &[]).is_err());
        let unknown = app
            .set_activity_tags(&post, &names(&["Hiring"]))
            .unwrap_err();
        assert_eq!(
            unknown.0,
            r#"no tag named "Hiring"; the tags are "Job post", "Funding""#
        );
        // Three changes made.
        assert_eq!(*refreshes.lock().unwrap(), 3);
    }

    #[tokio::test]
    async fn ranks_the_tags_or_changes_nothing() {
        let (app, refreshes) = cloud_app().await;
        let funding = app.add_tag("Funding", "A round.").await.unwrap();
        let hiring = app.add_tag("Hiring", "A job.").await.unwrap();

        let tags = app
            .set_priority_tags(&[hiring.id.clone(), funding.id.clone()])
            .await
            .unwrap();
        let places: Vec<(&str, Option<u32>)> = tags
            .iter()
            .map(|tag| (tag.name.as_str(), tag.priority))
            .collect();
        assert_eq!(places, [("Funding", Some(1)), ("Hiring", Some(0))]);

        assert!(app.set_priority_tags(&["nope".to_string()]).await.is_err());
        let unchanged = app.tags().await.unwrap();
        assert_eq!(unchanged.first().and_then(|tag| tag.priority), Some(1));
        // Two tags added, then one ranking saved; the refused one tells nobody.
        assert_eq!(*refreshes.lock().unwrap(), 3);
    }

    #[tokio::test]
    async fn checks_the_run_budget_before_saving_it() {
        let (app, refreshes) = cloud_app().await;

        assert!(app.set_run_budget(5).await.is_err());
        assert_eq!(app.status(1).await.unwrap().run_budget_cents, 100);

        app.set_run_budget(350).await.unwrap();
        assert_eq!(app.status(1).await.unwrap().run_budget_cents, 350);
        assert_eq!(*refreshes.lock().unwrap(), 1);
    }

    #[test]
    fn says_how_far_the_run_budget_went_tier_by_tier() {
        use crate::priority::{Tier, Tiers};

        let (app, _) = app();
        app.db.settings().set_run_budget_cents(100).unwrap();
        let jane = app
            .db
            .leads()
            .add("linkedin.com/in/jane-doe")
            .unwrap()
            .unwrap();
        let run = app.db.runs().start(None).unwrap();
        let plan = Tiers {
            fresh: 0,
            active: 2,
            quiet: 0,
            dormant: 0,
        };
        app.db.runs().set_planned(&run.id, plan).unwrap();
        let check = app
            .db
            .scrapes()
            .start_check(&run.id, &jane.id, Source::Posts, Tier::Active)
            .unwrap();
        app.db.scrapes().charge(&check.id, 0.002).unwrap();

        let covered = app.coverage(7).unwrap();

        let latest = covered.runs.last().unwrap();
        assert_eq!(latest.run_id, run.id);
        let active = latest
            .tiers
            .iter()
            .find(|share| share.tier == Tier::Active)
            .unwrap();
        assert_eq!((active.planned, active.checked), (2, 1));
        assert_eq!(covered.costs.len(), 4);
        // Two active leads at $0.002 a check: $0.004, well inside $1.00: both covered.
        let active_cost = covered.costs.get(1).unwrap();
        assert!((active_cost.cumulative_usd - 0.004).abs() < 1e-9);
        assert_eq!(
            (active_cost.covered, active_cost.covered_percent),
            (2, Some(100))
        );
    }

    #[test]
    fn charts_what_each_run_spent_against_the_run_budget() {
        let (app, _) = app();
        app.db.settings().set_run_budget_cents(350).unwrap();
        let run = app.db.runs().start(None).unwrap();
        // A run of before, which recorded its cost on its usage...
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
        // ...and a lead's check, which records it on its scrape.
        let lead = app.db.leads().add("linkedin.com/in/jane-doe").unwrap();
        let lead = lead.unwrap();
        let check = app
            .db
            .scrapes()
            .start(&run.id, &lead.id, Source::Posts)
            .unwrap();
        app.db.scrapes().charge(&check.id, 0.002).unwrap();

        let usage = app.usage(7).unwrap();

        assert!((usage.budget_usd - 3.5).abs() < 1e-9);
        // One run, its usage and its check added up; research still day by day.
        assert_eq!(usage.runs.len(), 1);
        let only = usage.runs.first().unwrap();
        assert_eq!(only.run_id, run.id);
        assert!((only.spent_usd - 0.016).abs() < 1e-9);
        assert_eq!(usage.research.len(), 7);
    }

    #[test]
    fn applies_launch_at_login_to_the_system_before_saving_it() {
        let db = Arc::new(Database::open_in_memory().unwrap());
        let account = account(None);
        let monitor = Arc::new(Monitor::new(account.clone(), || {}));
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
            account,
        );

        assert_eq!(app.set_launch_at_login(false).unwrap_err().0, "not allowed");
        assert!(app.db.settings().launch_at_login().unwrap());
    }

    // `cargo test` builds the dev channel, which never starts at login: the saved setting (on
    // by default) reads as off, turning it on is refused without touching the system, and
    // turning it off still works.
    #[tokio::test]
    async fn keeps_the_dev_build_from_starting_at_login() {
        let (app, _) = cloud_app().await;

        assert!(app.db.settings().launch_at_login().unwrap());
        assert!(!app.status(1).await.unwrap().launch_at_login);
        assert_eq!(
            app.set_launch_at_login(true).unwrap_err().0,
            "Xsocial Dev never starts at login; only the installed app does."
        );
        assert!(app.set_launch_at_login(false).is_ok());
    }

    // The extension saw the user like the lead's post 7515 on LinkedIn: an engagement, and the
    // like the app was to make on its own is cancelled. Seeing it again changes nothing, and a
    // like on a post no lead wrote is no error.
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
        // The app was to like it on its own later.
        app.db
            .proposals()
            .plan(&id, Part::Reaction, i64::MAX)
            .unwrap();
        let like = ByHand::Reaction {
            reaction: Reaction::Like,
        };

        let on_post = |id: &str, made: ByHand| {
            app.record_by_hand_on_activity(ActivityKind::Post, id, made)
                .unwrap()
        };

        let recorded = on_post("7515", like.clone());

        assert_eq!(recorded.len(), 1);
        assert_eq!(recorded[0].engagements.len(), 1);
        assert_eq!(
            recorded[0].engagements[0].source,
            EngagementSource::Extension
        );
        // Liked by hand: the like waiting is cancelled, never to go out twice.
        assert_eq!(recorded[0].schedules[0].status, ScheduleStatus::Cancelled);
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
    // the engagement all the same, and is reported as changed.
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

        assert_eq!(recorded.len(), 1);
        assert_eq!(recorded[0].proposal, None);
        let engagements = app.engagements(&activity[0]).unwrap();
        assert_eq!(engagements.len(), 1);
        assert_eq!(engagements[0].source, EngagementSource::Extension);
    }

    /// The lead jane's post 7515 (its activity on LinkedIn): its activity id here.
    pub fn janes_post(app: &AppState) -> String {
        use crate::models::activities::Found;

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
        app.db
            .activities()
            .with_linkedin_id(ActivityKind::Post, "7515")
            .unwrap()
            .remove(0)
    }

    // What a notification tells of a response by jane, the lead, to the user's comment `urn`.
    fn notified(urn: &str, comment_text: Option<&str>, response: ResponseContent) -> Notified {
        Notified {
            comment_urn: urn.to_string(),
            comment_text: comment_text.map(str::to_string),
            response,
            by: Person {
                name: "Jane".to_string(),
                url: Some("https://www.linkedin.com/in/jane/".to_string()),
            },
            made_at: 5_000,
        }
    }

    fn liked() -> ResponseContent {
        ResponseContent::Reaction {
            reaction: Some(Reaction::Like),
        }
    }

    // The extension saw the user comment on jane's post, named by its share (ugcPost:7514);
    // jane's like of it, which the notification names by the post's activity (activity:7515),
    // is recorded on it once, as the lead's.
    #[test]
    fn records_a_response_on_the_comment_it_answers() {
        let (app, refreshed) = app();
        let post = janes_post(&app);
        let comment = ByHand::Comment {
            text: "Well said, Jane!".to_string(),
            urn: Some("urn:li:comment:(ugcPost:7514,9001)".to_string()),
        };
        app.record_by_hand_on_activity(ActivityKind::Post, "7515", comment)
            .unwrap();
        let before = *refreshed.lock().unwrap();
        let like = || notified("urn:li:comment:(activity:7515,9001)", None, liked());

        let recorded = app.record_response(like()).unwrap();

        assert_eq!(recorded.len(), 1);
        assert_eq!(recorded[0].activity.id, post);
        assert_eq!(recorded[0].responses.len(), 1);
        assert_eq!(*refreshed.lock().unwrap(), before + 1);
        let responses = app.responses(&post).unwrap();
        assert_eq!(responses.len(), 1);
        assert_eq!(responses[0].content, liked());
        assert!(responses[0].by_lead);
        // The notifications page shows it again: nothing new.
        assert!(app.record_response(like()).unwrap().is_empty());
        assert_eq!(app.responses(&post).unwrap().len(), 1);
    }

    // The extension saw the user comment on jane's post but could not name it: the notification
    // finds it by its words, cut short there, and names it, so the next is found by its id.
    #[test]
    fn names_a_comment_seen_unnamed_by_its_words() {
        let (app, _) = app();
        let post = janes_post(&app);
        let comment = ByHand::Comment {
            text: "Well said, Jane! See you soon.".to_string(),
            urn: None,
        };
        app.record_by_hand_on_activity(ActivityKind::Post, "7515", comment)
            .unwrap();
        let urn = "urn:li:comment:(activity:7515,9001)";

        let recorded = app
            .record_response(notified(urn, Some("Well said, Jane! See…"), liked()))
            .unwrap();
        let reply = ResponseContent::Reply {
            text: "Thanks!".to_string(),
            urn: "urn:li:comment:(activity:7515,9002)".to_string(),
        };
        app.record_response(notified(urn, None, reply)).unwrap();

        assert_eq!(recorded.len(), 1);
        let engagements = app.engagements(&post).unwrap();
        assert_eq!(engagements.len(), 1);
        assert_eq!(engagements[0].linkedin_urn.as_deref(), Some(urn));
        assert_eq!(
            engagements[0].content,
            Content::Comment {
                text: "Well said, Jane! See you soon.".to_string()
            }
        );
        assert_eq!(app.responses(&post).unwrap().len(), 2);
    }

    // A comment the user made before the extension watched is known only from its
    // notification: recorded on jane's post with the text it shows, cut short, which a fuller
    // one completes. A comment on no lead's post, or one shown with no text, stays unknown.
    #[test]
    fn records_a_comment_known_only_from_its_notification() {
        let (app, _) = app();
        let post = janes_post(&app);
        let urn = "urn:li:comment:(activity:7515,9001)";

        let recorded = app
            .record_response(notified(urn, Some("Thanks for sharing, Ja…"), liked()))
            .unwrap();
        let completed = app
            .record_response(notified(urn, Some("Thanks for sharing, Jane!"), liked()))
            .unwrap();

        assert_eq!((recorded.len(), completed.len()), (1, 1));
        let engagements = app.engagements(&post).unwrap();
        assert_eq!(engagements.len(), 1);
        assert_eq!(engagements[0].source, EngagementSource::Extension);
        assert_eq!(engagements[0].made_at, 5_000);
        assert_eq!(
            engagements[0].content,
            Content::Comment {
                text: "Thanks for sharing, Jane!".to_string()
            }
        );
        assert_eq!(app.responses(&post).unwrap().len(), 1);
        let elsewhere = "urn:li:comment:(activity:9999,9003)";
        assert!(
            app.record_response(notified(elsewhere, Some("Hello"), liked()))
                .unwrap()
                .is_empty()
        );
        let untold = "urn:li:comment:(activity:7515,9004)";
        assert!(
            app.record_response(notified(untold, None, liked()))
                .unwrap()
                .is_empty()
        );
        assert_eq!(app.engagements(&post).unwrap().len(), 1);
    }

    // The notifications page shows responses to three comments: two of the user's on jane's
    // post (named by its share, then by its activity) and one on a stranger's post, never
    // recorded. Jane's post is listed once, with its response; the rest is passed over.
    #[test]
    fn lists_the_activities_the_users_comments_are_on() {
        let (app, _) = app();
        let post = janes_post(&app);
        for (text, urn) in [
            ("Well said!", "urn:li:comment:(ugcPost:7514,9001)"),
            ("And more.", "urn:li:comment:(activity:7515,9002)"),
        ] {
            let comment = ByHand::Comment {
                text: text.to_string(),
                urn: Some(urn.to_string()),
            };
            app.record_by_hand_on_activity(ActivityKind::Post, "7515", comment)
                .unwrap();
        }
        app.record_response(notified(
            "urn:li:comment:(activity:7515,9001)",
            None,
            liked(),
        ))
        .unwrap();
        let shown = [
            "urn:li:comment:(activity:7515,9001)",
            "urn:li:comment:(activity:9999,9003)",
            "urn:li:share:7515",
            "urn:li:comment:(ugcPost:7514,9002)",
        ]
        .map(str::to_string);

        let activities = app.activities_for_comments(&shown).unwrap();

        assert_eq!(activities.len(), 1);
        assert_eq!(activities[0].activity.id, post);
        assert_eq!(activities[0].engagements.len(), 2);
        assert_eq!(activities[0].responses.len(), 1);
        assert!(app.activities_for_comments(&[]).unwrap().is_empty());
    }

    // Jane's reply, recorded from its notification on one line, then seen on the post's page with
    // its lines: the page's text takes its place, and the activity is reported changed once;
    // seeing the page again, or a reply no notification told of, changes nothing.
    #[test]
    fn completes_a_reply_its_posts_page_shows() {
        let (app, _) = app();
        let post = janes_post(&app);
        let comment = ByHand::Comment {
            text: "Well said, Jane!".to_string(),
            urn: Some("urn:li:comment:(activity:7515,9001)".to_string()),
        };
        app.record_by_hand_on_activity(ActivityKind::Post, "7515", comment)
            .unwrap();
        let reply = ResponseContent::Reply {
            text: "Thanks!  See you there.".to_string(),
            urn: "urn:li:comment:(activity:7515,9002)".to_string(),
        };
        app.record_response(notified("urn:li:comment:(activity:7515,9001)", None, reply))
            .unwrap();
        let shown = |urn: &str, text: &str| ShownReply {
            urn: urn.to_string(),
            text: text.to_string(),
        };
        let page = [
            shown(
                "urn:li:comment:(activity:7515,9002)",
                "Thanks!\n\nSee you there.",
            ),
            shown(
                "urn:li:comment:(activity:7515,9003)",
                "Someone else's reply",
            ),
            shown("urn:li:comment:(activity:7515,9004)", "  "),
        ];

        let completed = app.complete_replies(&page).unwrap();

        assert_eq!(completed.len(), 1);
        assert_eq!(completed[0].activity.id, post);
        assert_eq!(
            completed[0].responses[0].content,
            ResponseContent::Reply {
                text: "Thanks!\n\nSee you there.".to_string(),
                urn: "urn:li:comment:(activity:7515,9002)".to_string(),
            }
        );
        assert!(app.complete_replies(&page).unwrap().is_empty());
    }

    // The profile-views page shows two viewers, one of them the lead jane (her profile as the
    // page links it), and an hour later the same view a little further back: her view is
    // recorded once, the stranger's not at all, and the panel finds her among the page's viewers.
    #[test]
    fn records_the_views_of_the_users_profile_by_leads() {
        const DAY: i64 = 24 * 60 * 60 * 1000;
        let (app, refreshed) = app();
        let jane = app.db.leads().add("linkedin.com/in/jane").unwrap().unwrap();
        let viewer = |profile: &str, viewed_at: i64| Viewer {
            profile: profile.to_string(),
            headline: Some(" Recruiter ".to_string()),
            viewed_at,
            precision: DAY,
        };
        let read = 1_791_000_000_000;
        let page = [
            viewer("https://www.linkedin.com/in/stranger/", read - DAY),
            viewer("https://www.linkedin.com/in/Jane/", read - 3 * DAY),
        ];
        let before = *refreshed.lock().unwrap();

        let recorded = app.record_profile_views(&page).unwrap();
        let again = app
            .record_profile_views(&[viewer("linkedin.com/in/jane", read + 3_600_000 - 3 * DAY)])
            .unwrap();

        assert_eq!(recorded.len(), 1);
        assert_eq!(recorded[0].lead, jane);
        assert_eq!(recorded[0].views.len(), 1);
        assert_eq!(recorded[0].views[0].headline.as_deref(), Some("Recruiter"));
        assert!(again.is_empty());
        assert_eq!(*refreshed.lock().unwrap(), before + 1);
        let shown = [
            "https://www.linkedin.com/in/stranger/",
            "https://www.linkedin.com/in/jane/",
        ]
        .map(str::to_string);
        let viewers = app.profile_viewers(&shown).unwrap();
        assert_eq!(viewers.len(), 1);
        assert_eq!(viewers[0].views.len(), 1);
        assert_eq!(app.profile_views(read - 4 * DAY).unwrap().len(), 1);
        assert!(app.profile_views(read - DAY).unwrap().is_empty());
        let mut unrounded = viewer("linkedin.com/in/jane", read);
        unrounded.precision = 0;
        assert!(app.record_profile_views(&[unrounded]).is_err());
    }

    // The user saves two posts of a company's page, the panel finds them among the page's posts
    // in its order, the user notes one, clears the note, and removes it: the window is told of
    // each change, the words come trimmed, and a URN that is no post's (an ad's) is refused.
    #[test]
    fn saves_finds_and_removes_refs() {
        use crate::models::refs::{Author, Counts, Posted};
        let (app, refreshed) = app();
        let post = |urn: &str| Post {
            urn: urn.to_string(),
            url: format!("https://www.linkedin.com/feed/update/{urn}/"),
            author: Author {
                name: Some(" Recruitera\n".to_string()),
                url: None,
                picture_url: None,
                headline: Some("  ".to_string()),
            },
            context: None,
            text: Some("Explore Recruitera today!".to_string()),
            media: Vec::new(),
            counts: Counts::default(),
            posted: Some(Posted {
                at: 1_792_000_000_000,
                precision: 86_400_000,
            }),
            page_url: "https://www.linkedin.com/company/recruitera-ai/posts/".to_string(),
        };
        let before = *refreshed.lock().unwrap();

        let first = app.save_ref(post("urn:li:activity:1")).unwrap();
        let second = app.save_ref(post("urn:li:ugcPost:2")).unwrap();

        assert_eq!(first.post.author.name.as_deref(), Some("Recruitera"));
        assert_eq!(first.post.author.headline, None);
        assert_eq!(app.refs().unwrap(), [second.clone(), first.clone()]);
        let shown =
            ["urn:li:activity:1", "urn:li:activity:9", "urn:li:ugcPost:2"].map(str::to_string);
        assert_eq!(app.refs_among(&shown).unwrap(), [first.clone(), second]);
        let noted = app
            .set_ref_note(&first.id, Some(" Open with a question. ".to_string()))
            .unwrap();
        assert_eq!(noted.note.as_deref(), Some("Open with a question."));
        let cleared = app.set_ref_note(&first.id, Some("  ".to_string())).unwrap();
        assert_eq!(cleared.note, None);
        assert!(app.set_ref_note("nope", Some("Hi".to_string())).is_err());
        assert!(app.remove_ref(&first.id).unwrap());
        assert!(!app.remove_ref(&first.id).unwrap());
        assert_eq!(*refreshed.lock().unwrap(), before + 5);
        assert!(app.save_ref(post("urn:li:inAppPromotion:16342")).is_err());
        let mut unrounded = post("urn:li:activity:3");
        unrounded.posted = Some(Posted {
            at: 1,
            precision: 0,
        });
        assert!(app.save_ref(unrounded).is_err());
    }

    #[test]
    fn refuses_a_response_it_cannot_record() {
        let (app, _) = app();
        let urn = "urn:li:comment:(activity:7515,9001)";
        let reply = |text: &str, urn: &str| ResponseContent::Reply {
            text: text.to_string(),
            urn: urn.to_string(),
        };
        let mut nameless = notified(urn, None, liked());
        nameless.by.name = "  ".to_string();

        let refusals = [
            notified("urn:li:share:7515", None, liked()),
            nameless,
            notified(
                urn,
                None,
                reply("  ", "urn:li:comment:(activity:7515,9002)"),
            ),
            notified(urn, None, reply("Thanks!", "urn:li:share:9002")),
        ]
        .map(|made| app.record_response(made).unwrap_err().0);

        assert_eq!(
            refusals,
            [
                "urn:li:share:7515 names no comment",
                "who answered has no name",
                "the reply is empty",
                "the reply's urn:li:share:9002 names no comment",
            ]
        );
    }

    // Schedules a reply for the proposal `id`, due at `at`, as the user would.
    fn reply_due(app: &AppState, id: &str, text: &str, at: i64) {
        let reply = Content::Comment {
            text: text.to_string(),
        };
        app.db.schedules().add_all(id, &[(reply, at)]).unwrap();
    }

    // An app with two of a lead's comments, each with a proposal Claude wrote.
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

    /// A comment of jane's on Acme's post, as Apify's comments actor returns it.
    pub fn comment_item(id: &str) -> serde_json::Value {
        serde_json::json!({
            "id": id,
            "linkedinUrl": format!("https://www.linkedin.com/feed/update/{id}"),
            "commentary": "Congrats!",
            "createdAtTimestamp": 2_000,
            "post": { "linkedinUrl": "https://www.linkedin.com/posts/acme" }
        })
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
        let found: Vec<_> = [comment("a"), comment("b")]
            .iter()
            .filter_map(|item| {
                match crate::sources::read(Source::Comments, item, &lead.linkedin_url, 0) {
                    crate::sources::Read::Inside(item) => Some(item.activity),
                    _ => None,
                }
            })
            .collect();
        app.db
            .activities()
            .record(&lead.id, &scrape.id, &found)
            .unwrap();
        app.db.proposals().open_for_scrape(&scrape.id).unwrap();
        let ids: Vec<String> = app
            .db
            .proposals()
            .in_status(ProposalStatus::Writing)
            .unwrap()
            .into_iter()
            .map(|proposal| proposal.id)
            .collect();
        (app, ids)
    }

    /// An app signed in to the shared API as jane (as [`cloud_app`]), with two comments of her
    /// lead collected there, each with a proposal being written.
    pub async fn cloud_being_written() -> (AppState, Vec<String>) {
        use crate::priority::{Tier, Tiers};

        let (app, _) = cloud_app().await;
        let remote = app.account.remote().unwrap();
        let mut added = remote.add_leads("linkedin.com/in/jane", &[]).await.unwrap();
        let lead = added.leads.remove(0);
        let run = remote
            .start_run(None, &Tiers::default())
            .await
            .unwrap()
            .unwrap();
        let scrape = remote
            .start_scrape(&run.id, &lead.id, Source::Comments, Tier::Active)
            .await
            .unwrap();
        let results = crate::monitor::results(crate::monitor::Returned {
            source: Source::Comments,
            lead: &lead,
            items: &[comment_item("a"), comment_item("b")],
            since: 0,
            cost_usd: 0.0,
            looked_up: false,
        });
        remote.scrape_results(&scrape.id, &results).await.unwrap();
        remote.finish_run(&run.id).await.unwrap();
        let ids = remote
            .proposals(ProposalStatus::Writing, None, 50)
            .await
            .unwrap()
            .proposals
            .into_iter()
            .map(|proposal| proposal.id)
            .collect();
        (app, ids)
    }

    /// [`cloud_being_written`], each proposal written: three choices, the first picked.
    pub async fn cloud_with_proposals() -> (AppState, Vec<String>) {
        use crate::remote::proposals::{Answer, Written};

        let (app, ids) = cloud_being_written().await;
        let remote = app.account.remote().unwrap();
        while let Some(leased) = remote.lease_proposal().await.unwrap() {
            let written = |text| Written {
                text,
                reason: "Agrees.",
            };
            let answer = Answer {
                lease: &leased.lease,
                summary: None,
                suggestion: None,
                choices: vec![written("Well said."), written("True."), written("Agreed.")],
                pick: 1,
                importance: None,
                tag_ids: &[],
                transcript: &serde_json::Value::Null,
            };
            remote
                .answer_proposal(&leased.proposal.id, &answer)
                .await
                .unwrap()
                .unwrap();
        }
        (app, ids)
    }

    #[test]
    fn counts_the_proposals_being_written() {
        let (app, ids) = being_written();
        let proposals = app.db.proposals();
        assert_eq!(proposals.count(ProposalStatus::Writing).unwrap(), 2);

        // One fails while being written: it leaves the count for the failed ones.
        proposals.fail(&ids[0], "Claude is down").unwrap();

        assert_eq!(
            (
                proposals.count(ProposalStatus::Writing).unwrap(),
                proposals.count(ProposalStatus::Failed).unwrap()
            ),
            (1, 1)
        );
    }

    // The activity a proposal answers.
    fn activity_of(app: &AppState, id: &str) -> String {
        app.db.proposals().get(id).unwrap().unwrap().activity_id
    }

    #[tokio::test]
    async fn schedules_an_engagement_a_random_gap_later() {
        let (app, ids) = with_proposals();
        let before = db::now();
        let reply = engage(None, false, Some("Well said!"));

        let card = app
            .schedule_engagement(&activity_of(&app, &ids[0]), &reply, false)
            .await
            .unwrap();

        // At least the shortest gap later; how much later depends on the hour the test runs at
        // (after 21:00 it is the next morning), which pacing's own tests cover.
        assert!(card.schedules[0].due_at >= before + xsocial_core::pacing::MIN_GAP);
    }

    #[tokio::test]
    async fn schedules_a_leads_engagements_past_the_daily_limit_on_a_later_day() {
        use crate::pacing::day_of;

        let (app, ids) = with_proposals();
        assert!(app.set_daily_limit(Some(0)).is_err());
        app.set_daily_limit(Some(1)).unwrap();
        assert_eq!(app.db.settings().daily_limit().unwrap(), Some(1));

        // Both are the same lead's: the second goes the day after the first, at the earliest.
        let reply = engage(None, false, Some("Agreed."));
        let mut due = Vec::new();
        for id in &ids {
            let card = app
                .schedule_engagement(&activity_of(&app, id), &reply, false)
                .await
                .unwrap();
            due.push(card.schedules[0].due_at);
        }
        let [first, second] = due[..] else {
            panic!("two were scheduled");
        };
        assert!(day_of(second, &Local).start >= day_of(first, &Local).end);

        app.set_daily_limit(None).unwrap();
        assert_eq!(app.db.settings().daily_limit().unwrap(), None);
    }

    // With scheduling off nothing is scheduled, to the queue or to post now: the user engages
    // by hand. Turned back on, scheduling works again.
    #[tokio::test]
    async fn refuses_to_schedule_while_scheduling_is_off() {
        let (app, ids) = with_proposals();
        app.set_scheduling(false).unwrap();
        assert!(!app.db.settings().scheduling().unwrap());
        let activity = activity_of(&app, &ids[0]);
        let reply = engage(None, false, Some("Agreed."));

        for now in [false, true] {
            let error = app
                .schedule_engagement(&activity, &reply, now)
                .await
                .unwrap_err();
            assert!(error.0.starts_with("scheduling is off"));
        }

        app.set_scheduling(true).unwrap();
        let card = app
            .schedule_engagement(&activity, &reply, false)
            .await
            .unwrap();
        assert_eq!(card.schedules.len(), 1);
    }

    // Posting now needs Publora; without it nothing is scheduled at all. (Sending itself talks
    // to Publora, so it is not run in tests.)
    #[tokio::test]
    async fn refuses_to_post_now_until_publishing_is_set_up() {
        let (app, ids) = with_proposals();
        let activity = activity_of(&app, &ids[1]);

        let error = app
            .schedule_engagement(&activity, &engage(None, false, Some("Agreed.")), true)
            .await
            .unwrap_err();

        assert!(error.0.starts_with("set up publishing first"));
        assert!(app.activity_card(&activity).unwrap().schedules.is_empty());
    }

    // With scheduling off, a reply the user wrote on LinkedIn themselves is recorded, trimmed; a
    // reaction to the lead's comment, or an empty reply, is not. These activities are the lead's
    // comments.
    #[test]
    fn records_a_reply_made_by_hand() {
        let (app, ids) = with_proposals();
        app.set_scheduling(false).unwrap();
        let activity = activity_of(&app, &ids[0]);

        let like = ByHand::Reaction {
            reaction: Reaction::Like,
        };
        let manual = EngagementSource::Manual;
        let error = app.record_engagement(&activity, like, manual).unwrap_err();
        assert!(error.0.starts_with("a lead's comment only gets a reply"));
        let empty = ByHand::Comment {
            text: "  ".to_string(),
            urn: None,
        };
        assert!(app.record_engagement(&activity, empty, manual).is_err());

        let reply = ByHand::Comment {
            text: " Thank you! ".to_string(),
            urn: Some("urn:li:comment:1".to_string()),
        };
        let recorded = app
            .record_engagement(&activity, reply.clone(), manual)
            .unwrap();
        assert_eq!(recorded.engagements.len(), 1);
        assert_eq!(recorded.engagements[0].source, manual);
        assert_eq!(
            recorded.engagements[0].content,
            Content::Comment {
                text: "Thank you!".to_string()
            }
        );

        let error = app.record_engagement(&activity, reply, manual).unwrap_err();
        assert_eq!(error.0, "this comment is recorded already");
    }

    // The review lists each activity whose proposal is written, with what was done on it, until
    // the user settles it; one still being written waits in Writing instead.
    #[test]
    fn reviews_each_written_activity_until_it_is_settled() {
        let (app, ids) = being_written();
        let review = || {
            app.review(Shelf::Waiting, None, None, 50)
                .unwrap()
                .activities
        };
        assert!(review().is_empty());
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
        app.record_engagement(&activity_of(&app, &ids[0]), reply, EngagementSource::Manual)
            .unwrap();

        let listed = review();
        assert_eq!(listed.len(), 1);
        let card = &listed[0];
        assert_eq!(
            card.proposal.as_ref().map(|p| p.id.as_str()),
            Some(ids[0].as_str())
        );
        assert_eq!(card.engagements.len(), 1);
        assert!(card.schedules.is_empty());

        let settled = app.settle_activity(&card.activity.id).unwrap();
        assert!(settled.activity.settled_at.is_some());
        assert!(review().is_empty());
    }

    fn engage(reaction: Option<Reaction>, repost: bool, comment: Option<&str>) -> Engage {
        Engage {
            reaction,
            repost,
            comment: comment.map(str::to_string),
        }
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
        reply_due(&app, &ids[0], "Well said!", 0);
        let queue = [ScheduleStatus::Scheduled, ScheduleStatus::Sending];

        let all =
            |statuses: &[ScheduleStatus]| app.schedules(statuses, None, 50).unwrap().schedules;
        let waiting = all(&queue);
        assert_eq!(waiting.len(), 1);
        assert!(waiting[0].activity.is_some());
        let comment = waiting[0].schedule.id.clone();
        assert!(app.retry_schedule(&comment).is_err());

        app.cancel_schedule(&comment).unwrap();
        assert!(all(&queue).is_empty());
        assert_eq!(all(&[ScheduleStatus::Cancelled]).len(), 1);
        let error = app.cancel_schedule(&comment).unwrap_err();
        assert_eq!(error.0, "only a schedule still waiting can be cancelled");

        // Publora refused the second's reply: retrying it schedules it again, due now. Its
        // proposal is untouched: only the schedule failed.
        reply_due(&app, &ids[1], "Agreed.", 0);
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
        app.retry_schedule(&claimed.id).unwrap();
        let again = all(&queue);
        assert_eq!(again.len(), 1);
        assert_eq!(
            app.db.proposals().get(&ids[1]).unwrap().unwrap().status,
            ProposalStatus::Written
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
        let activity = activity_of(&app, &ids[0]);
        app.record_engagement(&activity, reply, EngagementSource::Claude)
            .unwrap();
        let engagement = app.engagements(&activity).unwrap().remove(0);

        app.delete_engagement(&engagement.id).unwrap();

        assert!(app.engagements(&activity).unwrap().is_empty());
        let error = app.delete_engagement(&engagement.id).unwrap_err();
        assert_eq!(error.0, "no such engagement");
    }

    // Two unranked activities to review, both counted with medium; then one ranked high, then
    // settled.
    #[test]
    fn counts_the_activities_to_review_for_the_tab() {
        let (app, ids) = with_proposals();
        let counts = || {
            let ToReview {
                total,
                by_importance: by,
                snoozed,
            } = app.to_review().unwrap();
            (total, (by.high, by.medium, by.low), snoozed)
        };
        assert_eq!(counts(), (2, (0, 2, 0), 0));

        let first = activity_of(&app, &ids[0]);
        app.db.activities().rank(&first, Importance::High).unwrap();
        assert_eq!(counts(), (2, (1, 1, 0), 0));

        app.settle_activity(&first).unwrap();
        assert_eq!(counts(), (1, (0, 1, 0), 0));
    }

    // Snoozed, an activity leaves the review for the Snoozed list until tomorrow, and the counts
    // follow; woken, it is back at once. A settled one cannot be snoozed, nor one not snoozed woken.
    #[test]
    fn snoozes_an_activity_until_tomorrow_and_wakes_it() {
        let (app, ids) = with_proposals();
        let first = activity_of(&app, &ids[0]);
        let waiting = || {
            app.review(Shelf::Waiting, None, None, 50)
                .unwrap()
                .activities
        };
        let snoozed = || {
            app.review(Shelf::Snoozed, None, None, 50)
                .unwrap()
                .activities
        };
        let counts = || {
            let to_review = app.to_review().unwrap();
            (to_review.total, to_review.snoozed)
        };

        let card = app.snooze_activity(&first).unwrap();
        let until = card.activity.snoozed_until.unwrap();
        assert!(until > db::now(), "until tomorrow, after now");
        assert!(
            until - db::now() <= 25 * 60 * 60 * 1000,
            "no later than tomorrow"
        );
        assert_eq!(waiting().len(), 1);
        assert_eq!(snoozed()[0].activity.id, first);
        assert_eq!(counts(), (1, 1));

        app.wake_activity(&first).unwrap();
        assert_eq!(waiting().len(), 2);
        assert!(snoozed().is_empty());
        assert_eq!(counts(), (2, 0));
        assert!(app.wake_activity(&first).is_err());

        app.settle_activity(&first).unwrap();
        assert!(app.snooze_activity(&first).is_err());
    }

    #[tokio::test]
    async fn shows_each_proposal_with_the_activity_it_answers() {
        let (app, _) = cloud_with_proposals().await;

        let page = app
            .proposals(ProposalStatus::Written, None, 1)
            .await
            .unwrap();

        assert_eq!(page.proposals.len(), 1);
        let activity = page.proposals[0].activity.as_ref().unwrap();
        assert_eq!(activity.text.as_deref(), Some("Congrats!"));
        // The second on the next page, and none after it.
        let next = app
            .proposals(ProposalStatus::Written, page.next.as_deref(), 1)
            .await
            .unwrap();
        assert_eq!(next.proposals.len(), 1);
        assert_eq!(next.next, None);
    }

    #[test]
    fn shows_in_the_feed_whether_an_activity_has_a_proposal_and_reads_it_on_demand() {
        let (app, ids) = with_proposals();
        // The second is being written again, as after a failed writing was retried.
        app.db
            .connection()
            .execute(
                "UPDATE proposals SET status = 'writing' WHERE id = ?1",
                [&ids[1]],
            )
            .unwrap();

        let feed = app.feed(&FeedQuery::default(), 10).unwrap();

        let mut statuses: Vec<Option<ProposalStatus>> = feed
            .activities
            .iter()
            .map(|activity| activity.proposal_status)
            .collect();
        statuses.sort_by_key(|status| status.map(ProposalStatus::as_str));
        assert_eq!(
            statuses,
            [Some(ProposalStatus::Writing), Some(ProposalStatus::Written)]
        );
    }

    #[tokio::test]
    async fn reads_an_activitys_proposal_on_demand() {
        let (app, ids) = cloud_with_proposals().await;
        let card = app.proposal_card(&ids[0]).await.unwrap().unwrap();
        let activity = card.activity.unwrap();

        let proposal = app.activity_proposal(&activity.id).await.unwrap().unwrap();

        assert_eq!(proposal.id, ids[0]);
        assert_eq!(proposal.choices.len(), 3);
        assert_eq!(app.activity_proposal("nope").await.unwrap(), None);
        assert!(app.proposal_card("nope").await.unwrap().is_none());
    }

    #[tokio::test]
    async fn revises_a_written_proposal_and_refuses_a_bad_revision() {
        use crate::engagement::Revised;

        let (app, ids) = cloud_with_proposals().await;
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
            .await
            .unwrap();

        let texts: Vec<&str> = revised.choices.iter().map(|c| c.text.as_str()).collect();
        assert_eq!(texts, ["Which roles?", "Remote?", "Congrats!"]);
        assert!(revised.choices[1].pick);
        let empty = app.revise_proposal(&ids[0], revision(["a", " ", "c"]));
        let refused = empty.await.unwrap_err().0.to_lowercase();
        assert!(refused.contains("choice 2 has no text"), "{refused}");
        assert!(
            app.revise_proposal("nope", revision(["a", "b", "c"]))
                .await
                .is_err()
        );
    }

    #[tokio::test]
    async fn refuses_a_suggestion_for_a_reply_or_without_a_reason() {
        // These proposals answer comments: replies, which take no suggestion.
        let (app, ids) = cloud_with_proposals().await;
        let like = |reason: &str| Suggestion {
            reaction: Reaction::Like,
            action: crate::models::proposals::Action::None,
            reason: reason.to_string(),
        };

        let blank = app.suggest_proposal(&ids[0], like("  "));
        assert_eq!(blank.await.unwrap_err().0, "the suggestion needs a reason");
        assert!(
            app.suggest_proposal(&ids[0], like("A job post."))
                .await
                .is_err()
        );
    }

    #[tokio::test]
    async fn edits_a_note_by_hand() {
        let (app, _) = cloud_app().await;
        let added = app.add_leads("linkedin.com/in/jane").await.unwrap();
        let lead = added.leads.first().unwrap();
        let note = app.add_note(&lead.id, "Short.").await.unwrap();

        let edited = app
            .update_note(&note.id, "Two lines at most.")
            .await
            .unwrap();

        assert_eq!(edited.text, "Two lines at most.");
        assert!(app.update_note(&note.id, "   ").await.is_err());
    }

    #[test]
    fn opens_an_empty_chat_and_refuses_what_cannot_be_sent() {
        let (app, _) = app();
        let chat = app.start_chat().unwrap();

        let view = app.chat(&chat.id).unwrap().unwrap();

        assert!(view.messages.is_empty());
        assert!(!view.answering);
        assert_eq!(app.chats().unwrap().len(), 1);
        let writing = |text: &str| Writing {
            text: text.to_string(),
            ..Writing::default()
        };
        assert_eq!(
            app.send(&chat.id, writing("   ")).unwrap_err().0,
            "write something to send"
        );
        assert!(app.send("nope", writing("Hi")).is_err());
        let revise = Writing {
            proposal_id: Some("nope".to_string()),
            ..writing("Revise it")
        };
        assert!(app.send(&chat.id, revise).is_err());
        // An image Claude cannot read is refused before the message is kept.
        let drawing = Writing {
            images: vec![Sent {
                media_type: "image/svg+xml".to_string(),
                data: "PHN2Zy8+".to_string(),
            }],
            ..writing("What is this?")
        };
        assert!(app.send(&chat.id, drawing).unwrap_err().0.contains("svg"));
        assert!(app.chat(&chat.id).unwrap().unwrap().messages.is_empty());
        assert!(app.message_image("nope").is_err());
        assert!(
            app.page("nope")
                .unwrap_err()
                .0
                .starts_with("no page with id nope")
        );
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

    // Quiet until a comment is on its way to LinkedIn, and again once it is published.
    #[tokio::test]
    async fn is_quiet_unless_a_comment_is_being_sent() {
        let (app, ids) = with_proposals();
        assert!(app.is_quiet());

        reply_due(&app, &ids[0], "Well said!", 0);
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
