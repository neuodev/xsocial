//! Moving a member's local database into an org (docs/cloud.md, §5): the tables the desktop
//! sends, in the order it sends them ([`Table`]), each row as it sends it, in its own columns
//! (the desktop's names, in camelCase), and the checks the API holds each row to before it lands
//! ([`Lead::prepare_for_import`], …). A row that cannot land as it is (a blocklisted link that is no
//! LinkedIn profile, a tag name too long) is not imported, with why; one that can, with a little
//! tidying (a blank name as none, a run the app quit mid-way as failed), is tidied.
//!
//! The desktop builds these from its rows (its `import.rs`) and the API reads them (its
//! `imports.rs`): one shape for both, so they cannot disagree on it.
//!
//! The importer's chats, their messages and images, and what the agent knows them by (the links
//! they saved and the files they uploaded) move too, as the importer's own. What is not here
//! stays behind: launch-at-login stays on the device, the folders' paths move on the desktop's
//! own sync (its knowledge.rs, `sync_folders`); the settings move apart, as one object (the API's
//! imports.rs, `settings`).

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::activities::{Importance, Kind as ActivityKind};
use crate::engagements::{Content, MAX_COMMENT_CHARS, Part, Reaction, Source as EngagementSource};
use crate::leads::canonical_url;
use crate::messages::{IMAGE_TYPES, Role, ToolStatus};
use crate::priority::Tier;
use crate::proposals::{Action, Kind as ProposalKind, Status as ProposalStatus};
use crate::refs::{filled, is_post_urn};
use crate::runs::{Status as RunStatus, Trigger};
use crate::schedules::Status as ScheduleStatus;
use crate::scrapes::{Source as ScrapeSource, Status as ScrapeStatus};
use crate::text_enum;

/// A local table the desktop sends, in the order it sends them: each after those its rows point
/// at, so what a row points at has landed (or been mapped, or skipped) before it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Table {
    Leads,
    Blocklist,
    Tags,
    Notes,
    Runs,
    Scrapes,
    Usage,
    Researches,
    Activities,
    ActivityTags,
    Proposals,
    Choices,
    Transcripts,
    Engagements,
    Schedules,
    Responses,
    ProfileViews,
    Refs,
    Chats,
    Messages,
    MessageImages,
    Links,
    Files,
}

text_enum!(Table {
    Leads => "leads",
    Blocklist => "blocklist",
    Tags => "tags",
    Notes => "notes",
    Runs => "runs",
    Scrapes => "scrapes",
    Usage => "usage",
    Researches => "researches",
    Activities => "activities",
    ActivityTags => "activity-tags",
    Proposals => "proposals",
    Choices => "choices",
    Transcripts => "transcripts",
    Engagements => "engagements",
    Schedules => "schedules",
    Responses => "responses",
    ProfileViews => "profile-views",
    Refs => "refs",
    Chats => "chats",
    Messages => "messages",
    MessageImages => "message-images",
    Links => "links",
    Files => "files",
});

impl Table {
    /// Every table, in the order the desktop sends them.
    pub const ALL: [Table; 23] = [
        Table::Leads,
        Table::Blocklist,
        Table::Tags,
        Table::Notes,
        Table::Runs,
        Table::Scrapes,
        Table::Usage,
        Table::Researches,
        Table::Activities,
        Table::ActivityTags,
        Table::Proposals,
        Table::Choices,
        Table::Transcripts,
        Table::Engagements,
        Table::Schedules,
        Table::Responses,
        Table::ProfileViews,
        Table::Refs,
        Table::Chats,
        Table::Messages,
        Table::MessageImages,
        Table::Links,
        Table::Files,
    ];

    /// The fields of its rows that point at another table's rows, and which: a note's `leadId`
    /// at a lead. The API points each at the org's row it landed as.
    pub fn parents(self) -> &'static [(&'static str, Table)] {
        match self {
            Table::Notes | Table::ProfileViews => &[("leadId", Table::Leads)],
            Table::Scrapes => &[("runId", Table::Runs), ("leadId", Table::Leads)],
            Table::Usage => &[("runId", Table::Runs)],
            Table::Activities => &[("leadId", Table::Leads), ("scrapeId", Table::Scrapes)],
            Table::ActivityTags => &[("activityId", Table::Activities), ("tagId", Table::Tags)],
            Table::Proposals => &[("activityId", Table::Activities)],
            Table::Choices | Table::Transcripts => &[("proposalId", Table::Proposals)],
            Table::Engagements => &[("activityId", Table::Activities)],
            Table::Schedules => &[
                ("proposalId", Table::Proposals),
                ("engagementId", Table::Engagements),
            ],
            Table::Responses => &[("engagementId", Table::Engagements)],
            Table::Messages => &[("chatId", Table::Chats)],
            Table::MessageImages => &[("messageId", Table::Messages)],
            Table::Leads
            | Table::Blocklist
            | Table::Tags
            | Table::Runs
            | Table::Researches
            | Table::Refs
            | Table::Chats
            | Table::Links
            | Table::Files => &[],
        }
    }

    /// The fields of its rows that point at another table's row, but which a row stands
    /// without: pointed at the org's row as [`Table::parents`] are, and cleared when that row
    /// was not imported. A message showing a proposal's card lands without it when the proposal
    /// did not.
    pub fn loose(self) -> &'static [(&'static str, Table)] {
        match self {
            Table::Messages => &[("proposalId", Table::Proposals)],
            _ => &[],
        }
    }
}

