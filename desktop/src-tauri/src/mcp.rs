//! The app's MCP server, so Claude Desktop (chat and Cowork) can see and drive everything the
//! window can: leads, the activity feed, runs and their scrapes, the schedule, the settings.
//!
//! It listens on a private channel only this user's account can open (src/ipc.rs) while the app
//! runs. Claude Desktop starts `xsocial --mcp` (src/bridge.rs), which pipes Claude's stdio into
//! that channel, so the config needs no token and nothing listens on the network.
//!
//! The tools are thin wrappers over `AppState` (src/state.rs), shared with the window, so what
//! Claude changes shows in the window at once. The content's tools (ideas, their groups, content
//! tags) are in mcp/content.rs, the library's (assets) in mcp/assets.rs.

mod annotations;
mod assets;
mod companies;
mod content;
mod fields;
mod fit;
mod github;
mod issues;
mod projects;
mod publications;
mod publora;
mod pulls;
mod refs;
mod skills;
mod stages;
mod strategy;
mod tagging;
mod visits;

use std::path::Path;
use std::sync::Arc;

use rmcp::handler::server::router::tool::ToolRouter;
use rmcp::handler::server::tool::ToolCallContext;
use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::{
    CallToolRequestParams, CallToolResponse, CallToolResult, ContentBlock, Implementation,
    ListToolsResult, PaginatedRequestParams, ServerCapabilities, ServerConfig, Tool,
};
use rmcp::service::RequestContext;
use rmcp::{ErrorData, Json, RoleServer, ServerHandler, ServiceExt, tool, tool_router};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use self::fit::fitted;
use crate::account::Standing;
use crate::analytics::costs::Costs;
use crate::cloud::{AccountChange, Member, User};
use crate::coverage::BudgetCoverage;
use crate::engagement::Revision;
use crate::extension::Versions;
use crate::images::Sent;
use crate::logs;
use crate::media::Media;
use crate::models::activities::{FeedPage, FeedQuery, Importance, ImportanceCounts, Kind, Shelf};
use crate::models::blocklist::Blocked;
use crate::models::chats::Chat;
use crate::models::engagements::{ByHand, Engagement, Source as EngagementSource};
use crate::models::leads::{Lead, Seen};
use crate::models::links::Link;
use crate::models::messages::{AttachmentRef, Message};
use crate::models::notes::Note;
use crate::models::proposals::{Proposal, Status as ProposalStatus, Suggestion};
use crate::models::responses::Response;
use crate::models::runs::Run;
use crate::models::schedules::Status as ScheduleStatus;
use crate::models::settings::{Effort, ImportanceLevels, Model};
use crate::models::tags::Tag;
use crate::page::{self, Page, Within};
use crate::profile::Profile;
use crate::remote::chats::ChatSince;
use crate::research::{Plan, Researched, Within as Period};
use crate::search;
use crate::state::bulk::{Activities, Bulk, Many, Proposals, Schedules};
use crate::state::references::ReferencePage;
use crate::state::{
    ActivityCard, Added, Analytics, AppState, BlockedAdded, CardPage, ChatChanges, ChatView,
    CheckPage, Engage, Error, LeadViews, MessageImage, Notified, ProposalCard, ProposalPage,
    RunDetails, RunPage, SchedulePage, ShownReply, Status, ToReview, Usage, Viewer, Writing,
};
use crate::updates::Update;
use crate::uploads::FileToSend;
use crate::{channel, ipc, knowledge};
use xsocial_core::channels::{Channel, Owner};
use xsocial_core::messages::AttachmentKind;
use xsocial_core::publora::Connection as Linkedin;

/// What the instructions tell Claude about the app, sent when a client connects.
pub const INSTRUCTIONS: &str = "Xsocial monitors LinkedIn leads. The user keeps a list of leads \
(LinkedIn profiles); twice a day, at the times in get_status's schedule, unless the user turned \
the automatic runs off (set_auto_run), the app collects each \
lead's latest posts, as many as set_posts_per_lead says, and their comments if turned on \
(set_collect_comments), through Apify, checking \
each lead on its own since its last check (a new lead: its latest post of the last 60 days, none making it dormant), the most \
active and important leads first, until the run's budget in US dollars is spent (set_run_budget; \
get_usage charts what each run spent against it, get_coverage how much of each tier it reached), \
and stores each activity once, however many runs \
find it again. Use get_status first to see where things stand \
(the run in progress, recent runs, the next run, whether an Apify token is saved). Times are \
milliseconds since the Unix epoch. A check is billed to the user's Apify account (about $0.001 a \
lead with nothing new, $0.002 a post), so only call run_now when the user asks for fresh data. \
For each new post \
or comment, the app has Claude Code write a proposal (list_proposals; cancel_proposals stops \
those not written yet): only what you propose, for \
a post the reaction it suggests and at most one thing more, a repost or one of three comments; \
for a comment, three replies. The user reviews each activity (review): the post or comment, \
your proposal, what is scheduled for it and what was done on LinkedIn, then settles it \
(settle_activity), or archives it (archive_activity; list_archived, unarchive_activity, \
delete_activity). A lead they archive (archive_leads) is left out of runs and the review until \
unarchived (list_archived_leads, unarchive_leads). What they choose to send is scheduled (schedule_engagement) and goes out \
later through Publora, paced in one queue (list_schedules; retry_schedule, cancel_schedule); \
many at once, by importance or by id, with schedule_activities, settle_activities, \
snooze_activities, archive_activities, cancel_schedules and retry_schedules; \
unless they turned scheduling off (get_status, set_scheduling), in which case they react, \
repost and comment on LinkedIn by hand and nothing can be scheduled. Everything done on \
LinkedIn on a lead's post or comment is an engagement (list_engagements), whoever made it: the \
app through Publora, or the user by hand, as the Chrome extension saw it, as you recorded it \
when they told you (record_engagement), or as they recorded it in the app; delete_engagement \
removes one recorded by mistake. What people did in answer to the user's comments, a reaction \
or a reply, the lead's own included, is in list_responses, as LinkedIn's notifications told \
the extension; the leads who viewed the user's profile are in list_profile_views. Engagements \
are the truth of what the user sent; your \
proposals are only what you suggested. Schedule only what the user approves, and save what \
they want remembered about a lead with add_lead_note. What the app knows about the user \
themselves, their instructions and their material (folders, files, links), is in \
get_knowledge. With each proposal, the app also ranks the post or comment high, medium or low, \
and tags it, by what the user said each level and each tag means (get_importance_levels, \
list_tags); the user can change both for one activity (set_activity_importance, \
set_activity_tags). research_profile looks a LinkedIn profile up live (its details, recent posts \
and comments), billed to the user's Apify account, so only when they ask. Refs are what the \
org saved to learn from for its own posts: anyone's LinkedIn posts (from the Chrome extension, \
or a lead's activity), web pages and quotes (list_refs, add_refs); they are not activities. \
Everything written for the org or the user, posts, comments and replies alike, follows the org's \
strategy, and the user's own on top of it (get_org_strategy, get_member_strategy): before \
writing one, read get_brief for its task and follow it, stating no fact it does not give; check \
the text with check_text and fix what it finds before calling it done. Change a text that \
exists (a post's, an idea's, an issue's or a project's description) as a file is edited, with \
edit_publication, edit_idea, edit_issue or edit_project: read it, then give only the pieces that \
change, never the whole text again. Change a strategy only \
when the user asks, the org's (admins only) and their own alike, in its one draft: read it \
(get_org_strategy_draft, get_member_strategy_draft), then change only what they named, an item \
with set_org_strategy_item / set_member_strategy_item or remove_org_strategy_item / \
remove_member_strategy_item, a whole part with update_org_strategy_draft / \
update_member_strategy_draft; publish a draft (publish_org_strategy, publish_member_strategy) \
only when the user explicitly asks, as a step of its own. \
Asked to set one up, \
interview them for it a part at a time: read what the app holds first (the strategy, \
get_knowledge, list_refs, list_publications), propose each part from it, ask for what you cannot \
tell rather than make it up, and save each part alone once they confirm it. A list's page may \
hold fewer items than asked, to stay within what one answer can carry (mcp/fit.rs): that is not \
its end; its `next` goes on, null only after the last. Every tool takes `fields`, dotted paths of \
the answer to keep (\"name\", \"leads.name\"): on a list, each item keeps them and the page its \
`next` and `total`; ask for only what you need when you need few fields of many items.";

/// The most activities one get_activity call returns.
const MAX_PAGE: u32 = 100;

/// The most images one view_activity_media call returns: a post's photos (LinkedIn takes up to
/// 20, few post more than a handful) or a document's first pages, without filling Claude's
/// context with them.
const MAX_IMAGES: usize = 10;

/// The line before view_activity_media's images: what the post shows, and how many of its
/// images follow (fewer than it lists when some could not be downloaded, or past the tenth).
#[derive(Debug, Serialize)]
struct Viewed {
    attached: usize,
    #[serde(flatten)]
    media: Media,
}

/// The name the Chrome extension's panel gives itself when it connects (extension/src/desktop.ts),
/// which gets it the chat tools ([`Server::router_for`]).
pub const EXTENSION: &str = "xsocial-extension";

/// The tools that answer while no one is signed in: where the account stands, so Claude can say
/// why the rest are refused, and the extension's version check, so its panel still says whether
/// it is current. Every other tool answers [`SIGN_IN_FIRST`] until someone signs in, in the window.
const OPEN_SIGNED_OUT: [&str; 2] = ["get_account", "check_extension"];

const SIGN_IN_FIRST: &str =
    "No one is signed in to Xsocial on this computer. Open the Xsocial window and sign in first.";

const BACK_UP_FIRST: &str = "Xsocial is moving this computer's data to the cloud. Open the \
                             Xsocial window and let the backup finish first.";

/// The MCP server: one per connection, all sharing the app's state.
///
/// A "router" (rmcp's `ToolRouter`) is a table from each tool's name to the function that answers
/// it: a client calls `list_leads`, and the router finds `Server::list_leads`. The tools come in
/// groups, each an `impl Server` block marked `#[tool_router]`, which generates a function
/// returning that block's table:
///
/// | table              | tools                                                       |
/// | ------------------ | ----------------------------------------------------------- |
/// | `tool_router()`    | the app's: leads, runs, proposals, settings, …              |
/// | `content_router()` | the content's: ideas, their groups, content tags (mcp/content.rs) |
/// | `assets_router()`  | the library's images, videos and files (mcp/assets.rs)      |
/// | `refs_router()`    | the refs: posts, links and texts saved to learn from (mcp/refs.rs) |
/// | `publications_router()` | the org's posts in Publora, drafted and checked (mcp/publications.rs) |
/// | `strategy_router()` | the org's strategy and each member's, the brief, checking a text (mcp/strategy.rs) |
/// | `skills_router()`  | the org's skills: listed, used, added and changed (mcp/skills.rs) |
/// | `github_router()`  | the org's GitHub repositories, listed and queried (mcp/github.rs) |
/// | `issues_router()`  | the org's issues, their labels and comments (mcp/issues.rs) |
/// | `projects_router()` | the projects the org's issues belong to (mcp/projects.rs)  |
/// | `pulls_router()`   | the pull requests carrying out the org's issues (mcp/pulls.rs) |
/// | `annotations_router()` | the highlights and comments on PRs' lines (mcp/annotations.rs) |
/// | `companies_router()` | the companies followed and their leads (mcp/companies.rs)  |
/// | `tagging_router()` | the lead tags and company tags, and tagging (mcp/tagging.rs) |
/// | `publora_router()` | the org's Publora keys and the accounts they reach (mcp/publora.rs) |
/// | `visits_router()`  | the LinkedIn pages the user's account viewed, and the limits (mcp/visits.rs) |
/// | `stages_router()`  | each lead's stage, connections, marks and the stage settings (mcp/stages.rs) |
/// | `page_router()`   | reading the page the user shared from Chrome (src/page.rs)  |
/// | `chat_router()`    | chatting with the Xsocial agent (src/assistant.rs)          |
///
/// Each connection is answered from one of two tables made of them ([`Server::new`]), chosen by
/// who connected ([`Server::router_for`]).
#[derive(Clone)]
pub struct Server {
    state: Arc<AppState>,
    /// For Claude (Desktop, Code): the app's tools and the page's, without the chats.
    tool_router: ToolRouter<Self>,
    /// For the Chrome extension's panel: everything, the chats too.
    extension_router: ToolRouter<Self>,
}

