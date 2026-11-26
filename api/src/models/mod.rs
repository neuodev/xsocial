//! One module per table: its row types and its queries, reached as `db.users().by_email(…)`, as
//! the desktop's models are (desktop/src-tauri/src/models). Every query of the API lives here.
//!
//! A write that must happen with others is returned as a statement for the caller to run in one
//! D1 `batch()`, which is atomic: all its statements land, or none does (accounts.rs, creating
//! an account). D1 has no other transactions.
//!
//! Values cross into D1 as JavaScript values: text, null, and numbers, which are 64-bit floats,
//! so a timestamp in milliseconds is bound as [`ms`], exact up to 2^53 (the year 287,396).

pub mod activities;
pub mod annotations;
pub mod assets;
pub mod blacklist;
pub mod chats;
pub mod companies;
pub mod content;
pub mod conversations;
pub mod diffs;
pub mod drafts;
pub mod employees;
pub mod engagements;
pub mod imports;
pub mod invitations;
pub mod issues;
pub mod keys;
pub mod knowledge;
pub mod layers;
pub mod leads;
pub mod lookups;
pub mod members;
pub mod migrations;
pub mod notes;
pub mod orgs;
pub mod owners;
pub mod paces;
pub mod proposals;
pub mod publications;
pub mod refs;
pub mod repositories;
pub mod researches;
pub mod responses;
pub mod runs;
pub mod schedules;
pub mod scrapes;
pub mod sessions;
pub mod settings;
pub mod skills;
pub mod socials;
pub mod strategies;
pub mod tagging;
pub mod tags;
pub mod throttles;
pub mod users;
pub mod viewed;
pub mod views;
pub mod visits;
pub mod webhooks;

use worker::{D1Database, D1PreparedStatement, D1Result, D1Type};
use xsocial_core::tagging::Subject;

/// The database.
pub struct Db {
    d1: D1Database,
}

impl Db {
    /// The database the Worker's `DB` binding names.
    pub fn new(d1: D1Database) -> Self {
        Self { d1 }
    }