/// Why a run or scrape still running when the app quit is imported as failed.
pub const QUIT: &str = "the app quit while it ran";

/// Why a part being sent when the app quit is imported as failed: it may or may not be on
/// LinkedIn.
pub const CUT_SHORT: &str =
    "sending it was cut short: check LinkedIn before you retry, it may be there already";

/// Why something that failed with no reason recorded is imported as failed.
const NO_REASON: &str = "it failed, with no reason recorded";

/// A local lead.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Lead {
    pub id: String,
    pub linkedin_url: String,
    pub name: Option<String>,
    pub picture_url: Option<String>,
    pub headline: Option<String>,
    pub location: Option<String>,
    pub looked_up_at: Option<i64>,
    pub created_at: i64,
    pub removed_at: Option<i64>,
}

impl Lead {
    /// As it lands: its profile as the API writes one (`canonical_url`), blank details as none.
    /// Not imported when its link is no LinkedIn profile.
    pub fn prepare_for_import(self) -> Result<Self, String> {
        Ok(Self {
            linkedin_url: profile(&self.linkedin_url)?,
            name: filled(self.name),
            picture_url: filled(self.picture_url),
            headline: filled(self.headline),
            location: filled(self.location),
            ..self
        })
    }
}

/// A local blocklisted profile (the org's blacklist).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Blocked {
    pub id: String,
    pub linkedin_url: String,
    pub created_at: i64,
}

impl Blocked {
    /// As it lands: its profile as the API writes one; not imported when it is no LinkedIn
    /// profile.
    pub fn prepare_for_import(self) -> Result<Self, String> {
        Ok(Self {
            linkedin_url: profile(&self.linkedin_url)?,
            ..self
        })
    }
}

/// A local tag.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Tag {
    pub id: String,
    pub name: String,
    pub description: String,
    pub priority: Option<i64>,
    pub created_at: i64,
    pub updated_at: i64,
}

impl Tag {
    /// As it lands: its name and description trimmed; not imported when they break a tag's
    /// rules (`tags::check`: a name of at most 40 characters, a description).
    pub fn prepare_for_import(self) -> Result<Self, String> {
        if let Some(problem) = crate::tags::check(&self.name, &self.description) {
            return Err(problem);
        }
        Ok(Self {
            name: self.name.trim().to_string(),
            description: self.description.trim().to_string(),
            ..self
        })
    }
}

/// A local note on a lead.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Note {
    pub id: String,
    pub lead_id: String,
    pub text: String,
    pub created_at: i64,
}

impl Note {
    /// As it lands: trimmed; not imported when blank.
    pub fn prepare_for_import(self) -> Result<Self, String> {
        let text = filled(Some(self.text)).ok_or("the note is blank")?;
        Ok(Self { text, ..self })
    }
}

/// A local run.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Run {
    pub id: String,
    pub trigger: Trigger,
    pub slot: Option<String>,
    pub status: RunStatus,
    pub planned: Option<i64>,
    /// The leads it planned by tier: `{ "fresh": 3, "active": 10, … }`.
    pub planned_tiers: Option<Value>,
    pub started_at: i64,
    pub finished_at: Option<i64>,
}

impl Run {
    /// As it lands: one still running, which the app quit mid-way, as failed then.
    pub fn prepare_for_import(self) -> Result<Self, String> {
        if self.status != RunStatus::Running {
            return Ok(self);
        }
        Ok(Self {
            status: RunStatus::Failed,
            finished_at: Some(self.started_at),
            ..self
        })
    }
}

/// A local scrape: one source of one lead checked in a run.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Scrape {
    pub id: String,
    pub run_id: String,
    pub lead_id: String,
    pub source: ScrapeSource,
    pub status: ScrapeStatus,
    pub apify_run_id: Option<String>,
    pub found: Option<i64>,
    pub added: Option<i64>,
    pub error: Option<String>,
    pub cost_usd: Option<f64>,
    pub tier: Option<Tier>,
    pub started_at: i64,
    pub finished_at: Option<i64>,
}

impl Scrape {
    /// As it lands: one still running, which the app quit mid-way, failed with why ([`QUIT`]);
    /// one failed with no reason, with one.
    pub fn prepare_for_import(self) -> Result<Self, String> {
        let error = filled(self.error);
        Ok(match self.status {
            ScrapeStatus::Running => Self {
                status: ScrapeStatus::Failed,
                error: Some(QUIT.to_string()),
                finished_at: Some(self.started_at),
                ..self
            },
            ScrapeStatus::Failed => Self {
                error: error.or_else(|| Some(NO_REASON.to_string())),
                ..self
            },
            ScrapeStatus::Succeeded => Self { error, ..self },
        })
    }
}

/// A local run's legacy spending on one source, from before scrapes kept their own.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Usage {
    pub id: String,
    pub run_id: String,
    pub source: ScrapeSource,
    pub leads: i64,
    pub active: i64,
    pub budget: i64,
    pub returned: i64,
    pub cost_usd: Option<f64>,
    pub created_at: i64,
}