// Tool arguments. Doc comments become the descriptions Claude reads.

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AddLeadsArgs {
    /// LinkedIn profile URLs, in any form (with or without https://, a country subdomain,
    /// tracking parameters, a trailing slash): "linkedin.com/in/jane-doe".
    pub profiles: Vec<String>,
    /// What is already known about some of these profiles, e.g. from the page they are added
    /// from: their name, headline, location and picture. Optional; fills only what the app does
    /// not know yet.
    #[serde(default)]
    pub details: Vec<Seen>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CheckExtensionArgs {
    /// The extension's own version, from its manifest: "0.2.0".
    pub version: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FindLeadArgs {
    /// A LinkedIn profile URL, in any form: "https://eg.linkedin.com/in/jane-doe/".
    pub profile: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RemoveLeadArgs {
    /// The lead's id, or their LinkedIn profile URL in any form.
    pub lead: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RemoveLeadsArgs {
    /// The leads, each by id or by LinkedIn profile URL in any form.
    pub leads: Vec<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AssignLeadsArgs {
    /// The leads, each by id or by LinkedIn profile URL in any form.
    pub leads: Vec<String>,
    /// The member they go to, by user id (list_org_members).
    pub owner: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DefaultOwnerArgs {
    /// The member new leads go to, by user id (list_org_members); null for whoever adds them.
    pub owner: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ActivityArgs {
    /// Only this kind: "post" or "comment". Every kind when left out.
    pub kind: Option<Kind>,
    /// Only these leads' activity, by lead id. Every lead's when left out or empty.
    pub lead_ids: Option<Vec<String>>,
    /// Only this level of importance: "high", "medium" (with those not ranked) or "low". Every
    /// level when left out.
    pub importance: Option<Importance>,
    /// Where the page starts: the `next` of the previous page. The newest first when left out.
    pub cursor: Option<String>,
    /// How many activities to return, at most 100. 50 when left out.
    pub limit: Option<u32>,
}

/// Which part of the activity feed to count.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CountActivityArgs {
    /// Only this kind: "post" or "comment". Every kind when left out.
    pub kind: Option<Kind>,
    /// Only these leads' activity, by lead id. Every lead's when left out or empty.
    pub lead_ids: Option<Vec<String>>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ActivityItemArgs {
    /// The activity's id, from get_activity.
    pub activity_id: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct EngagementArgs {
    /// The engagement's id, from list_engagements.
    pub engagement_id: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ScheduleEngagementArgs {
    /// The activity's id, from review or get_activity.
    pub activity_id: String,
    /// What to send: `{ "reaction": "like", "repost": false, "comment": "Well said!" }`.
    pub engage: Engage,
    /// True to send all of it at once, skipping the queue; false to pace it.
    pub now: bool,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ScheduleActivitiesArgs {
    /// Which activities: `{ "from": "review", "importance": "low" }` for those waiting for review
    /// at one importance (null for all of them), or `{ "from": "ids", "activityIds": ["…"] }`.
    pub activities: Activities,
    /// What to send to every one of them, e.g. `{ "reaction": "like", "repost": false,
    /// "comment": null }` to only like them all; null to send each what you suggested for it
    /// (its suggested reaction, then the repost or your pick of a comment, as its proposal says).
    pub engage: Option<Engage>,
    /// True to also settle each one scheduled, so it leaves the review; false to leave them in
    /// it.
    pub settle: bool,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ActivitiesArgs {
    /// Which activities: `{ "from": "review", "importance": "low" }` for those waiting for review
    /// at one importance (null for all of them), or `{ "from": "ids", "activityIds": ["…"] }`.
    pub activities: Activities,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SchedulesBulkArgs {
    /// Which schedules: `{ "from": "all" }` for every one the tool applies to, or
    /// `{ "from": "ids", "scheduleIds": ["…"] }`.
    pub schedules: Schedules,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProposalsBulkArgs {
    /// Which proposals: `{ "from": "all" }` for every one waiting to be written or being
    /// written, or `{ "from": "ids", "proposalIds": ["…"] }`.
    pub proposals: Proposals,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ScheduleArgs {
    /// The schedule's id, from list_schedules or review.
    pub schedule_id: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SchedulesArgs {
    /// Only schedules in these statuses, e.g. ["scheduled", "sending"] for the queue.
    pub statuses: Vec<ScheduleStatus>,
    /// Where the page starts: the `next` of the previous page. The first page when left out.
    pub cursor: Option<String>,
    /// How many to return, at most 100. 50 when left out.
    pub limit: Option<u32>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RunArgs {
    /// The run's id, from get_status.
    pub run_id: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RunChecksArgs {
    /// The run's id, from get_status.
    pub run_id: String,
    /// Where the page starts: the `next` of the previous page. The first page when left out.
    pub cursor: Option<String>,
    /// How many to return, at most 100. 50 when left out.
    pub limit: Option<u32>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TokenArgs {
    /// The Apify API token, from console.apify.com under Settings, API & Integrations. An empty
    /// string removes the saved one.
    pub token: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PubloraKeyArgs {
    /// The Publora API key, from app.publora.com under Settings, API. An empty string removes
    /// the saved one.
    pub key: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PlatformArgs {
    /// The LinkedIn connection's id in Publora, "linkedin-Tz9W5i6ZYG", from
    /// list_publora_connections.
    pub platform_id: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct InstructionsArgs {
    /// All of the user's instructions, replacing the saved ones; an empty string removes them.
    pub text: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TagArgs {
    /// A short label, at most 40 characters, unique whatever its case: "Job post".
    pub name: String,
    /// What an activity must be about to get it, which the app's AI engine follows: "A lead's
    /// company hiring, or a job they share; not a post about hiring in general".
    pub description: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TagEditArgs {
    /// The tag's id, from list_tags.
    pub tag_id: String,
    /// Its name, new or as it was.
    pub name: String,
    /// Its description, new or as it was.
    pub description: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TagIdArgs {
    /// The tag's id, from list_tags.
    pub tag_id: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PriorityTagsArgs {
    /// The ids of the tags to rank, from list_tags, the one the user cares about most first.
    /// Every tag left out is unranked; an empty list unranks them all.
    pub tag_ids: Vec<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RunBudgetArgs {
    /// What one run may spend on Apify, in US cents: 100 for $1.00. From 10 ($0.10) to 5000
    /// ($50.00).
    pub cents: u32,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PostsPerLeadArgs {
    /// The most posts a run collects of one lead, its latest: 1 to 30.
    pub posts: u32,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ResearchArgs {
    /// The LinkedIn profile, in any form: "linkedin.com/in/jane-doe". A lead or anyone.
    pub profile: String,
    /// Whether to read the profile's details: headline, about, location, experience, education,
    /// skills, languages, followers. True when left out.
    pub details: Option<bool>,
    /// At most how many of their recent posts (and reposts) to fetch, at most 50. None when left
    /// out or 0: give a number only when the user wants their posts.
    pub posts: Option<u32>,
    /// At most how many of their recent comments on other people's posts to fetch, at most 50.
    /// None when left out or 0: give a number only when the user wants their comments.
    pub comments: Option<u32>,
    /// How far back to look for posts and comments: "day", "week", "month" or "any". "month"
    /// when left out.
    pub within: Option<Period>,
}

/// Which page of the review to return, and of which level of importance.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ReviewArgs {
    /// Keeps the activities of one level only: "high", "medium" (with those not ranked) or
    /// "low". All of them when left out.
    pub importance: Option<Importance>,
    /// Where the page starts: the `next` of the previous page. The first page when left out.
    pub cursor: Option<String>,
    /// How many to return, at most 100. 50 when left out.
    pub limit: Option<u32>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ActivityImportanceArgs {
    /// The activity's id, from review or get_activity.
    pub activity_id: String,
    /// How much it matters: "high", "medium" or "low".
    pub importance: Importance,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ActivityTagsArgs {
    /// The activity's id, from review or get_activity.
    pub activity_id: String,
    /// The names of every tag it should have, from list_tags, whatever their case; [] for none.
    pub tags: Vec<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FolderArgs {
    /// The folder's full path, "/Users/jane/Notes/About me".
    pub path: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct IdArgs {
    /// Its id, from get_knowledge.
    pub id: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FileArgs {
    /// The file's name, with a text extension: "bio.md", "talks.txt".
    pub name: String,
    /// What the file holds.
    pub text: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FileNameArgs {
    /// The uploaded file's name, from get_knowledge.
    pub name: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct LinkArgs {
    /// The page's web address.
    pub url: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct LaunchArgs {
    pub enabled: bool,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CommentsArgs {
    pub enabled: bool,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct MockArgs {
    pub enabled: bool,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ModelArgs {
    /// The Claude model: "claude-sonnet-5-5" (the default), "claude-opus-5-5",
    /// "claude-fable-5-1" or "claude-haiku-5-5".
    pub model: Model,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct EffortArgs {
    /// How hard it thinks: "low", "medium", "high" (the default), "xhigh" or "max".
    pub effort: Effort,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DailyLimitArgs {
    /// The most proposals of one lead that go out a day, 1 to 50; null for no limit.
    pub limit: Option<u32>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct UsageArgs {
    /// How many days back, today included: 30 for the last month. At most 365.
    pub days: u32,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProposalsArgs {
    /// "writing" (Claude is on it), "written", "failed" (writing it failed), or "cancelled" (the
    /// user stopped it).
    pub status: ProposalStatus,
    /// Where the page starts: the `next` of the previous page. The oldest first when left out.
    pub cursor: Option<String>,
    /// How many proposals to return, at most 100. 50 when left out.
    pub limit: Option<u32>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RecordEngagementArgs {
    /// The activity's id, from review or get_activity.
    pub activity_id: String,
    /// What the user made, by its part: `{ "part": "reaction", "reaction": "celebrate" }`,
    /// `{ "part": "repost", "urn": null }`, `{ "part": "comment", "text": "Well said!",
    /// "urn": null }` or `{ "part": "unreaction" }`.
    pub made: ByHand,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ByHandOnActivityArgs {
    /// What the user engaged with: the lead's "post", or their "comment".
    pub kind: Kind,
    /// LinkedIn's id of it: for a post, its activity id, "7515743575968473088" in
    /// urn:li:activity:7515743575968473088; for a comment, its comment id,
    /// "7516091798717480963" in urn:li:comment:(activity:7515389700782817280,7516091798717480963).
    pub linkedin_id: String,
    /// What the user made, as in record_engagement.
    pub made: ByHand,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ViewersArgs {
    /// The viewers LinkedIn's "Who's viewed your profile" page shows, each with their profile,
    /// headline and about when, in the page's order.
    pub viewers: Vec<Viewer>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProfilesArgs {
    /// LinkedIn profiles, in any form: "https://www.linkedin.com/in/jane-doe/".
    pub profiles: Vec<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProfileViewsArgs {
    /// How many days back to look; 90 when left out, as far as LinkedIn shows views.
    pub days: Option<u32>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ShownRepliesArgs {
    /// The replies others wrote that a post's page shows, each with its URN and its whole text.
    pub replies: Vec<ShownReply>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CommentUrnsArgs {
    /// The user's comments, by their URNs on LinkedIn, e.g.
    /// "urn:li:comment:(ugcPost:7516386688269733891,7516610787713548288)".
    pub comment_urns: Vec<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProposalArgs {
    /// The proposal's id, from list_proposals.
    pub proposal_id: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct LeadArgs {
    /// The lead's id, from list_leads.
    pub lead_id: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct LeadActivitiesArgs {
    /// The lead's id, from list_leads.
    pub lead_id: String,
    /// Where the page starts: the `next` of the previous page. The first page when left out.
    pub cursor: Option<String>,
    /// How many to return, at most 100. 50 when left out.
    pub limit: Option<u32>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct LeadNoteArgs {
    /// The lead's id, from list_leads.
    pub lead_id: String,
    /// One thing to remember about engaging with this lead, in the user's words: "Keep it
    /// short", "Reply in Egyptian Arabic", "Never joke about her company".
    pub text: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NoteArgs {
    /// The note's id, from get_lead_notes.
    pub note_id: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NoteTextArgs {
    /// The note's id, from get_lead_notes.
    pub note_id: String,
    /// Its new text: one thing to remember about engaging with the lead.
    pub text: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ReviseArgs {
    /// The proposal's id, from list_proposals or get_activity_proposal.
    pub proposal_id: String,
    /// The three new choices and your pick.
    #[serde(flatten)]
    pub revision: Revision,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SuggestArgs {
    /// The proposal's id, from list_proposals or get_activity_proposal.
    pub proposal_id: String,
    /// What to suggest doing with the post: always a reaction, then `none` more, a `repost` or a
    /// `comment`, with a reason in a line for the user, e.g.
    /// `{ "reaction": "like", "action": "none", "reason": "A job post: a like is enough." }`.
    pub suggestion: Suggestion,
}

// Tool results. Each is an object, as MCP's structured results must be.

/// A proposal's transcript, read for people (src/transcript.rs).
#[derive(Debug, Serialize, JsonSchema)]
pub struct TranscriptResult {
    pub transcript: crate::transcript::Transcript,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Found {
    /// Null when the profile is not on the list.
    pub lead: Option<Lead>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct OrgArgs {
    /// The org's id, from get_account's `orgs`.
    pub org_id: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PictureArgs {
    /// The image's full path on this computer: "/Users/jane/Pictures/me.jpg".
    pub path: String,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct AccountView {
    pub account: Standing,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct MemberList {
    pub members: Vec<Member>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Removed {
    /// False when nothing matched: no lead on the list, or no profile on the blocklist.
    pub removed: bool,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct BlocklistView {
    pub blocked: Vec<Blocked>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BlockArgs {
    /// LinkedIn profile URLs, in any form: "linkedin.com/in/jane-doe".
    pub profiles: Vec<String>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct RemovedCount {
    /// How many leads were removed; names matching no lead on the list count for nothing.
    pub removed: usize,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct ArchivedCount {
    /// How many leads were archived; one archived already, or matching no lead on the list,
    /// counts for nothing.
    pub archived: usize,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct UnarchivedCount {
    /// How many leads came back on the list; one not archived counts for nothing.
    pub unarchived: usize,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct AssignedCount {
    /// How many leads changed hands; one the member owned already, or matching no lead on the
    /// list, counts for nothing.
    pub assigned: usize,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Item {
    /// Everything the Apify actor returned for the activity: engagement counts, images, the
    /// author's headline, the post it was on.
    pub item: serde_json::Value,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct LinkedinConnections {
    pub connections: Vec<Linkedin>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Done {
    pub message: String,
}

/// The activities record_by_hand_on_activity or record_response changed, as the review shows
/// them.
#[derive(Debug, Serialize, JsonSchema)]
pub struct Recorded {
    pub activities: Vec<ActivityCard>,
}

/// What was done on an activity, as list_engagements returns it.
#[derive(Debug, Serialize, JsonSchema)]
pub struct Engagements {
    pub engagements: Vec<Engagement>,
}

/// What people did in answer to the user's comments on an activity, as list_responses returns
/// it.
#[derive(Debug, Serialize, JsonSchema)]
pub struct Responses {
    pub responses: Vec<Response>,
}

/// Leads who viewed the user's profile, each with their views, as record_profile_views,
/// profile_viewers and list_profile_views return them.
#[derive(Debug, Serialize, JsonSchema)]
pub struct Viewers {
    pub leads: Vec<LeadViews>,
}

/// The org's channels, as list_channels returns them.
#[derive(Debug, Serialize, JsonSchema)]
pub struct Channels {
    pub channels: Vec<Channel>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ChannelOwnerArgs {
    /// The channel, by its `platformId` from list_channels: "linkedin-Tz9W5i6ZYG".
    pub channel: String,
    /// Whose it is: `{ "kind": "org" }` (the org's own page), `{ "kind": "member", "memberId":
    /// "…" }` (a member's own account, a user id from list_org_members), or null for nobody's.
    pub owner: Option<Owner>,
}

/// Activities as the review shows them: those waiting for the user's review, as review returns
/// them, or those the user's comments are on, as activities_for_comments does.
#[derive(Debug, Serialize, JsonSchema)]
pub struct Review {
    pub activities: Vec<ActivityCard>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Notes {
    pub notes: Vec<Note>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Tags {
    pub tags: Vec<Tag>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Changed {
    /// False when nothing matched: the proposal was not in a state that allows it, or the id
    /// is unknown.
    pub changed: bool,
}

/// Whether a newer release is out (src/updates.rs), in an object, as MCP structured results are.
#[derive(Debug, Serialize, JsonSchema)]
pub struct UpdateCheck {
    pub update: Update,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct LogsArgs {
    /// How many entries, the newest first, 1 to 100; 30 when not given.
    #[serde(default)]
    pub limit: Option<usize>,
    /// The least level read: "warn" for warnings and errors only, "error" for errors only;
    /// "info", everything, when not given.
    #[serde(default)]
    pub level: Option<logs::Level>,
}

/// The log's latest entries, the newest first (src/logs.rs), in an object, as MCP structured
/// results are.
#[derive(Debug, Serialize, JsonSchema)]
pub struct Logged {
    pub entries: Vec<logs::Entry>,
}

/// How many entries get_logs reads when Claude asks for none.
const LOGS_PAGE: usize = 30;

// The chat tools' arguments and results, for the extension's panel only (see [`EXTENSION`]).

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ChatArgs {
    /// The chat's id, from list_chats or start_chat.
    pub chat_id: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ChatChangesArgs {
    /// The chat's id, from list_chats or start_chat.
    pub chat_id: String,
    /// What was read of it already: the last message's id, and the tool calls still running.
    #[serde(default)]
    pub since: ChatSince,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SendArgs {
    pub chat_id: String,
    /// What the user wrote.
    pub text: String,
    /// The proposal the message carries, when the user asked to revise it; the agent is given
    /// all of it.
    pub proposal_id: Option<String>,
    /// The ideas and publications the message references (`@[Why we hire slowly](idea:i1)` in
    /// its text), at most 10, each kept with it as it stands now; the agent is given all of
    /// them. None when left out.
    #[serde(default)]
    pub attachments: Vec<AttachmentRef>,
    /// The page open in Chrome as the user wrote, for the agent to read with the page tools.
    pub page: Option<Page>,
    /// The images the user sent with it, at most 10, each at most 700 KB; none when left out.
    #[serde(default)]
    pub images: Vec<Sent>,
    /// The files the user sent with it, in the order its text names them (`@[Q3 deck.pdf]
    /// (file:0)`), at most 10, each at most 10 MB; none when left out.
    #[serde(default)]
    pub files: Vec<FileToSend>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct MessageImageArgs {
    /// The image's id, from its message's `images`.
    pub image_id: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct MessageFileArgs {
    /// The chat the message is in.
    pub chat_id: String,
    /// The file's id, from its message's `files`.
    pub file_id: String,
}

/// Which page of a list paged by cursor to return.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CursorArgs {
    /// Where the page starts: the `next` of the previous page. The first page when left out.
    pub cursor: Option<String>,
    /// How many to return, at most 100. 50 when left out.
    pub limit: Option<u32>,
}

/// Which page of the archived leads to return, and which of them.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ArchivedLeadsArgs {
    /// Keeps the leads holding every word in their name, headline, location or profile URL,
    /// whatever the case: "recruiter cairo". Every archived lead when left out.
    pub search: Option<String>,
    /// Where the page starts: the `next` of the previous page. The first page when left out.
    pub cursor: Option<String>,
    /// How many to return, at most 100. 50 when left out.
    pub limit: Option<u32>,
}

impl CursorArgs {
    fn limit(&self) -> u32 {
        page_size(self.limit)
    }
}

// The page size asked for, within 1 to 100; 50 when left out. 0 → 1, 500 → 100.
fn page_size(limit: Option<u32>) -> u32 {
    limit.unwrap_or(50).clamp(1, MAX_PAGE)
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PageArgs {
    /// The page's id, from the message it came with.
    pub page_id: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PagePartArgs {
    /// The page's id, from the message it came with.
    pub page_id: String,
    /// The first one to show, counted from 1; 1 when left out. Read on from the last answer's
    /// `to + 1`.
    pub from: Option<usize>,
    /// How many to show: lines of text at most 500, 150 when left out; links at most 500, 100
    /// when left out. Fewer come when they would make the answer too long.
    pub limit: Option<usize>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PageHtmlArgs {
    /// The page's id, from the message it came with.
    pub page_id: String,
    /// Where to start, in bytes: a position grep_page gave ("@48120"), or the last answer's
    /// `to`; 0 for the start.
    pub from: usize,
    /// How many bytes to show, at most 20,000; 4,000 when left out.
    pub length: Option<usize>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct GrepPageArgs {
    /// The page's id, from the message it came with.
    pub page_id: String,
    /// A regular expression, Rust's syntax (like JavaScript's, without lookaround):
    /// "founder|ceo", "linkedin\\.com/in/[^\"?/]+".
    pub pattern: String,
    /// What to search: "text" (what the page shows, line by line), "links" (each link's text
    /// and address) or "html" (all of it, attributes and the data in its scripts included).
    /// "text" when left out.
    pub within: Option<Within>,
    /// Whether "Acme" misses "ACME"; false when left out.
    pub case_sensitive: Option<bool>,
    /// Around each match: in text, lines before and after, at most 10, 2 when left out; in
    /// HTML, bytes, at most 1,000, 150 when left out.
    pub context: Option<usize>,
    /// How many matches to show, at most 100; 20 when left out.
    pub limit: Option<usize>,
}

/// The chats with the Xsocial agent, the latest written in first.
#[derive(Debug, Serialize, JsonSchema)]
pub struct Chats {
    pub chats: Vec<Chat>,
}

/// One chat with its messages; null for an unknown id (deleted, perhaps from the window).
#[derive(Debug, Serialize, JsonSchema)]
pub struct Opened {
    pub chat: Option<ChatView>,
}

/// What changed in a chat since it was last read; null for an unknown id.
#[derive(Debug, Serialize, JsonSchema)]
pub struct ChangesOfChat {
    pub changes: Option<ChatChanges>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Deleted {
    /// False for an unknown id.
    pub deleted: bool,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SearchReferencesArgs {
    /// The words to find, as typed after "@"; empty for the first of each.
    pub query: String,
    /// Only this kind, a page of 10 of it ("@leads jane": `lead`); omitted or null for every kind.
    #[serde(default)]
    pub kind: Option<AttachmentKind>,
    /// With `kind`, where the page starts: the `next` of the page before; omitted for the first.
    #[serde(default)]
    pub from: Option<String>,
}

fn done(message: &str) -> Json<Done> {
    Json(Done {
        message: message.to_string(),
    })
}

#[tool_router]
impl Server {
    pub fn new(state: Arc<AppState>) -> Self {
        Self {
            state,
            // `+` joins two tables of tools into one holding the tools of both. Claude gets no
            // chat tools: the agent is Claude itself, which must never start a chat that runs
            // Claude again.
            tool_router: Self::tool_router()
                + Self::content_router()
                + Self::assets_router()
                + Self::refs_router()
                + Self::publications_router()
                + Self::strategy_router()
                + Self::skills_router()
                + Self::github_router()
                + Self::issues_router()
                + Self::projects_router()
                + Self::pulls_router()
                + Self::annotations_router()
                + Self::companies_router()
                + Self::tagging_router()
                + Self::publora_router()
                + Self::visits_router()
                + Self::stages_router()
                + Self::page_router(),
            extension_router: Self::tool_router()
                + Self::content_router()
                + Self::assets_router()
                + Self::refs_router()
                + Self::publications_router()
                + Self::strategy_router()
                + Self::skills_router()
                + Self::github_router()
                + Self::issues_router()
                + Self::projects_router()
                + Self::pulls_router()
                + Self::annotations_router()
                + Self::companies_router()
                + Self::tagging_router()
                + Self::publora_router()
                + Self::visits_router()
                + Self::stages_router()
                + Self::page_router()
                + Self::chat_router(),
        }
    }

    #[tool(
        description = "Where the monitor stands: the run in progress, the latest runs, when the next scheduled run starts, the schedule, how many leads are monitored, whether an Apify token is saved (shown with its middle hidden) and whether the app starts at login; how many activities wait for review (`toReview`: its `total`, and `byImportance`: `high`, `medium` with those not ranked, `low`). `pace` is how LinkedIn's limits pace the user's account: after LinkedIn limits it (a 429 through Publora), nothing goes out until `pausedUntil` (null when not paused), the gaps between two parts stretch (`minGapMinutes` to `maxGapMinutes`, 10 to 20 before any limit), at most `mostADay` go out in 24 hours (null before any), and the queue is re-timed to match; clean sends ease it back on their own. Use it to say why the queue moved or nothing went out. Also the app's version, and `update`: whether a newer version is out to install (see check_for_update). `visits` is how many LinkedIn profiles the user's account viewed in the last day, week and month, from Xsocial and from their own browsing, against the limits of their LinkedIn plan, with each period's level (`calm`, `near` from 80%, `over` from 100%): LinkedIn warns accounts that view too many profiles, so before suggesting the user open more profiles, check it, and when it is `near` or `over`, say so and suggest fewer."
    )]
    async fn get_status(&self) -> Result<Json<Status>, String> {
        self.state.read_status(20).await.map(Json).map_err(message)
    }

    #[tool(
        description = "Who is signed in to Xsocial's server on this device, as `account.state`: `signed-out` (every other tool is refused until the user signs in, in the window); `signed-in`, with the `user` (`id`, `email`, `name`: what the org sees them by, and `pictureAt`: when their picture was set, null when their initials show), their `orgs` (each `id`, `name` and their `role` in it: admin or member) and `org`, the id of the one this device works in (null until they create or join one); or `unreachable`, with the `reason`: signed in, but the server could not be asked who as (offline), and the app works on. Signing in, creating an account, inviting and joining are done in the window, never here. For now the app's data stays on this machine; the org only says who it will belong to."
    )]
    async fn get_account(&self) -> Result<Json<AccountView>, String> {
        let account = self.state.account().await.map_err(message)?;
        Ok(Json(AccountView { account }))
    }

    #[tool(
        description = "The members of one of the user's orgs (by its id from get_account's `orgs`), in the order they joined: each `userId`, `email`, `name` (what the org sees them by: call them by it), `pictureAt` (when their picture was set; null when their initials show), `role` (admin or member) and when they joined (`createdAt`)."
    )]
    async fn list_org_members(
        &self,
        Parameters(args): Parameters<OrgArgs>,
    ) -> Result<Json<MemberList>, String> {
        let members = self
            .state
            .org_members(&args.org_id)
            .await
            .map_err(message)?;
        Ok(Json(MemberList { members }))
    }

    #[tool(
        description = "Changes the signed-in user's details, each one left out kept: `name`, what their org sees them by (trimmed, 1 to 100 characters). Only when the user asks. Answers the account as get_account's `user` shows it."
    )]
    async fn update_account(
        &self,
        Parameters(change): Parameters<AccountChange>,
    ) -> Result<Json<User>, String> {
        self.state
            .update_account(&change)
            .await
            .map(Json)
            .map_err(message)
    }

    #[tool(
        description = "Sets the signed-in user's picture, shown on their disc wherever their org sees them, to the image at `path` on this computer (a PNG, JPEG, GIF or WebP, up to 25 MB): its centre is cropped to a square and shrunk to 512 px. Only when the user asks, with a file they chose. Answers the account, its `pictureAt` now."
    )]
    async fn set_picture(
        &self,
        Parameters(args): Parameters<PictureArgs>,
    ) -> Result<Json<User>, String> {
        self.state
            .set_picture_file(Path::new(&args.path))
            .await
            .map(Json)
            .map_err(message)
    }

    #[tool(
        description = "Every run, the latest first: each with how it started (scheduled or manual), its status, when it started and finished, and how many leads it set out to check; get_run tells one in detail. A page at a time: pass a page's `next` as `cursor` for the next one; `next` is null after the last."
    )]
    async fn list_runs(
        &self,
        Parameters(args): Parameters<CursorArgs>,
    ) -> Result<Json<RunPage>, String> {
        self.state
            .runs(args.cursor.as_deref(), args.limit())
            .await
            .map(|page| Json(fitted(page)))
            .map_err(message)
    }

    #[tool(
        description = "A page of the leads being monitored, oldest first (or with `order: \"run\"` in the order a run checks them), at most 100 (50 unless `limit` says), with `total` matching and the `next` page's cursor (null after the last). Every filter is optional and those given must all hold: `profiles` keeps only those LinkedIn profiles (in any form); `search` keeps leads whose name, headline, location or profile URL holds every word, whatever the case (\"recruiter cairo\"); `regex` keeps leads with any of those fields matching a regular expression, case-sensitive unless it starts with (?i) (\"(?i)^ahmed\"); each list filter keeps the leads matching any of its values, and every lead when empty or left out: `tiers` keeps those tiers (fresh: never checked; active: posted in the last 14 days; quiet: 15 to 60; dormant: longer or never); `importance` keeps those bands within their tier by the last 60 days' posts (high, medium, other); `owners` keeps the leads those members own (are assigned), by their user ids from list_org_members; `leadTags` keeps the leads tagged with those lead tags, and `companyTags` those working at a company tagged with those company tags, each by its id from list_subject_tags; `stages` keeps the leads in those stages (new, warming, warm, invited, connected, messaged, converted, cold, abandoned; each lead carries its `stage`, null until first decided): `[\"warm\"]` for the leads to recommend connecting with, `[\"connected\"]` for those to recommend the first message to, then act on them at once with set_lead_marks. To go through every lead, ask again with `cursor` set to `next` until it is null. count_leads tells how many are in each tier and band."
    )]
    async fn list_leads(
        &self,
        Parameters(query): Parameters<search::Query>,
    ) -> Result<Json<search::Page>, String> {
        self.state
            .list_leads(&query)
            .await
            .map(Json)
            .map_err(message)
    }

    #[tool(
        description = "One lead's profile (by its id from list_leads). `standing`: its `tier` and importance `band`, its `place` of `of` in the order the next run checks leads, `checkedAt` and `postedAt` (null off the list). `summary`: its `posts` and `comments` collected; the activities the user `engaged` with and how (`yourComments`, `yourReactions` still standing, `yourReposts`); the lead's own `likes` and `replies` to the user's comments, and how many of those comments it `answered`. `calendar`: its posts and comments by local `days` from `first` (a Sunday, a year back) to `today`, days with none left out. `importance`: its posts and comments by importance (`high`, `medium`, `low`, `unjudged`). `paths`: the way its posts and comments went, each with how many `activities` went it: their `level` of importance, what the user did (`you`: `commented`; else `reacted`, a like still standing or a repost; else `nothing`) and, once the user commented, whether the lead liked or replied to it (`they`: `answered` or `unanswered`; null otherwise).`cost`: what Apify charged for checking it (`usd` over `checks`). Its activities themselves: list_lead_activities."
    )]
    async fn get_lead_profile(
        &self,
        Parameters(args): Parameters<LeadArgs>,
    ) -> Result<Json<Profile>, String> {
        self.state
            .lead_profile(&args.lead_id)
            .await
            .map(Json)
            .map_err(message)
    }

    #[tool(
        description = "One lead's activities (by its id from list_leads), the latest done first, each with its proposal, schedules, the user's engagements and the responses to them, as review shows them. A page at a time: pass a page's `next` as `cursor` for the next one; `next` is null after the last."
    )]
    async fn list_lead_activities(
        &self,
        Parameters(args): Parameters<LeadActivitiesArgs>,
    ) -> Result<Json<CardPage>, String> {
        let limit = args.limit.unwrap_or(50).clamp(1, MAX_PAGE);
        self.state
            .lead_activities(&args.lead_id, args.cursor.as_deref(), limit)
            .await
            .map(|page| Json(fitted(page)))
            .map_err(message)
    }

    #[tool(
        description = "How many leads match the filters of list_leads (`profiles`, `search`, `regex`, `owners`, `leadTags`, `companyTags`, `stages`; its `tiers`, `importance`, `order`, `cursor` and `limit` are ignored) in each tier, in the order runs check them: `fresh` (never checked), `active` (posted in the last 14 days) and `quiet` (15 to 60), each split by the importance of its last 60 days' posts (`high`: one of high importance; `medium`: one of medium, none high; `other`), and `dormant` (longer ago, or never); `all` is every tier together."
    )]
    async fn count_leads(
        &self,
        Parameters(query): Parameters<search::Query>,
    ) -> Result<Json<search::Counts>, String> {
        self.state
            .count_leads(&query)
            .await
            .map(Json)
            .map_err(message)
    }

    #[tool(
        description = "Whether a LinkedIn profile is on the list of leads: its lead when it is, null when it is not (never added, or removed)."
    )]
    async fn find_lead(
        &self,
        Parameters(args): Parameters<FindLeadArgs>,
    ) -> Result<Json<Found>, String> {
        let lead = self.state.find_lead(&args.profile).await.map_err(message)?;
        Ok(Json(Found { lead }))
    }

    #[tool(
        description = "Adds LinkedIn profiles to monitor, with what is already known about them if anything (`details`: name, headline, location, picture), so it shows before the first run. Returns the leads added (or already on the list), the entries that were not LinkedIn profiles, and `blocked`: the profiles not added for being on the user's blocklist (list_blocklist); tell the user about those. Fails when every profile given is blocked. Collection starts at the next run."
    )]
    async fn add_leads(
        &self,
        Parameters(args): Parameters<AddLeadsArgs>,
    ) -> Result<Json<Added>, String> {
        let added = self
            .state
            .add_seen_leads(&args.profiles.join("\n"), args.details)
            .await
            .map_err(message)?;
        match added.refusal() {
            Some(refusal) => Err(refusal),
            None => Ok(Json(added)),
        }
    }

    #[tool(
        description = "The user's blocklist: the LinkedIn profiles they never want as leads, which add_leads refuses, the latest blocked first."
    )]
    async fn list_blocklist(&self) -> Result<Json<BlocklistView>, String> {
        let blocked = self.state.blocklist().await.map_err(message)?;
        Ok(Json(BlocklistView { blocked }))
    }

    #[tool(
        description = "Puts LinkedIn profiles on the blocklist, so they cannot be added as leads, from the app, Claude or the Chrome extension, until unblocked. One that is a lead now is taken off the leads (its collected activity is kept); `removedLeads` says how many. Returns the profiles blocked and the entries that were not LinkedIn profiles. Only when the user asks."
    )]
    async fn block_profiles(
        &self,
        Parameters(args): Parameters<BlockArgs>,
    ) -> Result<Json<BlockedAdded>, String> {
        self.state
            .block_profiles(&args.profiles.join("\n"))
            .await
            .map(Json)
            .map_err(message)
    }

    #[tool(
        description = "Takes a LinkedIn profile off the blocklist, so it can be added as a lead again; it is not added by this. Only when the user asks."
    )]
    async fn unblock_profile(
        &self,
        Parameters(args): Parameters<FindLeadArgs>,
    ) -> Result<Json<Removed>, String> {
        let removed = self
            .state
            .unblock_profile(&args.profile)
            .await
            .map_err(message)?;
        Ok(Json(Removed { removed }))
    }

    #[tool(
        description = "Stops monitoring a lead, by id or profile URL. Their collected activity is kept, so adding them back restores it."
    )]
    async fn remove_lead(
        &self,
        Parameters(args): Parameters<RemoveLeadArgs>,
    ) -> Result<Json<Removed>, String> {
        let removed = self.state.remove_lead(&args.lead).await.map_err(message)?;
        Ok(Json(Removed { removed }))
    }

    #[tool(
        description = "Stops monitoring several leads at once, each by id or profile URL. Their collected activity is kept. Returns how many were removed."
    )]
    async fn remove_leads(
        &self,
        Parameters(args): Parameters<RemoveLeadsArgs>,
    ) -> Result<Json<RemovedCount>, String> {
        let removed = self
            .state
            .remove_leads(&args.leads)
            .await
            .map_err(message)?;
        Ok(Json(RemovedCount { removed }))
    }

    #[tool(
        description = "Archives leads, each by id or profile URL: off the list, left out of every run (nothing spent on them) and their activities out of the review, until unarchived (unarchive_leads); listed by list_archived_leads. Adding one again leaves it archived; remove_leads deletes one. A member archives only their own leads, an admin anyone's. Returns how many were on the list. Only when the user asks."
    )]
    async fn archive_leads(
        &self,
        Parameters(args): Parameters<RemoveLeadsArgs>,
    ) -> Result<Json<ArchivedCount>, String> {
        let archived = self
            .state
            .archive_leads(&args.leads)
            .await
            .map_err(message)?;
        Ok(Json(ArchivedCount { archived }))
    }

    #[tool(
        description = "Puts archived leads (by id from list_archived_leads, or profile URL) back on the list: in the next run, their activities back in the review. Returns how many were archived. Only when the user asks."
    )]
    async fn unarchive_leads(
        &self,
        Parameters(args): Parameters<RemoveLeadsArgs>,
    ) -> Result<Json<UnarchivedCount>, String> {
        let unarchived = self
            .state
            .unarchive_leads(&args.leads)
            .await
            .map_err(message)?;
        Ok(Json(UnarchivedCount { unarchived }))
    }

    #[tool(
        description = "Lists the archived leads (archive_leads), oldest added first, those holding every word of `search` when given; list_leads lists only those on the list. A page at a time: pass a page's `next` as `cursor` for the next one, with the same `search`; `next` is null after the last, and `total` counts every page."
    )]
    async fn list_archived_leads(
        &self,
        Parameters(args): Parameters<ArchivedLeadsArgs>,
    ) -> Result<Json<search::Page>, String> {
        self.state
            .archived_leads(
                args.search.as_deref(),
                args.cursor.as_deref(),
                page_size(args.limit),
            )
            .await
            .map(Json)
            .map_err(message)
    }

    #[tool(
        description = "Gives leads, each by id or profile URL, to a member of the org (`owner`, a user id from list_org_members), for the org's admins only. A lead's owner is whose review its activities go to and whose desktop writes its proposals, in their voice. Returns how many changed hands. Only when the user asks."
    )]
    async fn assign_leads(
        &self,
        Parameters(args): Parameters<AssignLeadsArgs>,
    ) -> Result<Json<AssignedCount>, String> {
        let assigned = self
            .state
            .assign_leads(&args.leads, &args.owner)
            .await
            .map_err(message)?;
        Ok(Json(AssignedCount { assigned }))
    }

    #[tool(
        description = "The activity feed: what the leads posted and commented, newest finds first, each shown once. Filter by kind, lead or importance (high, medium or low; one not ranked counts as medium); page with `cursor` set to the previous page's `next` (null after the last page), with the same filters. createdAt is when the app found it. count_activity tells how many there are at each importance."
    )]
    async fn get_activity(
        &self,
        Parameters(args): Parameters<ActivityArgs>,
    ) -> Result<Json<FeedPage>, String> {
        let query = FeedQuery {
            kind: args.kind,
            lead_ids: args.lead_ids.unwrap_or_default(),
            importance: args.importance,
            from: args.cursor,
        };
        self.state
            .feed(&query, page_size(args.limit))
            .await
            .map(|page| Json(fitted(page)))
            .map_err(message)
    }

    #[tool(
        description = "How many activities the feed (get_activity) holds at each importance, for a kind and some leads (every kind and lead when left out): `high`, `medium` (with those not ranked) and `low`, as the Activity screen's sub-tabs count them. For those waiting for review, get_status's `toReview.byImportance`."
    )]
    async fn count_activity(
        &self,
        Parameters(args): Parameters<CountActivityArgs>,
    ) -> Result<Json<ImportanceCounts>, String> {
        let lead_ids = args.lead_ids.unwrap_or_default();
        self.state
            .count_feed(args.kind, &lead_ids)
            .await
            .map(Json)
            .map_err(message)
    }

    #[tool(
        description = "Everything collected for one activity: the full item the Apify actor returned, with what the feed leaves out (engagement counts, images, the author's headline)."
    )]
    async fn get_activity_item(
        &self,
        Parameters(args): Parameters<ActivityItemArgs>,
    ) -> Result<Json<Item>, String> {
        match self
            .state
            .activity_raw(&args.activity_id)
            .await
            .map_err(message)?
        {
            Some(item) => Ok(Json(Item { item })),
            None => Err(format!("no activity with id {}", args.activity_id)),
        }
    }

    #[tool(
        description = "Shows you what one activity's post shows besides its text, as images to look at: its photos, a video's cover, a document's first pages, then the picture of the card it links to (an article's preview, a job's logo), at most 10, after a line listing them. For a comment, the post it was on; for a repost, the original. An activity's `media` (in get_activity, list_proposals, get_proposal) says whether it has any. Look at them whenever what a post shows matters: judging it, or revising or suggesting a proposal for it."
    )]
    async fn view_activity_media(
        &self,
        Parameters(args): Parameters<ActivityItemArgs>,
    ) -> Result<CallToolResult, String> {
        let Some((media, pictures)) = self
            .state
            .activity_pictures(&args.activity_id, MAX_IMAGES)
            .await
            .map_err(message)?
        else {
            return Err(format!("no activity with id {}", args.activity_id));
        };
        let listed = serde_json::to_string(&Viewed {
            attached: pictures.len(),
            media,
        })
        .map_err(|error| error.to_string())?;
        let images = pictures
            .into_iter()
            .map(|picture| ContentBlock::image(picture.data, picture.media_type));
        Ok(CallToolResult::success(
            std::iter::once(ContentBlock::text(listed))
                .chain(images)
                .collect(),
        ))
    }

    #[tool(
        description = "One run in detail: its status; its `report`: the leads it `planned` to check and `checked` before its budget ran out (`notReached`), by tier in the order it checks them (`tiers`: fresh, active, quiet, dormant, each planned and checked), what it `found`, `added` new and cost (`costUsd`), and the leads with something new (`news`); and how many `checks` it made, each listed by list_run_checks. A tier planned but not fully checked means the run budget is too low for it; see get_coverage and suggest set_run_budget."
    )]
    async fn get_run(
        &self,
        Parameters(args): Parameters<RunArgs>,
    ) -> Result<Json<RunDetails>, String> {
        match self
            .state
            .run_details(&args.run_id)
            .await
            .map_err(message)?
        {
            Some(details) => Ok(Json(details)),
            None => Err(format!("no run with id {}", args.run_id)),
        }
    }

    #[tool(
        description = "A run's checks (by its id from get_status), in the order they started: per lead and source (posts, comments), its tier, what the Apify actor found, how much of it was new and what it cost, or why it failed. A page at a time: pass a page's `next` as `cursor` for the next one; `next` is null after the last."
    )]
    async fn list_run_checks(
        &self,
        Parameters(args): Parameters<RunChecksArgs>,
    ) -> Result<Json<CheckPage>, String> {
        let limit = args.limit.unwrap_or(50).clamp(1, MAX_PAGE);
        self.state
            .run_checks(&args.run_id, args.cursor.as_deref(), limit)
            .await
            .map(|page| Json(fitted(page)))
            .map_err(message)
    }

    #[tool(
        description = "Starts a run now, outside the schedule, and returns at once; follow it with get_status. Billed to the user's Apify account, so only when the user asks. Fails when no Apify token is saved, no lead is monitored, or a run is already going."
    )]
    async fn run_now(&self) -> Result<Json<Done>, String> {
        self.state.run_now().await.map_err(message)?;
        Ok(done("The run started. get_status shows its progress."))
    }

    #[tool(
        description = "Ends a run now, wherever it runs, and returns it as it ended: for one stuck `running` (get_status: its `heardAt` minutes ago, its computer asleep or quit), which keeps the org from starting another. Its checks so far stay; those under way fail. Only when the user asks. Refused for another member's run unless the user is an admin, or for one ended already."
    )]
    async fn end_run(&self, Parameters(args): Parameters<RunArgs>) -> Result<Json<Run>, String> {
        self.state
            .end_run(&args.run_id)
            .await
            .map(Json)
            .map_err(message)
    }

    #[tool(
        description = "Checks now whether a newer version of Xsocial has been released, and downloads it if so (the app also checks at launch and every hour, and installs a downloaded version on its own at the first quiet moment; get_status shows where it stands as `update`). `state` is `downloading` or `ready` with the new `version`, `installing`, `current` when this is the latest, `unknown` when the check failed, or `off` in a development copy, which never updates."
    )]
    async fn check_for_update(&self) -> Result<Json<UpdateCheck>, String> {
        let update = self.state.check_for_update().await.map_err(message)?;
        Ok(Json(UpdateCheck { update }))
    }

    #[tool(
        description = "What the app did on this computer lately, the newest first: the app's log of the last week. Every call to Xsocial's server, answered (`api-answered`: path, status, size, how long) or not (`api-failed`: why); its live connection to the org's changes (`changes-connected`, `changes-ended`, `changes-failed`) and each change it heard (`changed`, the topics); the app's starts, sign-ins, org switches, runs (`run-started`, `run-ended`), MCP tool calls (`mcp-called`) and updates. Ask `level: \"warn\"` for the failures alone, which the answered calls otherwise crowd out. Read it when the user reports errors or slowness, to say what failed, how often and why, how slow the calls were and how many there were, and whether it looks like their connection (cut-short answers, timeouts, a server out of reach) or the app. The user exports the whole log from Settings › App to share it."
    )]
    async fn get_logs(
        &self,
        Parameters(args): Parameters<LogsArgs>,
    ) -> Result<Json<Logged>, String> {
        let at_least = args.level.unwrap_or(logs::Level::Info);
        let entries = self
            .state
            .logs(args.limit.unwrap_or(LOGS_PAGE), at_least)
            .map_err(message)?;
        Ok(Json(Logged { entries }))
    }

    #[tool(
        description = "Installs the newer version of Xsocial now, instead of at the next quiet moment, and restarts the app into it, which ends this MCP session; reconnect after a few seconds. Only when the user asks. Fails when nothing newer is out, or in a development copy."
    )]
    async fn install_update(&self) -> Result<Json<Done>, String> {
        self.state.install_update().await.map_err(message)?;
        Ok(done(
            "Installed; Xsocial is restarting into the new version.",
        ))
    }

    #[tool(
        description = "Saves the Apify API token the runs use, replacing any saved one; an empty token removes it. The token can be set but never read back."
    )]
    async fn set_apify_token(
        &self,
        Parameters(args): Parameters<TokenArgs>,
    ) -> Result<Json<Done>, String> {
        self.state
            .set_apify_token(&args.token)
            .await
            .map_err(message)?;
        Ok(done("Saved."))
    }

    #[tool(
        description = "Saves the Publora API key schedules are sent with, replacing any saved one; an empty key removes it. Clears the chosen LinkedIn connection, to choose again with set_publora_platform. The key can be set but never read back."
    )]
    async fn set_publora_key(
        &self,
        Parameters(args): Parameters<PubloraKeyArgs>,
    ) -> Result<Json<Done>, String> {
        self.state
            .set_publora_key(&args.key)
            .await
            .map_err(message)?;
        Ok(done(
            "Saved. Choose the LinkedIn account to comment as with set_publora_platform.",
        ))
    }

    #[tool(
        description = "Lists the LinkedIn accounts connected to the user's Publora account, to choose which one comments. Needs the Publora key saved."
    )]
    async fn list_publora_connections(&self) -> Result<Json<LinkedinConnections>, String> {
        let connections = self.state.publora_connections().await.map_err(message)?;
        Ok(Json(LinkedinConnections { connections }))
    }

    #[tool(
        description = "Chooses the user's identity, the LinkedIn account their schedules are sent as, by its platformId from list_publora_accounts (filter.platform \"linkedin\"): one nobody owns, or theirs already, through any of the org's keys. Choosing it makes it theirs; one the org or another member owns is refused. Only when the user chooses it."
    )]
    async fn set_publora_platform(
        &self,
        Parameters(args): Parameters<PlatformArgs>,
    ) -> Result<Json<Done>, String> {
        self.state
            .set_publora_platform(&args.platform_id)
            .await
            .map_err(message)?;
        Ok(done(
            "Saved. Queued comments are published as this account from now on.",
        ))
    }

    #[tool(
        description = "Everything the app's AI engine knows about the user, whose LinkedIn account it writes for: their instructions, followed in everything written for them; their folders, which it only ever reads; the files they uploaded; and the links they gave, each saved once."
    )]
    async fn get_knowledge(&self) -> Result<Json<knowledge::View>, String> {
        self.state.knowledge().await.map(Json).map_err(message)
    }

    #[tool(
        description = "Replaces the user's instructions, followed in everything the app writes for them; an empty text removes them. Read the current ones with get_knowledge first, and change only what the user asked."
    )]
    async fn set_instructions(
        &self,
        Parameters(args): Parameters<InstructionsArgs>,
    ) -> Result<Json<Done>, String> {
        self.state
            .set_instructions(&args.text)
            .await
            .map_err(message)?;
        Ok(done("Saved."))
    }

    #[tool(
        description = "What the user said each level of importance means: high, medium and low, each null when they did not describe it. The app's AI engine ranks every post and comment by them with its proposal; one that fits neither high nor low is medium."
    )]
    async fn get_importance_levels(&self) -> Result<Json<ImportanceLevels>, String> {
        self.state
            .importance_levels()
            .await
            .map(Json)
            .map_err(message)
    }

    #[tool(
        description = "Replaces what each level of importance means, all three at once; a null or empty level clears it. Followed from the next proposal on. Read the current ones with get_importance_levels first, and change only what the user asked."
    )]
    async fn set_importance_levels(
        &self,
        Parameters(levels): Parameters<ImportanceLevels>,
    ) -> Result<Json<Done>, String> {
        self.state
            .set_importance_levels(&levels)
            .await
            .map_err(message)?;
        Ok(done("Saved."))
    }

    #[tool(
        description = "The tags the user defined, in the order they added them, each with what it means. The app's AI engine attaches to every post and comment, with its proposal, the tags whose description fits it."
    )]
    async fn list_tags(&self) -> Result<Json<Tags>, String> {
        let tags = self.state.tags().await.map_err(message)?;
        Ok(Json(Tags { tags }))
    }

    #[tool(
        description = "Defines a tag, attached from the next proposal on to the posts and comments its description fits. Write the description as a test the AI engine can apply: what is in, and what is not."
    )]
    async fn add_tag(&self, Parameters(args): Parameters<TagArgs>) -> Result<Json<Tag>, String> {
        self.state
            .add_tag(&args.name, &args.description)
            .await
            .map(Json)
            .map_err(message)
    }

    #[tool(
        description = "Renames a tag or rewrites its description; the posts and comments that have it keep it."
    )]
    async fn update_tag(
        &self,
        Parameters(args): Parameters<TagEditArgs>,
    ) -> Result<Json<Tag>, String> {
        self.state
            .update_tag(&args.tag_id, &args.name, &args.description)
            .await
            .map(Json)
            .map_err(message)
    }

    #[tool(
        description = "Ranks the tags by how much the user cares about the posts that carry them, the first id highest; every tag left out is unranked. Runs check first the leads whose recent posts carry the highest-ranked tag, after their tier (fresh, active, quiet, dormant), their turn and their posts' importance. Returns every tag with its `priority` (0 highest, null unranked). Only when the user asks."
    )]
    async fn set_priority_tags(
        &self,
        Parameters(args): Parameters<PriorityTagsArgs>,
    ) -> Result<Json<Tags>, String> {
        let tags = self
            .state
            .set_priority_tags(&args.tag_ids)
            .await
            .map_err(message)?;
        Ok(Json(Tags { tags }))
    }

    #[tool(description = "Removes a tag, and takes it off every post and comment that has it.")]
    async fn remove_tag(
        &self,
        Parameters(args): Parameters<TagIdArgs>,
    ) -> Result<Json<Changed>, String> {
        let changed = self.state.remove_tag(&args.tag_id).await.map_err(message)?;
        Ok(Json(Changed { changed }))
    }

    #[tool(
        description = "Researches a LinkedIn profile, a lead or anyone, live through Apify: its details (headline, about, experience, education, skills…), and, only when you give how many, its recent posts and its recent comments on other people's posts, each post with its counts and each comment with the post it is on. Left out, posts and comments are not fetched. Takes a minute or two. Billed to the user's Apify account (about $0.05 for the details, 10 posts and 10 comments), so only when the user asks to research or look someone up, and only for what they need. Nothing is saved: say what you found, and save what matters with the other tools (add_leads, add_lead_note). A part that failed is listed in `failed`, beside the others."
    )]
    async fn research_profile(
        &self,
        Parameters(args): Parameters<ResearchArgs>,
    ) -> Result<Json<Researched>, String> {
        let plan = Plan {
            profile_url: args.profile,
            details: args.details.unwrap_or(true),
            // Fetched only when asked for: each is billed.
            posts: args.posts.unwrap_or(0),
            comments: args.comments.unwrap_or(0),
            within: args.within.unwrap_or_default(),
        };
        self.state
            .research_profile(plan)
            .await
            .map(Json)
            .map_err(message)
    }

    #[tool(
        description = "Sets how much one activity (a lead's post or comment) matters to the user, high, medium or low, over the level the app's AI engine gave it with its proposal; the review lists the most important first. Returns the activity as review shows it. Only when the user asks."
    )]
    async fn set_activity_importance(
        &self,
        Parameters(args): Parameters<ActivityImportanceArgs>,
    ) -> Result<Json<ActivityCard>, String> {
        self.state
            .set_activity_importance(&args.activity_id, args.importance)
            .await
            .map(Json)
            .map_err(message)
    }

    #[tool(
        description = "Sets one activity's tags to exactly the ones named (list_tags), replacing those it has (its `tags`); [] takes them all off. To add a tag, name it with the ones it has; to remove one, name the others. Returns the activity as review shows it. Only when the user asks."
    )]
    async fn set_activity_tags(
        &self,
        Parameters(args): Parameters<ActivityTagsArgs>,
    ) -> Result<Json<ActivityCard>, String> {
        self.state
            .set_activity_tags(&args.activity_id, &args.tags)
            .await
            .map(Json)
            .map_err(message)
    }

    #[tool(
        description = "Lets the app's AI engine read a folder of the user's, where it is, for what it holds about them. It is only ever read, never written to. Not the whole disk or home folder."
    )]
    async fn add_knowledge_folder(
        &self,
        Parameters(args): Parameters<FolderArgs>,
    ) -> Result<Json<knowledge::Folder>, String> {
        self.state
            .add_knowledge_folder(&args.path)
            .await
            .map(Json)
            .map_err(message)
    }

    #[tool(
        description = "Stops the app's AI engine reading one of the user's folders, by its path as get_knowledge lists it; nothing in it is touched."
    )]
    async fn remove_knowledge_folder(
        &self,
        Parameters(args): Parameters<FolderArgs>,
    ) -> Result<Json<Changed>, String> {
        let changed = self
            .state
            .remove_knowledge_folder(&args.path)
            .await
            .map_err(message)?;
        Ok(Json(Changed { changed }))
    }

    #[tool(
        description = "Saves a text file about the user in the app's own knowledge (a bio, notes, a talk's transcript), under its name, or \"name (2).md\" when taken. At most 10 MB."
    )]
    async fn add_knowledge_file(
        &self,
        Parameters(args): Parameters<FileArgs>,
    ) -> Result<Json<knowledge::File>, String> {
        self.state
            .add_knowledge_file(&args.name, &args.text)
            .await
            .map(Json)
            .map_err(message)
    }

    #[tool(description = "Deletes a file the user uploaded to the app's own knowledge.")]
    async fn remove_knowledge_file(
        &self,
        Parameters(args): Parameters<FileNameArgs>,
    ) -> Result<Json<Changed>, String> {
        let changed = self
            .state
            .remove_knowledge_file(&args.name)
            .await
            .map_err(message)?;
        Ok(Json(Changed { changed }))
    }

    #[tool(
        description = "Fetches a web page about the user (their site, an interview, a talk) and saves it for the app's AI engine to read; a link given before is fetched again. Pages behind a sign-in, LinkedIn's among them, cannot be read."
    )]
    async fn add_link(&self, Parameters(args): Parameters<LinkArgs>) -> Result<Json<Link>, String> {
        self.state
            .add_link(&args.url)
            .await
            .map(Json)
            .map_err(message)
    }

    #[tool(
        description = "Fetches a saved link's page again; what was saved stays if it can no longer be fetched."
    )]
    async fn refresh_link(
        &self,
        Parameters(args): Parameters<IdArgs>,
    ) -> Result<Json<Link>, String> {
        self.state
            .refresh_link(&args.id)
            .await
            .map(Json)
            .map_err(message)
    }

    #[tool(description = "Forgets a link and deletes its saved page.")]
    async fn remove_link(
        &self,
        Parameters(args): Parameters<IdArgs>,
    ) -> Result<Json<Changed>, String> {
        let changed = self.state.remove_link(&args.id).await.map_err(message)?;
        Ok(Json(Changed { changed }))
    }

    #[tool(
        description = "Saves the Xsocial Chrome extension to the user's Downloads folder (\"Xsocial Extension\"), replacing an earlier copy, and returns the steps to load it in Chrome. Its side panel shows whether the LinkedIn profile open in Chrome is a lead, and adds it."
    )]
    async fn download_chrome_extension(&self) -> Result<Json<Done>, String> {
        let folder = self.state.download_extension().map_err(message)?;
        Ok(done(&format!(
            "Saved to {}. In Chrome: open chrome://extensions, turn on Developer mode (top right), \
             click Load unpacked and choose that folder. After a later download, press reload on \
             the extension's card instead.",
            folder.display()
        )))
    }

    #[tool(
        description = "For the Xsocial Chrome extension, which calls it when its panel opens: reports the extension's version and answers whether it is the one this app bundles (current). Any other version must be replaced with download_chrome_extension."
    )]
    async fn check_extension(
        &self,
        Parameters(args): Parameters<CheckExtensionArgs>,
    ) -> Result<Json<Versions>, String> {
        Ok(Json(self.state.check_extension(&args.version)))
    }

    #[tool(
        description = "Turns starting at login on or off. While on, the app starts in the menu bar when the user logs in, so the scheduled runs happen without opening it."
    )]
    async fn set_launch_at_login(
        &self,
        Parameters(args): Parameters<LaunchArgs>,
    ) -> Result<Json<Done>, String> {
        self.state
            .set_launch_at_login(args.enabled)
            .map_err(message)?;
        Ok(done("Saved."))
    }

    #[tool(
        description = "What was spent on Apify over the last `days` days: `runs` is each run, oldest first, with what Apify charged for checking its leads (`spentUsd`), against `budgetUsd`, what one run may spend as set now (set_run_budget); a run spent up to its budget left some leads for the next run. `research` is the profiles you researched each day, today last, and `lookups` the companies looked up on HarvestAPI each day (as each is followed, or looked up again), neither of which the run budget covers."
    )]
    async fn get_usage(
        &self,
        Parameters(args): Parameters<UsageArgs>,
    ) -> Result<Json<Usage>, String> {
        let days = args.days.clamp(1, 365);
        self.state.usage(days).await.map(Json).map_err(message)
    }

    #[tool(
        description = "How far the run budget goes. `runs`: each run of the last `days` days, oldest first, and for each tier in the order runs check them (fresh: never checked; active: posted in the last 14 days; quiet: 15 to 60; dormant: older or never) the leads `planned` and those `checked` before its budget ran out. `costs`: what checking each tier in full costs a run (`checkUsd` a lead, from what checks cost lately), `cumulativeUsd` adding the tiers before it, and how many of its leads `budgetUsd`, the run budget as set now, `covered` (`coveredPercent` of the tier, rounded down; null for a tier with no leads). When an important tier is under 100%, suggest a budget from its `cumulativeUsd` (set_run_budget); when every tier is at 100% with room to spare, a lower one. `stages`: each lead stage holding a lead now (new, warming, warm, invited, connected, messaged, converted, cold, abandoned), its `leads` and how many of them the runs `checked` over the same days; runs check the stages before a connection first, so a warm stage checked far below its leads means the budget is too low for it."
    )]
    async fn get_coverage(
        &self,
        Parameters(args): Parameters<UsageArgs>,
    ) -> Result<Json<BudgetCoverage>, String> {
        let days = args.days.clamp(1, 365);
        self.state.coverage(days).await.map(Json).map_err(message)
    }

    #[tool(
        description = "How engagement went, per local day, oldest first, today last: `collected` activities, how many of them got a proposal (`proposed`), and what became of those so far, the furthest each got: `commented` (a comment or reply made on LinkedIn), `engaged` (a reaction or repost, no comment), `scheduled` (something waits to go out), `skipped` (settled with nothing done), `toReview`, `writing`, `failed` (writing failed). Each day counts what came of the activities collected that day, as they stand now. `leads` is the list of leads over the same days, counting only the leads on the list now: `funnel` narrows step by step, each step keeping only the leads of the one before: `listed`, `active` (posted or commented), `engaged` (the user reacted, reposted or commented), `responded` (the lead liked or replied to the user's comment); `comments` is of the leads the user commented on (`commented`), how many `responded`; `weeks` is the leads `added` and `removed` each local week, Sunday to Saturday, by its Sunday (`start`), oldest first, this week so far last. `tiers` is the leads on the list now in each tier, as runs order them (fresh: never checked; active: posted in the last 14 days; quiet: 15 to 60; dormant: older or never); `funnel.active` is not that tier but any activity over `days`."
    )]
    async fn get_analytics(
        &self,
        Parameters(args): Parameters<UsageArgs>,
    ) -> Result<Json<Analytics>, String> {
        let days = args.days.clamp(1, 365);
        self.state.analytics(days).await.map(Json).map_err(message)
    }

    #[tool(
        description = "What checking the leads costs on Apify against what it brings: `days` (the last 30), `weeks` (the last 12, Sunday to Saturday) and `months` (the last 12), each period oldest first, the current one so far last, from the first Apify priced a check. Each by its first local day (`start`): `spentUsd` on the checks started in it (a check's own charge, or its even share of a run that asked about every lead at once), `checked` leads, `active` leads (posted or commented in it), `responded` leads (liked or replied to the user's comment in it), `perActiveUsd` and `perRespondedUsd` (spent over each; null with none), and `silentUsd`, what checking the leads that were not active cost. Removed leads count too. When silent leads take most of the spend, suggest a lower run budget (set_run_budget) or removing leads that never post."
    )]
    async fn get_costs(&self) -> Result<Json<Costs>, String> {
        self.state.costs().await.map(Json).map_err(message)
    }

    #[tool(
        description = "Turns collecting the leads' comments on or off, from the next run on. Off by default: comments cost as much per item as posts, and most leads rarely comment. Only when the user asks."
    )]
    async fn set_collect_comments(
        &self,
        Parameters(args): Parameters<CommentsArgs>,
    ) -> Result<Json<Done>, String> {
        self.state
            .set_collect_comments(args.enabled)
            .await
            .map_err(message)?;
        Ok(done("Saved."))
    }

    #[tool(
        description = "Turns the mocked Publora on or off for the org, for developing (the dev build, on a local API, for the org's admins): on, Xsocial answers in Publora's place with pretend channels and LinkedIn accounts, and records the reactions, reposts and comments it would have sent, while nothing reaches Publora or LinkedIn. A switch forgets each member's chosen LinkedIn account. get_status shows it as `mockPublora` (null where it isn't offered). Only when the user asks."
    )]
    async fn set_mock_publora(
        &self,
        Parameters(args): Parameters<MockArgs>,
    ) -> Result<Json<Done>, String> {
        self.state
            .set_mock_publora(args.enabled)
            .await
            .map_err(message)?;
        Ok(done("Saved."))
    }

    #[tool(
        description = "Names the member the org's new leads go to, whoever adds them (`owner`, a user id from list_org_members), or null for each to go to whoever adds it; for the org's admins only. get_status shows it as `defaultOwnerId`. Only when the user asks."
    )]
    async fn set_default_owner(
        &self,
        Parameters(args): Parameters<DefaultOwnerArgs>,
    ) -> Result<Json<Done>, String> {
        self.state
            .set_default_owner(args.owner.as_deref())
            .await
            .map_err(message)?;
        Ok(done("Saved."))
    }

    #[tool(
        description = "Turns on or off reacting on LinkedIn, on its own, to the posts you suggest reacting to, with the reaction you suggest, paced in the queue with the comments (10 to 20 minutes apart, at any hour). Applies to proposals written from then on; turning it off leaves those scheduled already in the queue, to cancel there (cancel_schedule) if the user wants. Only when the user asks."
    )]
    async fn set_auto_react(
        &self,
        Parameters(args): Parameters<CommentsArgs>,
    ) -> Result<Json<Done>, String> {
        self.state
            .set_auto_react(args.enabled)
            .await
            .map_err(message)?;
        Ok(done("Saved."))
    }

    #[tool(
        description = "Turns on or off reposting on LinkedIn, on its own, the posts you suggest reposting, paced as set_auto_react's reactions are. Only when the user asks."
    )]
    async fn set_auto_repost(
        &self,
        Parameters(args): Parameters<CommentsArgs>,
    ) -> Result<Json<Done>, String> {
        self.state
            .set_auto_repost(args.enabled)
            .await
            .map_err(message)?;
        Ok(done("Saved."))
    }

    #[tool(
        description = "Picks the Claude model the app's AI engine writes proposals and answers the Xsocial agent's chats with, from the next one on: Sonnet 5.5 (the default, fast and able), Opus 5.5 or Fable 5.1 (more capable, slower and heavier on the user's plan) or Haiku 5.5 (fastest and lightest). get_status's `model` is the current one. Only when the user asks."
    )]
    async fn set_model(
        &self,
        Parameters(args): Parameters<ModelArgs>,
    ) -> Result<Json<Done>, String> {
        self.state.set_model(args.model).await.map_err(message)?;
        Ok(done("Saved."))
    }

    #[tool(
        description = "Picks how hard the app's AI engine thinks before it writes a proposal or answers in a chat, from the next one on: low, medium, high (the default), xhigh or max; more is slower and heavier on the user's plan. get_status's `effort` is the current one. Only when the user asks."
    )]
    async fn set_effort(
        &self,
        Parameters(args): Parameters<EffortArgs>,
    ) -> Result<Json<Done>, String> {
        self.state.set_effort(args.effort).await.map_err(message)?;
        Ok(done("Saved."))
    }

    #[tool(
        description = "Turns scheduling on or off: sending the scheduled reactions, reposts and comments on LinkedIn through Publora, in the paced queue or at once. Off, the queue pauses (what is scheduled waits), scheduling and posting now are refused, nothing is planned on its own, and the user engages on LinkedIn by hand. get_status tells which. Only when the user asks."
    )]
    async fn set_scheduling(
        &self,
        Parameters(args): Parameters<CommentsArgs>,
    ) -> Result<Json<Done>, String> {
        self.state
            .set_scheduling(args.enabled)
            .await
            .map_err(message)?;
        Ok(done("Saved."))
    }

    #[tool(
        description = "Turns the automatic runs (the times in get_status's schedule) on or off. Off, nothing is collected unless the user starts a run (run_now). Turned back on, they start with the next scheduled time: one that passed while they were off is skipped. Only when the user asks."
    )]
    async fn set_auto_run(
        &self,
        Parameters(args): Parameters<CommentsArgs>,
    ) -> Result<Json<Done>, String> {
        self.state
            .set_auto_run(args.enabled)
            .await
            .map_err(message)?;
        Ok(done("Saved."))
    }

    #[tool(
        description = "Shows or hides the window's advanced views, such as the button that opens a proposal's transcript. Only when the user asks."
    )]
    async fn set_advanced(
        &self,
        Parameters(args): Parameters<CommentsArgs>,
    ) -> Result<Json<Done>, String> {
        self.state
            .set_advanced(args.enabled)
            .await
            .map_err(message)?;
        Ok(done("Saved."))
    }

    #[tool(
        description = "What the AI engine was given and did while writing a proposal: the system prompt, the question, the schema of its answer, the tools and folders it could read, and each attempt (accepted, refused or failed, with why) with its steps (its text and thinking, each tool call with its input and output), how it ended (the answer, cost, duration) and every raw message. Use it to explain why a proposal came out as it did or failed. Large: the files it read are in it."
    )]
    async fn get_proposal_transcript(
        &self,
        Parameters(args): Parameters<ProposalArgs>,
    ) -> Result<Json<TranscriptResult>, String> {
        match self
            .state
            .proposal_transcript(&args.proposal_id)
            .await
            .map_err(message)?
        {
            Some(transcript) => Ok(Json(TranscriptResult { transcript })),
            None => Err(format!(
                "proposal {} has no transcript: still being written, or written before transcripts were kept",
                args.proposal_id
            )),
        }
    }

    #[tool(
        description = "Sets what one run may spend on Apify, in US cents (100 for $1.00, from 10 to 5000); every run, scheduled or manual, starts with all of it. Checking a lead costs about $0.001 when it posted nothing new and $0.002 a post; once a run's budget is spent, the leads it did not reach go first in the next run. get_status's `runBudgetCents` is the current one; get_coverage's `costs` say what each tier needs. Only when the user asks."
    )]
    async fn set_run_budget(
        &self,
        Parameters(args): Parameters<RunBudgetArgs>,
    ) -> Result<Json<Done>, String> {
        self.state
            .set_run_budget(args.cents)
            .await
            .map_err(message)?;
        Ok(done("Saved."))
    }

    #[tool(
        description = "Sets the most posts one run collects of each lead, its latest, from 1 to 30; older ones since its last check are left out. Each post costs about $0.002 on Apify, so fewer stretch the run budget to more leads. get_status's `postsPerLead` is the current one. Only when the user asks."
    )]
    async fn set_posts_per_lead(
        &self,
        Parameters(args): Parameters<PostsPerLeadArgs>,
    ) -> Result<Json<Done>, String> {
        self.state
            .set_posts_per_lead(args.posts)
            .await
            .map_err(message)?;
        Ok(done("Saved."))
    }

    #[tool(
        description = "Sets the most proposals of one lead (person) that go out on LinkedIn a day through the queue, or removes the limit with null. A proposal counts on each day one of its parts (reaction, repost, comment) is due or made; the rest wait for the next day with room, e.g. 10 queued for one lead with a limit of 3 go out over 4 days. Sending now (schedule_engagement with `now`) is not held to it. get_status's `dailyLimit` is the current one. Only when the user asks."
    )]
    async fn set_daily_limit(
        &self,
        Parameters(args): Parameters<DailyLimitArgs>,
    ) -> Result<Json<Done>, String> {
        self.state
            .set_daily_limit(args.limit)
            .await
            .map_err(message)?;
        Ok(done("Saved."))
    }

    #[tool(
        description = "Engagement proposals in one status ('writing', 'written', 'failed', when writing it failed, or 'cancelled', when the user stopped it; a failed one whose activity the user settled is left out), oldest first, each with the activity it answers, a page at a time: pass a page's `next` as `cursor` for the next one; `next` is null after the last. For a lead's post: `suggestion` (what you suggested: a reaction, then none more, a repost or a comment) and three comment choices, one marked as its pick, when you suggest commenting. For a lead's comment: three replies. A proposal holds only what you proposed; what the user does is in review, list_schedules and list_engagements."
    )]
    async fn list_proposals(
        &self,
        Parameters(args): Parameters<ProposalsArgs>,
    ) -> Result<Json<ProposalPage>, String> {
        let limit = args.limit.unwrap_or(50).clamp(1, MAX_PAGE);
        self.state
            .proposals(args.status, args.cursor.as_deref(), limit)
            .await
            .map(|page| Json(fitted(page)))
            .map_err(message)
    }

    #[tool(
        description = "One proposal by its id, with its three choices, the pick, where it stands, and the activity it answers (the lead's post or comment, and the post a comment was on)."
    )]
    async fn get_proposal(
        &self,
        Parameters(args): Parameters<ProposalArgs>,
    ) -> Result<Json<ProposalCard>, String> {
        match self
            .state
            .proposal_card(&args.proposal_id)
            .await
            .map_err(message)?
        {
            Some(card) => Ok(Json(card)),
            None => Err(format!("no proposal with id {}", args.proposal_id)),
        }
    }

    #[tool(
        description = "The proposal answering one activity, with its three choices, the pick and where it stands; an activity in get_activity has one when its proposalStatus is not null."
    )]
    async fn get_activity_proposal(
        &self,
        Parameters(args): Parameters<ActivityItemArgs>,
    ) -> Result<Json<Proposal>, String> {
        match self
            .state
            .activity_proposal(&args.activity_id)
            .await
            .map_err(message)?
        {
            Some(proposal) => Ok(Json(proposal)),
            None => Err(format!("activity {} has no proposal", args.activity_id)),
        }
    }

    #[tool(
        description = "Records an engagement the user made by hand on LinkedIn on a lead's post or comment (an activity, by its id from review or get_activity), as they tell you: a reaction to the post, a repost of it, a comment on it (a reply, for a lead's comment), or taking a reaction back, with its URN on LinkedIn when known. The same part still waiting in the queue is cancelled, so it never goes out twice. Works whether scheduling is on or off. Only for what the user says they did."
    )]
    async fn record_engagement(
        &self,
        Parameters(args): Parameters<RecordEngagementArgs>,
    ) -> Result<Json<ActivityCard>, String> {
        self.state
            .record_engagement(&args.activity_id, args.made, EngagementSource::Claude)
            .await
            .map(Json)
            .map_err(message)
    }

    #[tool(
        description = "Lists what was done on LinkedIn on a lead's post or comment (an activity, by its id from get_activity or a proposal's activityId), the earliest first: each reaction (one taken back has undoneAt), repost and comment, with its source: 'schedule' (the app sent it through Publora), 'extension' (the Chrome extension saw the user do it), 'claude' (you recorded it with record_engagement) or 'manual' (the user recorded it in the app)."
    )]
    async fn list_engagements(
        &self,
        Parameters(args): Parameters<ActivityItemArgs>,
    ) -> Result<Json<Engagements>, String> {
        let engagements = self
            .state
            .engagements(&args.activity_id)
            .await
            .map_err(message)?;
        Ok(Json(Engagements { engagements }))
    }

    #[tool(
        description = "Completes the replies to the user's comments recorded from LinkedIn's notifications with the whole text a post's page shows them with, by their URNs: each takes the page's text when it says more, or the same with its lines. Returns the activities it changed: none when the page shows no recorded reply. For the Chrome extension."
    )]
    async fn complete_replies(
        &self,
        Parameters(args): Parameters<ShownRepliesArgs>,
    ) -> Result<Json<Recorded>, String> {
        let activities = self
            .state
            .complete_replies(&args.replies)
            .await
            .map_err(message)?;
        Ok(Json(Recorded { activities }))
    }

    #[tool(
        description = "Records the views of the user's LinkedIn profile that LinkedIn's \"Who's viewed your profile\" page shows, by the leads among the viewers; anyone else is passed over. Each viewer's time is reckoned back from when the page was read, with the unit LinkedIn rounded it to (a day for \"Viewed 3d ago\"); a view read again on a later visit is the same view. Returns the leads whose views changed, with their views. For the Chrome extension."
    )]
    async fn record_profile_views(
        &self,
        Parameters(args): Parameters<ViewersArgs>,
    ) -> Result<Json<Viewers>, String> {
        let leads = self
            .state
            .record_profile_views(&args.viewers)
            .await
            .map_err(message)?;
        Ok(Json(Viewers { leads }))
    }

    #[tool(
        description = "The leads among these LinkedIn profiles, in their order, each once, with their views of the user's profile, the latest first. For the Chrome extension's panel beside the \"Who's viewed your profile\" page; Claude uses list_profile_views."
    )]
    async fn profile_viewers(
        &self,
        Parameters(args): Parameters<ProfilesArgs>,
    ) -> Result<Json<Viewers>, String> {
        let leads = self
            .state
            .profile_viewers(&args.profiles)
            .await
            .map_err(message)?;
        Ok(Json(Viewers { leads }))
    }

    #[tool(
        description = "Lists the leads who viewed the user's LinkedIn profile in the last `days` (90 when left out), the latest viewer first, each with their views: viewedAt, about when, as precise as `precision` (the unit LinkedIn rounded it to, in milliseconds: a day for \"Viewed 3d ago\"), and their headline then. As the Chrome extension read LinkedIn's \"Who's viewed your profile\" page each time the user opened it; views before the extension read it, or from viewers who are not leads, are not known."
    )]
    async fn list_profile_views(
        &self,
        Parameters(args): Parameters<ProfileViewsArgs>,
    ) -> Result<Json<Viewers>, String> {
        const DAY: i64 = 24 * 60 * 60 * 1000;
        let since = crate::db::now() - i64::from(args.days.unwrap_or(90)) * DAY;
        let leads = self.state.profile_views(since).await.map_err(message)?;
        Ok(Json(Viewers { leads }))
    }

    #[tool(
        description = "Lists the org's channels: the social accounts connected to its Publora account (LinkedIn profiles and pages, X, Threads, Bluesky, …), which its own posts go out on, read from Publora now. Each has its `platform`, its Publora `platformId` (\"linkedin-Tz9W5i6ZYG\"), its name, username, picture and profile link, `connectionStatus` as Publora gives it (`reconnect_required` when the user must connect it again on app.publora.com), and its `owner`: `{ kind: org }` for the org's own page (posts there are the org's), `{ kind: member, memberId }` for a member's own account (posts there are that member's, in their voice), or null when nobody said. Needs the org's Publora key saved."
    )]
    async fn list_channels(&self) -> Result<Json<Channels>, String> {
        let channels = self.state.channels().await.map_err(message)?;
        Ok(Json(Channels { channels }))
    }

    #[tool(
        description = "Says whose a channel is (by its platformId from list_channels): the org's (`{ kind: org }`, its own page) or a member's (`{ kind: member, memberId }`, their own account, a user id from list_org_members), or nobody's (null). An admin sets any; a member only takes a channel nobody has as their own, or lets theirs go. Returns the channel, with its owner. Only when the user says whose it is."
    )]
    async fn set_channel_owner(
        &self,
        Parameters(args): Parameters<ChannelOwnerArgs>,
    ) -> Result<Json<Channel>, String> {
        self.state
            .set_channel_owner(&args.channel, args.owner.as_ref())
            .await
            .map(Json)
            .map_err(message)
    }

    #[tool(
        description = "Lists what people did in answer to the user's comments on a lead's post or comment (an activity, by its id from get_activity or a proposal's activityId), the earliest first, as LinkedIn's notifications told the Chrome extension: each reaction to a comment (its kind, or null when LinkedIn did not name it) and each reply (its text, perhaps cut short), with the engagementId of the comment it answers, who made it (name, profile url) and byLead, whether the lead did."
    )]
    async fn list_responses(
        &self,
        Parameters(args): Parameters<ActivityItemArgs>,
    ) -> Result<Json<Responses>, String> {
        let responses = self
            .state
            .responses(&args.activity_id)
            .await
            .map_err(message)?;
        Ok(Json(Responses { responses }))
    }

    #[tool(
        description = "Deletes an engagement recorded by mistake (by its id from list_engagements), e.g. one the user says they never made. Refused for one the app sent through Publora, which is on LinkedIn for sure. Only when the user asks."
    )]
    async fn delete_engagement(
        &self,
        Parameters(args): Parameters<EngagementArgs>,
    ) -> Result<Json<Done>, String> {
        self.state
            .delete_engagement(&args.engagement_id)
            .await
            .map_err(message)?;
        Ok(Json(Done {
            message: "Deleted.".to_string(),
        }))
    }

    #[tool(
        description = "Lists the lead activities waiting for the user's review, the most important first, then newest: each post or comment with what you proposed for it, what is scheduled for it (each schedule with its status: scheduled, sending, done, failed or cancelled), what was done on LinkedIn (its engagements) and what people did in answer to the user's comments (its responses, as list_responses). An activity leaves the list once settled (settle_activity). `importance` keeps one level only (high, medium or low; one not ranked counts as medium), as the To review sub-tabs show them; get_status counts each level (`toReview.byImportance`). A page at a time: pass a page's `next` as `cursor` for the next one, with the same `importance`; `next` is null after the last."
    )]
    async fn review(
        &self,
        Parameters(args): Parameters<ReviewArgs>,
    ) -> Result<Json<CardPage>, String> {
        self.state
            .review(
                Shelf::Waiting,
                args.importance,
                args.cursor.as_deref(),
                page_size(args.limit),
            )
            .await
            .map(|page| Json(fitted(page)))
            .map_err(message)
    }

    #[tool(
        description = "Lists the lead activities the user snoozed out of their review until later (snooze_activity), as review shows them and in its order: each back in review on its own the next day. A page at a time: pass a page's `next` as `cursor` for the next one; `next` is null after the last."
    )]
    async fn list_snoozed(
        &self,
        Parameters(args): Parameters<CursorArgs>,
    ) -> Result<Json<CardPage>, String> {
        self.state
            .review(
                Shelf::Snoozed,
                None,
                args.cursor.as_deref(),
                page_size(args.limit),
            )
            .await
            .map(|page| Json(fitted(page)))
            .map_err(message)
    }

    #[tool(
        description = "Snoozes a lead activity (by its id from review) out of the user's review until tomorrow, the start of the next local day, when it is back in review on its own; to leave it for another day without settling it, as when one lead posted many times today. Snoozing it again then moves it a day on. Refused for one settled. Only when the user asks."
    )]
    async fn snooze_activity(
        &self,
        Parameters(args): Parameters<ActivityItemArgs>,
    ) -> Result<Json<ActivityCard>, String> {
        self.state
            .snooze_activity(&args.activity_id)
            .await
            .map(Json)
            .map_err(message)
    }

    #[tool(
        description = "Wakes a snoozed lead activity (by its id from list_snoozed): back in the user's review now, rather than tomorrow. Refused for one not snoozed. Only when the user asks."
    )]
    async fn wake_activity(
        &self,
        Parameters(args): Parameters<ActivityItemArgs>,
    ) -> Result<Json<ActivityCard>, String> {
        self.state
            .wake_activity(&args.activity_id)
            .await
            .map(Json)
            .map_err(message)
    }

    #[tool(
        description = "How many lead activities wait for the user's review: `total`, and `byImportance` at each level (`high`, `medium` with those not ranked yet, `low`), which add up to it; as review lists them with `importance`; and how many the user `snoozed` until later (list_snoozed) and `archived` (list_archived), in none of those. The same as get_status's `toReview`, for the Chrome extension's panel, which shows them as To review's tabs."
    )]
    async fn count_to_review(&self) -> Result<Json<ToReview>, String> {
        self.state.to_review().await.map(Json).map_err(message)
    }

    #[tool(
        description = "Lists the lead activities the user's comments are on, by the comments' URNs on LinkedIn (urn:li:comment:(activity:…,…) or (ugcPost:…,…)), in their order, each once, as review shows them: with its engagements and responses. A comment not recorded, on no lead's activity, is passed over. For the Chrome extension's panel beside LinkedIn's notifications page; Claude uses review, list_engagements and list_responses."
    )]
    async fn activities_for_comments(
        &self,
        Parameters(args): Parameters<CommentUrnsArgs>,
    ) -> Result<Json<Review>, String> {
        let activities = self
            .state
            .activities_for_comments(&args.comment_urns)
            .await
            .map_err(message)?;
        Ok(Json(Review { activities }))
    }

    #[tool(
        description = "Settles a lead activity (by its id from review or get_activity): the user engaged with it, or chose not to, and it leaves their review, or Writing when writing its proposal failed. What is still scheduled for it goes out all the same. Only when the user asks."
    )]
    async fn settle_activity(
        &self,
        Parameters(args): Parameters<ActivityItemArgs>,
    ) -> Result<Json<ActivityCard>, String> {
        self.state
            .settle_activity(&args.activity_id)
            .await
            .map(Json)
            .map_err(message)
    }

    #[tool(
        description = "Lists the lead activities the user archived out of their review (archive_activity), as review shows them and in its order, until unarchived or deleted. A page at a time: pass a page's `next` as `cursor` for the next one; `next` is null after the last."
    )]
    async fn list_archived(
        &self,
        Parameters(args): Parameters<CursorArgs>,
    ) -> Result<Json<CardPage>, String> {
        self.state
            .review(
                Shelf::Archived,
                None,
                args.cursor.as_deref(),
                page_size(args.limit),
            )
            .await
            .map(|page| Json(fitted(page)))
            .map_err(message)
    }

    #[tool(
        description = "Archives a lead activity (by its id from review or list_snoozed) out of the user's review, snoozed or not, until unarchived (unarchive_activity) or deleted (delete_activity); listed by list_archived. What is still scheduled for it goes out all the same. Refused for one settled, deleted or archived already. Only when the user asks."
    )]
    async fn archive_activity(
        &self,
        Parameters(args): Parameters<ActivityItemArgs>,
    ) -> Result<Json<ActivityCard>, String> {
        self.state
            .archive_activity(&args.activity_id)
            .await
            .map(Json)
            .map_err(message)
    }

    #[tool(
        description = "Unarchives a lead activity (by its id from list_archived): back in the user's review now, waiting. Refused for one not archived. Only when the user asks."
    )]
    async fn unarchive_activity(
        &self,
        Parameters(args): Parameters<ActivityItemArgs>,
    ) -> Result<Json<ActivityCard>, String> {
        self.state
            .unarchive_activity(&args.activity_id)
            .await
            .map(Json)
            .map_err(message)
    }

    #[tool(
        description = "Deletes a lead activity (by its id), archived or not: out of the review, the archive, the feed and its lead's profile for good, and never collected again. It cannot be undone. Refused for one deleted already. Only when the user asks."
    )]
    async fn delete_activity(
        &self,
        Parameters(args): Parameters<ActivityItemArgs>,
    ) -> Result<Json<ActivityCard>, String> {
        self.state
            .delete_activity(&args.activity_id)
            .await
            .map(Json)
            .map_err(message)
    }

    #[tool(
        description = "Schedules the engagement the user chose for a lead's activity (by its id from review or get_activity), for the app to send through Publora: a reaction to the post (null for none), whether to repost it, and the comment, or the reply to a lead's comment (null for none), as the user wants it worded. Each part goes in the paced queue, a random gap after the one before, at any hour; with now true, all of it goes out at once instead. Nothing is written on the proposal, which stays what you proposed. Refused while scheduling is off, for a reaction or repost on a lead's comment, and for nothing chosen. Only what the user approves."
    )]
    async fn schedule_engagement(
        &self,
        Parameters(args): Parameters<ScheduleEngagementArgs>,
    ) -> Result<Json<ActivityCard>, String> {
        self.state
            .schedule_engagement(&args.activity_id, &args.engage, args.now)
            .await
            .map(Json)
            .map_err(message)
    }

    #[tool(
        description = "Schedules many lead activities at once in the paced queue, as schedule_engagement does one: those waiting for review at one importance (or all of them), or those named by id. Each gets `engage` if given (e.g. only a like for all), else what you suggested for it (its suggested reaction, then the repost or your pick of a comment). With `settle` true, each one scheduled also leaves the review. Taken from the review, an activity with something scheduled or sent already is left out. Acts on at most 100 per call: `remaining` says how many more there are, to call again for. Returns the ids `done` and those `skipped` with why (Claude proposed nothing yet, scheduling off, all of it scheduled already). Use it whenever the user asks to schedule several or all of something; only what the user asks for."
    )]
    async fn schedule_activities(
        &self,
        Parameters(args): Parameters<ScheduleActivitiesArgs>,
    ) -> Result<Json<Bulk>, String> {
        self.state
            .schedule_activities(&args.activities, args.engage.as_ref(), args.settle)
            .await
            .map(Json)
            .map_err(message)
    }

    #[tool(
        description = "Settles many lead activities at once, as settle_activity does one: those waiting for review at one importance (or all of them), or those named by id (on any shelf); each leaves the review, and what is still scheduled for it goes out all the same. All of them in one call, however many (thousands included): never call it again for the same ones. Returns how many were settled (`done`, a count) and, of those named by id, those `skipped` with why. Only when the user asks."
    )]
    async fn settle_activities(
        &self,
        Parameters(args): Parameters<ActivitiesArgs>,
    ) -> Result<Json<Many>, String> {
        self.state
            .settle_activities(&args.activities)
            .await
            .map(Json)
            .map_err(message)
    }

    #[tool(
        description = "Snoozes many lead activities at once out of the review until tomorrow, as snooze_activity does one: those waiting for review at one importance (or all of them), or those named by id. All of them in one call, however many (thousands included): never call it again for the same ones. Returns how many were snoozed (`done`, a count) and, of those named by id, those `skipped` with why. Only when the user asks."
    )]
    async fn snooze_activities(
        &self,
        Parameters(args): Parameters<ActivitiesArgs>,
    ) -> Result<Json<Many>, String> {
        self.state
            .snooze_activities(&args.activities)
            .await
            .map(Json)
            .map_err(message)
    }

    #[tool(
        description = "Archives many lead activities at once out of the review, onto the Archived shelf until unarchived or deleted, as archive_activity does one: those waiting for review at one importance (or all of them), or those named by id. All of them in one call, however many (thousands included): never call it again for the same ones, and never archive_activity them one by one. Returns how many were archived (`done`, a count) and, of those named by id, those `skipped` with why (another member's, settled, deleted or archived already). Only when the user asks."
    )]
    async fn archive_activities(
        &self,
        Parameters(args): Parameters<ActivitiesArgs>,
    ) -> Result<Json<Many>, String> {
        self.state
            .archive_activities(&args.activities)
            .await
            .map(Json)
            .map_err(message)
    }

    #[tool(
        description = "Cancels many schedules still waiting at once, as cancel_schedule does one: every one in the queue (`{ \"from\": \"all\" }`), or those named by id (list_schedules); none of them goes out. All of them in one call, however many: never call it again for the same ones. Returns how many were cancelled (`done`, a count) and, of those named by id, those `skipped` with why (being sent, or finished). Only when the user asks."
    )]
    async fn cancel_schedules(
        &self,
        Parameters(args): Parameters<SchedulesBulkArgs>,
    ) -> Result<Json<Many>, String> {
        self.state
            .cancel_schedules(&args.schedules)
            .await
            .map(Json)
            .map_err(message)
    }

    #[tool(
        description = "Cancels many proposals not written yet at once: every one waiting to be written or being written (`{ \"from\": \"all\" }`), or those named by id (list_proposals with 'writing'); none of them is written, and one being written stops. All of them in one call, however many: never call it again for the same ones. Returns how many were cancelled (`done`, a count) and, of those named by id, those `skipped` with why (written, failed, or cancelled already). retry_proposal writes a cancelled one again. Only when the user asks."
    )]
    async fn cancel_proposals(
        &self,
        Parameters(args): Parameters<ProposalsBulkArgs>,
    ) -> Result<Json<Many>, String> {
        self.state
            .cancel_proposals(&args.proposals)
            .await
            .map(Json)
            .map_err(message)
    }

    #[tool(
        description = "Sends many failed schedules again at once, as retry_schedule does one, each due now and paced as everything is: every failure worth retrying (`{ \"from\": \"all\" }`: the latest failure of each part not waiting to go out again), or those named by id (list_schedules with 'failed'). At most 100 per call: `remaining` says how many more there are, to call again for. Returns the ids `done` and those `skipped` with why. Only when the user asks."
    )]
    async fn retry_schedules(
        &self,
        Parameters(args): Parameters<SchedulesBulkArgs>,
    ) -> Result<Json<Bulk>, String> {
        self.state
            .retry_schedules(&args.schedules)
            .await
            .map(Json)
            .map_err(message)
    }

    #[tool(
        description = "Lists what the app will send or sent through Publora, each schedule with the activity it engages with, filtered by status: 'scheduled' and 'sending' (the queue, soonest first), 'done' (published, latest first, with the engagement it made), 'failed' (with its error), 'cancelled'. A page at a time: pass a page's `next` as `cursor` for the next one; `next` is null after the last."
    )]
    async fn list_schedules(
        &self,
        Parameters(args): Parameters<SchedulesArgs>,
    ) -> Result<Json<SchedulePage>, String> {
        let limit = args.limit.unwrap_or(50).clamp(1, MAX_PAGE);
        self.state
            .schedules(&args.statuses, args.cursor.as_deref(), limit)
            .await
            .map(|page| Json(fitted(page)))
            .map_err(message)
    }

    #[tool(
        description = "Sends a failed schedule again (by its id from list_schedules): what it held is scheduled anew, due now, and goes out next, paced as everything is. Refused for one that did not fail, or whose part was made since. Only when the user asks."
    )]
    async fn retry_schedule(
        &self,
        Parameters(args): Parameters<ScheduleArgs>,
    ) -> Result<Json<Done>, String> {
        self.state
            .retry_schedule(&args.schedule_id)
            .await
            .map_err(message)?;
        Ok(Json(Done {
            message: "Scheduled again.".to_string(),
        }))
    }

    #[tool(
        description = "Cancels a schedule still waiting (by its id from list_schedules): it will not go out. Refused once it is being sent or finished. Only when the user asks."
    )]
    async fn cancel_schedule(
        &self,
        Parameters(args): Parameters<ScheduleArgs>,
    ) -> Result<Json<Done>, String> {
        self.state
            .cancel_schedule(&args.schedule_id)
            .await
            .map_err(message)?;
        Ok(Json(Done {
            message: "Cancelled.".to_string(),
        }))
    }

    #[tool(
        description = "Records what the user made by hand on a lead's post or comment, named by LinkedIn's id for it (a post's activity id, \"7515743575968473088\" from urn:li:activity:7515743575968473088; a comment's id, \"7516091798717480963\" from urn:li:comment:(activity:…,7516091798717480963)), as the Chrome extension sees it in LinkedIn's own requests: an engagement on each lead activity with that id, as record_engagement does; a reply to the lead's comment is a comment on it. Returns the activities it changed: none for one no lead wrote, or one already recorded. For the Chrome extension; Claude uses record_engagement."
    )]
    async fn record_by_hand_on_activity(
        &self,
        Parameters(args): Parameters<ByHandOnActivityArgs>,
    ) -> Result<Json<Recorded>, String> {
        if args.kind == Kind::Reaction {
            return Err("only a lead's post or comment can be engaged with".to_string());
        }
        let activities = self
            .state
            .record_by_hand_on_activity(args.kind, &args.linkedin_id, args.made)
            .await
            .map_err(message)?;
        Ok(Json(Recorded { activities }))
    }

    #[tool(
        description = "Records a response to one of the user's comments on a lead's post or comment, as a LinkedIn notification tells it: a reaction to the comment (its kind, or null when LinkedIn does not name it) or a reply, by whom and about when. Recorded on the comment engagement it answers, found by the comment's URN, else by its text as the notification shows it; a comment on a lead's post known only from its notification is recorded as an engagement too, and its text cut short is completed by a fuller one. Returns the activities it changed: none for a response already recorded, or a comment on no lead's activity. For the Chrome extension; Claude reads them with list_responses."
    )]
    async fn record_response(
        &self,
        Parameters(notified): Parameters<Notified>,
    ) -> Result<Json<Recorded>, String> {
        let activities = self
            .state
            .record_response(notified)
            .await
            .map_err(message)?;
        Ok(Json(Recorded { activities }))
    }

    #[tool(
        description = "Writes a proposal that failed to be written, or was cancelled, again. A schedule that failed to go out is retried with retry_schedule instead."
    )]
    async fn retry_proposal(
        &self,
        Parameters(args): Parameters<ProposalArgs>,
    ) -> Result<Json<Changed>, String> {
        let changed = self
            .state
            .retry_proposal(&args.proposal_id)
            .await
            .map_err(message)?;
        Ok(Json(Changed { changed }))
    }

    #[tool(
        description = "The user's notes about engaging with a lead, oldest first. Every proposal for the lead is written to follow all of them."
    )]
    async fn get_lead_notes(
        &self,
        Parameters(args): Parameters<LeadArgs>,
    ) -> Result<Json<Notes>, String> {
        let notes = self
            .state
            .lead_notes(&args.lead_id)
            .await
            .map_err(message)?;
        Ok(Json(Notes { notes }))
    }

    #[tool(
        description = "Saves a note about engaging with a lead, for every proposal for them from now on. Save what the user asks you to remember, one note per thing, in their words."
    )]
    async fn add_lead_note(
        &self,
        Parameters(args): Parameters<LeadNoteArgs>,
    ) -> Result<Json<Note>, String> {
        self.state
            .add_note(&args.lead_id, &args.text)
            .await
            .map(Json)
            .map_err(message)
    }

    #[tool(description = "Forgets a note about a lead.")]
    async fn remove_lead_note(
        &self,
        Parameters(args): Parameters<NoteArgs>,
    ) -> Result<Json<Changed>, String> {
        let changed = self
            .state
            .remove_note(&args.note_id)
            .await
            .map_err(message)?;
        Ok(Json(Changed { changed }))
    }

    #[tool(
        description = "Rewrites a note about a lead, e.g. to make it clearer or merge another into it (then remove the other)."
    )]
    async fn update_lead_note(
        &self,
        Parameters(args): Parameters<NoteTextArgs>,
    ) -> Result<Json<Note>, String> {
        self.state
            .update_note(&args.note_id, &args.text)
            .await
            .map(Json)
            .map_err(message)
    }

    #[tool(
        description = "Replaces the three choices of a written proposal with three new ones, written as the user asked, your pick among them; for a post with no choices, gives it a comment again. Only when the user asks to change a proposal. Each choice is a comment or reply ready to post, in the language of what it answers, at most 1,250 characters."
    )]
    async fn revise_proposal(
        &self,
        Parameters(args): Parameters<ReviseArgs>,
    ) -> Result<Json<Proposal>, String> {
        self.state
            .revise_proposal(&args.proposal_id, args.revision)
            .await
            .map(Json)
            .map_err(message)
    }

    #[tool(
        description = "Changes what you suggest doing with a lead's post you have written a proposal for: the reaction it gets, then `none` more, a `repost` or a `comment`, with a reason in a line. Only when the user asks, e.g. \"no comments on reposts, just a like\". Anything but `comment` removes its comment choices; suggesting `comment` for a post with none needs revise_proposal to write them. Replies to comments take no suggestion."
    )]
    async fn suggest_proposal(
        &self,
        Parameters(args): Parameters<SuggestArgs>,
    ) -> Result<Json<Proposal>, String> {
        self.state
            .suggest_proposal(&args.proposal_id, args.suggestion)
            .await
            .map(Json)
            .map_err(message)
    }
}

