//! Everything the app can be asked to do, in one place: the window's commands (`commands.rs`)
//! and the MCP server's tools (`mcp.rs`) are both thin wrappers over these methods, so a lead
//! added from Claude and one added in the window go through the same code, and either way the
//! window is told to refresh. The content's actions (ideas, their groups, content tags) are on
//! `AppState` too, in a module of their own (state/content.rs).

pub mod annotations;
pub mod assets;
pub mod blocks;
pub mod bulk;
pub mod companies;
pub mod content;
pub mod diffs;
pub mod drafting;
pub mod github;
pub mod issues;
pub mod live;
pub mod logs;
pub mod me;
pub mod metrics;
pub mod projects;
pub mod publications;
pub mod pulls;
pub mod recent;
pub mod referable;
pub mod references;
pub mod refs;
pub mod skills;
pub mod strategy;
pub mod tagging;
pub mod transfers;

use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use chrono::{DateTime, Days, Local, NaiveDate, NaiveTime};
use futures_util::future::try_join_all;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize, Serializer};
use serde_json::json;

use crate::account::{Account, Signed, Standing};
// A member's role in an org, renamed apart from a chat message's `Role` below.
use crate::analytics;
use crate::analytics::costs::{self, Costs};
use crate::apify::Apify;
use crate::assistant::{Asked, Assistant, Busy};
use crate::backup::{self, Backup};
use crate::budget::{self, LookupDay, ResearchDay, RunSpend};
use crate::cloud::{Invitation, Invited, Made, Member, Role as OrgRole, Session};
use crate::coverage::{self, BudgetCoverage};
use crate::db::{self, Database};
use crate::differ::progress::Progress;
use crate::engagement::{self, Revision};
use crate::extension::{Extension, Versions};
use crate::images::{self, Picture, Sent};
use crate::knowledge::{self, Knowledge};
use crate::live::Live;
use crate::media::Media;
use crate::models::activities::{
    Activity, FeedPage, FeedQuery, Importance, ImportanceCounts, Kind as ActivityKind, Shelf,
};
use crate::models::blocklist::Blocked;
use crate::models::chats::Chat;
use crate::models::engagements::{
    ByHand, Engagement as Engaged, Source as EngagementSource, comment_id_of, post_id_of,
};
use crate::models::leads::{Lead, Seen, canonical_url};
use crate::remote::analytics::LeadDay;
use crate::uploads::{self, FileToSend, Filed, SentFile, Text};
// The entries of a pasted list of profiles, split as the API splits them (packages/core).
use crate::models::advocates::{Advocate, AdvocateChange};
use crate::models::boosts::{Boost, BoostChoice};
use crate::models::images::Attached;
use crate::models::keys::{AddedKey, KeyChange, PubloraKey};
use crate::models::links::Link;
use crate::models::messages::{Attachment, AttachmentRef, Message, PageRef, Role};
use crate::models::notes::Note;
use crate::models::proposals::{Proposal, Status as ProposalStatus, Suggestion};
use crate::models::researches::Research;
use crate::models::responses::{Content as ResponseContent, Person, Response};
use crate::models::runs::{Run, Status as RunStatus};
use crate::models::schedules::{Schedule, Status as ScheduleStatus};
use crate::models::scrapes::Scrape;
use crate::models::settings::{
    Effort, ImportanceLevels, Model, check_apify_token, check_daily_limit, check_posts_per_lead,
    check_run_budget,
};
use crate::models::socials::{AccountFilter, PubloraAccount};
use crate::models::tags::{self, Tag};
use crate::models::viewings::ProfileView;
use crate::monitor::{Monitor, NotStarted};
use crate::page::{self, Kept, Page, Pages};
use crate::remote::chats::{ChatSince, Said};
use crate::report::{self, Report};
use crate::research::{self, Plan, Researched};
use crate::search;
use crate::skills::mirror::Mirror;
use crate::transcript::{self, Transcript};
use crate::updates::{self, Update, Updates};
use crate::writer::Writer;
use crate::{channel, office, schedule};
use crate::{priority, profile};
use xsocial_core::changes::Topic;
use xsocial_core::channels::{Channel, Owner, Platform};
use xsocial_core::limits::PaceNow;
use xsocial_core::messages::{AttachmentKind, MAX_ATTACHMENTS};
use xsocial_core::publora::Connection;

/// Tells the window what changed, named (core's `changes::Topic`), for the screens showing it
/// to fetch again, and only them: `(self.notify)(&[Topic::Strategy])` after a draft is saved.
pub type Notify = Arc<dyn Fn(&[Topic]) + Send + Sync>;

/// Wakes a background worker, to look for work sooner than it would.
pub type Nudge = Arc<dyn Fn() + Send + Sync>;

/// Stops the proposal writer's work on one of these proposals, by id, should it be under way.
pub type StopWriting = Arc<dyn Fn(&[String]) + Send + Sync>;

/// Turns the operating system's login item on or off (`lib.rs` passes the autostart plugin's).
pub type LoginItem = Arc<dyn Fn(bool) -> Result<(), String> + Send + Sync>;

/// What the window and MCP clients act on.
pub struct AppState {
    pub db: Arc<Database>,
    pub monitor: Arc<Monitor>,
    /// What the user keeps about themselves for the AI engine (src/knowledge.rs).
    knowledge: Arc<Knowledge>,
    /// The org's skills, unpacked here for the AI engine (src/skills/mirror.rs).
    skills: Arc<Mirror>,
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
    /// Held while the leads are read from the API, so callers at the same moment (the Leads
    /// screen's page, its counts, the status) wait for one read rather than each making its own.
    listing_read: tokio::sync::Mutex<()>,
    /// What "@" searches in that is slow to read, as it last read it, each kept a minute
    /// (state/recent.rs): the org's latest posts, its channels, its members and its strategy.
    recent: references::Searched,
    /// The assets' blocks a video player read (state/blocks.rs), so its many small parts are a
    /// few requests to the API.
    blocks: blocks::Blocks,
    /// Live editing's pipe to the org's socket (src/live.rs); one that tells no window until
    /// lib.rs gives the app's (`live`), as in tests.
    live: Arc<Live>,
    /// How far the diff this desktop builds is (differ/progress.rs), as the differ last told it;
    /// none while it builds none. lib.rs gives the differ's (`building`); none in tests.
    building: Building,
    /// The window's uploads to the library under way, and the files picked for them
    /// (state/transfers.rs).
    transfers: transfers::Uploads,
}

/// How far the diff this desktop builds is, shared by the differ, which writes it as it goes,
/// and the state, which reads it for the window and MCP.
pub type Building = Arc<Mutex<Option<Progress>>>;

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
/// would look, or stops what it took away.
#[derive(Clone)]
pub struct Wake {
    /// The proposal writer (src/writer.rs), after a proposal is sent back to be written.
    pub writer: Nudge,
    /// The proposal writer again, after proposals are cancelled: it stops the one under way.
    pub stop_writing: StopWriting,
    /// The differ (differ/run.rs), after a diff is started.
    pub differ: Nudge,
}

impl Wake {
    /// Wakes nobody: for tests, which run no workers.
    #[cfg(test)]
    pub fn none() -> Self {
        Self {
            writer: Arc::new(|| {}),
            stop_writing: Arc::new(|_| {}),
            differ: Arc::new(|| {}),
        }
    }
}

/// Why an action failed, in words for the person (or the Claude) who asked; sent to the window
/// and to MCP clients as that message.
#[derive(Debug, Clone, PartialEq)]
pub struct Error(pub String);

/// A text an agent's edits left (core's `edits`), as an optional text is kept: none when blank.
///
///   "## Goal\n…" → Some("## Goal\n…");   "  \n" → None
pub(crate) fn written(text: String) -> Option<String> {
    if text.trim().is_empty() {
        return None;
    }
    Some(text)
}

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
    /// The most posts a run collects of one lead, its latest: 2 by default.
    pub posts_per_lead: u32,
    /// The member the org's new leads go to, by their user id; null for whoever adds them.
    pub default_owner_id: Option<String>,
    /// The saved Publora API key with its middle hidden; null when none is saved, in which case
    /// what is scheduled waits in the queue. The key itself is never sent.
    pub publora_key_hint: Option<String>,
    /// The saved GitHub token the agent reads the org's repositories with, its middle hidden;
    /// null when none is saved, in which case the agent can't ask GitHub. The token itself never
    /// leaves the API.
    pub github_token_hint: Option<String>,
    /// The LinkedIn connection comments are published as, its id in Publora
    /// ("linkedin-Tz9W5i6ZYG"); null until the user chooses one, comments waiting until then.
    pub publora_platform: Option<String>,
    /// Whether the org develops with the mocked Publora (api/src/mock.rs), which answers in
    /// Publora's place; null in a copy that doesn't offer it (channel.rs, `offers_mocks`).
    pub mock_publora: Option<bool>,
    /// Whether the app makes things on LinkedIn through Publora (the queue, "Post now"); off,
    /// the user reacts, reposts and comments by hand, and scheduling is refused.
    pub scheduling: bool,
    /// Whether the app reacts on its own to the posts Xsocial suggests reacting to, and reposts
    /// on its own the ones it suggests reposting; each paced like the comments.
    pub auto_react: bool,
    pub auto_repost: bool,
    /// The most proposals of one lead that go out a day through the queue; null for no limit.
    pub daily_limit: Option<u32>,
    /// The user's pace, learned from LinkedIn's limits (api/src/publisher.rs): until when their
    /// account is paused after one (null when it is not), the gaps between two parts in minutes
    /// (10 to 20 until a limit stretches them), the most it sends in 24 hours (null before
    /// any limit), and the limits not yet forgiven.
    pub pace: PaceNow,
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
/// medium, which add up to it; `snoozed`, those the user snoozed out of it until later, the
/// Snoozed sub-tab's count; and `archived`, those they archived, the Archived sub-tab's; each in
/// none of the others:
/// `{ "total": 8, "byImportance": { "high": 2, "medium": 5, "low": 1 }, "snoozed": 3,
///    "archived": 4 }`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ToReview {
    pub total: i64,
    pub by_importance: ImportanceCounts,
    pub snoozed: i64,
    pub archived: i64,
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
    /// The companies looked up on HarvestAPI (src/companies.rs), day by day over the same days,
    /// today last.
    pub lookups: Vec<LookupDay>,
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