impl Usage {
    /// As it lands, as it is.
    pub fn prepare_for_import(self) -> Result<Self, String> {
        Ok(self)
    }
}

/// A local research of a profile.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Research {
    pub id: String,
    pub profile_url: String,
    pub details: bool,
    pub posts: i64,
    pub comments: i64,
    pub returned: i64,
    pub cost_usd: Option<f64>,
    pub created_at: i64,
}

impl Research {
    /// As it lands: its profile as the API writes one; not imported when it is no LinkedIn
    /// profile.
    pub fn prepare_for_import(self) -> Result<Self, String> {
        Ok(Self {
            profile_url: profile(&self.profile_url)?,
            ..self
        })
    }
}

/// A local activity of a lead, with its Apify item (`raw`), which goes to R2.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Activity {
    pub id: String,
    pub lead_id: String,
    pub scrape_id: String,
    pub kind: ActivityKind,
    pub external_id: String,
    pub url: String,
    pub text: Option<String>,
    pub occurred_at: Option<i64>,
    pub target_url: Option<String>,
    pub target_text: Option<String>,
    pub target_author: Option<String>,
    pub target_author_picture: Option<String>,
    pub target_author_url: Option<String>,
    pub raw: Value,
    pub share_id: Option<String>,
    pub thread_id: Option<String>,
    pub counted_at: Option<i64>,
    pub reaction_count: Option<i64>,
    pub comment_count: Option<i64>,
    pub share_count: Option<i64>,
    pub like_count: Option<i64>,
    pub celebrate_count: Option<i64>,
    pub support_count: Option<i64>,
    pub love_count: Option<i64>,
    pub insightful_count: Option<i64>,
    pub funny_count: Option<i64>,
    pub summary: Option<String>,
    pub importance: Option<Importance>,
    pub settled_at: Option<i64>,
    pub snoozed_until: Option<i64>,
    pub created_at: i64,
}

impl Activity {
    /// As it lands: a blank summary as none. Not imported with no LinkedIn id or link.
    pub fn prepare_for_import(self) -> Result<Self, String> {
        if self.external_id.is_empty() || self.url.is_empty() {
            return Err("the activity has no LinkedIn id or link".to_string());
        }
        Ok(Self {
            summary: filled(self.summary),
            ..self
        })
    }
}

/// A local tag of an activity. Its key is the two ids, `<activity>:<tag>` ([`Self::key`]).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ActivityTag {
    pub activity_id: String,
    pub tag_id: String,
}

impl ActivityTag {
    /// What it is told by, as [`Table::ActivityTags`] rows are: "a1b2…:c3d4…".
    pub fn key(&self) -> String {
        format!("{}:{}", self.activity_id, self.tag_id)
    }

    /// As it lands, as it is.
    pub fn prepare_for_import(self) -> Result<Self, String> {
        Ok(self)
    }
}

/// A local proposal.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Proposal {
    pub id: String,
    pub activity_id: String,
    pub kind: ProposalKind,
    pub status: ProposalStatus,
    pub error: Option<String>,
    pub suggested_reaction: Option<Reaction>,
    pub suggested_action: Option<Action>,
    pub suggestion_reason: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
}

impl Proposal {
    /// As it lands: one failed with no reason, with one; a suggestion missing a part (or a
    /// reply's) as none.
    pub fn prepare_for_import(self) -> Result<Self, String> {
        let error = match self.status {
            ProposalStatus::Failed => filled(self.error).or_else(|| Some(NO_REASON.to_string())),
            ProposalStatus::Writing | ProposalStatus::Written | ProposalStatus::Cancelled => None,
        };
        let reason = filled(self.suggestion_reason);
        let whole = self.kind == ProposalKind::Comment
            && self.suggested_reaction.is_some()
            && self.suggested_action.is_some()
            && reason.is_some();
        Ok(Self {
            error,
            suggested_reaction: self.suggested_reaction.filter(|_| whole),
            suggested_action: self.suggested_action.filter(|_| whole),
            suggestion_reason: reason.filter(|_| whole),
            ..self
        })
    }
}

/// A local choice Claude proposed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Choice {
    pub id: String,
    pub proposal_id: String,
    pub position: i64,
    pub text: String,
    pub reason: String,
    pub pick: bool,
}

impl Choice {
    /// As it lands; not imported outside positions 1 to 3, with no text, or when longer than
    /// LinkedIn takes ([`MAX_COMMENT_CHARS`]).
    pub fn prepare_for_import(self) -> Result<Self, String> {
        if !(1..=3).contains(&self.position) {
            return Err(format!("position {} is not 1, 2 or 3", self.position));
        }
        if self.text.trim().is_empty() {
            return Err("the choice has no text".to_string());
        }
        if self.text.chars().count() > MAX_COMMENT_CHARS {
            return Err(format!(
                "the choice is longer than LinkedIn's {MAX_COMMENT_CHARS} characters"
            ));
        }
        Ok(self)
    }
}

/// A local transcript of how Claude wrote a proposal, which goes to R2. Told by its proposal's
/// id.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Transcript {
    pub proposal_id: String,
    pub body: Value,
    pub created_at: i64,
}

impl Transcript {
    /// As it lands, as it is.
    pub fn prepare_for_import(self) -> Result<Self, String> {
        Ok(self)
    }
}

