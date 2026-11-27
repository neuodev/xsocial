//! What the window can ask of the app: thin wrappers over `AppState` (src/state.rs), which the
//! MCP server shares. The window only renders; the app tells it to refresh with the
//! `monitor-changed` event.
//!
//! From TypeScript: `invoke("add_leads", { text })`. Arguments arrive camelCase and are
//! renamed to snake_case by Tauri; results go back as the models' camelCase JSON.
//!
//! Every command is `async`, even with nothing to await: Tauri runs a plain `fn` command on the
//! main thread, where anything slow (a query waiting on the database lock) freezes the window.
//! An `async` one runs on Tauri's worker threads instead.
//!
//! The content's commands (ideas, their groups, content tags) are in commands/content.rs.

pub mod annotations;
pub mod assets;
pub mod companies;
pub mod content;
pub mod github;
pub mod issues;
pub mod live;
pub mod me;
pub mod metrics;
pub mod projects;
pub mod publications;
pub mod pulls;
pub mod refs;
pub mod skills;
pub mod stages;
pub mod strategy;
pub mod tagging;
pub mod visits;

use std::sync::Arc;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, State};
use tauri_plugin_autostart::ManagerExt;
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_opener::OpenerExt;
use xsocial_core::visits::{VisitOrigin, classify_page};

use crate::account::{Signed, Standing};
// A member's role in an org, renamed apart from a chat message's.
use crate::cloud::{Invitation, Invited, Made, Member, Role as OrgRole, Session};
use crate::extension::Versions;
use crate::knowledge;
use crate::logs::{self, Level};
use crate::mcp::{self, Connection};
use crate::models::activities::{
    FeedPage, FeedQuery, Importance, ImportanceCounts, Kind as ActivityKind, Shelf,
};
use crate::models::chats::Chat;
use crate::models::engagements::{ByHand, Engagement, Source as EngagementSource};
use crate::models::keys::{AddedKey, KeyChange, PubloraKey};
use crate::models::leads::Lead;
use crate::models::links::Link;
use crate::models::messages::{AttachmentRef, Message};
use crate::models::notes::Note;
use crate::models::proposals::{Proposal, Status as ProposalStatus};
use crate::models::runs::Run;
use crate::models::socials::{AccountFilter, PubloraAccount};
// Publora's LinkedIn connection, renamed apart from MCP's `Connection` above.
use crate::analytics::costs::Costs;
use crate::coverage::BudgetCoverage;
use crate::images::Sent;
use crate::models::schedules::Status as ScheduleStatus;
use crate::models::settings::{Effort, ImportanceLevels, Model};
use crate::models::tags::Tag;
use crate::profile::Profile;
use crate::remote::chats::ChatSince;
use crate::state::bulk::{Many, Proposals};
use crate::state::references::ReferencePage;
use crate::state::{
    ActivityCard, Added, Analytics, AppState, BackupView, CardPage, ChatChanges, ChatView,
    CheckPage, Engage, Error, MessageImage, ProposalCard, ProposalPage, RunDetails, RunPage,
    SchedulePage, Status, Usage, Writing,
};
use crate::transcript::Transcript;
use crate::updates::Update;
use crate::uploads::FileToSend;
use crate::{agent, channel, claude, search};
use xsocial_core::channels::{Channel, Owner};
use xsocial_core::messages::AttachmentKind;
use xsocial_core::publora::Connection as Linkedin;

type Result<T> = std::result::Result<T, Error>;

/// How many proposals a page of the Writing list holds: each card is tall, so a few screens.
const PROPOSALS_PAGE: u32 = 20;

/// A page of the proposals in one status, oldest first, each with the activity it answers, from
/// the proposal `from` on (the previous page's `next`; the oldest when null).
#[tauri::command]
pub async fn proposals(
    state: State<'_, Arc<AppState>>,
    status: ProposalStatus,
    from: Option<String>,
) -> Result<ProposalPage> {
    state
        .proposals(status, from.as_deref(), PROPOSALS_PAGE)
        .await
}

/// The proposal answering an activity, for its card in the feed; null when it has none.
#[tauri::command]
pub async fn activity_proposal(
    state: State<'_, Arc<AppState>>,
    activity_id: String,
) -> Result<Option<Proposal>> {
    state.activity_proposal(&activity_id).await
}

/// One proposal with the activity it answers, for its card in a chat; null for an unknown id.
#[tauri::command]
pub async fn proposal(state: State<'_, Arc<AppState>>, id: String) -> Result<Option<ProposalCard>> {
    state.proposal_card(&id).await
}

/// Writes a failed or cancelled proposal again; false when it was neither.
#[tauri::command]
pub async fn retry_proposal(state: State<'_, Arc<AppState>>, id: String) -> Result<bool> {
    state.retry_proposal(&id).await
}

/// Cancels proposals not written yet, by id or all of them: how many, and those passed over.
#[tauri::command]
pub async fn cancel_proposals(
    state: State<'_, Arc<AppState>>,
    proposals: Proposals,
) -> Result<Many> {
    state.cancel_proposals(&proposals).await
}

#[tauri::command]
pub async fn lead_notes(state: State<'_, Arc<AppState>>, lead_id: String) -> Result<Vec<Note>> {
    state.lead_notes(&lead_id).await
}

#[tauri::command]
pub async fn add_note(
    state: State<'_, Arc<AppState>>,
    lead_id: String,
    text: String,
) -> Result<Note> {
    state.add_note(&lead_id, &text).await
}

#[tauri::command]
pub async fn remove_note(state: State<'_, Arc<AppState>>, id: String) -> Result<bool> {
    state.remove_note(&id).await
}

#[tauri::command]
pub async fn update_note(
    state: State<'_, Arc<AppState>>,
    id: String,
    text: String,
) -> Result<Note> {
    state.update_note(&id, &text).await
}

// Chats with the Xsocial agent. Window-only, not MCP tools: the agent is Claude itself, so it
// has no use for tools that chat with it.