// The page the user has open in Chrome, which the extension's panel sends with a chat message
// (src/page.rs), for the agent to read a little at a time: the message names the page's id.
#[tool_router(router = page_router)]
impl Server {
    #[tool(
        description = "Start here with a page the user sent from Chrome: its address, title, how many lines of text and links it has, how long its HTML is, and its first 40 lines."
    )]
    async fn read_page(
        &self,
        Parameters(args): Parameters<PageArgs>,
    ) -> Result<Json<page::Outline>, String> {
        let page = self.state.page(&args.page_id).map_err(message)?;
        Ok(Json(page::outline(&page)))
    }

    #[tool(
        description = "Reads a page's text, what it shows as Chrome lays it out, in numbered lines (blank and repeated lines left out), a part at a time. To find something specific, grep_page is cheaper."
    )]
    async fn read_page_text(
        &self,
        Parameters(args): Parameters<PagePartArgs>,
    ) -> Result<Json<page::TextPart>, String> {
        let page = self.state.page(&args.page_id).map_err(message)?;
        page::text(
            &page,
            args.from.unwrap_or(1),
            args.limit.unwrap_or(page::LINES),
        )
        .map(Json)
    }

    #[tool(
        description = "Lists a page's links, numbered, each its text and its full address, each once, a part at a time. To find some, grep_page with within \"links\" is cheaper."
    )]
    async fn list_page_links(
        &self,
        Parameters(args): Parameters<PagePartArgs>,
    ) -> Result<Json<page::LinksPart>, String> {
        let page = self.state.page(&args.page_id).map_err(message)?;
        page::links(
            &page,
            args.from.unwrap_or(1),
            args.limit.unwrap_or(page::LINKS),
        )
        .map(Json)
    }

    #[tool(
        description = "Searches a page with a regular expression, in its text, its links or its HTML, and shows the matches with what is around them, as grep does: how many there are, and the first ones. In HTML, each passage starts with its position, to read more around it with read_page_html. Use it to find a name, a profile link, a date, or data the text does not show (the HTML's attributes and scripts)."
    )]
    async fn grep_page(
        &self,
        Parameters(args): Parameters<GrepPageArgs>,
    ) -> Result<Json<page::Found>, String> {
        let page = self.state.page(&args.page_id).map_err(message)?;
        let within = args.within.unwrap_or(Within::Text);
        let search = page::Search {
            pattern: &args.pattern,
            within,
            case_sensitive: args.case_sensitive.unwrap_or(false),
            context: args.context.unwrap_or(within.context()),
            limit: args.limit.unwrap_or(page::MATCHES),
        };
        page::grep(&page, &search).map(Json)
    }

    #[tool(
        description = "Reads a page's HTML from a position, in bytes: one grep_page gave, to see the markup around a match, or 0 for the start. Prefer the text and grep_page; the HTML is long."
    )]
    async fn read_page_html(
        &self,
        Parameters(args): Parameters<PageHtmlArgs>,
    ) -> Result<Json<page::HtmlPart>, String> {
        let page = self.state.page(&args.page_id).map_err(message)?;
        page::html(&page, args.from, args.length.unwrap_or(page::HTML)).map(Json)
    }
}