/// A local engagement, the importer's own.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Engagement {
    pub id: String,
    pub activity_id: String,
    pub part: Part,
    pub reaction: Option<Reaction>,
    pub text: Option<String>,
    pub linkedin_urn: Option<String>,
    pub source: EngagementSource,
    pub made_at: i64,
    pub undone_at: Option<i64>,
    pub created_at: i64,
}

impl Engagement {
    /// As it lands: a blank URN as none, a comment's text trimmed. Not imported when its content
    /// is not its part's (a reaction with no kind, a comment with no text: `Content`), a reaction
    /// alone is taken back, or a schedule's repost or comment has no URN (Publora always answers
    /// one).
    pub fn prepare_for_import(self) -> Result<Self, String> {
        let trimmed_urn = filled(self.linkedin_urn);
        let trimmed_text = filled(self.text);
        if Content::from_columns(self.part, self.reaction, trimmed_text.clone()).is_none() {
            return Err(format!(
                "the {} doesn't hold what one does",
                self.part.as_str()
            ));
        }
        if self.undone_at.is_some() && self.part != Part::Reaction {
            return Err("only a reaction is taken back".to_string());
        }
        let is_app_post_without_urn = self.source == EngagementSource::Schedule
            && self.part != Part::Reaction
            && trimmed_urn.is_none();
        if is_app_post_without_urn {
            return Err("a repost or comment the app sent has no URN".to_string());
        }
        Ok(Self {
            linkedin_urn: trimmed_urn,
            text: trimmed_text,
            ..self
        })
    }
}

/// A local schedule, the importer's own.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Schedule {
    pub id: String,
    pub proposal_id: String,
    pub part: Part,
    pub reaction: Option<Reaction>,
    pub text: Option<String>,
    pub due_at: i64,
    pub status: ScheduleStatus,
    pub engagement_id: Option<String>,
    pub error: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
}

impl Schedule {
    /// As it lands: one being sent when the app quit, failed with why ([`CUT_SHORT`]); one
    /// failed with no reason, with one. Not imported when its comment is longer than LinkedIn
    /// takes.
    pub fn prepare_for_import(self) -> Result<Self, String> {
        if self
            .text
            .as_ref()
            .is_some_and(|text| text.chars().count() > MAX_COMMENT_CHARS)
        {
            return Err(format!(
                "the comment is longer than LinkedIn's {MAX_COMMENT_CHARS} characters"
            ));
        }
        let (status, error) = match self.status {
            ScheduleStatus::Sending => (ScheduleStatus::Failed, Some(CUT_SHORT.to_string())),
            ScheduleStatus::Failed => (
                ScheduleStatus::Failed,
                filled(self.error).or_else(|| Some(NO_REASON.to_string())),
            ),
            status => (status, None),
        };
        Ok(Self {
            status,
            error,
            ..self
        })
    }
}

/// A local response to one of the importer's comments.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Response {
    pub id: String,
    pub engagement_id: String,
    /// `reaction` or `reply`.
    pub part: String,
    pub reaction: Option<Reaction>,
    pub text: Option<String>,
    pub linkedin_urn: Option<String>,
    pub by_name: String,
    pub by_url: Option<String>,
    pub made_at: i64,
    pub created_at: i64,
}

impl Response {
    /// As it lands: a blank profile or URN as none, its texts trimmed. Not imported when it is
    /// neither a reaction (with no text, URN) nor a reply (its text and URN, no reaction), or no
    /// one's.
    ///
    /// | part     | reaction | text      | URN | imported |
    /// | -------- | -------- | --------- | --- | -------- |
    /// | reaction | any      | none      | any | yes      |
    /// | reply    | none     | "Thanks!" | yes | yes      |
    /// | reply    | none     | "  "      | yes | no       |
    /// | reply    | like     | "Thanks!" | yes | no       |
    pub fn prepare_for_import(self) -> Result<Self, String> {
        let trimmed_urn = filled(self.linkedin_urn);
        let trimmed_text = filled(self.text);
        let trimmed_name = self.by_name.trim().to_string();
        let is_whole_response = match self.part.as_str() {
            "reaction" => trimmed_text.is_none(),
            "reply" => trimmed_urn.is_some() && trimmed_text.is_some() && self.reaction.is_none(),
            _ => false,
        };
        if !is_whole_response || trimmed_name.is_empty() {
            return Err("the response is neither a whole reaction nor a whole reply".to_string());
        }
        Ok(Self {
            linkedin_urn: trimmed_urn,
            text: trimmed_text,
            by_name: trimmed_name,
            by_url: filled(self.by_url),
            ..self
        })
    }
}

/// A local view of the importer's profile by a lead.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProfileView {
    pub id: String,
    pub lead_id: String,
    pub viewed_at: i64,
    pub precision: i64,
    pub headline: Option<String>,
    pub created_at: i64,
}

impl ProfileView {
    /// As it lands: a blank headline as none.
    pub fn prepare_for_import(self) -> Result<Self, String> {
        Ok(Self {
            headline: filled(self.headline),
            ..self
        })
    }
}