#[tauri::command]
pub async fn chats(state: State<'_, Arc<AppState>>) -> Result<Vec<Chat>> {
    state.chats().await
}

#[tauri::command]
pub async fn start_chat(state: State<'_, Arc<AppState>>) -> Result<Chat> {
    state.start_chat().await
}

/// A chat with its messages; null for an unknown id.
#[tauri::command]
pub async fn chat(state: State<'_, Arc<AppState>>, id: String) -> Result<Option<ChatView>> {
    state.chat(&id).await
}

/// What changed in a chat since the window last read it: the messages after the last it has, and
/// its tool calls still running as they stand now; null for a chat deleted meanwhile.
#[tauri::command]
pub async fn chat_changes(
    state: State<'_, Arc<AppState>>,
    id: String,
    since: ChatSince,
) -> Result<Option<ChatChanges>> {
    state.chat_changes(&id, &since).await
}

/// Writes in a chat, with the images and files the user sent, if any, and the ideas and
/// publications it references (each kept as it stands now); the agent's answer arrives later,
/// with a `monitor-changed` event.
#[tauri::command]
pub async fn send_message(
    state: State<'_, Arc<AppState>>,
    chat_id: String,
    text: String,
    proposal_id: Option<String>,
    attachments: Vec<AttachmentRef>,
    images: Vec<Sent>,
    files: Vec<FileToSend>,
) -> Result<Message> {
    let writing = Writing {
        text,
        proposal_id,
        attachments,
        // The window has no page open; only the extension's panel sends one.
        page: None,
        images,
        files,
    };
    state.send(&chat_id, writing).await
}

/// An image the user sent with a chat message, for the chat to show.
#[tauri::command]
pub async fn message_image(state: State<'_, Arc<AppState>>, id: String) -> Result<MessageImage> {
    state.message_image(&id).await
}

#[tauri::command]
pub async fn delete_chat(state: State<'_, Arc<AppState>>, id: String) -> Result<bool> {
    state.delete_chat(&id).await
}

/// Opens a file sent with a message of the chat `chat_id` in the system's own app for it
/// (state.rs, `open_message_file`).
#[tauri::command]
pub async fn open_message_file(
    state: State<'_, Arc<AppState>>,
    chat_id: String,
    file_id: String,
) -> Result<()> {
    state.open_message_file(&chat_id, &file_id).await
}

/// What "@" offers in the message box for `query`: what holds its words, of `kind` only, a page
/// from `from` (the page before's `next`), or of every kind for none, as one page
/// (state/references.rs).
#[tauri::command]
pub async fn search_references(
    state: State<'_, Arc<AppState>>,
    query: String,
    kind: Option<AttachmentKind>,
    from: Option<String>,
) -> Result<ReferencePage> {
    state.search_references(&query, kind, from.as_deref()).await
}

/// Whether Claude Code is installed and signed in, for Settings to say whether proposals can be
/// written and guide the user through what is missing. Window-only: Claude Desktop has no use
/// for it.
#[tauri::command]
pub async fn claude_code() -> Result<agent::Setup> {
    Ok(agent::check_setup().await)
}

/// A page of Anthropic's Claude Code documentation the Settings screen links to.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Guide {
    /// How to open a terminal and paste a command into it, for people who never have.
    Terminal,
    /// How to install Claude Code and sign in.
    Install,
}

impl Guide {
    fn url(self) -> &'static str {
        match self {
            Self::Terminal => "https://code.claude.com/docs/en/terminal-guide",
            Self::Install => "https://code.claude.com/docs/en/setup",
        }
    }
}

/// Opens a Claude Code guide in the default browser. The window names a guide, never a link, so
/// it cannot open anything else.
#[tauri::command]
pub async fn open_guide(app: AppHandle, guide: Guide) -> Result<()> {
    app.opener()
        .open_url(guide.url(), None::<&str>)
        .map_err(|error| Error(format!("could not open the browser: {error}")))
}

/// How many activities a page of the feed holds.
const FEED_PAGE: u32 = 50;

/// How many past runs the window shows.
const RECENT_RUNS: u32 = 20;

#[tauri::command]
pub async fn leads(state: State<'_, Arc<AppState>>) -> Result<Vec<Lead>> {
    state.leads().await
}

/// One page of the leads matching a search (src/search.rs): the Leads screen loads it a page at
/// a time as the list scrolls, as `list_leads` serves Claude and the Chrome extension.
#[tauri::command]
pub async fn list_leads(
    state: State<'_, Arc<AppState>>,
    query: search::Query,
) -> Result<search::Page> {
    state.list_leads(&query).await
}

/// A lead's profile page: where it stands, what it did and how it answered, its activity over a
/// year and by importance, and what it cost.
#[tauri::command]
pub async fn lead_profile(state: State<'_, Arc<AppState>>, id: String) -> Result<Profile> {
    state.lead_profile(&id).await
}

/// How many activities a page of a lead's profile holds: each card is tall, so a few screens.
const LEAD_ACTIVITIES_PAGE: u32 = 20;

/// A page of a lead's activities, the latest done first, each as the review shows it, from the
/// activity `from` on (the previous page's `next`; the latest when null).
#[tauri::command]
pub async fn lead_activities(
    state: State<'_, Arc<AppState>>,
    id: String,
    from: Option<String>,
) -> Result<CardPage> {
    state
        .lead_activities(&id, from.as_deref(), LEAD_ACTIVITIES_PAGE)
        .await
}

/// How many leads match a search in each tier and band of importance: the Leads screen's tabs.
#[tauri::command]
pub async fn count_leads(
    state: State<'_, Arc<AppState>>,
    query: search::Query,
) -> Result<search::Counts> {
    state.count_leads(&query).await
}

#[tauri::command]
pub async fn add_leads(state: State<'_, Arc<AppState>>, text: String) -> Result<Added> {
    state.add_leads(&text).await
}