// Chats with the Xsocial agent (src/assistant.rs), the window's own, served to the extension's
// panel alone so it can be a second window onto them: the agent is Claude itself, so Claude has
// no use for tools that chat with it, and must never start a chat that runs Claude again.
#[tool_router(router = chat_router)]
impl Server {
    #[tool(description = "The chats with the Xsocial agent, the latest written in first.")]
    async fn list_chats(&self) -> Result<Json<Chats>, String> {
        let chats = self.state.chats().await.map_err(message)?;
        Ok(Json(Chats { chats }))
    }

    #[tool(description = "Starts a new, empty chat with the Xsocial agent.")]
    async fn start_chat(&self) -> Result<Json<Chat>, String> {
        self.state.start_chat().await.map(Json).map_err(message)
    }

    #[tool(
        description = "A chat with its messages, oldest first, and whether the agent is answering in it now; null for an unknown id."
    )]
    async fn get_chat(
        &self,
        Parameters(args): Parameters<ChatArgs>,
    ) -> Result<Json<Opened>, String> {
        let chat = self.state.chat(&args.chat_id).await.map_err(message)?;
        Ok(Json(Opened { chat }))
    }

    #[tool(
        description = "What changed in a chat since it was last read: the messages after `since.after` (the last one read; all without it), and those named in `since.refresh` (the tool calls read while still running) as they stand now, in order, to merge into what was read; and whether the agent is answering in it now. `changes` is null for an unknown id."
    )]
    async fn get_chat_changes(
        &self,
        Parameters(args): Parameters<ChatChangesArgs>,
    ) -> Result<Json<ChangesOfChat>, String> {
        let changes = self
            .state
            .chat_changes(&args.chat_id, &args.since)
            .await
            .map_err(message)?;
        Ok(Json(ChangesOfChat { changes }))
    }

    #[tool(
        description = "One image the user sent with a chat message, for the chat to show: its type and its bytes in base64."
    )]
    async fn get_message_image(
        &self,
        Parameters(args): Parameters<MessageImageArgs>,
    ) -> Result<Json<MessageImage>, String> {
        self.state
            .message_image(&args.image_id)
            .await
            .map(Json)
            .map_err(message)
    }

    #[tool(
        description = "Opens a file the user sent with a chat message (by its id from the message's `files`) in their system's own app for it, on this computer: the copy kept here, or read again from the server when it was sent from another of their computers."
    )]
    async fn open_message_file(
        &self,
        Parameters(args): Parameters<MessageFileArgs>,
    ) -> Result<Json<Done>, String> {
        self.state
            .open_message_file(&args.chat_id, &args.file_id)
            .await
            .map_err(message)?;
        Ok(done("Opened."))
    }

    #[tool(
        description = "Writes in a chat, with the images the user sent, if any; the agent answers in the background, its tool calls and its answer arriving in get_chat as they come. Refused while it is still answering the message before, and for an image the agent cannot take."
    )]
    async fn send_message(
        &self,
        Parameters(args): Parameters<SendArgs>,
    ) -> Result<Json<Message>, String> {
        self.state
            .send(
                &args.chat_id,
                Writing {
                    text: args.text,
                    proposal_id: args.proposal_id,
                    attachments: args.attachments,
                    page: args.page,
                    images: args.images,
                    files: args.files,
                },
            )
            .await
            .map(Json)
            .map_err(message)
    }

    #[tool(
        description = "What a chat message can reference, for the message box's \"@\", holding every word of `query`: the org's ideas (by the API's search) and its posts (of the 60 latest), at most 5 of each, then, once a word is given, its leads, library files (asset), channels, members, the user's settings and the strategies (the org's and the user's own, whole, by section or by field; each other member's, whole), at most 3 of each; with `kind`, only that kind, a page of 10, and `next` to pass back as `from` for the next page (null after the last, and always without `kind`). Each its `kind`, `id`, `title` and `detail` (an idea's tags, a post's status, …). A kind that could not be searched is left out. A message references one as `@[title](kind:id)` in its text, with { kind, id } in its `attachments`."
    )]
    async fn search_references(
        &self,
        Parameters(args): Parameters<SearchReferencesArgs>,
    ) -> Result<Json<ReferencePage>, String> {
        self.state
            .search_references(&args.query, args.kind, args.from.as_deref())
            .await
            .map(Json)
            .map_err(message)
    }

    #[tool(description = "Deletes a chat and its messages.")]
    async fn delete_chat(
        &self,
        Parameters(args): Parameters<ChatArgs>,
    ) -> Result<Json<Deleted>, String> {
        let deleted = self
            .state
            .delete_chat(&args.chat_id)
            .await
            .map_err(message)?;
        Ok(Json(Deleted { deleted }))
    }
}