/// A local ref: a post saved for Claude to learn from.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Ref {
    pub id: String,
    pub urn: String,
    pub url: String,
    pub author_name: Option<String>,
    pub author_url: Option<String>,
    pub author_picture_url: Option<String>,
    pub author_headline: Option<String>,
    pub context: Option<String>,
    pub text: Option<String>,
    /// Its images and video, a JSON array.
    pub media: Value,
    pub reactions: Option<i64>,
    pub comments: Option<i64>,
    pub reposts: Option<i64>,
    pub posted_at: Option<i64>,
    pub precision: Option<i64>,
    pub page_url: String,
    pub note: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
}

impl Ref {
    /// As it lands: blank details as none. Not imported when it names no post the API keeps
    /// (`refs::is_post_urn`).
    pub fn prepare_for_import(self) -> Result<Self, String> {
        if !is_post_urn(&self.urn) {
            return Err(format!("{} names no post", self.urn));
        }
        Ok(Self {
            author_name: filled(self.author_name),
            author_url: filled(self.author_url),
            author_picture_url: filled(self.author_picture_url),
            author_headline: filled(self.author_headline),
            context: filled(self.context),
            text: filled(self.text),
            note: filled(self.note),
            media: if self.media.is_array() {
                self.media
            } else {
                Value::Array(Vec::new())
            },
            ..self
        })
    }
}

/// A local chat with the agent, the importer's own. Its Claude Code session, when it has one,
/// is on the device the import comes from, which the API names beside it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Chat {
    pub id: String,
    pub title: Option<String>,
    pub session_id: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
}

impl Chat {
    /// As it lands: a blank title or session as none.
    pub fn prepare_for_import(self) -> Result<Self, String> {
        Ok(Self {
            title: filled(self.title),
            session_id: filled(self.session_id),
            ..self
        })
    }
}

/// A local message of a chat.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Message {
    pub id: String,
    pub chat_id: String,
    pub role: Role,
    pub text: String,
    /// What the agent gave a tool, as JSON; only for a tool.
    pub tool_input: Option<Value>,
    pub tool_status: Option<ToolStatus>,
    pub tool_output: Option<String>,
    pub proposal_id: Option<String>,
    pub page_title: Option<String>,
    pub page_url: Option<String>,
    pub created_at: i64,
}

impl Message {
    /// As it lands: a tool's fields only on a tool (one with no input as given `{}`, one still
    /// running when the app quit as failed), and a page only whole. Not imported with no text.
    ///
    /// ```text
    /// tool "list_leads", running, no input → failed, input {}
    /// user "Hi", page title "Jane" and no address → no page
    /// ```
    pub fn prepare_for_import(self) -> Result<Self, String> {
        if self.text.trim().is_empty() {
            return Err("the message is empty".to_string());
        }
        let tool = self.role == Role::Tool;
        let status = match self.tool_status {
            Some(ToolStatus::Running) | None => ToolStatus::Failed,
            Some(status) => status,
        };
        let input = self
            .tool_input
            .filter(|input| !input.is_null())
            .unwrap_or_else(|| Value::Object(Default::default()));
        let (page_title, page_url) = match (filled(self.page_title), filled(self.page_url)) {
            (Some(title), Some(url)) => (Some(title), Some(url)),
            _ => (None, None),
        };
        Ok(Self {
            tool_input: tool.then_some(input),
            tool_status: tool.then_some(status),
            tool_output: self.tool_output.filter(|_| tool),
            proposal_id: filled(self.proposal_id),
            page_title,
            page_url,
            ..self
        })
    }
}

/// A local image sent with a message, its bytes in base64 (`data`), which go to R2.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct MessageImage {
    pub id: String,
    pub message_id: String,
    pub position: i64,
    pub media_type: String,
    pub data: String,
}

impl MessageImage {
    /// As it lands; not imported when Claude reads no image of its type, or it has no bytes.
    pub fn prepare_for_import(self) -> Result<Self, String> {
        if !IMAGE_TYPES.contains(&self.media_type.as_str()) {
            return Err(format!("Claude reads no image of type {}", self.media_type));
        }
        if self.data.is_empty() || self.position < 0 {
            return Err("the image has no bytes".to_string());
        }
        Ok(self)
    }
}

/// A local link: a page the importer gave the agent, with the page as saved (`data`, its
/// bytes in base64, read from the knowledge folder), which goes to R2; `None` when the saved
/// page is gone from the disk.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Link {
    pub id: String,
    pub url: String,
    pub title: Option<String>,
    /// The saved page's file name, "<id>.md", or "<id>.pdf" for a PDF.
    pub file: String,
    pub fetched_at: i64,
    pub created_at: i64,
    pub data: Option<String>,
}

impl Link {
    /// As it lands: a blank title as none, its file "<id>.md" or "<id>.pdf". Not imported when
    /// its address is no web page's or its saved page is gone.
    pub fn prepare_for_import(self) -> Result<Self, String> {
        let url = self.url.trim().to_string();
        if !(url.starts_with("https://") || url.starts_with("http://")) {
            return Err(format!("{url} is no web page's address"));
        }
        if self.data.as_deref().is_none_or(str::is_empty) {
            return Err("its saved page is gone from the disk".to_string());
        }
        Ok(Self {
            file: format!("{}.{}", self.id, self.extension()),
            title: filled(self.title),
            url,
            ..self
        })
    }