#[tauri::command]
pub async fn remove_lead(state: State<'_, Arc<AppState>>, id: String) -> Result<bool> {
    state.remove_lead(&id).await
}

/// Removes the leads picked on the Leads screen; returns how many were removed.
#[tauri::command]
pub async fn remove_leads(state: State<'_, Arc<AppState>>, ids: Vec<String>) -> Result<usize> {
    state.remove_leads(&ids).await
}

/// Archives the leads picked on the Leads screen: out of runs and the review; returns how many
/// were on the list.
#[tauri::command]
pub async fn archive_leads(state: State<'_, Arc<AppState>>, ids: Vec<String>) -> Result<usize> {
    state.archive_leads(&ids).await
}

/// Puts the archived leads picked back on the list; returns how many were archived.
#[tauri::command]
pub async fn unarchive_leads(state: State<'_, Arc<AppState>>, ids: Vec<String>) -> Result<usize> {
    state.unarchive_leads(&ids).await
}

/// How many leads a page of the Leads screen's Archived tab holds.
const ARCHIVED_LEADS_PAGE: u32 = 50;

/// A page of the archived leads (the Leads screen's Archived tab), oldest added first, holding
/// every word of `search` (all when null), from the lead `from` on (the first page when null).
#[tauri::command]
pub async fn archived_leads(
    state: State<'_, Arc<AppState>>,
    search: Option<String>,
    from: Option<String>,
) -> Result<search::Page> {
    state
        .archived_leads(search.as_deref(), from.as_deref(), ARCHIVED_LEADS_PAGE)
        .await
}

/// Gives the leads picked on the Leads screen to the member `owner` (admins only); returns how
/// many changed hands.
#[tauri::command]
pub async fn assign_leads(
    state: State<'_, Arc<AppState>>,
    ids: Vec<String>,
    owner: String,
) -> Result<usize> {
    state.assign_leads(&ids, &owner).await
}

/// The org's channels, read from Publora, for Content's Channels section.
#[tauri::command]
pub async fn channels(state: State<'_, Arc<AppState>>) -> Result<Vec<Channel>> {
    state.channels().await
}

/// Makes `owner` whose the channel is (the org, or a member), or nobody's for null; the
/// channel, with its owner.
#[tauri::command]
pub async fn set_channel_owner(
    state: State<'_, Arc<AppState>>,
    channel: String,
    owner: Option<Owner>,
) -> Result<Channel> {
    state.set_channel_owner(&channel, owner.as_ref()).await
}

/// The org's Publora keys, each only as its hint, for Settings → Publora.
#[tauri::command]
pub async fn publora_keys(state: State<'_, Arc<AppState>>) -> Result<Vec<PubloraKey>> {
    state.publora_keys().await
}

/// Brings the Publora key `key` into the org as `name` (admins only); it, and the org's keys of
/// the same value.
#[tauri::command]
pub async fn add_publora_key(
    state: State<'_, Arc<AppState>>,
    name: String,
    key: String,
) -> Result<AddedKey> {
    state.add_publora_key(&name, &key).await
}

/// Renames the key `id`, replaces its value, or publishes through it, as `change` says (admins
/// only); the key as it is then.
#[tauri::command]
pub async fn update_publora_key(
    state: State<'_, Arc<AppState>>,
    id: String,
    change: KeyChange,
) -> Result<PubloraKey> {
    state.update_publora_key(&id, &change).await
}

/// Removes the key `id` (admins only); false when the org had none such.
#[tauri::command]
pub async fn delete_publora_key(state: State<'_, Arc<AppState>>, id: String) -> Result<bool> {
    state.delete_publora_key(&id).await
}

/// Reads the key `id`'s accounts from its Publora now (Refresh); the key as its sync left it.
#[tauri::command]
pub async fn sync_publora_key(state: State<'_, Arc<AppState>>, id: String) -> Result<PubloraKey> {
    state.sync_publora_key(&id).await
}

/// The org's social accounts, once each however many keys reach them, as `filter` narrows them.
#[tauri::command]
pub async fn publora_accounts(
    state: State<'_, Arc<AppState>>,
    filter: AccountFilter,
) -> Result<Vec<PubloraAccount>> {
    state.publora_accounts(&filter).await
}

/// Makes `owner` whose the account `id` is (the org, or a member), or nobody's for null; the
/// account, with its owner.
#[tauri::command]
pub async fn set_publora_account_owner(
    state: State<'_, Arc<AppState>>,
    id: String,
    owner: Option<Owner>,
) -> Result<PubloraAccount> {
    state.set_publora_account_owner(&id, owner.as_ref()).await
}

#[tauri::command]
pub async fn feed(state: State<'_, Arc<AppState>>, query: FeedQuery) -> Result<FeedPage> {
    state.feed(&query, FEED_PAGE).await
}

/// How many activities the feed holds at each level of importance, for a kind (every kind when
/// null) and some leads (every lead when empty): the counts of the feed's sub-tabs.
#[tauri::command]
pub async fn count_feed(
    state: State<'_, Arc<AppState>>,
    kind: Option<ActivityKind>,
    lead_ids: Vec<String>,
) -> Result<ImportanceCounts> {
    state.count_feed(kind, &lead_ids).await
}

#[tauri::command]
pub async fn status(state: State<'_, Arc<AppState>>) -> Result<Status> {
    state.read_status(RECENT_RUNS).await
}

/// How many runs a page of the Runs screen's list holds.
const RUNS_PAGE: u32 = 20;

/// A page of the runs, the latest first, from the run `from` on (the previous page's `next`; the
/// latest when null).
#[tauri::command]
pub async fn runs(state: State<'_, Arc<AppState>>, from: Option<String>) -> Result<RunPage> {
    state.runs(from.as_deref(), RUNS_PAGE).await
}