impl ServerHandler for Server {
    fn get_info(&self) -> ServerConfig {
        info(self.state.version())
    }

    // Every tool is listed with `fields` among its inputs, and its output schema's fields
    // optional, so an answer cut to some of them still matches it (mcp/fields.rs).
    async fn list_tools(
        &self,
        _request: Option<PaginatedRequestParams>,
        context: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, ErrorData> {
        let tools = self
            .router_for(&context)
            .list_all()
            .into_iter()
            .map(fields::advertised)
            .collect();
        Ok(ListToolsResult::with_all_items(tools))
    }

    async fn call_tool(
        &self,
        mut request: CallToolRequestParams,
        context: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, ErrorData> {
        // The fields asked for, out of the arguments before the tool reads them (it takes no
        // field it doesn't know); a `fields` that is no list of paths is refused, saying so.
        let paths = match fields::take(&mut request.arguments) {
            Ok(paths) => paths,
            Err(why) => return Ok(CallToolResult::error(vec![ContentBlock::text(why)]).into()),
        };
        if !OPEN_SIGNED_OUT.contains(&request.name.as_ref()) {
            if !self.state.is_signed_in() {
                return Ok(CallToolResult::error(vec![ContentBlock::text(SIGN_IN_FIRST)]).into());
            }
            if self.state.is_held() {
                return Ok(CallToolResult::error(vec![ContentBlock::text(BACK_UP_FIRST)]).into());
            }
        }
        // Picked before `context` moves into the call, which consumes it, as is who asked.
        let router = self.router_for(&context);
        let client = context
            .peer
            .peer_info()
            .map(|info| info.client_info.name.clone());
        let tool = request.name.to_string();
        let started = std::time::Instant::now();
        let answer = router
            .call(ToolCallContext::new(self, request, context))
            .await;
        // In the log: {"event":"mcp-called","message":"list_leads","context":{"client":
        // "claude-ai","ms":412,"failed":false}}.
        let context = serde_json::json!({
            "client": client,
            "ms": started.elapsed().as_millis(),
            "failed": answer.is_err(),
        });
        logs::record(logs::Level::Info, "mcp-called", &tool, context);
        Ok(fields::cut(answer?, paths.as_deref()))
    }

    fn get_tool(&self, name: &str) -> Option<Tool> {
        self.tool_router.get(name).cloned().map(fields::advertised)
    }
}

impl Server {
    // The tools this connection's client may see and call: the extension's panel gets the chats
    // too, every other client (Claude Desktop, the agent itself) the app's tools alone. The client
    // names itself in the handshake, before any tool is listed or called.
    //
    // | client name (`clientInfo.name`) | tools                          |
    // | ------------------------------- | ------------------------------ |
    // | `xsocial-extension`             | the app's tools and the chats  |
    // | `claude-ai`, `claude-code`, …   | the app's tools                |
    //
    // Not a lock: anything running as this user can open the private channel and name itself
    // the extension. It keeps Claude from ever chatting with itself.
    fn router_for(&self, context: &RequestContext<RoleServer>) -> &ToolRouter<Self> {
        let client = context.peer.peer_info();
        let is_extension = client.is_some_and(|info| info.client_info.name == EXTENSION);
        if is_extension {
            return &self.extension_router;
        }
        &self.tool_router
    }
}

/// What the server says about itself when a client connects: its name and the app's `version`
/// (the GitHub release's, as Settings shows it), that it has tools, and the instructions.
fn info(version: &str) -> ServerConfig {
    ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
        .with_server_info(Implementation::new("xsocial", version))
        .with_instructions(INSTRUCTIONS)
}

fn message(error: Error) -> String {
    error.0
}

/// How to connect Claude, for the Settings screen.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Connection {
    /// The entry for Claude Desktop's claude_desktop_config.json (chat and Cowork), as JSON.
    pub claude_desktop: String,
}

/// How to connect Claude to this app: the `claude_desktop_config.json` entry that starts this
/// executable with `--mcp`, at its current path (so copy it again after moving the app). Under
/// this copy's own name (src/channel.rs), as "Add to Claude Desktop" writes it, so the installed
/// app and the dev build each keep an entry: `{ "mcpServers": { "xsocial-dev": { … } } }` from
/// the dev build, `"xsocial"` from the installed one.
pub fn connection() -> Result<Connection, Error> {
    let entry = crate::claude::entry()
        .map_err(|error| Error(format!("could not find the app's executable: {error}")))?;
    let server = channel::CURRENT.claude_server();
    let desktop = serde_json::json!({ "mcpServers": { server: entry } });
    let claude_desktop = serde_json::to_string_pretty(&desktop)
        .map_err(|error| Error(format!("could not write the config: {error}")))?;
    Ok(Connection { claude_desktop })
}

/// Serves MCP on the app's private channel (src/ipc.rs) for as long as the app runs: one MCP
/// session per connection, each a Claude Desktop conversation's `xsocial --mcp`. A failure to
/// listen is logged and leaves the rest of the app running.
pub fn start(state: Arc<AppState>) {
    tauri::async_runtime::spawn(async move {
        let listening = ipc::listen(move |stream| {
            let server = Server::new(state.clone());
            tauri::async_runtime::spawn(serve(server, stream));
        });
        if let Err(error) = listening.await {
            eprintln!("xsocial: the MCP server stopped: {error}");
        }
    });
}

/// Runs one MCP session over a connection until the client hangs up. MCP's stdio framing (one
/// JSON message per line) is what crosses it, as the bridge passes Claude Desktop's stdio through
/// unchanged.
pub async fn serve(server: Server, stream: Box<dyn ipc::Stream>) {
    if let Ok(session) = server.serve(tokio::io::split(stream)).await {
        let _ = session.waiting().await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::tests::cloud_app;

    #[test]
    fn instructions_name_the_tool_to_start_with() {
        assert!(INSTRUCTIONS.contains("get_status"));
        assert!(
            INSTRUCTIONS.contains("get_brief") && INSTRUCTIONS.contains("check_text"),
            "every client reads the brief before writing"
        );
        assert!(
            INSTRUCTIONS.contains("save each part alone once they confirm it"),
            "every client sets a strategy up the agent's way"
        );
        let info = info("1.1.0");
        assert_eq!(info.server_info.name, "xsocial");
        assert_eq!(info.server_info.version, "1.1.0");
    }

    // A whole session as Claude Desktop holds it, one JSON message per line, over an in-memory
    // pipe standing in for the socket: the handshake, then a tool call.
    #[tokio::test]
    async fn serves_a_session_over_a_stream() {
        use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

        let (state, _) = cloud_app().await;
        state.add_leads("linkedin.com/in/jane").await.unwrap();
        let (app_end, claude_end) = tokio::io::duplex(64 * 1024);
        tokio::spawn(serve(Server::new(Arc::new(state)), Box::new(app_end)));
        let (from_app, mut to_app) = tokio::io::split(claude_end);
        let mut lines = BufReader::new(from_app).lines();

        let initialize = r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"test","version":"1"}}}"#;
        to_app
            .write_all(format!("{initialize}\n").as_bytes())
            .await
            .unwrap();
        let hello: serde_json::Value =
            serde_json::from_str(&lines.next_line().await.unwrap().unwrap()).unwrap();
        let call = r#"{"jsonrpc":"2.0","method":"notifications/initialized"}
{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"list_leads","arguments":{}}}
"#;
        to_app.write_all(call.as_bytes()).await.unwrap();
        let answer: serde_json::Value =
            serde_json::from_str(&lines.next_line().await.unwrap().unwrap()).unwrap();

        assert_eq!(hello["result"]["serverInfo"]["name"], "xsocial");
        let leads = &answer["result"]["structuredContent"]["leads"];
        assert_eq!(leads[0]["linkedinUrl"], "https://www.linkedin.com/in/jane");
    }

    // With no one signed in, a tool is refused, saying to sign in, as a tool error Claude reads;
    // get_account still answers, so Claude can tell why.
    #[tokio::test]
    async fn refuses_every_tool_but_the_accounts_while_signed_out() {
        use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

        let state = crate::state::tests::signed_out_app();
        let (app_end, claude_end) = tokio::io::duplex(64 * 1024);
        tokio::spawn(serve(Server::new(Arc::new(state)), Box::new(app_end)));
        let (from_app, mut to_app) = tokio::io::split(claude_end);
        let mut lines = BufReader::new(from_app).lines();

        let session = r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"test","version":"1"}}}
{"jsonrpc":"2.0","method":"notifications/initialized"}
{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"list_leads","arguments":{}}}
{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"get_account","arguments":{}}}
"#;
        to_app.write_all(session.as_bytes()).await.unwrap();
        let mut answers = Vec::new();
        for _ in 0..3 {
            let line = lines.next_line().await.unwrap().unwrap();
            answers.push(serde_json::from_str::<serde_json::Value>(&line).unwrap());
        }
        let by_id = |id: u64| answers.iter().find(|answer| answer["id"] == id).unwrap();

        let refused = &by_id(2)["result"];
        assert_eq!(refused["isError"], true);
        assert_eq!(refused["content"][0]["text"], SIGN_IN_FIRST);
        let account = &by_id(3)["result"]["structuredContent"]["account"];
        assert_eq!(account["state"], "signed-out");
    }

    // The tools a client sees, after a handshake naming it `client`, then what calling
    // `start_chat` answers it.
    async fn tools_seen_by(client: &str) -> (Vec<String>, serde_json::Value) {
        use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

        let (state, _) = cloud_app().await;
        let (app_end, client_end) = tokio::io::duplex(256 * 1024);
        tokio::spawn(serve(Server::new(Arc::new(state)), Box::new(app_end)));
        let (from_app, mut to_app) = tokio::io::split(client_end);
        let mut lines = BufReader::new(from_app).lines();

        let initialize = serde_json::json!({
            "jsonrpc": "2.0", "id": 1, "method": "initialize",
            "params": {
                "protocolVersion": "2025-06-18",
                "capabilities": {},
                "clientInfo": { "name": client, "version": "1" },
            },
        });
        to_app
            .write_all(format!("{initialize}\n").as_bytes())
            .await
            .unwrap();
        lines.next_line().await.unwrap().unwrap();
        let requests = r#"{"jsonrpc":"2.0","method":"notifications/initialized"}
{"jsonrpc":"2.0","id":2,"method":"tools/list","params":{}}
{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"start_chat","arguments":{}}}
"#;
        to_app.write_all(requests.as_bytes()).await.unwrap();
        let listed: serde_json::Value =
            serde_json::from_str(&lines.next_line().await.unwrap().unwrap()).unwrap();
        let started: serde_json::Value =
            serde_json::from_str(&lines.next_line().await.unwrap().unwrap()).unwrap();

        let names = listed["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .map(|tool| tool["name"].as_str().unwrap().to_string())
            .collect();
        (names, started)
    }

    const CHAT_TOOLS: [&str; 9] = [
        "list_chats",
        "start_chat",
        "get_chat",
        "get_chat_changes",
        "send_message",
        "get_message_image",
        "open_message_file",
        "delete_chat",
        "search_references",
    ];

    #[tokio::test]
    async fn serves_the_chats_to_the_extension_alone() {
        let (extension, started) = tools_seen_by(EXTENSION).await;
        let (claude, refused) = tools_seen_by("claude-code").await;

        for tool in CHAT_TOOLS {
            assert!(extension.iter().any(|name| name == tool), "{tool}");
            assert!(!claude.iter().any(|name| name == tool), "{tool}");
        }
        assert!(extension.iter().any(|name| name == "review"));
        assert!(claude.iter().any(|name| name == "review"));
        // The agent, which is Claude Code, reads the pages the panel sends.
        for tool in [
            "read_page",
            "read_page_text",
            "list_page_links",
            "grep_page",
            "read_page_html",
        ] {
            assert!(claude.iter().any(|name| name == tool), "{tool}");
        }
        assert!(started["result"]["structuredContent"]["id"].is_string());
        assert!(refused["error"].is_object());
    }

    #[tokio::test]
    async fn chats_through_the_tools() {
        let server = Server::new(Arc::new(cloud_app().await.0));

        let Json(chat) = server.start_chat().await.unwrap();
        let Json(Chats { chats }) = server.list_chats().await.unwrap();
        let Json(Opened { chat: opened }) = server
            .get_chat(Parameters(ChatArgs {
                chat_id: chat.id.clone(),
            }))
            .await
            .unwrap();
        let Json(Deleted { deleted }) = server
            .delete_chat(Parameters(ChatArgs {
                chat_id: chat.id.clone(),
            }))
            .await
            .unwrap();
        let Json(Opened { chat: gone }) = server
            .get_chat(Parameters(ChatArgs { chat_id: chat.id }))
            .await
            .unwrap();

        assert_eq!(chats.len(), 1);
        assert!(opened.is_some_and(|view| view.messages.is_empty() && !view.answering));
        assert!(deleted);
        assert!(gone.is_none());
    }

    #[test]
    fn lists_every_tool() {
        // Every tool of every table the server joins, by name.
        let names: Vec<String> = (Server::tool_router()
            + Server::content_router()
            + Server::assets_router()
            + Server::refs_router()
            + Server::publications_router()
            + Server::strategy_router()
            + Server::skills_router()
            + Server::issues_router()
            + Server::projects_router()
            + Server::pulls_router()
            + Server::annotations_router()
            + Server::companies_router()
            + Server::tagging_router()
            + Server::publora_router()
            + Server::visits_router()
            + Server::stages_router())
        .list_all()
        .into_iter()
        .map(|tool| tool.name.to_string())
        .collect();

        // Each tool Claude and the extension are told of is among them.
        for expected in [
            "get_status",
            "list_leads",
            "get_lead_profile",
            "list_lead_activities",
            "count_leads",
            "find_lead",
            "add_leads",
            "remove_lead",
            "remove_leads",
            "archive_leads",
            "unarchive_leads",
            "list_archived_leads",
            "list_blocklist",
            "block_profiles",
            "unblock_profile",
            "get_activity",
            "count_activity",
            "get_activity_item",
            "view_activity_media",
            "list_runs",
            "get_run",
            "list_run_checks",
            "run_now",
            "end_run",
            "check_for_update",
            "get_logs",
            "install_update",
            "set_apify_token",
            "set_launch_at_login",
            "get_usage",
            "get_coverage",
            "get_analytics",
            "get_costs",
            "set_collect_comments",
            "set_mock_publora",
            "list_channels",
            "set_channel_owner",
            "list_ideas",
            "get_idea",
            "add_idea",
            "update_idea",
            "edit_idea",
            "move_idea",
            "remove_idea",
            "list_idea_comments",
            "comment_on_idea",
            "update_idea_comment",
            "remove_idea_comment",
            "list_idea_groups",
            "add_idea_group",
            "rename_idea_group",
            "reorder_idea_groups",
            "remove_idea_group",
            "list_content_tags",
            "add_content_tag",
            "rename_content_tag",
            "remove_content_tag",
            "list_issues",
            "get_issue",
            "add_issue",
            "update_issue",
            "edit_issue",
            "remove_issue",
            "list_issue_comments",
            "comment_on_issue",
            "update_issue_comment",
            "remove_issue_comment",
            "list_projects",
            "get_project",
            "add_project",
            "update_project",
            "edit_project",
            "remove_project",
            "list_companies",
            "get_company",
            "find_company",
            "follow_company",
            "look_up_company",
            "get_company_item",
            "assign_company",
            "remove_company",
            "list_company_leads",
            "link_leads_to_company",
            "unlink_leads_from_company",
            "list_lead_companies",
            "list_subject_tags",
            "add_subject_tag",
            "update_subject_tag",
            "remove_subject_tag",
            "tag_leads",
            "tag_companies",
            "list_publora_keys",
            "add_publora_key",
            "update_publora_key",
            "remove_publora_key",
            "sync_publora_key",
            "list_publora_accounts",
            "set_publora_account_owner",
            "list_issue_labels",
            "add_issue_label",
            "rename_issue_label",
            "remove_issue_label",
            "search_pull_requests",
            "list_issue_pull_requests",
            "link_pull_request",
            "unlink_pull_request",
            "start_pull_request_diff",
            "list_pull_request_diffs",
            "read_diff",
            "read_diff_files",
            "list_viewed_diff_files",
            "mark_diff_files_viewed",
            "read_repository_file",
            "list_pull_request_files",
            "read_diff_progress",
            "list_pull_request_annotations",
            "annotate_pull_request",
            "edit_annotation",
            "resolve_annotation",
            "remove_annotation",
            "reply_to_annotation",
            "edit_annotation_reply",
            "remove_annotation_reply",
            "list_assets",
            "get_asset",
            "get_asset_link",
            "view_asset",
            "add_asset",
            "update_asset",
            "remove_asset",
            "list_skills",
            "use_skill",
            "read_skill_file",
            "create_skill",
            "update_skill",
            "import_skill",
            "set_skill_enabled",
            "remove_skill",
            "set_auto_react",
            "set_auto_repost",
            "set_model",
            "set_effort",
            "set_scheduling",
            "set_advanced",
            "set_auto_run",
            "get_proposal_transcript",
            "set_run_budget",
            "set_posts_per_lead",
            "set_priority_tags",
            "set_daily_limit",
            "download_chrome_extension",
            "check_extension",
            "set_publora_key",
            "list_publora_connections",
            "set_publora_platform",
            "get_knowledge",
            "set_instructions",
            "add_knowledge_folder",
            "remove_knowledge_folder",
            "add_knowledge_file",
            "remove_knowledge_file",
            "add_link",
            "refresh_link",
            "remove_link",
            "record_engagement",
            "record_by_hand_on_activity",
            "list_engagements",
            "delete_engagement",
            "record_response",
            "list_responses",
            "activities_for_comments",
            "complete_replies",
            "record_profile_views",
            "profile_viewers",
            "list_profile_views",
            "list_refs",
            "get_ref",
            "read_ref",
            "add_refs",
            "update_ref",
            "download_asset",
            "list_publications",
            "get_publication",
            "draft_publication",
            "update_publication",
            "edit_publication",
            "add_publication_medium",
            "remove_publication_medium",
            "check_publication",
            "schedule_publication",
            "publish_now",
            "unschedule_publication",
            "get_publication_metrics",
            "get_channel_stats",
            "get_content_insights",
            "get_org_strategy",
            "get_org_strategy_draft",
            "update_org_strategy_draft",
            "set_org_strategy_item",
            "remove_org_strategy_item",
            "discard_org_strategy_draft",
            "publish_org_strategy",
            "get_org_strategy_versions",
            "delete_org_strategy_version",
            "get_member_strategy",
            "get_member_strategy_draft",
            "update_member_strategy_draft",
            "set_member_strategy_item",
            "remove_member_strategy_item",
            "discard_member_strategy_draft",
            "publish_member_strategy",
            "get_member_strategy_versions",
            "delete_member_strategy_version",
            "get_brief",
            "check_text",
            "delete_publication",
            "set_ref_note",
            "tag_ref",
            "remove_ref",
            "review",
            "count_to_review",
            "list_snoozed",
            "snooze_activity",
            "wake_activity",
            "settle_activity",
            "list_archived",
            "archive_activity",
            "unarchive_activity",
            "delete_activity",
            "set_activity_importance",
            "set_activity_tags",
            "research_profile",
            "schedule_engagement",
            "list_schedules",
            "retry_schedule",
            "cancel_schedule",
            "schedule_activities",
            "settle_activities",
            "snooze_activities",
            "archive_activities",
            "cancel_schedules",
            "retry_schedules",
            "cancel_proposals",
        ] {
            assert!(names.iter().any(|name| name == expected), "{expected}");
        }
    }

    #[test]
    fn labels_every_tool() {
        // The chat's labels for the tools, read in as text when the test compiles: each a line
        // of tool.tsx's `LABEL_BY_TOOL` like `["get_account", "Checked your account"],`.
        let labels = include_str!("../../../packages/ui/src/agent/tool.tsx");

        // Every tool of every table the server joins, Claude's and the extension's alike.
        let tools = Server::tool_router()
            + Server::content_router()
            + Server::assets_router()
            + Server::refs_router()
            + Server::publications_router()
            + Server::strategy_router()
            + Server::skills_router()
            + Server::github_router()
            + Server::issues_router()
            + Server::projects_router()
            + Server::pulls_router()
            + Server::annotations_router()
            + Server::companies_router()
            + Server::tagging_router()
            + Server::publora_router()
            + Server::visits_router()
            + Server::stages_router()
            + Server::page_router()
            + Server::chat_router();

        // The tools with no label, which the chat would show by their bare name (`add_issue`
        // rather than "Added an issue"): none.
        let unlabelled: Vec<String> = tools
            .list_all()
            .into_iter()
            .map(|tool| tool.name.to_string())
            .filter(|name| !labels.contains(&format!("[\"{name}\", ")))
            .collect();
        assert!(
            unlabelled.is_empty(),
            "no label in packages/ui/src/agent/tool.tsx for {unlabelled:?}"
        );
    }

    #[tokio::test]
    async fn adds_and_lists_leads_through_the_tools() {
        let (state, refreshes) = cloud_app().await;
        let server = Server::new(Arc::new(state));

        let Json(added) = server
            .add_leads(Parameters(AddLeadsArgs {
                profiles: vec!["linkedin.com/in/jane".into(), "acme.com".into()],
                details: Vec::new(),
            }))
            .await
            .unwrap();
        let Json(listed) = server
            .list_leads(Parameters(search::Query::default()))
            .await
            .unwrap();

        let Json(found) = server
            .find_lead(Parameters(FindLeadArgs {
                profile: "https://eg.linkedin.com/in/Jane/".into(),
            }))
            .await
            .unwrap();

        assert_eq!(added.rejected, ["acme.com"]);
        assert_eq!(listed.leads.len(), 1);
        assert_eq!(found.lead, listed.leads.first().cloned());
        assert_eq!(*refreshes.lock().unwrap(), 1);
    }

    #[tokio::test]
    async fn refuses_to_add_a_blocked_profile_until_it_is_unblocked() {
        let (state, _) = cloud_app().await;
        let server = Server::new(Arc::new(state));
        let add = |profiles: Vec<&str>| {
            server.add_leads(Parameters(AddLeadsArgs {
                profiles: profiles.into_iter().map(String::from).collect(),
                details: Vec::new(),
            }))
        };
        // Jane is a lead, then blocked: she is taken off the leads.
        add(vec!["linkedin.com/in/jane"]).await.unwrap();
        let Json(blocked) = server
            .block_profiles(Parameters(BlockArgs {
                profiles: vec![
                    "https://www.linkedin.com/in/Jane/".into(),
                    "acme.com".into(),
                ],
            }))
            .await
            .unwrap();
        assert_eq!((blocked.removed_leads, blocked.rejected.len()), (1, 1));
        let Json(listed) = server
            .list_leads(Parameters(search::Query::default()))
            .await
            .unwrap();
        assert!(listed.leads.is_empty());

        // Adding her alone fails, saying why; with John, John is added and she is listed.
        let refused = add(vec!["eg.linkedin.com/in/jane"]).await.err().unwrap();
        assert!(refused.contains("is on your blocklist"), "{refused}");
        let Json(mixed) = add(vec!["linkedin.com/in/jane", "linkedin.com/in/john"])
            .await
            .unwrap();
        assert_eq!(mixed.leads.len(), 1);
        assert_eq!(mixed.blocked, ["linkedin.com/in/jane"]);

        let Json(listed) = server.list_blocklist().await.unwrap();
        assert_eq!(listed.blocked.len(), 1);
        let Json(unblocked) = server
            .unblock_profile(Parameters(FindLeadArgs {
                profile: "linkedin.com/in/jane".into(),
            }))
            .await
            .unwrap();
        assert!(unblocked.removed);
        assert!(add(vec!["linkedin.com/in/jane"]).await.is_ok());
    }

    #[tokio::test]
    async fn explains_failures_as_tool_errors() {
        let (state, _) = cloud_app().await;
        let server = Server::new(Arc::new(state));

        // `.err()` rather than `unwrap_err()`: the tools' success types are not Debug.
        let error = server.run_now().await.err();
        let missing = server
            .get_run(Parameters(RunArgs {
                run_id: "nope".into(),
            }))
            .await
            .err();

        assert_eq!(
            error.as_deref(),
            Some("add your Apify API token in Settings first")
        );
        assert_eq!(missing.as_deref(), Some("no run with id nope"));
    }

    // A reply by jane, the lead, to the user's comment on her post, sent as the extension sends
    // it, and read back as Claude lists it: the comment, known only from the notification, is
    // recorded too, and the reply's fields sit beside the others.
    #[tokio::test]
    async fn records_and_lists_a_response_through_the_tools() {
        use crate::models::activities::Kind as ActivityKind;
        use crate::models::engagements::ByHand;

        let (state, _) = crate::state::tests::cloud_with_proposals().await;
        // The user replied to jane's comment "a" on Acme's post 9, as the extension saw it.
        let replied = state
            .record_by_hand_on_activity(
                ActivityKind::Comment,
                "a",
                ByHand::Comment {
                    text: "Well said, Jane!".to_string(),
                    urn: Some("urn:li:comment:(activity:9,9001)".to_string()),
                },
            )
            .await
            .unwrap();
        let post = replied[0].activity.id.clone();
        let server = Server::new(Arc::new(state));
        let notified: Notified = serde_json::from_value(serde_json::json!({
            "commentUrn": "urn:li:comment:(activity:9,9001)",
            "commentText": "Well said, Jane!",
            "response": {
                "part": "reply",
                "text": "Thanks!",
                "urn": "urn:li:comment:(activity:9,9002)"
            },
            "by": { "name": "Jane", "url": "https://www.linkedin.com/in/jane/" },
            "madeAt": 5000
        }))
        .unwrap();

        let Json(recorded) = server.record_response(Parameters(notified)).await.unwrap();
        let Json(listed) = server
            .list_responses(Parameters(ActivityItemArgs {
                activity_id: post.clone(),
            }))
            .await
            .unwrap();

        assert_eq!(recorded.activities.len(), 1);
        let comment = &recorded.activities[0].engagements[0];
        let mut response = serde_json::to_value(&listed.responses).unwrap();
        response[0]["createdAt"] = serde_json::json!(0);
        assert_eq!(
            response,
            serde_json::json!([{
                "id": listed.responses[0].id,
                "engagementId": comment.id,
                "part": "reply",
                "text": "Thanks!",
                "urn": "urn:li:comment:(activity:9,9002)",
                "by": { "name": "Jane", "url": "https://www.linkedin.com/in/jane" },
                "byLead": true,
                "madeAt": 5000,
                "createdAt": 0
            }])
        );
    }

    #[tokio::test]
    async fn caps_a_page_of_activity() {
        let (state, _) = cloud_app().await;
        let server = Server::new(Arc::new(state));

        let Json(page) = server
            .get_activity(Parameters(ActivityArgs {
                kind: Some(Kind::Comment),
                lead_ids: None,
                importance: None,
                cursor: None,
                limit: Some(10_000),
            }))
            .await
            .unwrap();

        assert!(page.activities.is_empty());
        assert_eq!(page.next, None);
    }

    #[test]
    fn tells_claude_desktop_how_to_start_the_bridge() {
        let connection = connection().unwrap();
        let config: serde_json::Value = serde_json::from_str(&connection.claude_desktop).unwrap();
        // Under this copy's own name: "xsocial-dev" in a debug build such as the tests'.
        let entry = &config["mcpServers"][channel::CURRENT.claude_server()];

        assert_eq!(entry["args"], serde_json::json!(["--mcp"]));
        let executable = std::env::current_exe().unwrap();
        assert_eq!(entry["command"], executable.to_string_lossy().as_ref());
    }
}