    /// The kind of file its page is saved as: "pdf", or "md".
    pub fn extension(&self) -> &str {
        if self.file.ends_with(".pdf") {
            "pdf"
        } else {
            "md"
        }
    }
}

/// A file the importer uploaded for the agent, read from the knowledge folder, its bytes in
/// base64 (`data`), which go to R2. Told by its name.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct File {
    pub name: String,
    pub data: String,
}

impl File {
    /// As it lands; not imported when its name is no plain file's (no folder, not hidden, 1 to
    /// 255 characters) or it is empty.
    ///
    /// ```text
    /// "cv.pdf" → kept; ".env", "notes/cv.md" → not imported
    /// ```
    pub fn prepare_for_import(self) -> Result<Self, String> {
        if !is_plain_name(&self.name) {
            return Err(format!("{} is no plain file name", self.name));
        }
        if self.data.is_empty() {
            return Err("the file is empty".to_string());
        }
        Ok(self)
    }
}

/// Whether `name` is a plain file's, as the API keeps a member's files: 1 to 255 characters, no
/// folder, nothing hidden. "cv.pdf" is; "../cv.pdf", "a/b.md" and ".env" are not.
pub fn is_plain_name(name: &str) -> bool {
    !name.is_empty()
        && name.chars().count() <= 255
        && !name.contains('/')
        && !name.contains('\\')
        && !name.starts_with('.')
}

/// The importer's local settings, as their desktop reads them, which the API splits as it
/// keeps them (docs/cloud.md, §2): the org's (only for an org with none of its own yet), the
/// importer's own (only while they have none in it), and the org's secrets (each only while the
/// org has none). Launch at login stays on the device; the knowledge folders' paths move on the
/// desktop's own sync, not here.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Settings {
    pub run_budget_cents: u32,
    pub collect_comments: bool,
    /// When the automatic runs were last turned on (0 for always); `None` while they are off.
    pub auto_run_since: Option<i64>,
    pub importance: crate::settings::ImportanceLevels,
    pub instructions: Option<String>,
    pub model: crate::settings::Model,
    pub effort: crate::settings::Effort,
    pub daily_limit: Option<u32>,
    pub auto_react: bool,
    pub auto_repost: bool,
    pub scheduling: bool,
    pub advanced: bool,
    pub publora_platform: Option<String>,
    pub apify_token: Option<String>,
    pub publora_key: Option<String>,
}