/// A run, its report and how many scrapes it made; null for an unknown id.
#[tauri::command]
pub async fn run_details(
    state: State<'_, Arc<AppState>>,
    run_id: String,
) -> Result<Option<RunDetails>> {
    state.run_details(&run_id).await
}

/// How many checks a page of a run's checks holds: one short row each.
const CHECKS_PAGE: u32 = 100;

/// A page of a run's scrapes, in the order they started, from the scrape `from` on (the previous
/// page's `next`; the first when null).
#[tauri::command]
pub async fn run_checks(
    state: State<'_, Arc<AppState>>,
    run_id: String,
    from: Option<String>,
) -> Result<CheckPage> {
    state
        .run_checks(&run_id, from.as_deref(), CHECKS_PAGE)
        .await
}

#[tauri::command]
pub async fn run_now(state: State<'_, Arc<AppState>>) -> Result<()> {
    state.run_now().await
}

#[tauri::command]
pub async fn end_run(state: State<'_, Arc<AppState>>, run_id: String) -> Result<Run> {
    state.end_run(&run_id).await
}

#[tauri::command]
pub async fn check_for_update(state: State<'_, Arc<AppState>>) -> Result<Update> {
    state.check_for_update().await
}

/// Installs the newer release and restarts into it: when it succeeds, the app exits right after
/// the window's call returns, so the window has no time to act on the answer.
#[tauri::command]
pub async fn install_update(state: State<'_, Arc<AppState>>) -> Result<()> {
    state.install_update().await
}

#[tauri::command]
pub async fn set_apify_token(state: State<'_, Arc<AppState>>, token: String) -> Result<()> {
    state.set_apify_token(&token).await
}

#[tauri::command]
pub async fn set_publora_key(state: State<'_, Arc<AppState>>, key: String) -> Result<()> {
    state.set_publora_key(&key).await
}

/// The LinkedIn accounts connected to Publora, for the Settings screen to choose from.
#[tauri::command]
pub async fn publora_connections(state: State<'_, Arc<AppState>>) -> Result<Vec<Linkedin>> {
    state.publora_connections().await
}

#[tauri::command]
pub async fn set_publora_platform(
    state: State<'_, Arc<AppState>>,
    platform_id: String,
) -> Result<()> {
    state.set_publora_platform(&platform_id).await
}

#[tauri::command]
pub async fn set_launch_at_login(state: State<'_, Arc<AppState>>, enabled: bool) -> Result<()> {
    state.set_launch_at_login(enabled)
}

/// What runs spent on Apify over the last `days` days, for the usage chart.
#[tauri::command]
pub async fn usage(state: State<'_, Arc<AppState>>, days: u32) -> Result<Usage> {
    state.usage(days).await
}

/// How far the run budget went in the runs of the last `days` days, tier by tier, and what run
/// budget would check each tier in full, for the Runs screen.
#[tauri::command]
pub async fn coverage(state: State<'_, Arc<AppState>>, days: u32) -> Result<BudgetCoverage> {
    state.coverage(days).await
}

/// How engagement went over the last `days` days, for the Analytics screen.
#[tauri::command]
pub async fn analytics(state: State<'_, Arc<AppState>>, days: u32) -> Result<Analytics> {
    state.analytics(days).await
}

/// What checking the leads cost against what it brought, by day, week and month, for the
/// Analytics screen.
#[tauri::command]
pub async fn costs(state: State<'_, Arc<AppState>>) -> Result<Costs> {
    state.costs().await
}

#[tauri::command]
pub async fn set_collect_comments(state: State<'_, Arc<AppState>>, enabled: bool) -> Result<()> {
    state.set_collect_comments(enabled).await
}

/// Turns the mocked Publora on or off for the org, in the dev build's Settings.
#[tauri::command]
pub async fn set_mock_publora(state: State<'_, Arc<AppState>>, enabled: bool) -> Result<()> {
    state.set_mock_publora(enabled).await
}

/// Names the member the org's new leads go to (admins only); none gives each to whoever adds it.
#[tauri::command]
pub async fn set_default_owner(
    state: State<'_, Arc<AppState>>,
    owner: Option<String>,
) -> Result<()> {
    state.set_default_owner(owner.as_deref()).await
}

/// Turns reacting on its own to the posts Xsocial suggests reacting to on or off.
#[tauri::command]
pub async fn set_auto_react(state: State<'_, Arc<AppState>>, enabled: bool) -> Result<()> {
    state.set_auto_react(enabled).await
}

/// Turns reposting on its own the posts Xsocial suggests reposting on or off.
#[tauri::command]
pub async fn set_auto_repost(state: State<'_, Arc<AppState>>, enabled: bool) -> Result<()> {
    state.set_auto_repost(enabled).await
}

/// Picks the Claude model the AI engine answers with.
#[tauri::command]
pub async fn set_model(state: State<'_, Arc<AppState>>, model: Model) -> Result<()> {
    state.set_model(model).await
}

/// Picks how hard the AI engine thinks.
#[tauri::command]
pub async fn set_effort(state: State<'_, Arc<AppState>>, effort: Effort) -> Result<()> {
    state.set_effort(effort).await
}

/// Records a reaction, repost or comment the user made by hand on LinkedIn on an activity, as
/// they marked it themselves (an engagement whose source is `manual`).
#[tauri::command]
pub async fn record_engagement(
    state: State<'_, Arc<AppState>>,
    activity_id: String,
    made: ByHand,
) -> Result<ActivityCard> {
    state
        .record_engagement(&activity_id, made, EngagementSource::Manual)
        .await
}

/// What was done on LinkedIn on an activity, the earliest first.
#[tauri::command]
pub async fn list_engagements(
    state: State<'_, Arc<AppState>>,
    activity_id: String,
) -> Result<Vec<Engagement>> {
    state.engagements(&activity_id).await
}

/// Deletes an engagement recorded by mistake.
#[tauri::command]
pub async fn delete_engagement(state: State<'_, Arc<AppState>>, id: String) -> Result<()> {
    state.delete_engagement(&id).await
}