    /// What collection found: each lead's posts, comments and reactions, once each.
    pub fn activities(&self) -> activities::Activities<'_> {
        activities::Activities { db: self }
    }

    /// The org's library: images, videos and files, their bytes in R2.
    pub fn assets(&self) -> assets::Assets<'_> {
        assets::Assets { db: self }
    }

    /// Each member's chats with the Xsocial agent, and their messages.
    pub fn chats(&self) -> chats::Chats<'_> {
        chats::Chats { db: self }
    }

    /// The org's chat: its channels and DMs (docs/chat.md).
    pub fn conversations(&self) -> conversations::conversation::Conversations<'_> {
        conversations::conversation::Conversations { db: self }
    }

    /// Who is in each of the org's channels and DMs.
    pub fn conversation_members(&self) -> conversations::members::ConversationMembers<'_> {
        conversations::members::ConversationMembers { db: self }
    }

    /// The messages written in the org's channels and DMs, and their threads' replies.
    pub fn conversation_messages(&self) -> conversations::messages::Messages<'_> {
        conversations::messages::Messages { db: self }
    }

    /// The emoji members gave the org's chat messages.
    pub fn conversation_reactions(&self) -> conversations::reactions::Reactions<'_> {
        conversations::reactions::Reactions { db: self }
    }

    /// The files sent in the org's channels and DMs, their bytes in R2.
    pub fn conversation_files(&self) -> conversations::files::ConversationFiles<'_> {
        conversations::files::ConversationFiles { db: self }
    }

    /// Whom each of the org's chat messages mentions.
    pub fn conversation_mentions(&self) -> conversations::mentions::Mentions<'_> {
        conversations::mentions::Mentions { db: self }
    }

    /// Who follows each thread in the org's chat, and how far they read it.
    pub fn thread_followers(&self) -> conversations::followers::ThreadFollowers<'_> {
        conversations::followers::ThreadFollowers { db: self }
    }

    /// What each member hasn't read yet in the org's chat.
    pub fn conversation_unread(&self) -> conversations::unread::Unread<'_> {
        conversations::unread::Unread { db: self }
    }

    /// The companies the org follows, one per LinkedIn company page.
    pub fn companies(&self) -> companies::Companies<'_> {
        companies::Companies { db: self }
    }

    /// Which of the org's leads work at which of its companies.
    pub fn employees(&self) -> employees::Employees<'_> {
        employees::Employees { db: self }
    }

    /// The org's content tags, which its members give their ideas.
    pub fn content_tags(&self) -> content::tags::ContentTags<'_> {
        content::tags::ContentTags { db: self }
    }

    /// The Ideas board's groups, left to right.
    pub fn idea_groups(&self) -> content::groups::IdeaGroups<'_> {
        content::groups::IdeaGroups { db: self }
    }

    /// The org's ideas: what its members mean to write about.
    pub fn ideas(&self) -> content::ideas::Ideas<'_> {
        content::ideas::Ideas { db: self }
    }

    /// The comments on the org's ideas, in threads.
    pub fn idea_comments(&self) -> content::comments::IdeaComments<'_> {
        content::comments::IdeaComments { db: self }
    }

    /// What each member keeps for the agent to know them by: links and files.
    pub fn knowledge(&self) -> knowledge::Knowledge<'_> {
        knowledge::Knowledge { db: self }
    }

    /// The layers of the org's GitHub repositories, in their order.
    pub fn layers(&self) -> layers::Layers<'_> {
        layers::Layers { db: self }
    }

    /// The diffs of the org's pull requests, one per build at a head commit.
    pub fn diffs(&self) -> diffs::Diffs<'_> {
        diffs::Diffs { db: self }
    }

    /// The annotations on the lines of the org's pull requests.
    pub fn annotations(&self) -> annotations::annotation::Annotations<'_> {
        annotations::annotation::Annotations { db: self }
    }

    /// The replies under the org's annotations.
    pub fn annotation_replies(&self) -> annotations::replies::AnnotationReplies<'_> {
        annotations::replies::AnnotationReplies { db: self }
    }

    /// The changed files of a pull request each member marked viewed.
    pub fn viewed(&self) -> viewed::Viewed<'_> {
        viewed::Viewed { db: self }
    }

    /// The strategy drafts: what is being edited of each strategy until it is published.
    pub fn drafts(&self) -> drafts::Drafts<'_> {
        drafts::Drafts { db: self }
    }

    /// What each member did on LinkedIn on their leads' posts and comments.
    pub fn engagements(&self) -> engagements::Engagements<'_> {
        engagements::Engagements { db: self }
    }

    /// The org's settings and secrets, and each member's settings in it.
    pub fn settings(&self) -> settings::Settings<'_> {
        settings::Settings { db: self }
    }

    /// The org's skills, each's archive in R2.
    pub fn skills(&self) -> skills::Skills<'_> {
        skills::Skills { db: self }
    }

    /// The org's strategy and each member's, every save a version.
    pub fn strategies(&self) -> strategies::Strategies<'_> {
        strategies::Strategies { db: self }
    }

    /// The companies the org's members looked up on HarvestAPI, with what each cost.
    pub fn lookups(&self) -> lookups::Lookups<'_> {
        lookups::Lookups { db: self }
    }

    /// The profiles the org's members researched on Apify, with what each cost.
    pub fn researches(&self) -> researches::Researches<'_> {
        researches::Researches { db: self }
    }

    /// What the org saves to learn from: posts, pages, texts and files.
    pub fn refs(&self) -> refs::Refs<'_> {
        refs::Refs { db: self }
    }

    /// The leads who viewed each member's own LinkedIn profile.
    pub fn views(&self) -> views::Views<'_> {
        views::Views { db: self }
    }

    /// The LinkedIn pages each member's account viewed: Xsocial's, and their own browsing.
    pub fn visits(&self) -> visits::visit::Visits<'_> {
        visits::visit::Visits { db: self }
    }

    /// What people did in answer to each member's comments: a reaction or a reply.
    pub fn responses(&self) -> responses::Responses<'_> {
        responses::Responses { db: self }
    }

    /// What Claude proposes doing with each new post or comment of a lead.
    pub fn proposals(&self) -> proposals::Proposals<'_> {
        proposals::Proposals { db: self }
    }

    /// What we know of the org's publications that Publora has no place for.
    pub fn publications(&self) -> publications::Publications<'_> {
        publications::Publications { db: self }
    }

    /// The pretend Publora's post groups, for an org that mocks Publora (src/mock.rs).
    pub fn mock_publications(&self) -> publications::MockPublications<'_> {
        publications::MockPublications { db: self }
    }

    /// The org's runs, each one pass over its leads.
    pub fn runs(&self) -> runs::Runs<'_> {
        runs::Runs { db: self }
    }

    /// What the publisher is to send for each member through Publora, and when.
    pub fn schedules(&self) -> schedules::Schedules<'_> {
        schedules::Schedules { db: self }
    }

    /// A run's scrapes: one Apify actor run each, for one lead and one source.
    pub fn scrapes(&self) -> scrapes::Scrapes<'_> {
        scrapes::Scrapes { db: self }
    }

    /// The profiles the org never adds as leads.
    pub fn blacklist(&self) -> blacklist::Blacklist<'_> {
        blacklist::Blacklist { db: self }
    }

    /// Each member's local database moving into an org, and how far it got.
    pub fn imports(&self) -> imports::Imports<'_> {
        imports::Imports { db: self }
    }

    /// The one-time codes that bring a person in, into an org or not.
    pub fn invitations(&self) -> invitations::Invitations<'_> {
        invitations::Invitations { db: self }
    }

    /// The org's issues: its pieces of work.
    pub fn issues(&self) -> issues::issue::Issues<'_> {
        issues::issue::Issues { db: self }
    }

    /// The org's issue labels ("Bug", "Design").
    pub fn issue_labels(&self) -> issues::labels::IssueLabels<'_> {
        issues::labels::IssueLabels { db: self }
    }

    /// The comments on the org's issues, in threads.
    pub fn issue_comments(&self) -> issues::comments::IssueComments<'_> {
        issues::comments::IssueComments { db: self }
    }

    /// The org's Publora keys.
    pub fn keys(&self) -> keys::Keys<'_> {
        keys::Keys { db: self }
    }

    /// The org's social accounts, which its Publora keys reach.
    pub fn socials(&self) -> socials::Socials<'_> {
        socials::Socials { db: self }
    }

    /// Each issue's links to its pull requests.
    pub fn issue_pulls(&self) -> issues::pulls::IssuePulls<'_> {
        issues::pulls::IssuePulls { db: self }
    }

    /// The org's projects, which its issues may belong to.
    pub fn projects(&self) -> issues::projects::Projects<'_> {
        issues::projects::Projects { db: self }
    }

    /// The people the org monitors, one per LinkedIn profile.
    pub fn leads(&self) -> leads::Leads<'_> {
        leads::Leads { db: self }
    }

    /// Memberships: each user in an org, as an admin or a member.
    pub fn members(&self) -> members::Members<'_> {
        members::Members { db: self }
    }

    /// The migrations wrangler applied to the database.
    pub fn migrations(&self) -> migrations::Migrations<'_> {
        migrations::Migrations { db: self }
    }

    /// What members taught Claude about engaging with a lead.
    pub fn notes(&self) -> notes::Notes<'_> {
        notes::Notes { db: self }
    }

    /// The orgs, each owning its leads and what was collected of them.
    pub fn orgs(&self) -> orgs::Orgs<'_> {
        orgs::Orgs { db: self }
    }

    /// The org's GitHub repositories, which its agent reads.
    pub fn repositories(&self) -> repositories::Repositories<'_> {
        repositories::Repositories { db: self }
    }

    /// The sessions: one per signed-in device.
    pub fn sessions(&self) -> sessions::Sessions<'_> {
        sessions::Sessions { db: self }
    }

    /// The org's activity tags, each a name and what it means.
    pub fn tags(&self) -> tags::Tags<'_> {
        tags::Tags { db: self }
    }

    /// The lead tags or company tags, by `subject`.
    pub fn subject_tags(&self, subject: Subject) -> tagging::tags::SubjectTags<'_> {
        tagging::tags::SubjectTags { db: self, subject }
    }

    /// What each lead or company is tagged with, by `subject`.
    pub fn subject_tag_links(&self, subject: Subject) -> tagging::links::SubjectTagLinks<'_> {
        tagging::links::SubjectTagLinks { db: self, subject }
    }

    /// Failed sign-ins and invitation codes in a row, which the throttle reads.
    pub fn throttles(&self) -> throttles::Throttles<'_> {
        throttles::Throttles { db: self }
    }

    /// The accounts: an email, a password's hash, and a name.
    pub fn users(&self) -> users::Users<'_> {
        users::Users { db: self }
    }

    /// The webhook each org's Publora sends its posts' news to.
    pub fn webhooks(&self) -> webhooks::Webhooks<'_> {
        webhooks::Webhooks { db: self }
    }

    /// Whose each of the org's channels is: the org's own, or a member's.
    pub fn owners(&self) -> owners::Owners<'_> {
        owners::Owners { db: self }
    }

    /// Each LinkedIn account's pace to LinkedIn's limits.
    pub fn paces(&self) -> paces::Paces<'_> {
        paces::Paces { db: self }
    }

    /// `sql` with its `?1`, `?2`, … bound to `values`, in order.
    fn statement(&self, sql: &str, values: &[D1Type]) -> worker::Result<D1PreparedStatement> {
        self.d1.prepare(sql).bind_refs(values)
    }

    /// Runs `statements` together: all land, or none does.
    pub async fn batch(&self, statements: Vec<D1PreparedStatement>) -> worker::Result<()> {
        self.d1.batch(statements).await?;
        Ok(())
    }

    /// Runs `statements` together, as [`Db::batch`], and answers each one's result, in order.
    pub async fn batch_results(
        &self,
        statements: Vec<D1PreparedStatement>,
    ) -> worker::Result<Vec<D1Result>> {
        self.d1.batch(statements).await
    }
}