/// `link` as a lead's profile is written (`canonical_url`), or why it is none.
fn profile(link: &str) -> Result<String, String> {
    canonical_url(link).ok_or_else(|| format!("not a LinkedIn profile: {link}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn sends_each_table_after_those_it_points_at() {
        for table in Table::ALL {
            for (_, parent) in table.parents().iter().chain(table.loose()) {
                assert!(*parent < table, "{table:?} after {parent:?}");
            }
        }
    }

    #[test]
    fn imports_a_lead_with_its_profile_written_as_the_api_writes_one() {
        let lead = Lead {
            id: "l".to_string(),
            linkedin_url: "linkedin.com/in/jane-doe/".to_string(),
            name: Some("  ".to_string()),
            picture_url: None,
            headline: Some(" CTO ".to_string()),
            location: None,
            looked_up_at: None,
            created_at: 1,
            removed_at: None,
        };

        let prepared_lead = lead.clone().prepare_for_import().unwrap();
        assert_eq!(
            prepared_lead.linkedin_url,
            "https://www.linkedin.com/in/jane-doe"
        );
        assert_eq!(
            (prepared_lead.name, prepared_lead.headline.as_deref()),
            (None, Some("CTO"))
        );
        let lead_elsewhere = Lead {
            linkedin_url: "https://example.com/jane".to_string(),
            ..lead
        };
        assert_eq!(
            lead_elsewhere.prepare_for_import().unwrap_err(),
            "not a LinkedIn profile: https://example.com/jane"
        );
    }

    #[test]
    fn leaves_out_a_tag_that_breaks_a_tags_rules() {
        let tag = |name: &str| Tag {
            id: "t".to_string(),
            name: name.to_string(),
            description: " Hiring. ".to_string(),
            priority: None,
            created_at: 1,
            updated_at: 1,
        };

        assert_eq!(
            tag(" Job post ").prepare_for_import().unwrap().name,
            "Job post"
        );
        assert_eq!(
            tag(" Job post ").prepare_for_import().unwrap().description,
            "Hiring."
        );
        assert!(tag(&"a".repeat(41)).prepare_for_import().is_err());
    }

    #[test]
    fn leaves_out_a_choice_that_breaks_a_choices_rules() {
        let choice = |position: i64, text: &str| Choice {
            id: "c".to_string(),
            proposal_id: "p".to_string(),
            position,
            text: text.to_string(),
            reason: "Asks.".to_string(),
            pick: true,
        };

        assert!(choice(3, "Congrats!").prepare_for_import().is_ok());
        assert_eq!(
            choice(4, "Congrats!").prepare_for_import().unwrap_err(),
            "position 4 is not 1, 2 or 3"
        );
        assert_eq!(
            choice(1, "  ").prepare_for_import().unwrap_err(),
            "the choice has no text"
        );
        assert!(
            choice(1, &"é".repeat(MAX_COMMENT_CHARS + 1))
                .prepare_for_import()
                .is_err()
        );
    }

    #[test]
    fn fails_what_the_app_quit_in_the_middle_of() {
        let scrape = Scrape {
            id: "s".to_string(),
            run_id: "r".to_string(),
            lead_id: "l".to_string(),
            source: ScrapeSource::Posts,
            status: ScrapeStatus::Running,
            apify_run_id: None,
            found: None,
            added: None,
            error: None,
            cost_usd: None,
            tier: None,
            started_at: 5,
            finished_at: None,
        };
        let prepared_scrape = scrape.clone().prepare_for_import().unwrap();
        assert_eq!(
            (
                prepared_scrape.status,
                prepared_scrape.error.as_deref(),
                prepared_scrape.finished_at
            ),
            (ScrapeStatus::Failed, Some(QUIT), Some(5))
        );
        let failed_scrape = Scrape {
            status: ScrapeStatus::Failed,
            error: Some(" ".to_string()),
            finished_at: Some(6),
            ..scrape
        };
        assert_eq!(
            failed_scrape.prepare_for_import().unwrap().error.as_deref(),
            Some(NO_REASON)
        );

        let schedule = Schedule {
            id: "x".to_string(),
            proposal_id: "p".to_string(),
            part: Part::Reaction,
            reaction: Some(Reaction::Like),
            text: None,
            due_at: 1,
            status: ScheduleStatus::Sending,
            engagement_id: None,
            error: None,
            created_at: 1,
            updated_at: 1,
        };
        let prepared_schedule = schedule.prepare_for_import().unwrap();
        assert_eq!(
            (prepared_schedule.status, prepared_schedule.error.as_deref()),
            (ScheduleStatus::Failed, Some(CUT_SHORT))
        );
    }

    #[test]
    fn keeps_a_suggestion_only_whole() {
        let proposal = Proposal {
            id: "p".to_string(),
            activity_id: "a".to_string(),
            kind: ProposalKind::Comment,
            status: ProposalStatus::Written,
            error: Some("stale".to_string()),
            suggested_reaction: Some(Reaction::Like),
            suggested_action: Some(Action::None),
            suggestion_reason: Some(" ".to_string()),
            created_at: 1,
            updated_at: 1,
        };

        let prepared_proposal = proposal.prepare_for_import().unwrap();
        assert_eq!(
            prepared_proposal.error, None,
            "only a failed proposal says why"
        );
        assert_eq!(
            (
                prepared_proposal.suggested_reaction,
                prepared_proposal.suggested_action
            ),
            (None, None)
        );
    }

    #[test]
    fn reads_a_row_as_the_desktop_sends_it_and_nothing_more() {
        let note = json!({ "id": "n", "leadId": "l", "text": "Met at a fair.", "createdAt": 1 });
        assert!(serde_json::from_value::<Note>(note.clone()).is_ok());
        let mut more = note;
        more["memberId"] = json!("someone");
        assert!(serde_json::from_value::<Note>(more).is_err());
        assert_eq!(
            serde_json::to_value(Table::ProfileViews).unwrap(),
            "profile-views"
        );
    }

    /// Jane's comment "Well said!", made by hand, as an import gives it.
    fn jane_comment() -> Engagement {
        Engagement {
            id: "e".to_string(),
            activity_id: "a".to_string(),
            part: Part::Comment,
            reaction: None,
            text: Some(" Well said! ".to_string()),
            linkedin_urn: Some(" ".to_string()),
            source: EngagementSource::Manual,
            made_at: 1,
            undone_at: None,
            created_at: 1,
        }
    }

    // What the table's CHECKs held until 0061, the import's own now.
    #[test]
    fn imports_an_engagement_only_whole() {
        let prepared_comment = jane_comment().prepare_for_import().unwrap();
        assert_eq!(prepared_comment.text.as_deref(), Some("Well said!"));
        assert_eq!(prepared_comment.linkedin_urn, None, "a blank URN as none");

        let comment_without_text = Engagement {
            text: Some("  ".to_string()),
            ..jane_comment()
        };
        assert!(comment_without_text.prepare_for_import().is_err());
        let reaction_without_kind = Engagement {
            part: Part::Reaction,
            text: None,
            ..jane_comment()
        };
        assert!(reaction_without_kind.prepare_for_import().is_err());
        let taken_back_comment = Engagement {
            undone_at: Some(2),
            ..jane_comment()
        };
        assert!(
            taken_back_comment.prepare_for_import().is_err(),
            "only a reaction is taken back"
        );
        let app_comment_without_urn = Engagement {
            source: EngagementSource::Schedule,
            ..jane_comment()
        };
        assert!(app_comment_without_urn.prepare_for_import().is_err());
        let taken_back_like = Engagement {
            part: Part::Reaction,
            reaction: Some(Reaction::Like),
            text: None,
            undone_at: Some(2),
            ..jane_comment()
        };
        assert!(taken_back_like.prepare_for_import().is_ok());
    }

    #[test]
    fn imports_a_response_only_whole() {
        let reply = Response {
            id: "r".to_string(),
            engagement_id: "e".to_string(),
            part: "reply".to_string(),
            reaction: None,
            text: Some(" Thanks! ".to_string()),
            linkedin_urn: Some("urn:li:comment:(activity:1,2)".to_string()),
            by_name: " Omar ".to_string(),
            by_url: Some(" ".to_string()),
            made_at: 1,
            created_at: 1,
        };
        let prepared_reply = reply.clone().prepare_for_import().unwrap();
        assert_eq!(
            (
                prepared_reply.text.as_deref(),
                prepared_reply.by_name.as_str()
            ),
            (Some("Thanks!"), "Omar")
        );
        assert_eq!(prepared_reply.by_url, None, "a blank profile as none");

        let reply_without_text = Response {
            text: Some("  ".to_string()),
            ..reply.clone()
        };
        assert!(reply_without_text.prepare_for_import().is_err());
        let reply_with_reaction = Response {
            reaction: Some(Reaction::Like),
            ..reply.clone()
        };
        assert!(reply_with_reaction.prepare_for_import().is_err());
        let reply_without_name = Response {
            by_name: " ".to_string(),
            ..reply
        };
        assert!(reply_without_name.prepare_for_import().is_err());
    }

    #[test]
    fn leaves_out_a_ref_to_no_post_and_a_half_response() {
        let response = Response {
            id: "r".to_string(),
            engagement_id: "e".to_string(),
            part: "reply".to_string(),
            reaction: None,
            text: Some("Thanks!".to_string()),
            linkedin_urn: Some(" ".to_string()),
            by_name: "Omar".to_string(),
            by_url: None,
            made_at: 1,
            created_at: 1,
        };
        assert!(
            response.prepare_for_import().is_err(),
            "a reply with no URN"
        );
        assert_eq!(
            Activity::prepare_for_import(Activity {
                id: "a".to_string(),
                lead_id: "l".to_string(),
                scrape_id: "s".to_string(),
                kind: ActivityKind::Post,
                external_id: String::new(),
                url: "u".to_string(),
                text: None,
                occurred_at: None,
                target_url: None,
                target_text: None,
                target_author: None,
                target_author_picture: None,
                target_author_url: None,
                raw: json!({}),
                share_id: None,
                thread_id: None,
                counted_at: None,
                reaction_count: None,
                comment_count: None,
                share_count: None,
                like_count: None,
                celebrate_count: None,
                support_count: None,
                love_count: None,
                insightful_count: None,
                funny_count: None,
                summary: None,
                importance: None,
                settled_at: None,
                snoozed_until: None,
                created_at: 1,
            })
            .unwrap_err(),
            "the activity has no LinkedIn id or link"
        );
    }

    #[test]
    fn fails_a_tool_the_app_quit_in_the_middle_of_and_keeps_a_page_only_whole() {
        let message = |role: Role, status: Option<ToolStatus>| Message {
            id: "m".to_string(),
            chat_id: "c".to_string(),
            role,
            text: "list_leads".to_string(),
            tool_input: None,
            tool_status: status,
            tool_output: Some("[]".to_string()),
            proposal_id: Some(" ".to_string()),
            page_title: Some("Jane Doe".to_string()),
            page_url: None,
            created_at: 1,
        };

        let tool = message(Role::Tool, Some(ToolStatus::Running))
            .prepare_for_import()
            .unwrap();
        let said = message(Role::User, None).prepare_for_import().unwrap();

        assert_eq!(tool.tool_status, Some(ToolStatus::Failed));
        assert_eq!(tool.tool_input, Some(json!({})));
        assert_eq!((tool.page_title, tool.page_url), (None, None));
        assert_eq!(tool.proposal_id, None);
        assert_eq!(
            (said.tool_input, said.tool_status, said.tool_output),
            (None, None, None),
            "a tool's fields only on a tool"
        );
        let empty = Message {
            text: "  ".to_string(),
            ..message(Role::User, None)
        };
        assert_eq!(
            empty.prepare_for_import().unwrap_err(),
            "the message is empty"
        );
    }

    #[test]
    fn imports_what_the_agent_knows_only_when_it_can_be_read_again() {
        let link = Link {
            id: "l".to_string(),
            url: " https://janedoe.com/about ".to_string(),
            title: Some(" ".to_string()),
            file: "l.pdf".to_string(),
            fetched_at: 1,
            created_at: 1,
            data: Some("JVBE".to_string()),
        };

        let prepared_link = link.clone().prepare_for_import().unwrap();

        assert_eq!(prepared_link.url, "https://janedoe.com/about");
        assert_eq!(
            (prepared_link.file.as_str(), prepared_link.title),
            ("l.pdf", None)
        );
        let gone = Link { data: None, ..link };
        assert_eq!(
            gone.prepare_for_import().unwrap_err(),
            "its saved page is gone from the disk"
        );
        let file = |name: &str| File {
            name: name.to_string(),
            data: "IyBDVg==".to_string(),
        };
        assert!(file("cv notes.md").prepare_for_import().is_ok());
        assert!(file(".env").prepare_for_import().is_err());
        assert!(file("notes/cv.md").prepare_for_import().is_err());
        let drawing = MessageImage {
            id: "i".to_string(),
            message_id: "m".to_string(),
            position: 0,
            media_type: "image/svg+xml".to_string(),
            data: "PHN2Zz4=".to_string(),
        };
        assert!(drawing.prepare_for_import().is_err());
    }
}