/// How many activities a page of To review holds: each card is tall, so a few screens.
const REVIEW_PAGE: u32 = 20;

/// A page of the lead activities waiting for the user's review, the most important first, each
/// with its proposal, schedules and engagements, from the activity `from` on (the previous page's
/// `next`; the first when null). `importance` keeps one level only (To review's sub-tabs), the
/// unranked ones with medium; null keeps them all.
#[tauri::command]
pub async fn review(
    state: State<'_, Arc<AppState>>,
    importance: Option<Importance>,
    from: Option<String>,
) -> Result<CardPage> {
    state
        .review(Shelf::Waiting, importance, from.as_deref(), REVIEW_PAGE)
        .await
}

/// A page of the activities the user snoozed out of the review until later (To review's Snoozed
/// sub-tab), in the review's order, from the activity `from` on (the first when null).
#[tauri::command]
pub async fn snoozed(state: State<'_, Arc<AppState>>, from: Option<String>) -> Result<CardPage> {
    state
        .review(Shelf::Snoozed, None, from.as_deref(), REVIEW_PAGE)
        .await
}

/// Snoozes an activity out of the review until tomorrow, when it is back on its own.
#[tauri::command]
pub async fn snooze_activity(
    state: State<'_, Arc<AppState>>,
    activity_id: String,
) -> Result<ActivityCard> {
    state.snooze_activity(&activity_id).await
}

/// Wakes a snoozed activity: back in the review now.
#[tauri::command]
pub async fn wake_activity(
    state: State<'_, Arc<AppState>>,
    activity_id: String,
) -> Result<ActivityCard> {
    state.wake_activity(&activity_id).await
}

/// Settles an activity: it leaves the review.
#[tauri::command]
pub async fn settle_activity(
    state: State<'_, Arc<AppState>>,
    activity_id: String,
) -> Result<ActivityCard> {
    state.settle_activity(&activity_id).await
}

/// A page of the activities the user archived out of the review (To review's Archived sub-tab),
/// in the review's order, from the activity `from` on (the first when null).
#[tauri::command]
pub async fn archived(state: State<'_, Arc<AppState>>, from: Option<String>) -> Result<CardPage> {
    state
        .review(Shelf::Archived, None, from.as_deref(), REVIEW_PAGE)
        .await
}

/// Archives an activity out of the review, until unarchived or deleted.
#[tauri::command]
pub async fn archive_activity(
    state: State<'_, Arc<AppState>>,
    activity_id: String,
) -> Result<ActivityCard> {
    state.archive_activity(&activity_id).await
}

/// Unarchives an activity: back in the review now.
#[tauri::command]
pub async fn unarchive_activity(
    state: State<'_, Arc<AppState>>,
    activity_id: String,
) -> Result<ActivityCard> {
    state.unarchive_activity(&activity_id).await
}

/// Deletes an activity for good: out of every list, and never collected again.
#[tauri::command]
pub async fn delete_activity(
    state: State<'_, Arc<AppState>>,
    activity_id: String,
) -> Result<ActivityCard> {
    state.delete_activity(&activity_id).await
}

/// Schedules the engagement the user chose for an activity, paced in the queue, or sent at once
/// with `now` ("Post now").
#[tauri::command]
pub async fn schedule_engagement(
    state: State<'_, Arc<AppState>>,
    activity_id: String,
    engage: Engage,
    now: bool,
) -> Result<ActivityCard> {
    state.schedule_engagement(&activity_id, &engage, now).await
}

/// How many schedules a page of the Schedules screen holds.
const SCHEDULES_PAGE: u32 = 30;

/// A page of the schedules in any of `statuses`, each with its activity, from the schedule `from`
/// on (the previous page's `next`; the first when null).
#[tauri::command]
pub async fn schedules(
    state: State<'_, Arc<AppState>>,
    statuses: Vec<ScheduleStatus>,
    from: Option<String>,
) -> Result<SchedulePage> {
    state
        .schedules(&statuses, from.as_deref(), SCHEDULES_PAGE)
        .await
}

/// Sends a failed schedule again.
#[tauri::command]
pub async fn retry_schedule(state: State<'_, Arc<AppState>>, id: String) -> Result<()> {
    state.retry_schedule(&id).await
}

/// Cancels a schedule still waiting.
#[tauri::command]
pub async fn cancel_schedule(state: State<'_, Arc<AppState>>, id: String) -> Result<()> {
    state.cancel_schedule(&id).await
}

/// Turns making things on LinkedIn through Publora (the queue, "Post now") on or off.
#[tauri::command]
pub async fn set_scheduling(state: State<'_, Arc<AppState>>, enabled: bool) -> Result<()> {
    state.set_scheduling(enabled).await
}

/// Turns the automatic runs at 8am and 1pm on or off.
#[tauri::command]
pub async fn set_auto_run(state: State<'_, Arc<AppState>>, enabled: bool) -> Result<()> {
    state.set_auto_run(enabled).await
}

/// Shows or hides the advanced views, such as a proposal's transcript.
#[tauri::command]
pub async fn set_advanced(state: State<'_, Arc<AppState>>, enabled: bool) -> Result<()> {
    state.set_advanced(enabled).await
}

/// What Claude was given and did while writing a proposal, read for people (src/transcript.rs);
/// null when it has none.
#[tauri::command]
pub async fn proposal_transcript(
    state: State<'_, Arc<AppState>>,
    id: String,
) -> Result<Option<Transcript>> {
    state.proposal_transcript(&id).await
}

/// Sets the most proposals of one lead that go out a day, or removes the limit (`null`).
#[tauri::command]
pub async fn set_daily_limit(state: State<'_, Arc<AppState>>, limit: Option<u32>) -> Result<()> {
    state.set_daily_limit(limit).await
}