/// A list of texts as a row holds it: the JSON text a statement aggregated
/// (`json_group_array`, D1 answering it as text), or a list already, as it reads back from its
/// own JSON. Declared `#[serde(default, deserialize_with = "…::text_list")]`.
///
///   `"[\"t1\",\"t2\"]"` → `["t1", "t2"]`; `["t1"]` → `["t1"]`; `"nope"` → an error
fn text_list<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<Vec<String>, D::Error> {
    #[derive(serde::Deserialize)]
    #[serde(untagged)]
    enum Given {
        Text(String),
        List(Vec<String>),
    }
    match <Given as serde::Deserialize>::deserialize(deserializer)? {
        Given::List(list) => Ok(list),
        Given::Text(text) => serde_json::from_str(&text).map_err(serde::de::Error::custom),
    }
}

/// `value` as the JSON text a statement reads with `json_each`.
fn json<T: serde::Serialize + ?Sized>(value: &T) -> worker::Result<String> {
    serde_json::to_string(value).map_err(|error| worker::Error::RustError(error.to_string()))
}

/// How many rows a statement changed. D1 always counts them; a result without a count is a
/// failure, not none.
pub fn changes(result: &D1Result) -> worker::Result<usize> {
    result
        .meta()?
        .and_then(|meta| meta.changes)
        .ok_or_else(|| worker::Error::RustError("D1 gave no count of the rows changed".into()))
}

/// A timestamp, in milliseconds, as D1 takes a number.
fn ms(value: i64) -> D1Type<'static> {
    D1Type::Real(value as f64)
}

/// A whole number that may be large or negative (a place on the Ideas board), as D1 takes one:
/// exact, as [`ms`], up to 2^53.
fn number(value: i64) -> D1Type<'static> {
    D1Type::Real(value as f64)
}

/// Text that may be missing, as D1 takes it: the text, or null.
fn optional(value: Option<&str>) -> D1Type<'_> {
    value.map_or(D1Type::Null, D1Type::Text)
}