/// What changed in a chat since a reader last read it ([`AppState::chat_changes`]): the chat as it
/// stands (its title), the messages after the last it had and those it asked for again, in
/// order, for it to merge into what it has; and whether Claude is answering in it now.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ChatChanges {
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
    /// The ideas and publications they referenced (`@[Why we hire slowly](idea:i1)` in the
    /// text), each read as it stands now and kept with the message as its snapshot, given to the
    /// agent in full; at most [`MAX_ATTACHMENTS`].
    pub attachments: Vec<AttachmentRef>,
    /// The page open in Chrome, sent by the extension's panel for "@page" (src/page.rs).
    pub page: Option<Page>,
    /// The images they sent, as they arrived (src/images.rs, `receive`).
    pub images: Vec<Sent>,
    /// The files they sent, in the order the text names them (`file:0`, src/uploads.rs).
    pub files: Vec<FileToSend>,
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
#[derive(Debug, Serialize, Deserialize, JsonSchema)]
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
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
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
#[derive(Debug, Serialize, Deserialize, JsonSchema)]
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
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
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
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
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
        skills: Arc<Mirror>,
        notify: Notify,
        wake: Wake,
        login_item: LoginItem,
        extension: Extension,
        version: String,
        updates: Arc<Updates>,
        account: Arc<Account>,
    ) -> Self {
        let assistant = Assistant::new(
            account.clone(),
            knowledge.clone(),
            skills.clone(),
            notify.clone(),
        );
        Self {
            db,
            monitor,
            knowledge,
            skills,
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
            listing_read: tokio::sync::Mutex::new(()),
            recent: references::Searched::default(),
            blocks: blocks::Blocks::default(),
            live: Arc::new(Live::new(Arc::new(|_| {}))),
            building: Building::default(),
            transfers: transfers::Uploads::default(),
        }
    }

    /// The state with the differ's progress (src/lib.rs, `setup`).
    pub fn building(self, building: Building) -> Self {
        Self { building, ..self }
    }

    /// The state with this device's move to the cloud (src/lib.rs, `setup`).
    pub fn moving(self, moving: Moving) -> Self {
        Self {
            moving: Some(moving),
            ..self
        }
    }

    /// The state with the app's live editing, which tells the window (src/lib.rs, `setup`).
    pub fn live(self, live: Arc<Live>) -> Self {
        Self { live, ..self }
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

    /// Something of the org changed on the API (changes.rs), named by `topics`: the window
    /// fetches again what shows it; the leads are read again only when they or their tags
    /// changed, the writer looks for proposals to write only when activities or proposals did,
    /// and the differ for diffs to build only when diffs did.
    ///
    /// | topics             | leads read again | writer woken | differ woken | window told  |
    /// | ------------------ | ---------------- | ------------ | ------------ | ------------ |
    /// | chats              | no               | no           | no           | chats        |
    /// | leads              | yes              | no           | no           | leads        |
    /// | activities         | no               | yes          | no           | activities   |
    /// | diffs              | no               | no           | yes          | diffs        |
    /// | everything         | yes              | yes          | yes          | everything   |
    pub fn changed_on_the_api(&self, topics: &[Topic]) {
        let any = |wanted: &[Topic]| {
            topics
                .iter()
                .any(|topic| *topic == Topic::Everything || wanted.contains(topic))
        };
        if any(&[Topic::Leads, Topic::Tags]) {
            *self.lock_listing() = None;
        }
        (self.notify)(topics);
        if any(&[Topic::Activities, Topic::Proposals]) {
            (self.wake.writer)();
        }
        if any(&[Topic::Diffs]) {
            (self.wake.differ)();
        }
    }

    /// Whether the device is held while its data moves to the cloud (backup.rs): MCP refuses its
    /// tools then too, and the window shows only the backup.
    pub fn is_held(&self) -> bool {
        self.account.presence().held()
    }

    /// Signs in with `email` and `password`.
    pub async fn sign_in(&self, email: &str, password: &str) -> Result<Signed, Error> {
        let signed = self.account.sign_in(email, password).await?;
        noted("signed-in", Some(&signed));
        self.after_sign_in();
        self.tell_time_zone().await;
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
        noted("signed-in", Some(&signed));
        self.after_sign_in();
        self.tell_time_zone().await;
        Ok(signed)
    }

    // Someone just signed in: the window fetches again, and the writer and the differ, which
    // waited while no one was, take up what waits (the scheduler looks again within a minute).
    fn after_sign_in(&self) {
        (self.notify)(&[Topic::Everything]);
        (self.wake.writer)();
        (self.wake.differ)();
    }

    /// Tells the API this device's time zone, by its IANA name, as the user's in the org they
    /// work in: the days their daily limit is counted in (api/src/publisher.rs). Done when they start working in an org and when the app starts;
    /// one the system can't name, or an API out of reach, is left as it was, to say next time.
    pub async fn tell_time_zone(&self) {
        let (Ok(zone), Ok(remote)) = (iana_time_zone::get_timezone(), self.account.remote()) else {
            return;
        };
        let _ = remote
            .change_member_settings(json!({ "timeZone": zone }))
            .await;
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
            (backup::Busy::Chat, self.assistant.is_answering_any()),
        ]
        .into_iter()
        .filter_map(|(busy, under_way)| under_way.then_some(busy))
        .collect()
    }

    /// Signs this device out.
    pub async fn sign_out(&self) -> Result<(), Error> {
        self.account.sign_out().await?;
        noted("signed-out", None);
        (self.notify)(&[Topic::Everything]);
        Ok(())
    }

    /// Works in `org` from now on, on this device.
    pub async fn switch_org(&self, org: &str) -> Result<Signed, Error> {
        let signed = self.account.switch_org(org).await?;
        noted("org-switched", Some(&signed));
        (self.notify)(&[Topic::Everything]);
        self.tell_time_zone().await;
        Ok(signed)
    }

    /// Creates the org `name`, which the user runs, and works in it.
    pub async fn create_org(&self, name: &str) -> Result<Signed, Error> {
        let signed = self.account.create_org(name).await?;
        noted("org-created", Some(&signed));
        (self.notify)(&[Topic::Everything]);
        self.tell_time_zone().await;
        Ok(signed)
    }

    /// Joins an org with its invitation `code`, and works in it.
    pub async fn join_org(&self, code: &str) -> Result<Signed, Error> {
        let signed = self.account.join_org(code).await?;
        noted("org-joined", Some(&signed));
        (self.notify)(&[Topic::Everything]);
        self.tell_time_zone().await;
        Ok(signed)
    }

    /// The members of `org`, which the user is a member of.
    pub async fn org_members(&self, org: &str) -> Result<Vec<Member>, Error> {
        self.account.members(org).await
    }

    /// Gives `user` the role `role` in `org`; admins only.
    pub async fn set_member_role(&self, org: &str, user: &str, role: OrgRole) -> Result<(), Error> {
        self.account.set_role(org, user, role).await?;
        (self.notify)(&[Topic::Members]);
        Ok(())
    }

    /// Removes `user` from `org`, or leaves it when `user` is the user.
    pub async fn remove_member(&self, org: &str, user: &str) -> Result<(), Error> {
        self.account.remove_member(org, user).await?;
        (self.notify)(&[Topic::Members]);
        Ok(())
    }

    /// Makes an invitation to `org` for `email` with `role`, and its code, for the admin to pass
    /// on.
    pub async fn invite(&self, org: &str, email: &str, role: OrgRole) -> Result<Made, Error> {
        let made = self.account.invite(org, email, role).await?;
        (self.notify)(&[Topic::Members]);
        Ok(made)
    }

    /// `org`'s open invitations, without their codes; admins only.
    pub async fn org_invitations(&self, org: &str) -> Result<Vec<Invitation>, Error> {
        self.account.invitations(org).await
    }

    /// Takes back `org`'s invitation `id`; admins only.
    pub async fn revoke_invitation(&self, org: &str, id: &str) -> Result<(), Error> {
        self.account.revoke(org, id).await?;
        (self.notify)(&[Topic::Members]);
        Ok(())
    }

    /// The user's sessions, this device's marked current.
    pub async fn sessions(&self) -> Result<Vec<Session>, Error> {
        self.account.sessions().await
    }

    /// Ends one of the user's sessions.
    pub async fn end_session(&self, id: &str) -> Result<(), Error> {
        self.account.end_session(id).await?;
        (self.notify)(&[Topic::Settings]);
        Ok(())
    }

    /// Changes the password, given the current one; every other device is signed out.
    pub async fn change_password(&self, current: &str, password: &str) -> Result<(), Error> {
        self.account.change_password(current, password).await?;
        (self.notify)(&[Topic::Settings]);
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
        !self.monitor.is_running() && !self.assistant.is_answering_any()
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
            (self.notify)(&[Topic::Settings]);
        }
        versions
    }

    /// The lead for the LinkedIn profile at `url`, in any form, on the list or archived (its
    /// `archived_at` set); `None` when that profile is neither. The Chrome extension asks this
    /// for the profile you are on.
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
    /// importance left aside, and how many hold each tag (src/search.rs): the Leads screen's tabs
    /// and its tag filters' choices.
    pub async fn count_leads(&self, query: &search::Query) -> Result<search::Counts, Error> {
        let listing = self.listing().await?;
        search::counts(&listing.leads, &listing.ranked, query).map_err(Error)
    }

    // The leads on the list, and the order a run would check them in now, with their tiers and
    // bands (src/priority.rs), as `list_leads` and `count_leads` search them: read from the API
    // (every lead, the candidates, the tags) at most once every LISTING_FOR, as the Leads screen
    // asks for a page and its counts together, and afresh after any change made here.
    //
    // One read at a time: those asking while it goes wait for it, and take what it read, rather
    // than each asking the API for every lead (8 at once, as the Leads screen opened, before).
    async fn listing(&self) -> Result<Arc<Listing>, Error> {
        if let Some(listing) = self.fresh_listing() {
            return Ok(listing);
        }
        let _reading = self.listing_read.lock().await;
        // Read meanwhile by the one this waited for: taken as it is.
        if let Some(listing) = self.fresh_listing() {
            return Ok(listing);
        }
        let remote = self.account.remote()?;
        // The three asked at once: one round trip's wait, not three.
        let (leads, candidates, ranked_tags) =
            tokio::try_join!(remote.leads(), remote.candidates(), remote.ranked_tags())?;
        let now = db::now();
        let listing = Arc::new(Listing {
            leads,
            ranked: priority::ranked(candidates, &ranked_tags, now, &Local),
            read_at: Instant::now(),
        });
        *self.lock_listing() = Some(listing.clone());
        Ok(listing)
    }

    // The leads as last read, while read under LISTING_FOR ago; none otherwise.
    fn fresh_listing(&self) -> Option<Arc<Listing>> {
        self.lock_listing()
            .as_ref()
            .filter(|listing| listing.read_at.elapsed() < LISTING_FOR)
            .cloned()
    }

    // Forgets the leads read for searching, after a change to them, their tags or the tags'
    // ranks, so the next search reads them again.
    fn changed_leads(&self) {
        *self.lock_listing() = None;
        (self.notify)(&[Topic::Leads]);
    }

    // As `changed_leads`, for leads taken off the list or put back on it, whose activities
    // leave the review or come back to it: the window reads both again, told once.
    fn changed_leads_and_review(&self) {
        *self.lock_listing() = None;
        (self.notify)(&[Topic::Leads, Topic::Activities]);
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
    pub async fn lead_profile(&self, id: &str) -> Result<profile::Profile, Error> {
        let remote = self.account.remote()?;
        // What the profile shows, asked at once; only the activities' cards wait on the
        // activities. Its place and times come with the order the Leads screen reads too
        // (`listing`, read at most every LISTING_FOR), and its cost is the API's sum of its own
        // checks: never every lead's checks, nor the org's every charge by day.
        let (lead, activities, listing, cost) = tokio::try_join!(
            remote.lead(id),
            remote.all_lead_activities(id),
            self.listing(),
            remote.lead_cost(id),
        )?;
        let (Some(lead), Some(cost)) = (lead, cost) else {
            return Err(Error("no such lead".to_string()));
        };
        let cards = remote.cards_of(activities).await?;
        let facts = profile::Facts {
            ranked: &listing.ranked,
            cost,
        };
        let today = Local::now().date_naive();
        Ok(profile::profile(lead, &cards, &facts, today, &Local))
    }

    /// A page of a lead's activities, the latest done first, each as the review shows it: up to
    /// `limit`, from the activity `from` on (the latest when `None`), with the one the next page
    /// starts at. Whether or not the lead is still on the list.
    pub async fn lead_activities(
        &self,
        lead_id: &str,
        from: Option<&str>,
        limit: u32,
    ) -> Result<CardPage, Error> {
        self.account
            .remote()?
            .lead_activities(lead_id, from, limit)
            .await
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
        (self.notify)(&[Topic::Activities]);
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
        self.changed_leads_and_review();
        Ok(removed)
    }

    /// Archives several leads at once, each named as `remove_lead` takes it: off the list, out
    /// of every run and their activities out of the review, listed under Archived
    /// ([`Self::archived_leads`]) until unarchived or deleted. Adding one again leaves it
    /// archived. How many were on the list; a member archives only their own; an admin, anyone's.
    ///
    /// `["<jane's id>", "linkedin.com/in/john", "<an archived one>"]` → 2
    pub async fn archive_leads(&self, leads: &[String]) -> Result<usize, Error> {
        let archived = self.account.remote()?.archive_leads(leads).await?;
        self.changed_leads_and_review();
        Ok(archived)
    }

    /// Puts archived leads back on the list, each named as `remove_lead` takes it: in the next
    /// run, their activities back in the review. How many were archived.
    pub async fn unarchive_leads(&self, leads: &[String]) -> Result<usize, Error> {
        let unarchived = self.account.remote()?.unarchive_leads(leads).await?;
        self.changed_leads_and_review();
        Ok(unarchived)
    }

    /// A page of the archived leads, oldest added first, holding every word of `search` in their
    /// name, headline, location or profile (all of them when `None`): up to `limit` (1 to 100),
    /// from the lead `from` on (the previous page's `next`; the first page when `None`).
    pub async fn archived_leads(
        &self,
        search: Option<&str>,
        from: Option<&str>,
        limit: u32,
    ) -> Result<search::Page, Error> {
        self.account
            .remote()?
            .archived_leads(search, from, limit)
            .await
    }

    /// Gives leads (ids or profiles) to the member `owner`, as an admin: their review and the
    /// writing of their proposals go to them. How many changed hands.
    pub async fn assign_leads(&self, leads: &[String], owner: &str) -> Result<usize, Error> {
        let assigned = self.account.remote()?.assign_leads(leads, owner).await?;
        self.changed_leads();
        Ok(assigned)
    }

    pub async fn feed(&self, query: &FeedQuery, limit: u32) -> Result<FeedPage, Error> {
        self.account.remote()?.feed(query, limit).await
    }

    /// How many activities the feed holds at each level of importance, the unranked ones with
    /// medium, for a kind (every kind when `None`) and some leads (every lead when empty).
    pub async fn count_feed(
        &self,
        kind: Option<ActivityKind>,
        lead_ids: &[String],
    ) -> Result<ImportanceCounts, Error> {
        self.account.remote()?.feed_counts(kind, lead_ids).await
    }

    /// The Apify item an activity came from, as collected; `None` for an unknown id.
    pub async fn activity_raw(&self, id: &str) -> Result<Option<serde_json::Value>, Error> {
        self.account.remote()?.raw(id).await
    }

    /// What an activity's post shows, with its images downloaded for Claude to look at: the
    /// first `limit` of them, each that downloads (src/images.rs). `None` for an unknown id.
    pub async fn activity_pictures(
        &self,
        id: &str,
        limit: usize,
    ) -> Result<Option<(Media, Vec<Picture>)>, Error> {
        let Some(activity) = self.account.remote()?.activity(id).await? else {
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
        // Everything the status shows, asked of the API at once over one connection: the window
        // reads it again on every change, every 5 seconds during a run, and nine requests one
        // after another took two to four seconds; at once, one round trip's wait.
        let (org, runs, member, writing, failed_writing, queued, failed, listing, to_review) = tokio::try_join!(
            remote.org_settings(),
            remote.runs(None, recent.max(1)),
            remote.member_settings(),
            remote.count_proposals(ProposalStatus::Writing),
            remote.count_proposals(ProposalStatus::Failed),
            remote.count_schedules(&[ScheduleStatus::Scheduled, ScheduleStatus::Sending]),
            remote.count_schedules(&[ScheduleStatus::Failed]),
            self.listing(),
            self.to_review(),
        )?;
        let runs = runs.runs;
        let auto_run = org.auto_run_since.is_some();
        let engine = member.engine();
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
            scheduling: member.scheduling,
            auto_react: member.auto_react,
            auto_repost: member.auto_repost,
            daily_limit: member.daily_limit,
            pace: member.pace,
            advanced: member.advanced,
            model: engine.model,
            effort: engine.effort,
            run_budget_cents: org.run_budget_cents,
            posts_per_lead: org.posts_per_lead,
            default_owner_id: org.default_owner_id,
            publora_key_hint: org.secrets.publora_key,
            github_token_hint: org.secrets.github_token,
            publora_platform: member.publora_platform,
            mock_publora: channel::CURRENT.offers_mocks().then_some(org.mock_publora),
            writing,
            failed_writing,
            queued,
            failed,
            leads: listing.leads.len(),
            to_review,
            version: self.version.clone(),
            update: self.updates.state(),
        })
    }

    /// A page of the runs, the latest first: up to `limit`, from the run `from` on (the latest
    /// when `None`), with the one the next page starts at (remote/collection.rs, `runs`).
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
        // The run and its scrapes, asked at once; for an unknown run, whatever the scrapes
        // answered, there is none.
        let (run, scrapes) = tokio::join!(remote.run(run_id), remote.all_scrapes(run_id));
        let Some(run) = run? else {
            return Ok(None);
        };
        let scrapes = scrapes?;
        Ok(Some(RunDetails {
            report: report::report(&run, &scrapes),
            run,
            checks: u32::try_from(scrapes.len()).unwrap_or(u32::MAX),
        }))
    }

    /// A page of a run's scrapes, in the order they started: up to `limit`, from the scrape
    /// `from` on (the first when `None`), with the one the next page starts at
    /// (remote/collection.rs, `scrapes`).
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

    /// Ends the run `id` now, wherever it runs: one stuck on a computer that slept or quit, so
    /// the org can run again. Its checks so far stay; those still under way fail, and the desktop
    /// running it, if any, finds it ended and stops. Returns it as it ended. Refused, with why,
    /// for another member's run unless the user is an admin, or one ended already.
    pub async fn end_run(&self, id: &str) -> Result<Run, Error> {
        let ended = self
            .account
            .remote()?
            .finish_run(id)
            .await?
            .map_err(Error)?;
        (self.notify)(&[Topic::Runs]);
        Ok(ended)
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
        let remote = self.account.remote()?;
        // The engagement and the leads' tiers, asked at once.
        let (facts, listing) = tokio::try_join!(remote.engagement(since), self.listing())?;
        Ok(Analytics {
            days: analytics::days(&facts.collected, first, today, &Local),
            leads: analytics::leads::leads(&facts.standings, today, &Local),
            tiers: priority::Tiers::count(listing.ranked.iter().map(|lead| lead.tier)),
        })
    }

    /// What checking the leads cost on Apify against what it brought, by day, week and month
    /// (src/analytics/costs.rs): read from the oldest period the costs can show, the first of the
    /// month eleven months back.
    pub async fn costs(&self) -> Result<Costs, Error> {
        let today = Local::now().date_naive();
        let first = costs::first_day(today).and_time(NaiveTime::MIN);
        let since = schedule::to_epoch_ms(first).unwrap_or(0);
        let facts = self.account.remote()?.costs(since).await?;
        let day = |day: &str| NaiveDate::parse_from_str(day, "%Y-%m-%d").ok();
        let charges: Vec<costs::Charge> = facts
            .charges
            .iter()
            .filter_map(|charge| {
                Some(costs::Charge {
                    lead_id: charge.lead_id.clone(),
                    day: day(&charge.day)?,
                    usd: charge.usd,
                })
            })
            .collect();
        let on = |days: &[LeadDay]| -> Vec<(String, NaiveDate)> {
            days.iter()
                .filter_map(|lead| Some((lead.lead_id.clone(), day(&lead.day)?)))
                .collect()
        };
        let (posted, responded) = (on(&facts.posted), on(&facts.responded));
        let facts = costs::Facts {
            charges: &charges,
            posted: &posted,
            responded: &responded,
        };
        Ok(costs::costs(&facts, today))
    }

    /// How far the run budget went in the runs of the last `days` days (today included): each
    /// tier's leads a run checked against those it planned, run by run, and what run budget would
    /// check each tier in full, from what checks cost over those days, with how much of each the
    /// budget as set now covers (src/coverage.rs).
    pub async fn coverage(&self, days: u32) -> Result<BudgetCoverage, Error> {
        let facts = self.account.remote()?.coverage(days_ago_ms(days)).await?;
        let budget_usd = f64::from(facts.run_budget_cents) / 100.0;
        Ok(coverage::coverage(&facts.runs, &facts.checks, budget_usd))
    }

    /// What each run of the last `days` days (today included) spent on Apify, against the run
    /// budget, and the research the agent ran, day by day (src/budget.rs). A run's spending is
    /// what Apify charged for each of its leads' checks, and for the runs before runs checked
    /// leads one by one, for each of their sources.
    pub async fn usage(&self, days: u32) -> Result<Usage, Error> {
        let today = Local::now().date_naive();
        let first = today
            .checked_sub_days(Days::new(u64::from(days.saturating_sub(1))))
            .unwrap_or(today);
        let dates: Vec<NaiveDate> = first.iter_days().take_while(|day| *day <= today).collect();
        let facts = self.account.remote()?.usage(days_ago_ms(days)).await?;
        Ok(Usage {
            budget_usd: f64::from(facts.run_budget_cents) / 100.0,
            runs: facts
                .runs
                .into_iter()
                .map(|run| RunSpend {
                    run_id: run.run_id,
                    started_at: run.started_at,
                    spent_usd: run.spent_usd,
                })
                .collect(),
            research: budget::research_daily(&facts.researches, &dates, local_date),
            lookups: budget::lookup_daily(&facts.lookups, &dates, local_date),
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
        (self.notify)(&[Topic::Leads]);
        Ok(found)
    }

    /// Turns collecting the leads' comments on or off, from the next run on.
    pub async fn set_collect_comments(&self, enabled: bool) -> Result<(), Error> {
        self.change_org_settings(json!({ "collectComments": enabled }))
            .await
    }

    /// Turns the mocked Publora on or off for the org (admins only), for developing: on, the API
    /// answers in Publora's place, and nothing reaches Publora or LinkedIn. A switch forgets each
    /// member's chosen LinkedIn account, which was the other Publora's. Refused by a copy that
    /// doesn't offer it, and by an API that doesn't allow it (the deployed one).
    pub async fn set_mock_publora(&self, enabled: bool) -> Result<(), Error> {
        if !channel::CURRENT.offers_mocks() {
            return Err(Error(
                "A mocked Publora is for the dev build only.".to_string(),
            ));
        }
        self.change_org_settings(json!({ "mockPublora": enabled }))
            .await
    }

    /// Names the member the org's new leads go to, whoever adds them (admins only); `None` gives
    /// each new lead to whoever adds it.
    pub async fn set_default_owner(&self, owner: Option<&str>) -> Result<(), Error> {
        self.change_org_settings(json!({ "defaultOwnerId": owner }))
            .await
    }

    /// Turns giving every post its suggested reaction on its own, before the user reviews it, on
    /// or off, for the proposals written from now on. Those scheduled already stay in the queue,
    /// to cancel there (Schedules) if the user no longer wants them.
    pub async fn set_auto_react(&self, enabled: bool) -> Result<(), Error> {
        self.change_member_settings(json!({ "autoReact": enabled }))
            .await
    }

    /// Turns reposting on its own the posts Xsocial suggests reposting on or off, as
    /// [`Self::set_auto_react`] does for reactions.
    pub async fn set_auto_repost(&self, enabled: bool) -> Result<(), Error> {
        self.change_member_settings(json!({ "autoRepost": enabled }))
            .await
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
        (self.notify)(&[Topic::Settings]);
        Ok(())
    }

    /// Turns making things on LinkedIn through Publora on or off. Off, the queue pauses (what is
    /// scheduled waits for it to be turned back on), nothing new can be scheduled or sent at once,
    /// and nothing is planned on its own; what the user makes by hand meanwhile cancels the same
    /// part waiting, so it never goes out twice. Back on, the queue picks up where it stopped.
    pub async fn set_scheduling(&self, enabled: bool) -> Result<(), Error> {
        self.change_member_settings(json!({ "scheduling": enabled }))
            .await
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
        (self.notify)(&[Topic::Settings]);
        Ok(())
    }

    /// Shows or hides the window's advanced views, such as a proposal's transcript. Only what
    /// the window shows changes: transcripts are kept either way.
    pub async fn set_advanced(&self, enabled: bool) -> Result<(), Error> {
        self.change_member_settings(json!({ "advanced": enabled }))
            .await
    }

    /// Sets the most items one run may collect from `source` across every lead, from the next
    /// run on. Between 1 and 10,000; reactions are not collected, so they have none.
    /// Sets the most proposals of one lead that go out a day, through the queue, or removes the
    /// limit (`None`). From now on: what is scheduled or planned next is paced by it, and the
    /// publisher holds back what was queued before, a day at a time. "Post now" is not held to
    /// it.
    pub async fn set_daily_limit(&self, limit: Option<u32>) -> Result<(), Error> {
        if let Some(problem) = limit.and_then(check_daily_limit) {
            return Err(Error(problem));
        }
        self.change_member_settings(json!({ "dailyLimit": limit }))
            .await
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

    /// Sets the most posts a run collects of one lead, its latest, from the next run on. Refused,
    /// with why, below 1 or above 30.
    pub async fn set_posts_per_lead(&self, posts: u32) -> Result<(), Error> {
        if let Some(problem) = check_posts_per_lead(posts) {
            return Err(Error(problem));
        }
        self.change_org_settings(json!({ "postsPerLead": posts }))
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
        (self.notify)(&[Topic::Settings]);
        Ok(())
    }

    /// Saves the Publora API key schedules are sent with; an empty one clears it.
    /// Either way the LinkedIn connection to comment as is cleared too, for the user to choose
    /// it among the new key's connections.
    pub async fn set_publora_key(&self, key: &str) -> Result<(), Error> {
        let trimmed_key = key.trim();
        if let Some(problem) = publora_key_problem(trimmed_key) {
            return Err(Error(problem.to_string()));
        }
        self.set_secret("publora-key", trimmed_key).await
    }

    /// The org's Publora keys (docs/publora.md, §2), in the order they were brought, each only
    /// as its hint: whether it publishes the org's posts, how it stood at its last sync.
    pub async fn publora_keys(&self) -> Result<Vec<PubloraKey>, Error> {
        self.account.remote()?.publora_keys().await
    }

    /// Brings the Publora key `value` into the org as `name` (admins only): the org's first one
    /// publishes, and its accounts are read at once. It, and the org's keys of the same value;
    /// the window is told.
    pub async fn add_publora_key(&self, name: &str, value: &str) -> Result<AddedKey, Error> {
        let trimmed_value = value.trim();
        if let Some(problem) = publora_key_problem(trimmed_value) {
            return Err(Error(problem.to_string()));
        }
        let added_key = self
            .account
            .remote()?
            .add_publora_key(name, trimmed_value)
            .await?;
        (self.notify)(&[Topic::Settings]);
        Ok(added_key)
    }

    /// Renames the org's key `id`, replaces its value, or makes it the one the org's posts go out
    /// through, as `change` says (admins only); the key as it is then. The window is told.
    pub async fn update_publora_key(
        &self,
        id: &str,
        change: &KeyChange,
    ) -> Result<PubloraKey, Error> {
        if let Some(problem) = change.key.as_deref().and_then(publora_key_problem) {
            return Err(Error(problem.to_string()));
        }
        let updated_key = self
            .account
            .remote()?
            .update_publora_key(id, change)
            .await?;
        (self.notify)(&[Topic::Settings, Topic::Channels]);
        Ok(updated_key)
    }

    /// Removes the org's key `id` (admins only); false when it had none such. Its accounts stay,
    /// reached by the org's other keys or by none. The window is told.
    pub async fn delete_publora_key(&self, id: &str) -> Result<bool, Error> {
        let deleted = self.account.remote()?.delete_publora_key(id).await?;
        (self.notify)(&[Topic::Settings, Topic::Channels]);
        Ok(deleted)
    }

    /// Reads the org's key `id`'s accounts from its Publora now; the key as its sync left it
    /// (`refused` when Publora refused it). The window is told.
    pub async fn sync_publora_key(&self, id: &str) -> Result<PubloraKey, Error> {
        let synced_key = self.account.remote()?.sync_publora_key(id).await?;
        (self.notify)(&[Topic::Settings]);
        Ok(synced_key)
    }

    /// The org's social accounts (docs/publora.md, §3): every one its keys reach, once however
    /// many keys reach it, by name, as `filter` narrows them, each with whose it is.
    pub async fn publora_accounts(
        &self,
        filter: &AccountFilter,
    ) -> Result<Vec<PubloraAccount>, Error> {
        self.account.remote()?.publora_accounts(filter).await
    }

    /// Makes `owner` whose the org's account `id` is: the org (its pages) or a member (their own
    /// profile), or nobody's for `None`. An admin sets any; a member only takes an account
    /// nobody has as their own, or lets theirs go. The account, with its owner; the window is
    /// told, its channels and advocates too (an account's owner is its channel's, and says whose
    /// advocate it is).
    pub async fn set_publora_account_owner(
        &self,
        id: &str,
        owner: Option<&Owner>,
    ) -> Result<PubloraAccount, Error> {
        let owned_account = self
            .account
            .remote()?
            .set_publora_account_owner(id, owner)
            .await?;
        (self.notify)(&[Topic::Settings, Topic::Channels, Topic::Advocates]);
        Ok(owned_account)
    }

    /// The org's advocates (docs/advocacy.md, §3), by their account's name, each with what they
    /// commit to.
    pub async fn advocates(&self) -> Result<Vec<Advocate>, Error> {
        self.account.remote()?.advocates().await
    }

    /// Makes each of the org's LinkedIn accounts `account_ids` an advocate, every part on (an
    /// admin any, a member only their own); those already one stay as they are. Their
    /// advocates; the window is told.
    pub async fn add_advocates(&self, account_ids: &[String]) -> Result<Vec<Advocate>, Error> {
        let added_advocates = self.account.remote()?.add_advocates(account_ids).await?;
        (self.notify)(&[Topic::Advocates]);
        Ok(added_advocates)
    }

    /// Changes what the advocate `id` commits to, who they are, or pauses them, as `change`
    /// says (an admin any, a member only their own); the advocate as it is then. The window is
    /// told.
    pub async fn update_advocate(
        &self,
        id: &str,
        change: &AdvocateChange,
    ) -> Result<Advocate, Error> {
        let updated_advocate = self.account.remote()?.update_advocate(id, change).await?;
        (self.notify)(&[Topic::Advocates]);
        Ok(updated_advocate)
    }

    /// Removes the advocate `id` (an admin any, a member only their own); false when the org had
    /// none such. The window is told.
    pub async fn remove_advocate(&self, id: &str) -> Result<bool, Error> {
        let removed = self.account.remote()?.remove_advocate(id).await?;
        (self.notify)(&[Topic::Advocates]);
        Ok(removed)
    }

    /// The boost of the publication `publication` (docs/advocacy.md, §4): whether it is boosted,
    /// the parts it leaves out, and its advocates' parts on each of its LinkedIn posts, finished
    /// ones included.
    pub async fn publication_boost(&self, publication: &str) -> Result<Boost, Error> {
        self.account.remote()?.publication_boost(publication).await
    }

    /// Chooses the publication `publication`'s boost, whole: boosted or not, and the parts it
    /// leaves out, before scheduling or after (the API cancelling or planning what is planned).
    /// Its boost then; the window is told.
    pub async fn set_publication_boost(
        &self,
        publication: &str,
        choice: &BoostChoice,
    ) -> Result<Boost, Error> {
        let boost = self
            .account
            .remote()?
            .set_publication_boost(publication, choice)
            .await?;
        (self.notify)(&[Topic::Publications, Topic::Schedules]);
        Ok(boost)
    }

    /// Takes the waiting boost part `id` off its post: one advocate's part, for this post only,
    /// left out from then on. Its publication's boost then; the window is told.
    pub async fn cancel_boost_part(&self, id: &str) -> Result<Boost, Error> {
        let boost = self.account.remote()?.cancel_boost_part(id).await?;
        (self.notify)(&[Topic::Schedules]);
        Ok(boost)
    }

    /// Tries the failed boost part `id` again, due now. Its publication's boost then; the window
    /// is told.
    pub async fn retry_boost_part(&self, id: &str) -> Result<Boost, Error> {
        let boost = self.account.remote()?.retry_boost_part(id).await?;
        (self.notify)(&[Topic::Schedules]);
        Ok(boost)
    }

    /// The LinkedIn accounts connected to the user's Publora account, to choose which one
    /// comments. Asks Publora, so it needs the key saved first.
    pub async fn publora_connections(&self) -> Result<Vec<Connection>, Error> {
        self.account.remote()?.publora_connections().await
    }

    /// The org's channels: the accounts connected to its Publora on every platform we publish
    /// to, which its publications go out on (docs/content.md, §4.4). Asks Publora each time,
    /// so it needs the org's key saved first.
    pub async fn channels(&self) -> Result<Vec<Channel>, Error> {
        self.account.remote()?.channels().await
    }

    /// Makes `owner` whose the channel is: the org (its pages; posts there are the org's,
    /// org-post) or a member (their own account; posts there are theirs, member-post, in their
    /// voice), or nobody's for `None`. An admin sets any; a member only takes a channel nobody
    /// has as their own, or lets theirs go. The channel, with its owner; the window is told.
    pub async fn set_channel_owner(
        &self,
        channel: &str,
        owner: Option<&Owner>,
    ) -> Result<Channel, Error> {
        let changed = self
            .account
            .remote()?
            .set_channel_owner(channel, owner)
            .await?;
        (self.notify)(&[Topic::Channels]);
        Ok(changed)
    }

    /// Chooses the user's identity, the LinkedIn account they engage as, by its id in Publora
    /// ("linkedin-Tz9W5i6ZYG"), after checking a key of the org's reaches it (docs/publora.md,
    /// §4). The API makes it theirs, refusing one the org or another member owns. Queued
    /// comments that are due go out as it from then on, through any key reaching it.
    pub async fn set_publora_platform(&self, platform_id: &str) -> Result<(), Error> {
        let linkedin_filter = AccountFilter {
            platform: Some(Platform::Linkedin),
            key: None,
        };
        let linkedin_accounts = self.publora_accounts(&linkedin_filter).await?;
        if !linkedin_accounts
            .iter()
            .any(|account| account.platform_id == platform_id)
        {
            return Err(Error(format!(
                "no key of the org reaches the LinkedIn account {platform_id}: connect it on app.publora.com"
            )));
        }
        self.change_member_settings(json!({ "publoraPlatform": platform_id }))
            .await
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
        (self.notify)(&[Topic::Settings]);
        Ok(())
    }

    /// The org on the API, for what the agent knows of the user. Refused while the backup holds
    /// the device (backup.rs): mirroring the API's knowledge into the folder deletes what the API
    /// lacks, which until the backup is done includes the uploads and saved pages it has still to
    /// send.
    fn knowledge_remote(&self) -> Result<crate::remote::Remote, Error> {
        if self.is_held() {
            return Err(Error(
                "Your data is moving to the cloud. Try again once it's done.".into(),
            ));
        }
        self.account.remote()
    }

    /// Everything the AI engine knows about the user: their instructions, their folders, the
    /// files they uploaded and the links they gave.
    pub async fn knowledge(&self) -> Result<knowledge::View, Error> {
        let remote = self.knowledge_remote()?;
        // The member's files brought here, and their instructions, at once.
        let ((), settings) = tokio::try_join!(
            async { Ok::<_, Error>(self.knowledge.sync(&remote).await?) },
            remote.member_settings(),
        )?;
        let instructions = settings.instructions;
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
    pub async fn importance_levels(&self) -> Result<ImportanceLevels, Error> {
        Ok(self.account.remote()?.org_settings().await?.importance)
    }

    /// Saves what each level of importance means, all three at once, followed from the next
    /// proposal on; a blank level clears it. Activities ranked before keep their level.
    pub async fn set_importance_levels(&self, levels: &ImportanceLevels) -> Result<(), Error> {
        self.change_org_settings(json!({ "importance": levels }))
            .await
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
        (self.notify)(&[Topic::Tags]);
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
        (self.notify)(&[Topic::Tags]);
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
    pub async fn set_activity_importance(
        &self,
        activity_id: &str,
        importance: Importance,
    ) -> Result<ActivityCard, Error> {
        let remote = self.account.remote()?;
        let card = remote.set_importance(activity_id, importance).await?;
        (self.notify)(&[Topic::Activities]);
        Ok(card)
    }

    /// Sets an activity's tags to exactly these, by name, whatever their case, replacing those
    /// Claude attached with its proposal; none takes every tag off. Returns it as the review
    /// shows it; refused for an unknown id, or a name no tag has (naming the tags there are).
    ///
    /// With the tags "Job post" and "Funding", an activity tagged "Job post" and the names
    /// `["job post", "funding"]` is tagged with both; with `[]`, with neither.
    pub async fn set_activity_tags(
        &self,
        activity_id: &str,
        names: &[String],
    ) -> Result<ActivityCard, Error> {
        let remote = self.account.remote()?;
        let tag_ids = tags::resolve(&remote.tags().await?, names).map_err(Error)?;
        let card = remote.set_tags(activity_id, &tag_ids).await?;
        (self.notify)(&[Topic::Activities]);
        Ok(card)
    }

    /// Lets the AI engine read a folder of the user's, where it is: never written to. Its path
    /// is kept among the member's settings on the API, its files only ever read here.
    pub async fn add_knowledge_folder(&self, path: &str) -> Result<knowledge::Folder, Error> {
        let remote = self.knowledge_remote()?;
        let folder = self.knowledge.add_folder(&remote, path).await?;
        (self.notify)(&[Topic::Knowledge]);
        Ok(folder)
    }

    /// Stops the AI engine reading a folder, by its path; nothing in it is touched. False for a
    /// path not among the user's folders.
    pub async fn remove_knowledge_folder(&self, path: &str) -> Result<bool, Error> {
        let remote = self.knowledge_remote()?;
        let removed = self.knowledge.remove_folder(&remote, path).await?;
        (self.notify)(&[Topic::Knowledge]);
        Ok(removed)
    }

    /// Copies files from the user's disk into the app's own knowledge, all or none: a file it
    /// cannot take (a photo, over 10 MB) refuses the lot before any is copied, so trying again
    /// does not copy the rest twice.
    pub async fn upload_knowledge_files(
        &self,
        paths: &[PathBuf],
    ) -> Result<Vec<knowledge::File>, Error> {
        for path in paths {
            knowledge::check_upload(path)?;
        }
        let remote = self.knowledge_remote()?;
        self.knowledge.sync(&remote).await?;
        let mut files = Vec::with_capacity(paths.len());
        for path in paths {
            let uploaded = self.knowledge.upload_to(&remote, path).await;
            files.push(uploaded);
        }
        (self.notify)(&[Topic::Knowledge]);
        Ok(files.into_iter().collect::<Result<_, _>>()?)
    }

    /// Saves a text file in the user's knowledge, under `name`, or "name (2).md" when taken.
    pub async fn add_knowledge_file(
        &self,
        name: &str,
        text: &str,
    ) -> Result<knowledge::File, Error> {
        let remote = self.knowledge_remote()?;
        self.knowledge.sync(&remote).await?;
        let file = self
            .knowledge
            .add_file_to(&remote, name, text.as_bytes())
            .await?;
        (self.notify)(&[Topic::Knowledge]);
        Ok(file)
    }

    /// Deletes an uploaded file from the user's knowledge; false when there is none of that
    /// name.
    pub async fn remove_knowledge_file(&self, name: &str) -> Result<bool, Error> {
        let remote = self.knowledge_remote()?;
        let removed = self.knowledge.remove_file_from(&remote, name).await?;
        (self.notify)(&[Topic::Knowledge]);
        Ok(removed)
    }

    /// Fetches a page and saves it for the AI engine to read; a link given before is fetched
    /// again.
    pub async fn add_link(&self, url: &str) -> Result<Link, Error> {
        let remote = self.knowledge_remote()?;
        let link = self.knowledge.add_link(&remote, url).await?;
        (self.notify)(&[Topic::Knowledge]);
        Ok(link)
    }

    /// Fetches a link's page again; what was saved stays when it can no longer be fetched.
    pub async fn refresh_link(&self, id: &str) -> Result<Link, Error> {
        let remote = self.knowledge_remote()?;
        let link = self
            .knowledge
            .refresh_link(&remote, id)
            .await?
            .ok_or_else(|| Error(format!("no link {id}")))?;
        (self.notify)(&[Topic::Knowledge]);
        Ok(link)
    }

    /// Forgets a link and deletes its saved page; false for an unknown id.
    pub async fn remove_link(&self, id: &str) -> Result<bool, Error> {
        let remote = self.knowledge_remote()?;
        let removed = self.knowledge.remove_link(&remote, id).await?;
        (self.notify)(&[Topic::Knowledge]);
        Ok(removed)
    }

    /// A page of the proposals in one status, oldest first, each with the activity it answers:
    /// up to `limit`, from the proposal `from` on (the oldest when `None`), with the one the next
    /// page starts at (remote/proposals.rs, `proposals`).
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

    /// Records what the user made by hand on LinkedIn on an activity: a reaction, a repost or a
    /// comment, as an engagement, told by `source` (Claude, or the user in the window or panel).
    /// That part's schedule still waiting is cancelled, so it never goes out twice. Works whether
    /// scheduling is on or off. Refused, with why, for an unknown activity, an empty comment, a
    /// reaction or repost on a lead's comment, or what was recorded already (the reaction
    /// standing, the repost). Returns the activity as the review shows it.
    pub async fn record_engagement(
        &self,
        activity_id: &str,
        made: ByHand,
        source: EngagementSource,
    ) -> Result<ActivityCard, Error> {
        let made = trimmed(made)?;
        let remote = self.account.remote()?;
        let card = remote.card(activity_id).await?;
        let on_comment = card.activity.kind == ActivityKind::Comment;
        if on_comment && !matches!(made, ByHand::Comment { .. }) {
            return Err(Error(
                "a lead's comment only gets a reply: it cannot be reacted to or reposted"
                    .to_string(),
            ));
        }
        if remote
            .record_engagement(activity_id, &made, source)
            .await?
            .is_err()
        {
            return Err(Error(by_hand_refusal(&made).to_string()));
        }
        (self.notify)(&[Topic::Engagements, Topic::Activities]);
        remote.card(activity_id).await
    }

    /// Records what the user made by hand on a lead's post or comment, named by its LinkedIn id,
    /// as the Chrome extension saw it in LinkedIn's own requests: an engagement on each lead
    /// activity with that id, as [`Self::record_engagement`] does (a reply to a comment is a
    /// comment on it). Returns the activities it changed: none for an activity no lead wrote,
    /// and none when it was recorded already (a repost seen twice), as the extension reports
    /// every time it sees one and only a change matters.
    pub async fn record_by_hand_on_activity(
        &self,
        kind: ActivityKind,
        linkedin_id: &str,
        made: ByHand,
    ) -> Result<Vec<ActivityCard>, Error> {
        let made = trimmed(made)?;
        let recorded = self
            .account
            .remote()?
            .record_engaged(kind, linkedin_id, &made)
            .await?;
        if !recorded.is_empty() {
            (self.notify)(&[Topic::Engagements, Topic::Activities]);
        }
        Ok(recorded)
    }

    /// What the user did on LinkedIn on an activity (a lead's post or comment), the earliest
    /// first: their reactions (one taken back is marked `undoneAt`), repost and comments. Empty
    /// for an activity nothing was done on.
    pub async fn engagements(&self, activity_id: &str) -> Result<Vec<Engaged>, Error> {
        self.account.remote()?.engagements(activity_id).await
    }

    /// Records a response to one of the user's comments (a reaction to it or a reply), as a
    /// LinkedIn notification tells it ([`Notified`]), on each comment engagement it answers. The
    /// API finds the comment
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
    pub async fn record_response(&self, notified: Notified) -> Result<Vec<ActivityCard>, Error> {
        let notified = notified.trimmed()?;
        let urn = notified.comment_urn.as_str();
        if post_id_of(urn).is_none() || comment_id_of(urn).is_none() {
            return Err(Error(format!("{urn} names no comment")));
        }
        let changed = self.account.remote()?.record_response(&notified).await?;
        if !changed.is_empty() {
            (self.notify)(&[Topic::Activities]);
        }
        Ok(changed)
    }

    /// The lead activities the user's comments `comment_urns` are on, as the review shows them,
    /// in the order of the comments, each once: what the Chrome extension's panel shows beside
    /// LinkedIn's notifications page, for the comments its notifications answer. A comment not
    /// recorded (none on a lead's activity), or a URN that names no comment, is passed over.
    ///
    ///   [comment on jane's post, a comment on a stranger's, another on jane's post] → [jane's post]
    pub async fn activities_for_comments(
        &self,
        comment_urns: &[String],
    ) -> Result<Vec<ActivityCard>, Error> {
        self.account.remote()?.commented(comment_urns).await
    }

    /// Completes the replies a post's page shows ([`ShownReply`]), as the Chrome extension reads
    /// it, that are recorded from LinkedIn's notifications: each takes the page's text when it
    /// says more, or the same with its lines. Returns the activities it changed, once each: none
    /// when the page shows no reply recorded, or each as recorded already. A reply with no text,
    /// or a URN that names no comment, is passed over.
    pub async fn complete_replies(&self, shown: &[ShownReply]) -> Result<Vec<ActivityCard>, Error> {
        let shown: Vec<ShownReply> = shown
            .iter()
            .filter(|reply| !reply.text.trim().is_empty())
            .cloned()
            .collect();
        if shown.is_empty() {
            return Ok(Vec::new());
        }
        let changed = self.account.remote()?.complete_replies(&shown).await?;
        if !changed.is_empty() {
            (self.notify)(&[Topic::Activities]);
        }
        Ok(changed)
    }

    /// What people did in answer to the user's comments on an activity, the earliest first:
    /// their reactions and replies, each with who made it and whether the lead did. Empty for
    /// none.
    pub async fn responses(&self, activity_id: &str) -> Result<Vec<Response>, Error> {
        self.account.remote()?.responses(activity_id).await
    }

    /// Records the views of the user's profile that LinkedIn's "Who's viewed your profile" page
    /// shows ([`Viewer`]) by the leads among the viewers; anyone else is passed over. A view
    /// read again on a later visit is the same view (models::viewings' `record`). Returns the
    /// leads whose views changed, with all their views, in the page's order, once each: none
    /// when the page shows nothing new. Refused, with why, for a time not rounded to a positive
    /// unit.
    pub async fn record_profile_views(&self, viewers: &[Viewer]) -> Result<Vec<LeadViews>, Error> {
        if let Some(viewer) = viewers.iter().find(|viewer| viewer.precision <= 0) {
            return Err(Error(format!(
                "the view by {} has no precision: give the unit its time is rounded to",
                viewer.profile
            )));
        }
        let changed = self.account.remote()?.record_views(viewers).await?;
        if !changed.is_empty() {
            (self.notify)(&[Topic::Activities]);
        }
        Ok(changed)
    }

    /// The leads among `profiles` (in any form a lead's is found by), in their order, once each,
    /// with their views of the user's profile, the latest first: what the Chrome extension's
    /// panel shows beside the "Who's viewed your profile" page, for the viewers it lists. A
    /// profile that is no lead's is passed over; a lead with no view recorded comes with none.
    pub async fn profile_viewers(&self, profiles: &[String]) -> Result<Vec<LeadViews>, Error> {
        self.account.remote()?.viewers(profiles).await
    }

    /// The leads who viewed the user's profile since `since`, the latest viewer first, each with
    /// all their views, the latest first; a lead off the list is left out.
    pub async fn profile_views(&self, since: i64) -> Result<Vec<LeadViews>, Error> {
        self.account.remote()?.views(since).await
    }

    /// Deletes an engagement recorded by mistake, e.g. one the user says they never made; its
    /// proposal reads what is left, and keeps its status. Refused, with why, for an unknown id,
    /// and for one the app made through Publora, which is on LinkedIn for sure.
    pub async fn delete_engagement(&self, id: &str) -> Result<(), Error> {
        if !self.account.remote()?.delete_engagement(id).await? {
            return Err(Error("no such engagement".to_string()));
        }
        (self.notify)(&[Topic::Engagements, Topic::Activities]);
        Ok(())
    }

    /// How many activities wait for the user's review, in all and at each level of importance,
    /// the unranked ones with medium ([`ToReview`]): To review's tabs' counts, in the window
    /// (through the status) and in the extension's panel; and how many are snoozed, and archived.
    pub async fn to_review(&self) -> Result<ToReview, Error> {
        let remote = self.account.remote()?;
        // The three asked at once, over one connection: one round trip's wait, not three.
        let (by_importance, snoozed, archived) = tokio::try_join!(
            remote.review_counts(Shelf::Waiting),
            remote.review_counts(Shelf::Snoozed),
            remote.review_counts(Shelf::Archived),
        )?;
        Ok(ToReview {
            total: by_importance.total(),
            by_importance,
            snoozed: snoozed.total(),
            archived: archived.total(),
        })
    }

    /// The lead activities waiting for the user's review, the most important first, then the
    /// newest, each with what Claude proposed for it, what is scheduled and what was done on
    /// LinkedIn ([`ActivityCard`]). An activity leaves the list once settled
    /// ([`Self::settle_activity`]). `importance` keeps those of one level only, the unranked ones
    /// with medium; `None` keeps them all. A page at a time: up to `limit`, from the activity
    /// `from` on (the first when `None`), with the one the next page starts at. `shelf` lists
    /// those waiting, or those the user snoozed until later ([`Self::snooze_activity`]).
    pub async fn review(
        &self,
        shelf: Shelf,
        importance: Option<Importance>,
        from: Option<&str>,
        limit: u32,
    ) -> Result<CardPage, Error> {
        self.account
            .remote()?
            .review(shelf, importance, from, limit)
            .await
    }

    /// Snoozes an activity out of the review until tomorrow, the start of the next local day,
    /// when it is back in the review on its own; snoozing it again then moves it to the day after.
    /// Returns it as the review shows it; refused for an unknown id or one settled.
    pub async fn snooze_activity(&self, activity_id: &str) -> Result<ActivityCard, Error> {
        let until = tomorrow()?;
        let remote = self.account.remote()?;
        let card = remote.snooze(activity_id, until).await?;
        (self.notify)(&[Topic::Activities]);
        Ok(card)
    }

    /// Wakes a snoozed activity: back in the review now rather than tomorrow. Returns it as the
    /// review shows it; refused for an unknown id or one not snoozed.
    pub async fn wake_activity(&self, activity_id: &str) -> Result<ActivityCard, Error> {
        let remote = self.account.remote()?;
        let card = remote.wake(activity_id).await?;
        (self.notify)(&[Topic::Activities]);
        Ok(card)
    }

    /// Settles an activity: the user engaged with it, or chose not to, and it leaves their
    /// review; one settled already stays as it is. What is still scheduled for it goes out all
    /// the same. Returns it as the review shows it; refused for an unknown id.
    pub async fn settle_activity(&self, activity_id: &str) -> Result<ActivityCard, Error> {
        let remote = self.account.remote()?;
        let card = remote.settle(activity_id).await?;
        (self.notify)(&[Topic::Activities]);
        Ok(card)
    }

    /// Archives an activity: out of the review (snoozed or not) onto its Archived shelf, until
    /// unarchived or deleted. What is still scheduled for it goes out all the same. Returns it as
    /// the review shows it; refused for an unknown id, or one settled, deleted or archived.
    pub async fn archive_activity(&self, activity_id: &str) -> Result<ActivityCard, Error> {
        let remote = self.account.remote()?;
        let card = remote.archive(activity_id).await?;
        (self.notify)(&[Topic::Activities]);
        Ok(card)
    }

    /// Unarchives an activity: back in the review now, waiting, its snooze dropped. Returns it
    /// as the review shows it; refused for an unknown id or one not archived.
    pub async fn unarchive_activity(&self, activity_id: &str) -> Result<ActivityCard, Error> {
        let remote = self.account.remote()?;
        let card = remote.unarchive(activity_id).await?;
        (self.notify)(&[Topic::Activities]);
        Ok(card)
    }

    /// Deletes an activity, archived or not: out of the review, the archive, the feed and its
    /// lead's profile for good, and never collected again. Returns it as it was last shown;
    /// refused for an unknown id or one deleted already.
    pub async fn delete_activity(&self, activity_id: &str) -> Result<ActivityCard, Error> {
        let remote = self.account.remote()?;
        let card = remote.remove_activity(activity_id).await?;
        (self.notify)(&[Topic::Activities]);
        Ok(card)
    }

    /// Schedules the engagement the user chose for an activity ([`Engage`]): each part in its own
    /// slot of the user's paced queue, in the order they go out, on the first day its lead is
    /// under their daily limit (Settings), in their time zone, a random gap after the one before,
    /// at any hour. The org's Durable Object sends them through Publora
    /// (api/src/publisher.rs). Nothing is written on its proposal, which stays what Claude
    /// proposed. A part already scheduled keeps its time.
    ///
    /// With `now` ("Post now") every part skips the queue and the gap, and goes
    /// out on LinkedIn before this returns; that needs Publora set up. A part Publora refuses
    /// fails its schedule, and its reason is the error returned.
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
        let remote = self.account.remote()?;
        let scheduled = remote.schedule(activity_id, engage, now).await;
        (self.notify)(&[Topic::Schedules, Topic::Activities]);
        scheduled?;
        remote.card(activity_id).await
    }

    /// The user's schedules in any of `statuses`, each with the activity it engages with, those
    /// still to go out soonest first, the others latest first. A page at a time: up to `limit`,
    /// from the schedule `from` on (the first when `None`), with the one the next page starts at.
    pub async fn schedules(
        &self,
        statuses: &[ScheduleStatus],
        from: Option<&str>,
        limit: u32,
    ) -> Result<SchedulePage, Error> {
        let page = self
            .account
            .remote()?
            .schedules(statuses, from, limit)
            .await?;
        let schedules = page
            .schedules
            .into_iter()
            .map(|schedule| {
                let activity = page
                    .activities
                    .iter()
                    .find(|activity| activity.proposal_id.as_deref() == Some(&schedule.proposal_id))
                    .cloned();
                ScheduleCard { schedule, activity }
            })
            .collect();
        Ok(SchedulePage {
            schedules,
            next: page.next,
        })
    }

    /// Sends a failed schedule again: what it held is scheduled anew, due now, so it goes out
    /// next (paced as everything is). Refused, with why, for an unknown id, one that did not
    /// fail, or a part made since.
    pub async fn retry_schedule(&self, id: &str) -> Result<(), Error> {
        self.account.remote()?.retry_schedule(id).await?;
        (self.notify)(&[Topic::Schedules]);
        Ok(())
    }

    /// Cancels a schedule still waiting: it will not go out. Refused, with why, for an unknown
    /// id, or one being sent or finished.
    pub async fn cancel_schedule(&self, id: &str) -> Result<(), Error> {
        self.account.remote()?.cancel_schedule(id).await?;
        (self.notify)(&[Topic::Schedules]);
        Ok(())
    }

    /// Tries writing a failed or cancelled proposal again. False when it was neither.
    pub async fn retry_proposal(&self, id: &str) -> Result<bool, Error> {
        let retried = self.account.remote()?.retry_proposal(id).await?;
        (self.wake.writer)();
        (self.notify)(&[Topic::Proposals]);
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
        (self.notify)(&[Topic::Leads]);
        Ok(note)
    }

    /// Forgets a note about a lead, one's own. False for an unknown id.
    pub async fn remove_note(&self, id: &str) -> Result<bool, Error> {
        let removed = self.account.remote()?.remove_note(id).await?;
        (self.notify)(&[Topic::Leads]);
        Ok(removed)
    }

    /// Rewrites a note about a lead, one's own, by hand in the window or by Claude.
    pub async fn update_note(&self, id: &str, text: &str) -> Result<Note, Error> {
        let note = self.account.remote()?.update_note(id, text).await?;
        (self.notify)(&[Topic::Leads]);
        Ok(note)
    }

    /// Replaces the choices of a proposal waiting for the user with three Claude rewrote at their
    /// request in a chat, its pick marked. Refused, with why, when the choices break the shape
    /// rules (three, a pick among them, none empty or too long) or the proposal is no longer
    /// waiting for the user.
    pub async fn revise_proposal(&self, id: &str, revision: Revision) -> Result<Proposal, Error> {
        let choices = engagement::revise(revision).map_err(Error)?;
        let proposal = self.account.remote()?.revise_proposal(id, &choices).await?;
        (self.notify)(&[Topic::Proposals]);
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
        (self.notify)(&[Topic::Proposals]);
        Ok(proposal)
    }

    /// The chats with the Xsocial agent, the latest written in first.
    pub async fn chats(&self) -> Result<Vec<Chat>, Error> {
        self.account.remote()?.chats().await
    }

    /// Starts a new, empty chat with the Xsocial agent.
    pub async fn start_chat(&self) -> Result<Chat, Error> {
        let chat = self.account.remote()?.start_chat().await?;
        (self.notify)(&[Topic::Chats]);
        Ok(chat)
    }

    /// A chat with its messages, and whether Claude is answering in it now; `None` for an
    /// unknown id.
    pub async fn chat(&self, id: &str) -> Result<Option<ChatView>, Error> {
        let Some(shown) = self.account.remote()?.chat(id).await? else {
            return Ok(None);
        };
        Ok(Some(ChatView {
            messages: shown.messages,
            answering: self.assistant.is_answering(id),
            chat: shown.chat,
        }))
    }

    /// What changed in a chat since a reader last read it (`since`: the last message it has, and
    /// its tool calls still running), with whether Claude is answering in it now: as each answer
    /// and tool call comes, one or two messages, not the whole chat again. `None` for a chat
    /// deleted meanwhile.
    pub async fn chat_changes(
        &self,
        id: &str,
        since: &ChatSince,
    ) -> Result<Option<ChatChanges>, Error> {
        let changed = self.account.remote()?.chat_changes(id, since).await?;
        Ok(changed.map(|changed| ChatChanges {
            chat: changed.chat,
            messages: changed.messages,
            answering: self.assistant.is_answering(id),
        }))
    }

    /// Writes in a chat, and has the Xsocial agent answer in the background; the window is told
    /// of each tool it calls and of its answer as they come. With a proposal (the user asked to
    /// revise it), the message carries it, shown as its card, and the agent is given all of it:
    /// the proposal, the activity it answers and the lead's notes. With a page (the extension's
    /// panel sends the one open in Chrome), the page is kept and the agent told it can read it
    /// ([`Self::page`]). With images, they are kept with the message, for the chat to show, and
    /// the agent sees them and is told their ids, to save one as a ref ([`images_named`]).
    /// Refused while the agent is still answering the message before, and for images Claude
    /// cannot take (src/images.rs, `receive`), before anything is kept.
    pub async fn send(&self, chat_id: &str, writing: Writing) -> Result<Message, Error> {
        // Refused before anything is kept: a blank message, an unknown chat, or one the agent is
        // still answering.
        if writing.text.trim().is_empty() {
            return Err(Error("write something to send".to_string()));
        }
        let remote = self.account.remote()?;
        if self.assistant.is_answering(chat_id) {
            return Err(Busy.into());
        }
        if writing.attachments.len() > MAX_ATTACHMENTS {
            return Err(Error(format!(
                "a message references at most {MAX_ATTACHMENTS} things"
            )));
        }
        // The files' bytes, decoded to write where Claude reads them once the message is kept;
        // more than 10, one over 10 MB or one named with a folder refuses it here.
        let file_bytes = uploads::decoded(&writing.files).map_err(Error)?;

        // The chat, to refuse an unknown one, and what the message carries for the agent: the
        // proposal it revises in full, each idea or publication it references as it stands now
        // (kept with it); asked at once, none waiting on another. Then the images checked, and
        // the page open in Chrome, kept for the page tools.
        let (chat, context, attachments) = tokio::try_join!(
            remote.chat(chat_id),
            async {
                match writing.proposal_id.as_deref() {
                    Some(id) => self.proposal_context(id).await.map(Some),
                    None => Ok(None),
                }
            },
            self.snapshots(&writing.attachments),
        )?;
        if chat.is_none() {
            return Err(Error(format!("no chat with id {chat_id}")));
        }
        let about = attachments_context(&attachments)?;
        let pictures: Vec<Picture> = images::receive(writing.images).map_err(Error)?;
        // As the API keeps them: each in its type's usual name ("image/jpeg").
        let sent: Vec<Sent> = pictures
            .iter()
            .map(|picture| Sent {
                media_type: picture.media_type.to_string(),
                data: picture.data.clone(),
            })
            .collect();
        let (page, mention) = match writing.page {
            Some(page) => {
                let kept = self.pages.keep(page);
                let named = PageRef {
                    title: kept.title.clone(),
                    url: kept.url.clone(),
                };
                (Some(named), Some(page::mention(&kept)))
            }
            None => (None, None),
        };

        // The message kept, then the agent asked: its text, then what it carries, each a
        // paragraph ("Save this as a ref" + "The images I sent… 1. a1 (image/png)").
        let said = Said {
            role: Role::User,
            text: &writing.text,
            proposal: writing.proposal_id.as_deref(),
            page: page.as_ref(),
            images: &sent,
            files: &writing.files,
            attachments: &attachments,
            compacted: None,
        };
        let message = remote.say(chat_id, &said).await?;
        let named = images_named(&message.images);
        let written = self.write_files(chat_id, &message, file_bytes)?;
        let filed = uploads::files_named(&written);
        let prompt = [
            Some(message.text.clone()),
            context,
            about,
            mention,
            named,
            filed,
        ]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join("\n\n");
        // Claude gets the tools that read when there are files to read.
        let asked = Asked {
            prompt,
            pictures,
            reads_files: !written.is_empty(),
        };
        self.assistant.answer(chat_id, asked).map_err(Error::from)?;
        (self.notify)(&[Topic::Chats]);
        Ok(message)
    }

    // Writes each file `message` came with where Claude reads it, in the knowledge folder under
    // the chat and the message (uploads.rs, `path_of`), with `bytes` in the message's order, and
    // the text of each Word, PowerPoint or Excel file beside it (office.rs): each file as the
    // message lists it, where it went, and where its text is. None for a message without files.
    fn write_files(
        &self,
        chat_id: &str,
        message: &Message,
        bytes: Vec<Vec<u8>>,
    ) -> Result<Vec<Filed>, Error> {
        message
            .files
            .iter()
            .zip(bytes)
            .map(|(file, bytes)| self.keep_file(chat_id, &message.id, file, &bytes))
            .collect()
    }

    // Writes one file of the message `message_id` where Claude reads it, its text beside it for
    // a Word, PowerPoint or Excel file (`write_text`): the file, where it went, and where its
    // text is.
    fn keep_file(
        &self,
        chat_id: &str,
        message_id: &str,
        file: &SentFile,
        bytes: &[u8],
    ) -> Result<Filed, Error> {
        let path = uploads::path_of(self.knowledge.root(), chat_id, message_id, &file.name);
        let unkept = |error: std::io::Error| {
            Error(format!(
                "{} could not be kept for the agent: {error}",
                file.name
            ))
        };
        if let Some(folder) = path.parent() {
            std::fs::create_dir_all(folder).map_err(unkept)?;
        }
        std::fs::write(&path, bytes).map_err(unkept)?;
        let text = write_text(&file.name, bytes, &path).map_err(unkept)?;
        Ok(Filed {
            file: file.clone(),
            path,
            text,
        })
    }

    /// Opens a file sent with a message of the chat `chat_id`, by its id as the message lists it,
    /// in the system's own app for it (Preview, Word, Excel, …): the copy kept where Claude reads
    /// it (uploads.rs, `path_of`), or, for one sent from another of the member's desktops, read
    /// from the API and kept there first. The chat says which message has it, so no path comes
    /// from the asker. Refused, saying so, for a file no message of the chat has.
    pub async fn open_message_file(&self, chat_id: &str, file_id: &str) -> Result<(), Error> {
        let remote = self.account.remote()?;
        let shown = remote
            .chat(chat_id)
            .await?
            .ok_or_else(|| Error("No chat of yours has that id.".to_string()))?;
        let (message, file) = shown
            .messages
            .iter()
            .find_map(|message| {
                let file = message.files.iter().find(|file| file.id == file_id)?;
                Some((message, file))
            })
            .ok_or_else(|| Error("No message of this chat has that file.".to_string()))?;

        // Kept on this desktop already, or read from the API and kept now.
        let kept = uploads::path_of(self.knowledge.root(), chat_id, &message.id, &file.name);
        let path = if kept.exists() {
            kept
        } else {
            let sent = remote
                .message_file(file_id)
                .await?
                .ok_or_else(|| Error(format!("{} is no longer kept.", file.name)))?;
            let bytes = uploads::decoded(std::slice::from_ref(&sent)).map_err(Error)?;
            let first = bytes
                .first()
                .ok_or_else(|| Error(format!("{} came back empty.", file.name)))?;
            self.keep_file(chat_id, &message.id, file, first)?.path
        };
        tauri_plugin_opener::open_path(&path, None::<&str>)
            .map_err(|error| Error(format!("{} could not be opened: {error}", file.name)))
    }

    /// An image the user sent with a chat message, for the chat to show: its type and its bytes
    /// in base64. Refused for an unknown id.
    pub async fn message_image(&self, id: &str) -> Result<MessageImage, Error> {
        let image = self
            .account
            .remote()?
            .image(id)
            .await?
            .ok_or_else(|| Error(format!("no image with id {id}")))?;
        Ok(MessageImage {
            data: image.data,
            media_type: image.media_type,
        })
    }

    // Everything about a proposal the agent needs to revise it without looking it up: the
    // proposal with its choices, the activity it answers (with the post it was on) and every
    // note about the lead, as JSON under a line saying which proposal the user means.
    async fn proposal_context(&self, proposal_id: &str) -> Result<String, Error> {
        let remote = self.account.remote()?;
        let proposal = remote
            .proposal(proposal_id)
            .await?
            .ok_or_else(|| Error(format!("no proposal with id {proposal_id}")))?;
        let activity = remote.activity(&proposal.activity_id).await?;
        let notes = match &activity {
            Some(activity) => remote.notes(&activity.lead_id).await?,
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

    // Each thing `wanted` as it stands now, in order, once each: the snapshots kept with the
    // message. Referenced twice ("@Draft A … then @Draft A again") is read once. All are read at
    // once, so ten references take about as long as one. Refused, saying so, when any is gone.
    async fn snapshots(&self, wanted: &[AttachmentRef]) -> Result<Vec<Attachment>, Error> {
        // Each one once, where it was first referenced: [A, B, A] → [A, B].
        let once: Vec<&AttachmentRef> = wanted
            .iter()
            .enumerate()
            .filter(|&(index, one)| !wanted[..index].contains(one))
            .map(|(_, one)| one)
            .collect();
        try_join_all(once.into_iter().map(|one| self.snapshot(one))).await
    }

    // The idea or publication `wanted` as it stands now: refused, saying so, for one that is gone.
    async fn snapshot(&self, wanted: &AttachmentRef) -> Result<Attachment, Error> {
        let remote = self.account.remote()?;
        let now = db::now();
        match wanted.kind {
            AttachmentKind::Idea => {
                let idea = remote.idea(&wanted.id).await?.ok_or_else(|| {
                    Error("that idea is gone: open another, or write without it".to_string())
                })?;
                Ok(Attachment::idea(&idea, now))
            }
            AttachmentKind::Publication => {
                let publication = remote.publication(&wanted.id).await?.ok_or_else(|| {
                    Error("that post is gone: open another, or write without it".to_string())
                })?;
                Ok(Attachment::publication(&publication, now))
            }
            // Anything else as its snapshot (state/references.rs).
            kind => {
                let snapshot = self.referenced(kind, &wanted.id, now).await?;
                Attachment::snapshot(kind, snapshot)
                    .ok_or_else(|| Error(format!("{} has a shape of its own", kind.as_str())))
            }
        }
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
    pub async fn delete_chat(&self, id: &str) -> Result<bool, Error> {
        let deleted = self.account.remote()?.delete_chat(id).await?;
        (self.notify)(&[Topic::Chats]);
        Ok(deleted)
    }
}

// Records in the app's log (src/logs.rs; not `state::logs`, its commands) a change of who works
// in which org on this device, by the org's id alone, never the user's email:
//
//   noted("org-switched", Some(&signed)) → {"event":"org-switched","message":"Working in
//     c5fb…","context":{"org":"c5fb…"}}
//   noted("signed-out", None)            → {"event":"signed-out","message":"Signed out",…}
fn noted(event: &str, signed: Option<&Signed>) {
    let org = signed.and_then(|signed| signed.org.as_deref());
    let message = match org {
        Some(org) => format!("Working in {org}"),
        None if signed.is_some() => "Working in no org yet".to_string(),
        None => "Signed out".to_string(),
    };
    let context = json!({ "org": org });
    crate::logs::record(crate::logs::Level::Info, event, &message, context);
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

/// Why `key` (trimmed) is plainly no Publora API key, or `None` when it may be one: a link, or
/// words with spaces between, were pasted in its place.
///
/// | key                                  | problem                    |
/// | ------------------------------------ | -------------------------- |
/// | `sk_pub_4bWn…5m`                     | none                       |
/// | `https://app.publora.com/settings`   | "that does not look like…" |
/// | `my publora key`                     | "that does not look like…" |
fn publora_key_problem(key: &str) -> Option<&'static str> {
    let pasted_otherwise = key.contains("://") || key.chars().any(char::is_whitespace);
    pasted_otherwise.then_some(
        "that does not look like a Publora API key: copy it from app.publora.com, under Settings, then API",
    )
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

/// When a snoozed activity is back in the review: the start of the next local day, in
/// milliseconds (on Oct 21 at 15:00, Oct 22's midnight). Shared by snoozing one and many
/// (state/bulk.rs).
fn tomorrow() -> Result<i64, Error> {
    Local::now()
        .date_naive()
        .succ_opt()
        .and_then(|tomorrow| schedule::to_epoch_ms(tomorrow.and_time(NaiveTime::MIN)))
        .ok_or_else(|| Error("no tomorrow to snooze until".to_string()))
}

/// What the agent is told of the ideas and publications a message references, after its text:
/// one paragraph each, in order; nothing for none.
fn attachments_context(attachments: &[Attachment]) -> Result<Option<String>, Error> {
    if attachments.is_empty() {
        return Ok(None);
    }
    let told = attachments
        .iter()
        .map(attachment_context)
        .collect::<Result<Vec<_>, _>>()?;
    Ok(Some(told.join("\n\n")))
}

/// Where Claude reads what a file kept at `path` says: a Word, PowerPoint or Excel file's text,
/// taken out of its `bytes` (office.rs) and written beside it (uploads.rs, `text_path`), or why
/// it couldn't be; any other file is read itself. Fails only when the text can't be written.
///
///   "Plan.docx" → Beside(…/Plan.docx.txt); "Q3 deck.pdf" → Itself;
///   "broken.xlsx" → Unreadable("it isn't a valid Office file")
fn write_text(name: &str, bytes: &[u8], path: &Path) -> std::io::Result<Text> {
    let Some(kind) = office::kind_of(name) else {
        return Ok(Text::Itself);
    };
    match office::text_of(kind, bytes) {
        Ok(text) => {
            let beside = uploads::text_path(path);
            std::fs::write(&beside, text)?;
            Ok(Text::Beside(beside))
        }
        Err(why) => Ok(Text::Unreadable(why)),
    }
}

/// What the agent is told of one thing a message references: a line naming it as the text does
/// (`idea:i1`, in `@[Why we hire slowly](idea:i1)`), by the id it acts on it with
/// (update_publication on a draft), and its snapshot as JSON, as it stood when sent.
///
/// | attachment          | told                                                                 |
/// | ------------------- | -------------------------------------------------------------------- |
/// | idea `i1`           | "The idea I referenced as idea:i1, as it stands now:" and its JSON   |
/// | publication `g7`    | "The post I referenced as publication:g7, as it stands now:" and its JSON |
fn attachment_context(attachment: &Attachment) -> Result<String, Error> {
    let line = match attachment {
        Attachment::Idea(idea) => {
            format!(
                "The idea I referenced as idea:{}, as it stands now:",
                idea.id
            )
        }
        Attachment::Publication(post) => format!(
            "The post I referenced as publication:{}, as it stands now:",
            post.id
        ),
        // A lead, a file of the library, a channel, a member, a setting, the strategy: "The
        // strategy I referenced as strategy:voice.tone, as it stands now:".
        Attachment::Lead(snapshot)
        | Attachment::Asset(snapshot)
        | Attachment::Channel(snapshot)
        | Attachment::Member(snapshot)
        | Attachment::Setting(snapshot)
        | Attachment::Strategy(snapshot) => {
            let kind = attachment.kind().as_str();
            format!(
                "The {kind} I referenced as {kind}:{}, as it stands now:",
                snapshot.id
            )
        }
    };
    let json = serde_json::to_string_pretty(attachment)
        .map_err(|error| Error(format!("could not describe what you referenced: {error}")))?;
    Ok(format!("{line}\n```json\n{json}\n```"))
}

/// What the agent is told of the images sent with a message, after its text: their ids, in the
/// order it sees them, for it to save one as a ref (add_refs, a file's `imageId`); nothing for
/// none.
///
/// | images                     | told                                                         |
/// | -------------------------- | ------------------------------------------------------------ |
/// | none                       | nothing                                                      |
/// | `a1` (PNG), `b2` (JPEG)    | "The images I sent with this message, in order, by id (…): 1. a1 (image/png); 2. b2 (image/jpeg)" |
fn images_named(images: &[Attached]) -> Option<String> {
    if images.is_empty() {
        return None;
    }
    let listed: Vec<String> = (1..)
        .zip(images)
        .map(|(place, image)| format!("{place}. {} ({})", image.id, image.media_type))
        .collect();
    Some(format!(
        "The images I sent with this message, in order, by id (to save one as a ref: add_refs, \
         a file's `imageId`): {}",
        listed.join("; ")
    ))
}

#[cfg(test)]
pub mod tests {
    use std::sync::Mutex;

    use super::*;
    use crate::models::engagements::Reaction;
    use crate::models::scrapes::Source;
    use crate::vault::Saved;

    // `publora_key_problem`'s table, row by row.
    #[test]
    fn refuses_a_link_or_words_in_place_of_a_publora_key() {
        assert_eq!(publora_key_problem("sk_pub_4bWnbAWu5m"), None);
        assert!(publora_key_problem("https://app.publora.com/settings").is_some());
        assert!(publora_key_problem("my publora key").is_some());
    }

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

    #[test]
    fn tells_the_agent_the_ids_of_the_images_sent_in_order() {
        let attached = |id: &str, media_type: &str| Attached {
            id: id.to_string(),
            media_type: media_type.to_string(),
        };

        assert_eq!(images_named(&[]), None);
        let told =
            images_named(&[attached("a1", "image/png"), attached("b2", "image/jpeg")]).unwrap();
        assert!(
            told.ends_with("1. a1 (image/png); 2. b2 (image/jpeg)"),
            "{told}"
        );
        assert!(told.contains("add_refs"), "{told}");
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
        let monitor = Arc::new(Monitor::new(
            account.clone(),
            crate::unfinished::Unfinished::temporary(),
            || {},
        ));
        let refreshes = Arc::new(Mutex::new(0));
        let counter = refreshes.clone();
        let notify: Notify = Arc::new(move |_| *counter.lock().unwrap() += 1);
        let login_item: LoginItem = Arc::new(|_| Ok(()));
        let app = AppState::new(
            db.clone(),
            monitor,
            knowledge(db),
            skills(),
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

    // A skills' folder and scratch folders of their own under the system's temporary folder.
    fn skills() -> Arc<Mirror> {
        let app = std::env::temp_dir().join(format!("xsocial-app-{}", crate::db::new_id()));
        Arc::new(
            Mirror::open(
                app.join(crate::skills::mirror::FOLDER),
                app.join(crate::skills::sandbox::FOLDER),
            )
            .unwrap(),
        )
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

    // Jane, an admin, names Omar for the org's new leads: the lead she adds is his, and Status
    // says who they go to. She gives it back to herself with another, by id or URL: only the one
    // that was his changes hands.
    #[tokio::test]
    async fn gives_leads_to_the_member_named_for_them_and_to_whom_an_admin_picks() {
        let test = crate::remote::tests::Test::new();
        let jane = test.admin("jane").await;
        test.member(&jane, "omar", crate::cloud::Role::Member).await;
        let org = jane.remote().unwrap().org().to_string();
        let (app, _) = app_of(jane);
        let members = app.org_members(&org).await.unwrap();
        let id_of = |name: &str| {
            let email = test.email(name);
            members
                .iter()
                .find(|member| member.email == email)
                .map(|member| member.user_id.clone())
                .unwrap()
        };
        let (jane_id, omar_id) = (id_of("jane"), id_of("omar"));
        app.add_leads("linkedin.com/in/sam").await.unwrap();

        app.set_default_owner(Some(&omar_id)).await.unwrap();
        let added = app.add_leads("linkedin.com/in/lina").await.unwrap();
        let assigned = app
            .assign_leads(
                &[
                    added.leads[0].id.clone(),
                    "https://www.linkedin.com/in/sam".to_string(),
                ],
                &jane_id,
            )
            .await
            .unwrap();

        assert_eq!(added.leads[0].owner_id, omar_id);
        assert_eq!(assigned, 1, "Sam was Jane's already");
        let status = app.status(1).await.unwrap();
        assert_eq!(status.default_owner_id, Some(omar_id));
        let owners: Vec<String> = app
            .leads()
            .await
            .unwrap()
            .into_iter()
            .map(|lead| lead.owner_id)
            .collect();
        assert_eq!(owners, [jane_id.clone(), jane_id]);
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

    // A run stuck under way (its computer quit) is ended by hand, telling the window; once.
    #[tokio::test]
    async fn ends_a_run_by_hand() {
        let (app, refreshes) = cloud_app().await;
        let remote = app.account.remote().unwrap();
        let run = remote
            .start_run(None, &crate::priority::Tiers::default())
            .await
            .unwrap()
            .unwrap();

        let ended = app.end_run(&run.id).await.unwrap();

        assert_eq!(ended.status, RunStatus::Succeeded, "no check failed");
        assert!(ended.heard_at.is_some());
        assert_eq!(*refreshes.lock().unwrap(), 1, "the window is told");
        assert!(app.end_run(&run.id).await.is_err(), "ended already");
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

    // A file written on one desktop is on the member's others once they look: their knowledge
    // folders mirror the API's; one removed there goes from the other's too.
    #[tokio::test]
    async fn mirrors_the_users_knowledge_on_every_desktop() {
        let (app, _) = cloud_app().await;
        let file = app.add_knowledge_file("bio.md", "# Jane").await.unwrap();
        let other = knowledge(Arc::new(Database::open_in_memory().unwrap()));
        let remote = app.account.remote().unwrap();

        other.sync(&remote).await.unwrap();
        let mirrored = std::fs::read_to_string(other.root().join("files/bio.md")).unwrap();
        app.remove_knowledge_file(&file.name).await.unwrap();
        other.sync(&remote).await.unwrap();

        assert_eq!(mirrored, "# Jane");
        assert!(!other.root().join("files/bio.md").exists());
    }

    #[tokio::test]
    async fn uploads_all_the_files_or_none() {
        let (app, _) = cloud_app().await;
        let disk = std::env::temp_dir().join(format!("xsocial-disk-{}", crate::db::new_id()));
        std::fs::create_dir_all(&disk).unwrap();
        for name in ["bio.md", "photo.png"] {
            std::fs::write(disk.join(name), "…").unwrap();
        }

        let refused = app
            .upload_knowledge_files(&[disk.join("bio.md"), disk.join("photo.png")])
            .await;
        let uploaded = app
            .upload_knowledge_files(&[disk.join("bio.md")])
            .await
            .unwrap();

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

    #[tokio::test]
    async fn saves_what_each_level_of_importance_means() {
        let (app, refreshes) = cloud_app().await;
        let levels = ImportanceLevels {
            high: Some("A lead's launch.".to_string()),
            medium: None,
            low: Some("Job posts.".to_string()),
        };

        app.set_importance_levels(&levels).await.unwrap();

        assert_eq!(app.importance_levels().await.unwrap(), levels);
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

    #[tokio::test]
    async fn checks_the_posts_per_lead_before_saving_them() {
        let (app, refreshes) = cloud_app().await;

        assert!(app.set_posts_per_lead(0).await.is_err());
        assert!(app.set_posts_per_lead(31).await.is_err());
        assert_eq!(app.status(1).await.unwrap().posts_per_lead, 2);

        app.set_posts_per_lead(5).await.unwrap();
        assert_eq!(app.status(1).await.unwrap().posts_per_lead, 5);
        assert_eq!(*refreshes.lock().unwrap(), 1);
    }

    // Signed in, the device tells the API its time zone, which the user's schedules are paced in.
    #[tokio::test]
    async fn tells_the_api_this_devices_time_zone() {
        let (app, _) = cloud_app().await;

        app.tell_time_zone().await;

        let settings = app
            .account
            .remote()
            .unwrap()
            .member_settings()
            .await
            .unwrap();
        assert_eq!(settings.time_zone, iana_time_zone::get_timezone().unwrap());
    }

    // A run planning two active leads checks one of them for $0.002: the coverage chart says so
    // tier by tier, and what a run budget of $1.00 covers; the usage chart counts what it spent.
    #[tokio::test]
    async fn charts_how_far_the_run_budget_went_and_what_each_run_spent() {
        use crate::priority::{Tier, Tiers};

        let (app, _) = cloud_app().await;
        let remote = app.account.remote().unwrap();
        let jane = remote
            .add_leads("linkedin.com/in/jane-doe", &[])
            .await
            .unwrap()
            .leads
            .remove(0);
        let plan = Tiers {
            active: 2,
            ..Tiers::default()
        };
        let run = remote.start_run(None, &plan).await.unwrap().unwrap();
        let check = remote
            .start_scrape(&run.id, &jane.id, Source::Posts, Tier::Active)
            .await
            .unwrap()
            .unwrap();
        let found = crate::monitor::results(crate::monitor::Returned {
            source: Source::Posts,
            lead: &jane,
            items: &[],
            since: 0,
            cost_usd: 0.002,
            looked_up: false,
        });
        remote.scrape_results(&check.id, &found).await.unwrap();
        remote.finish_run(&run.id).await.unwrap().unwrap();

        let covered = app.coverage(7).await.unwrap();
        let usage = app.usage(7).await.unwrap();

        let latest = covered.runs.last().unwrap();
        assert_eq!(latest.run_id, run.id);
        let active = latest
            .tiers
            .iter()
            .find(|share| share.tier == Tier::Active)
            .unwrap();
        assert_eq!((active.planned, active.checked), (2, 1));
        // Two active leads at $0.002 a check: $0.004, well inside $1.00: both covered.
        let active_cost = covered.costs.get(1).unwrap();
        assert!((active_cost.cumulative_usd - 0.004).abs() < 1e-9);
        assert_eq!(
            (active_cost.covered, active_cost.covered_percent),
            (2, Some(100))
        );
        assert!((usage.budget_usd - 1.0).abs() < 1e-9);
        assert_eq!(usage.runs.len(), 1);
        assert!((usage.runs[0].spent_usd - 0.002).abs() < 1e-9);
        assert_eq!(usage.research.len(), 7);
        assert_eq!(
            usage.lookups.len(),
            7,
            "a day each, though none was looked up"
        );
        let costs = app.costs().await.unwrap();
        assert!(
            costs
                .days
                .last()
                .is_some_and(|today| (today.spent_usd - 0.002).abs() < 1e-9 && today.checked == 1)
        );
    }

    #[test]
    fn applies_launch_at_login_to_the_system_before_saving_it() {
        let db = Arc::new(Database::open_in_memory().unwrap());
        let account = account(None);
        let monitor = Arc::new(Monitor::new(
            account.clone(),
            crate::unfinished::Unfinished::temporary(),
            || {},
        ));
        let refused: LoginItem = Arc::new(|_| Err("not allowed".to_string()));
        let app = AppState::new(
            db.clone(),
            monitor,
            knowledge(db),
            skills(),
            Arc::new(|_| {}),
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

    // The two comments' activities, the first one's id, from the review.
    async fn reviewed(app: &AppState) -> Vec<ActivityCard> {
        app.review(Shelf::Waiting, None, None, 20)
            .await
            .unwrap()
            .activities
    }

    // The review shows each written activity as a card, with its proposal; settling one takes it
    // out, and settling it again changes nothing; the counts follow.
    #[tokio::test]
    async fn reviews_each_written_activity_until_it_is_settled() {
        let (app, _) = cloud_with_proposals().await;
        let cards = reviewed(&app).await;
        let first = cards[0].activity.id.clone();

        let settled = app.settle_activity(&first).await.unwrap();
        let again = app.settle_activity(&first).await.unwrap();

        assert_eq!(cards.len(), 2);
        assert!(cards.iter().all(|card| card.proposal.is_some()));
        assert!(settled.activity.settled_at.is_some());
        assert_eq!(again.activity.settled_at, settled.activity.settled_at);
        let left = app.to_review().await.unwrap();
        assert_eq!((left.total, left.snoozed), (1, 0));
    }

    // Snoozed until tomorrow's midnight, out of the waiting shelf and on the snoozed one; woken,
    // back.
    #[tokio::test]
    async fn snoozes_an_activity_until_tomorrow_and_wakes_it() {
        let (app, _) = cloud_with_proposals().await;
        let first = reviewed(&app).await[0].activity.id.clone();

        let snoozed = app.snooze_activity(&first).await.unwrap();
        let shelved = app.review(Shelf::Snoozed, None, None, 20).await.unwrap();
        let woken = app.wake_activity(&first).await.unwrap();

        assert!(
            snoozed
                .activity
                .snoozed_until
                .is_some_and(|until| until > db::now())
        );
        assert_eq!(shelved.activities.len(), 1);
        assert_eq!(app.to_review().await.unwrap().total, 2);
        assert_eq!(woken.activity.snoozed_until, None);
        assert!(app.wake_activity(&first).await.is_err(), "not snoozed");
    }

    // Archived, out of the waiting shelf and on the archived one, counted there; unarchived,
    // back; archived again and deleted, on neither, and deleting it again is refused.
    #[tokio::test]
    async fn archives_unarchives_and_deletes_an_activity() {
        let (app, _) = cloud_with_proposals().await;
        let first = reviewed(&app).await[0].activity.id.clone();

        let archived = app.archive_activity(&first).await.unwrap();
        let shelved = app.review(Shelf::Archived, None, None, 20).await.unwrap();
        let counted = app.to_review().await.unwrap();
        let back = app.unarchive_activity(&first).await.unwrap();
        app.archive_activity(&first).await.unwrap();
        app.delete_activity(&first).await.unwrap();
        let left = app.to_review().await.unwrap();

        assert!(archived.activity.archived_at.is_some());
        assert_eq!(shelved.activities.len(), 1);
        assert_eq!((counted.total, counted.archived), (1, 1));
        assert_eq!(back.activity.archived_at, None);
        assert_eq!((left.total, left.archived), (1, 0));
        assert!(
            app.delete_activity(&first).await.is_err(),
            "deleted already"
        );
    }

    // An archived lead leaves the list, and its activities the review, listed apart; unarchived,
    // both are back.
    #[tokio::test]
    async fn archives_a_lead_off_the_list_and_out_of_the_review() {
        let (app, _) = cloud_with_proposals().await;
        let cards = reviewed(&app).await;
        let lead = cards[0].activity.lead_id.clone();
        let of_lead = cards
            .iter()
            .filter(|card| card.activity.lead_id == lead)
            .count();
        let on_list = app.leads().await.unwrap().len();

        let archived = app
            .archive_leads(std::slice::from_ref(&lead))
            .await
            .unwrap();
        let listed = app.archived_leads(None, None, 50).await.unwrap();
        let listing = app.leads().await.unwrap().len();
        let waiting = app.to_review().await.unwrap().total;
        let unarchived = app
            .unarchive_leads(std::slice::from_ref(&lead))
            .await
            .unwrap();

        assert_eq!((archived, unarchived), (1, 1));
        let ids: Vec<&str> = listed.leads.iter().map(|lead| lead.id.as_str()).collect();
        assert_eq!(ids, [lead.as_str()]);
        assert!(listed.leads[0].archived_at.is_some());
        assert_eq!(listing, on_list - 1);
        assert_eq!(waiting, (cards.len() - of_lead) as i64);
        assert_eq!(app.to_review().await.unwrap().total, cards.len() as i64);
        assert!(
            app.archived_leads(None, None, 50)
                .await
                .unwrap()
                .leads
                .is_empty()
        );
    }

    // The user overrides what Claude judged: a new level, then tags by name, then none; a name
    // no tag has is refused, naming the tags there are.
    #[tokio::test]
    async fn sets_an_activitys_importance_and_tags() {
        let (app, _) = cloud_with_proposals().await;
        let first = reviewed(&app).await[0].activity.id.clone();
        app.add_tag("Job post", "A job they share.").await.unwrap();
        app.add_tag("Funding", "A round raised.").await.unwrap();
        let names = |names: &[&str]| {
            names
                .iter()
                .map(|name| name.to_string())
                .collect::<Vec<_>>()
        };

        let ranked = app
            .set_activity_importance(&first, Importance::High)
            .await
            .unwrap();
        let tagged = app
            .set_activity_tags(&first, &names(&["funding", "JOB POST"]))
            .await
            .unwrap();
        let untagged = app.set_activity_tags(&first, &[]).await.unwrap();
        let unknown = app
            .set_activity_tags(&first, &names(&["Hiring"]))
            .await
            .unwrap_err();

        assert_eq!(ranked.activity.importance, Some(Importance::High));
        assert_eq!(tagged.activity.tags, ["Job post", "Funding"]);
        assert!(untagged.activity.tags.is_empty());
        assert_eq!(
            unknown.0,
            r#"no tag named "Hiring"; the tags are "Job post", "Funding""#
        );
    }

    // A reply made by hand on a lead's comment is the user's engagement on it; a reaction is
    // refused, as a comment only gets a reply; recorded twice, refused; deleted, gone.
    #[tokio::test]
    async fn records_a_reply_made_by_hand_and_deletes_it() {
        let (app, _) = cloud_with_proposals().await;
        let first = reviewed(&app).await[0].activity.id.clone();
        let reply = ByHand::Comment {
            text: " Thanks! ".to_string(),
            urn: Some("urn:li:comment:(activity:9,555)".to_string()),
        };

        let card = app
            .record_engagement(&first, reply.clone(), EngagementSource::Manual)
            .await
            .unwrap();
        let twice = app
            .record_engagement(&first, reply, EngagementSource::Manual)
            .await;
        let reaction = app
            .record_engagement(
                &first,
                ByHand::Reaction {
                    reaction: Reaction::Like,
                },
                EngagementSource::Manual,
            )
            .await;

        assert_eq!(card.engagements.len(), 1);
        assert!(twice.is_err());
        assert!(reaction.unwrap_err().0.contains("only gets a reply"));
        let engagement = app.engagements(&first).await.unwrap().remove(0);
        app.delete_engagement(&engagement.id).await.unwrap();
        assert!(app.engagements(&first).await.unwrap().is_empty());
        assert_eq!(
            app.delete_engagement(&engagement.id).await.unwrap_err().0,
            "no such engagement"
        );
    }

    // The extension saw the user reply to the lead's comment "a", named by its LinkedIn id: the
    // engagement on it; then a notification of the lead liking that reply: its response, which
    // the panel finds by the reply's URN.
    #[tokio::test]
    async fn records_what_the_extension_saw_and_the_response_to_it() {
        let (app, _) = cloud_with_proposals().await;
        let urn = "urn:li:comment:(activity:9,556)";
        let reply = ByHand::Comment {
            text: "Thank you!".to_string(),
            urn: Some(urn.to_string()),
        };

        let recorded = app
            .record_by_hand_on_activity(ActivityKind::Comment, "a", reply)
            .await
            .unwrap();
        let responded = app
            .record_response(notified(urn, Some("Thank you!"), liked()))
            .await
            .unwrap();
        let found = app
            .activities_for_comments(&[urn.to_string()])
            .await
            .unwrap();

        assert_eq!(recorded.len(), 1);
        assert_eq!(responded.len(), 1);
        assert_eq!(responded[0].responses.len(), 1);
        assert_eq!(found.len(), 1);
        let activity = &recorded[0].activity.id;
        assert_eq!(app.responses(activity).await.unwrap().len(), 1);
        assert!(
            app.record_response(notified("urn:li:activity:9", None, liked()))
                .await
                .is_err()
        );
        assert!(app.complete_replies(&[]).await.unwrap().is_empty());
    }

    fn engage(reaction: Option<Reaction>, repost: bool, comment: Option<&str>) -> Engage {
        Engage {
            reaction,
            repost,
            comment: comment.map(str::to_string),
        }
    }

    // A reply scheduled in the user's paced queue, listed with its activity, cancelled; posting
    // one now needs Publora set up first; scheduling off refuses both.
    #[tokio::test]
    async fn schedules_lists_and_cancels_an_engagement() {
        let (app, _) = cloud_with_proposals().await;
        let first = reviewed(&app).await[0].activity.id.clone();

        let card = app
            .schedule_engagement(&first, &engage(None, false, Some("Agreed.")), false)
            .await
            .unwrap();
        let now = app
            .schedule_engagement(&first, &engage(None, false, Some("Now.")), true)
            .await;
        let page = app
            .schedules(&[ScheduleStatus::Scheduled], None, 30)
            .await
            .unwrap();

        assert_eq!(card.schedules.len(), 1);
        assert!(now.is_err(), "Publora is not set up");
        assert_eq!(page.schedules.len(), 1);
        let listed = &page.schedules[0];
        assert_eq!(
            listed.activity.as_ref().map(|activity| &activity.id),
            Some(&first)
        );
        app.cancel_schedule(&listed.schedule.id).await.unwrap();
        assert!(
            app.retry_schedule(&listed.schedule.id).await.is_err(),
            "it did not fail"
        );
        let status = app.status(5).await.unwrap();
        assert_eq!((status.queued, status.failed), (0, 0));

        app.set_scheduling(false).await.unwrap();
        assert!(!app.status(5).await.unwrap().scheduling);
        assert!(
            app.schedule_engagement(&first, &engage(None, false, Some("Agreed.")), false)
                .await
                .is_err()
        );
    }

    // The feed holds both comments, counted by importance, unranked ones as medium; the lead's
    // profile counts them, and its timeline lists them as cards.
    #[tokio::test]
    async fn shows_the_feed_and_a_leads_profile() {
        let (app, _) = cloud_with_proposals().await;
        let lead = app.leads().await.unwrap().remove(0);

        let feed = app.feed(&FeedQuery::default(), 50).await.unwrap();
        let counts = app.count_feed(None, &[]).await.unwrap();
        let profile = app.lead_profile(&lead.id).await.unwrap();
        let timeline = app.lead_activities(&lead.id, None, 20).await.unwrap();

        assert_eq!(feed.activities.len(), 2);
        assert_eq!((counts.high, counts.medium, counts.low), (0, 2, 0));
        assert_eq!(profile.lead.id, lead.id);
        assert_eq!(timeline.activities.len(), 2);
        assert!(
            timeline
                .activities
                .iter()
                .all(|card| card.proposal.is_some())
        );
        assert!(app.lead_profile("nope").await.is_err());
        let raw = app
            .activity_raw(&feed.activities[0].id)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(raw["commentary"], "Congrats!");
    }

    #[tokio::test]
    async fn describes_a_proposal_in_full_for_the_agent() {
        let (app, ids) = cloud_with_proposals().await;

        let context = app.proposal_context(&ids[0]).await.unwrap();

        assert!(context.starts_with(&format!("The proposal I mean (id {})", ids[0])));
        assert!(context.contains("\"choices\""));
        assert!(context.contains("\"activity\""));
        assert!(context.contains("Congrats!"));
        assert!(context.contains("\"leadNotes\": []"));
    }

    // The profile-views page shows two viewers, one of them the lead jane (her profile as the
    // page links it), and an hour later the same view a little further back: her view is
    // recorded once, the stranger's not at all, and the panel finds her among the page's viewers.
    #[tokio::test]
    async fn records_the_views_of_the_users_profile_by_leads() {
        const DAY: i64 = 24 * 60 * 60 * 1000;
        let (app, refreshed) = cloud_app().await;
        let jane = app
            .add_leads("linkedin.com/in/jane")
            .await
            .unwrap()
            .leads
            .remove(0);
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

        let recorded = app.record_profile_views(&page).await.unwrap();
        let again = app
            .record_profile_views(&[viewer("linkedin.com/in/jane", read + 3_600_000 - 3 * DAY)])
            .await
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
        let viewers = app.profile_viewers(&shown).await.unwrap();
        assert_eq!(viewers.len(), 1);
        assert_eq!(viewers[0].views.len(), 1);
        assert_eq!(app.profile_views(read - 4 * DAY).await.unwrap().len(), 1);
        assert!(app.profile_views(read - DAY).await.unwrap().is_empty());
        let mut unrounded = viewer("linkedin.com/in/jane", read);
        unrounded.precision = 0;
        assert!(app.record_profile_views(&[unrounded]).await.is_err());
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
            .unwrap()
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
        remote.finish_run(&run.id).await.unwrap().unwrap();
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
                strategy_id: None,
                member_strategy_id: None,
            };
            remote
                .answer_proposal(&leased.proposal.id, &answer)
                .await
                .unwrap()
                .unwrap();
        }
        (app, ids)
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

    // The agent is told of each thing a message references, named as its text does, with its
    // snapshot as JSON, a paragraph each; of nothing when it references nothing.
    #[test]
    fn tells_the_agent_what_a_message_references() {
        let idea = |id: &str| {
            Attachment::Idea(xsocial_core::messages::IdeaSnapshot {
                id: id.to_string(),
                body: "# Why we hire slowly".to_string(),
                tags: vec!["Hiring".to_string()],
                taken_at: 1,
            })
        };

        let told = attachments_context(&[idea("i1"), idea("i2")])
            .unwrap()
            .unwrap();

        assert!(told.starts_with("The idea I referenced as idea:i1, as it stands now:\n```json\n"));
        assert!(told.contains("\"body\": \"# Why we hire slowly\""));
        assert!(told.contains("```\n\nThe idea I referenced as idea:i2,"));
        assert_eq!(attachments_context(&[]).unwrap(), None);
    }

    #[tokio::test]
    async fn opens_an_empty_chat_and_refuses_what_cannot_be_sent() {
        let (app, _) = cloud_app().await;
        let chat = app.start_chat().await.unwrap();

        let view = app.chat(&chat.id).await.unwrap().unwrap();

        assert!(view.messages.is_empty());
        assert!(!view.answering);
        assert_eq!(app.chats().await.unwrap().len(), 1);
        let writing = |text: &str| Writing {
            text: text.to_string(),
            ..Writing::default()
        };
        assert_eq!(
            app.send(&chat.id, writing("   ")).await.unwrap_err().0,
            "write something to send"
        );
        assert!(app.send("nope", writing("Hi")).await.is_err());
        let revise = Writing {
            proposal_id: Some("nope".to_string()),
            ..writing("Revise it")
        };
        assert!(app.send(&chat.id, revise).await.is_err());
        // An idea that is gone can't be referenced, nor more than 10 things at once: refused
        // before the message is kept.
        let idea = |id: &str| AttachmentRef {
            kind: AttachmentKind::Idea,
            id: id.to_string(),
        };
        let about = Writing {
            attachments: vec![idea("gone")],
            ..writing("Draft from this")
        };
        assert!(
            app.send(&chat.id, about)
                .await
                .unwrap_err()
                .0
                .starts_with("that idea is gone")
        );
        let many = Writing {
            attachments: (0..11).map(|n| idea(&n.to_string())).collect(),
            ..writing("Compare them")
        };
        assert_eq!(
            app.send(&chat.id, many).await.unwrap_err().0,
            "a message references at most 10 things"
        );
        // A file named with a folder is refused before the message is kept.
        let foldered = Writing {
            files: vec![FileToSend {
                name: "notes/q3.md".to_string(),
                media_type: "text/markdown".to_string(),
                data: "IyBRMw==".to_string(),
            }],
            ..writing("What does this say?")
        };
        assert!(
            app.send(&chat.id, foldered)
                .await
                .unwrap_err()
                .0
                .contains("names a folder")
        );
        // An image Claude cannot read is refused before the message is kept.
        let drawing = Writing {
            images: vec![Sent {
                media_type: "image/svg+xml".to_string(),
                data: "PHN2Zy8+".to_string(),
            }],
            ..writing("What is this?")
        };
        assert!(
            app.send(&chat.id, drawing)
                .await
                .unwrap_err()
                .0
                .contains("svg")
        );
        assert!(
            app.chat(&chat.id)
                .await
                .unwrap()
                .unwrap()
                .messages
                .is_empty()
        );
        assert!(app.message_image("nope").await.is_err());
        assert!(
            app.page("nope")
                .unwrap_err()
                .0
                .starts_with("no page with id nope")
        );
        assert!(app.delete_chat(&chat.id).await.unwrap());
        assert_eq!(
            app.chat(&chat.id).await.unwrap().map(|view| view.chat),
            None
        );
    }
}