/// Sets what one run may spend on Apify, in US cents: 100 for $1.00.
#[tauri::command]
pub async fn set_run_budget(state: State<'_, Arc<AppState>>, cents: u32) -> Result<()> {
    state.set_run_budget(cents).await
}

/// Sets the most posts a run collects of one lead, its latest: 1 to 30.
#[tauri::command]
pub async fn set_posts_per_lead(state: State<'_, Arc<AppState>>, posts: u32) -> Result<()> {
    state.set_posts_per_lead(posts).await
}

/// Everything the AI engine knows about the user, for Settings.
#[tauri::command]
pub async fn knowledge(state: State<'_, Arc<AppState>>) -> Result<knowledge::View> {
    state.knowledge().await
}

#[tauri::command]
pub async fn set_instructions(state: State<'_, Arc<AppState>>, text: String) -> Result<()> {
    state.set_instructions(&text).await
}

/// What the user said each level of importance means, for Settings.
#[tauri::command]
pub async fn importance_levels(state: State<'_, Arc<AppState>>) -> Result<ImportanceLevels> {
    state.importance_levels().await
}

#[tauri::command]
pub async fn set_importance_levels(
    state: State<'_, Arc<AppState>>,
    levels: ImportanceLevels,
) -> Result<()> {
    state.set_importance_levels(&levels).await
}

/// The tags the user defined, for Settings.
#[tauri::command]
pub async fn tags(state: State<'_, Arc<AppState>>) -> Result<Vec<Tag>> {
    state.tags().await
}

#[tauri::command]
pub async fn add_tag(
    state: State<'_, Arc<AppState>>,
    name: String,
    description: String,
) -> Result<Tag> {
    state.add_tag(&name, &description).await
}

#[tauri::command]
pub async fn update_tag(
    state: State<'_, Arc<AppState>>,
    id: String,
    name: String,
    description: String,
) -> Result<Tag> {
    state.update_tag(&id, &name, &description).await
}

#[tauri::command]
pub async fn remove_tag(state: State<'_, Arc<AppState>>, id: String) -> Result<bool> {
    state.remove_tag(&id).await
}

/// Ranks the tags by interest, the first id highest; every tag left out is unranked.
#[tauri::command]
pub async fn set_priority_tags(
    state: State<'_, Arc<AppState>>,
    ids: Vec<String>,
) -> Result<Vec<Tag>> {
    state.set_priority_tags(&ids).await
}

/// Opens the system's folder picker, and lets the AI engine read the folder chosen; null when
/// the user cancelled. The picker opens from here, so the path never passes through the window.
#[tauri::command]
pub async fn choose_knowledge_folder(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
) -> Result<Option<knowledge::Folder>> {
    let (chosen, picked) = tokio::sync::oneshot::channel();
    app.dialog()
        .file()
        .set_title("Choose a folder Xsocial may read")
        .pick_folder(move |folder| {
            let _ = chosen.send(folder);
        });
    // A dropped sender (the picker closed some other way) counts as cancelled.
    let Some(folder) = picked.await.ok().flatten() else {
        return Ok(None);
    };
    let path = folder
        .into_path()
        .map_err(|error| Error(format!("could not use that folder: {error}")))?;
    state
        .add_knowledge_folder(&path.to_string_lossy())
        .await
        .map(Some)
}

/// Stops the AI engine reading the folder at `path`, as Settings lists it.
#[tauri::command]
pub async fn remove_knowledge_folder(
    state: State<'_, Arc<AppState>>,
    path: String,
) -> Result<bool> {
    state.remove_knowledge_folder(&path).await
}

/// Opens the system's file picker, for text files and PDFs, and copies the files chosen into the
/// app's own knowledge; none when the user cancelled.
#[tauri::command]
pub async fn choose_knowledge_files(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
) -> Result<Vec<knowledge::File>> {
    let (chosen, picked) = tokio::sync::oneshot::channel();
    app.dialog()
        .file()
        .set_title("Upload files to Xsocial")
        .add_filter("Text and PDF", &knowledge::READABLE)
        .pick_files(move |files| {
            let _ = chosen.send(files);
        });
    let Some(files) = picked.await.ok().flatten() else {
        return Ok(Vec::new());
    };
    let paths = files
        .into_iter()
        .map(|file| file.into_path())
        .collect::<std::result::Result<Vec<_>, _>>()
        .map_err(|error| Error(format!("could not use those files: {error}")))?;
    state.upload_knowledge_files(&paths).await
}

#[tauri::command]
pub async fn remove_knowledge_file(state: State<'_, Arc<AppState>>, name: String) -> Result<bool> {
    state.remove_knowledge_file(&name).await
}

#[tauri::command]
pub async fn add_link(state: State<'_, Arc<AppState>>, url: String) -> Result<Link> {
    state.add_link(&url).await
}

#[tauri::command]
pub async fn refresh_link(state: State<'_, Arc<AppState>>, id: String) -> Result<Link> {
    state.refresh_link(&id).await
}

#[tauri::command]
pub async fn remove_link(state: State<'_, Arc<AppState>>, id: String) -> Result<bool> {
    state.remove_link(&id).await
}

/// How to connect Claude Desktop to the app's MCP server by hand, for the Settings screen.
#[tauri::command]
pub async fn mcp_connection() -> Result<Connection> {
    mcp::connection()
}

// Claude Desktop's config. These three are window-only, not MCP tools: asking Claude to edit
// the config that connects Claude would go in a circle.

/// Where Xsocial stands in Claude Desktop: installed, added, up to date.
#[tauri::command]
pub async fn claude_desktop() -> Result<claude::Setup> {
    claude::setup().map_err(|error| Error(error.to_string()))
}

/// Adds Xsocial to Claude Desktop, or points its entry at this copy of the app.
#[tauri::command]
pub async fn add_to_claude_desktop() -> Result<claude::Setup> {
    claude::add().map_err(|error| Error(error.to_string()))
}

#[tauri::command]
pub async fn remove_from_claude_desktop() -> Result<claude::Setup> {
    claude::remove().map_err(|error| Error(error.to_string()))
}

/// Makes the operating system's login item match `enabled`: a Launch Agent on macOS, a Run
/// registry entry on Windows. A copy that never starts at login (the dev build, channel.rs)
/// only ever removes it.
///
/// It writes only when the item differs from the setting: the app applies it at every launch,
/// and each Launch Agent written anew is one more registration macOS's background-task manager
/// may announce ("xsocial can run in the background"), which an ad-hoc signed app, never known
/// as the same app across updates, otherwise saw after every update. An app moved elsewhere
/// keeps its item pointing at its old place until the setting is turned off and on.
pub fn apply_launch_at_login(app: &AppHandle, enabled: bool) -> std::result::Result<(), String> {
    let should_start_at_login = enabled && channel::CURRENT.starts_at_login();
    let autolaunch = app.autolaunch();
    let is_registered = autolaunch
        .is_enabled()
        .map_err(|error| format!("could not read the login item: {error}"))?;
    if is_registered == should_start_at_login {
        return Ok(());
    }
    let applied = if should_start_at_login {
        autolaunch.enable()
    } else {
        autolaunch.disable()
    };
    applied.map_err(|error| format!("could not change the login item: {error}"))
}

/// The Chrome extension version the app bundles and the one last seen in Chrome, for Settings.
#[tauri::command]
pub async fn extension_versions(state: State<'_, Arc<AppState>>) -> Result<Versions> {
    Ok(state.extension_versions())
}

/// Saves the Chrome extension to `~/Downloads/Xsocial Extension` and shows it in Finder (or
/// Explorer), ready for Chrome's "Load unpacked"; returns the folder's path for the steps the
/// window shows. A folder that cannot be shown is still saved, so that failure is ignored.
#[tauri::command]
pub async fn download_extension(app: AppHandle, state: State<'_, Arc<AppState>>) -> Result<String> {
    let folder = state.download_extension()?;
    let _ = app.opener().reveal_item_in_dir(&folder);
    Ok(folder.to_string_lossy().into_owned())
}

/// What exporting the log saved: where, and how many entries it holds.
#[derive(Debug, Serialize)]
pub struct ExportedLogs {
    pub path: String,
    pub entries: usize,
}

/// Opens the system's save dialog for the log, named for today ("Xsocial logs 2026-10-26.jsonl"),
/// saves it there and shows it in Finder (or Explorer), to share; null when the user cancelled.
/// The dialog opens from here, so the path never passes through the window. A file that cannot
/// be shown is still saved, so that failure is ignored.
#[tauri::command]
pub async fn export_logs(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
) -> Result<Option<ExportedLogs>> {
    let name = format!(
        "Xsocial logs {}.jsonl",
        chrono::Local::now().format("%Y-%m-%d")
    );
    let (chosen, picked) = tokio::sync::oneshot::channel();
    app.dialog()
        .file()
        .set_title("Export the log")
        .set_file_name(&name)
        .add_filter("JSON Lines", &["jsonl"])
        .save_file(move |path| {
            let _ = chosen.send(path);
        });
    // A dropped sender (the dialog closed some other way) counts as cancelled.
    let Some(path) = picked.await.ok().flatten() else {
        return Ok(None);
    };
    let path = path
        .into_path()
        .map_err(|error| Error(format!("could not save there: {error}")))?;
    let entries = state.export_logs(&path)?;
    let _ = app.opener().reveal_item_in_dir(&path);
    Ok(Some(ExportedLogs {
        path: path.to_string_lossy().into_owned(),
        entries,
    }))
}

/// Opens a LinkedIn page in the default browser: a lead, a profile, an activity, a company or
/// a ref, and records it as Xsocial's visit, opened from the window (`record_open_later`). Only
/// LinkedIn links: the window has no reason to open anything else, so nothing else gets through
/// even if it asked.
#[tauri::command]
pub async fn open_linkedin(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    url: String,
) -> Result<()> {
    if !is_linkedin_link(&url) {
        return Err(Error(format!("not a LinkedIn link: {url}")));
    }
    open_in_default_browser(&app, url.clone())?;
    record_open_later(&state, url, VisitOrigin::Window);
    Ok(())
}

/// Opens `url` in the default browser.
fn open_in_default_browser(app: &AppHandle, url: String) -> Result<()> {
    app.opener()
        .open_url(url, None::<&str>)
        .map_err(|error| Error(format!("could not open the browser: {error}")))
}

/// Records the page just opened at `url` as Xsocial's visit from `origin`, in the background, so
/// the click never waits on the API. A failure is only logged: the page is open, and the
/// extension's own record of its load still counts it, as the member's.
fn record_open_later(state: &Arc<AppState>, url: String, origin: VisitOrigin) {
    let recording_state = Arc::clone(state);
    tauri::async_runtime::spawn(async move {
        if let Err(error) = recording_state.record_open(&url, origin).await {
            logs::record(
                Level::Warn,
                "open-record-failed",
                &error.0,
                serde_json::json!({ "url": url }),
            );
        }
    });
}

// A link to LinkedIn over https: a profile, a post or a comment. Every link we store has this
// form (profiles are canonical, and Apify returns posts and comments on www.linkedin.com).
fn is_linkedin_link(url: &str) -> bool {
    url.starts_with("https://www.linkedin.com/")
}

/// Opens a web page in the default browser: a link in one of the agent's answers. Web links
/// only, so a link can never open a local file or run a script. A LinkedIn page is recorded as
/// Xsocial's visit, opened by the agent, as `open_linkedin` records the window's.
#[tauri::command]
pub async fn open_link(app: AppHandle, state: State<'_, Arc<AppState>>, url: String) -> Result<()> {
    if !is_web_link(&url) {
        return Err(Error(format!("not a web link: {url}")));
    }
    let is_linkedin_page = classify_page(&url).is_some();
    open_in_default_browser(&app, url.clone())?;
    if is_linkedin_page {
        record_open_later(&state, url, VisitOrigin::Agent);
    }
    Ok(())
}

/// Whether a link is a web page's: http or https, with a host.
///
/// | link                          | web |
/// | ----------------------------- | --- |
/// | `https://example.com/a`       | yes |
/// | `HTTP://example.com`          | yes |
/// | `file:///etc/passwd`          | no  |
/// | `javascript:alert(1)`         | no  |
/// | `https://`                    | no  |
fn is_web_link(url: &str) -> bool {
    url::Url::parse(url).is_ok_and(|url| {
        matches!(url.scheme(), "http" | "https")
            && url.host_str().is_some_and(|host| !host.is_empty())
    })
}

// --- The account (src/account.rs) ---------------------------------------------------------------
//
// Passwords come in from the window and go straight to the API; the session's token never goes
// back out. Window-only, these, apart from the read-only ones MCP also has (mcp.rs): Claude never
// handles a password or an invitation code.

/// Where this device stands: signed out, signed in (as whom), or unreachable.
#[tauri::command]
pub async fn account(state: State<'_, Arc<AppState>>) -> Result<Standing> {
    state.account().await
}

/// Whether this device's data has still to move to the cloud, and where its backup is.
#[tauri::command]
pub fn backup(state: State<'_, Arc<AppState>>) -> BackupView {
    state.backup()
}

/// Starts moving this device's data to the cloud, or resumes it, in the background, and returns
/// at once; the window follows it with `backup`, fetched again at each `monitor-changed`.
/// Refused at once while signed out or before an org is chosen.
#[tauri::command]
pub async fn back_up(state: State<'_, Arc<AppState>>) -> Result<()> {
    state.check_back_up()?;
    let state = state.inner().clone();
    tauri::async_runtime::spawn(async move {
        let _ = state.back_up().await;
    });
    Ok(())
}

#[tauri::command]
pub async fn sign_in(
    state: State<'_, Arc<AppState>>,
    email: String,
    password: String,
) -> Result<Signed> {
    state.sign_in(&email, &password).await
}

/// What an invitation code is for: whom, and which org, if any.
#[tauri::command]
pub async fn look_up_invitation(state: State<'_, Arc<AppState>>, code: String) -> Result<Invited> {
    state.look_up_invitation(&code).await
}

/// Accepts an invitation code with a password, signed in: creates its account, or signs in to
/// it, and joins its org, if it has one.
#[tauri::command]
pub async fn accept_invitation(
    state: State<'_, Arc<AppState>>,
    code: String,
    password: String,
) -> Result<Signed> {
    state.accept_invitation(&code, &password).await
}

#[tauri::command]
pub async fn sign_out(state: State<'_, Arc<AppState>>) -> Result<()> {
    state.sign_out().await
}

/// Works in another of the user's orgs, on this device.
#[tauri::command]
pub async fn switch_org(state: State<'_, Arc<AppState>>, org: String) -> Result<Signed> {
    state.switch_org(&org).await
}

#[tauri::command]
pub async fn create_org(state: State<'_, Arc<AppState>>, name: String) -> Result<Signed> {
    state.create_org(&name).await
}

/// Joins an org with its invitation code.
#[tauri::command]
pub async fn join_org(state: State<'_, Arc<AppState>>, code: String) -> Result<Signed> {
    state.join_org(&code).await
}

#[tauri::command]
pub async fn org_members(state: State<'_, Arc<AppState>>, org: String) -> Result<Vec<Member>> {
    state.org_members(&org).await
}

#[tauri::command]
pub async fn set_member_role(
    state: State<'_, Arc<AppState>>,
    org: String,
    user: String,
    role: OrgRole,
) -> Result<()> {
    state.set_member_role(&org, &user, role).await
}

/// Removes a member, or leaves the org when `user` is the user.
#[tauri::command]
pub async fn remove_member(
    state: State<'_, Arc<AppState>>,
    org: String,
    user: String,
) -> Result<()> {
    state.remove_member(&org, &user).await
}

/// Makes an invitation to the org, and its code, shown this once for the admin to pass on.
#[tauri::command]
pub async fn invite(
    state: State<'_, Arc<AppState>>,
    org: String,
    email: String,
    role: OrgRole,
) -> Result<Made> {
    state.invite(&org, &email, role).await
}

#[tauri::command]
pub async fn org_invitations(
    state: State<'_, Arc<AppState>>,
    org: String,
) -> Result<Vec<Invitation>> {
    state.org_invitations(&org).await
}

#[tauri::command]
pub async fn revoke_invitation(
    state: State<'_, Arc<AppState>>,
    org: String,
    id: String,
) -> Result<()> {
    state.revoke_invitation(&org, &id).await
}

/// The user's sessions: the devices they're signed in on.
#[tauri::command]
pub async fn sessions(state: State<'_, Arc<AppState>>) -> Result<Vec<Session>> {
    state.sessions().await
}

#[tauri::command]
pub async fn end_session(state: State<'_, Arc<AppState>>, id: String) -> Result<()> {
    state.end_session(&id).await
}

/// Changes the password, given the current one; every other device is signed out.
#[tauri::command]
pub async fn change_password(
    state: State<'_, Arc<AppState>>,
    current: String,
    password: String,
) -> Result<()> {
    state.change_password(&current, &password).await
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

    #[test]
    fn opens_any_web_link_but_nothing_else() {
        assert!(is_web_link("https://example.com/a?b=c"));
        assert!(is_web_link("HTTP://example.com"));
        assert!(is_web_link("https://www.linkedin.com/in/jane"));
        assert!(!is_web_link("file:///etc/passwd"));
        assert!(!is_web_link("javascript:alert(1)"));
        assert!(!is_web_link("mailto:jane@example.com"));
        assert!(!is_web_link("https://"));
        assert!(!is_web_link("example.com"));
    }
}
