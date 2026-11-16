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
pub mod advocates;
pub mod annotations;
pub mod assets;
pub mod blacklist;
pub mod boosts;
pub mod chats;
pub mod companies;
pub mod content;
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
pub mod webhooks;

use worker::{D1Database, D1PreparedStatement, D1Result, D1Type};
use xsocial_core::tagging::Subject;

/// The database.
pub struct Db {
    d1: D1Database,
}

impl Db {
    pub fn new(d1: D1Database) -> Self {
        Self { d1 }
    }

    pub fn activities(&self) -> activities::Activities<'_> {
        activities::Activities { db: self }
    }

    pub fn assets(&self) -> assets::Assets<'_> {
        assets::Assets { db: self }
    }

    pub fn chats(&self) -> chats::Chats<'_> {
        chats::Chats { db: self }
    }

    pub fn companies(&self) -> companies::Companies<'_> {
        companies::Companies { db: self }
    }

    pub fn employees(&self) -> employees::Employees<'_> {
        employees::Employees { db: self }
    }

    pub fn content_tags(&self) -> content::tags::ContentTags<'_> {
        content::tags::ContentTags { db: self }
    }

    pub fn idea_groups(&self) -> content::groups::IdeaGroups<'_> {
        content::groups::IdeaGroups { db: self }
    }

    pub fn ideas(&self) -> content::ideas::Ideas<'_> {
        content::ideas::Ideas { db: self }
    }

    pub fn idea_comments(&self) -> content::comments::IdeaComments<'_> {
        content::comments::IdeaComments { db: self }
    }

    pub fn knowledge(&self) -> knowledge::Knowledge<'_> {
        knowledge::Knowledge { db: self }
    }

    pub fn layers(&self) -> layers::Layers<'_> {
        layers::Layers { db: self }
    }

    pub fn diffs(&self) -> diffs::Diffs<'_> {
        diffs::Diffs { db: self }
    }

    pub fn annotations(&self) -> annotations::annotation::Annotations<'_> {
        annotations::annotation::Annotations { db: self }
    }

    pub fn annotation_replies(&self) -> annotations::replies::AnnotationReplies<'_> {
        annotations::replies::AnnotationReplies { db: self }
    }

    pub fn viewed(&self) -> viewed::Viewed<'_> {
        viewed::Viewed { db: self }
    }

    pub fn drafts(&self) -> drafts::Drafts<'_> {
        drafts::Drafts { db: self }
    }

    pub fn engagements(&self) -> engagements::Engagements<'_> {
        engagements::Engagements { db: self }
    }

    pub fn settings(&self) -> settings::Settings<'_> {
        settings::Settings { db: self }
    }

    pub fn skills(&self) -> skills::Skills<'_> {
        skills::Skills { db: self }
    }

    pub fn strategies(&self) -> strategies::Strategies<'_> {
        strategies::Strategies { db: self }
    }

    pub fn lookups(&self) -> lookups::Lookups<'_> {
        lookups::Lookups { db: self }
    }

    pub fn researches(&self) -> researches::Researches<'_> {
        researches::Researches { db: self }
    }

    pub fn refs(&self) -> refs::Refs<'_> {
        refs::Refs { db: self }
    }

    pub fn views(&self) -> views::Views<'_> {
        views::Views { db: self }
    }

    pub fn responses(&self) -> responses::Responses<'_> {
        responses::Responses { db: self }
    }

    pub fn proposals(&self) -> proposals::Proposals<'_> {
        proposals::Proposals { db: self }
    }

    pub fn publications(&self) -> publications::Publications<'_> {
        publications::Publications { db: self }
    }

    pub fn mock_publications(&self) -> publications::MockPublications<'_> {
        publications::MockPublications { db: self }
    }

    pub fn runs(&self) -> runs::Runs<'_> {
        runs::Runs { db: self }
    }

    pub fn schedules(&self) -> schedules::Schedules<'_> {
        schedules::Schedules { db: self }
    }

    pub fn scrapes(&self) -> scrapes::Scrapes<'_> {
        scrapes::Scrapes { db: self }
    }

    pub fn blacklist(&self) -> blacklist::Blacklist<'_> {
        blacklist::Blacklist { db: self }
    }

    pub fn imports(&self) -> imports::Imports<'_> {
        imports::Imports { db: self }
    }

    pub fn invitations(&self) -> invitations::Invitations<'_> {
        invitations::Invitations { db: self }
    }

    pub fn issues(&self) -> issues::issue::Issues<'_> {
        issues::issue::Issues { db: self }
    }

    pub fn issue_labels(&self) -> issues::labels::IssueLabels<'_> {
        issues::labels::IssueLabels { db: self }
    }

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

    /// The org's advocates, chosen from its accounts.
    pub fn advocates(&self) -> advocates::Advocates<'_> {
        advocates::Advocates { db: self }
    }

    /// What members chose of each publication's boost: boosted or not, and the parts it leaves
    /// out.
    pub fn boost_choices(&self) -> boosts::choices::BoostChoices<'_> {
        boosts::choices::BoostChoices { db: self }
    }

    /// Each advocate's comment on each of a publication's posts, written and approved on the
    /// draft.
    pub fn boost_comments(&self) -> boosts::comments::BoostComments<'_> {
        boosts::comments::BoostComments { db: self }
    }

    pub fn issue_pulls(&self) -> issues::pulls::IssuePulls<'_> {
        issues::pulls::IssuePulls { db: self }
    }

    pub fn projects(&self) -> issues::projects::Projects<'_> {
        issues::projects::Projects { db: self }
    }

    pub fn leads(&self) -> leads::Leads<'_> {
        leads::Leads { db: self }
    }

    pub fn members(&self) -> members::Members<'_> {
        members::Members { db: self }
    }

    pub fn migrations(&self) -> migrations::Migrations<'_> {
        migrations::Migrations { db: self }
    }

    pub fn notes(&self) -> notes::Notes<'_> {
        notes::Notes { db: self }
    }

    pub fn orgs(&self) -> orgs::Orgs<'_> {
        orgs::Orgs { db: self }
    }

    pub fn repositories(&self) -> repositories::Repositories<'_> {
        repositories::Repositories { db: self }
    }

    pub fn sessions(&self) -> sessions::Sessions<'_> {
        sessions::Sessions { db: self }
    }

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

    pub fn throttles(&self) -> throttles::Throttles<'_> {
        throttles::Throttles { db: self }
    }

    pub fn users(&self) -> users::Users<'_> {
        users::Users { db: self }
    }

    pub fn webhooks(&self) -> webhooks::Webhooks<'_> {
        webhooks::Webhooks { db: self }
    }

    pub fn owners(&self) -> owners::Owners<'_> {
        owners::Owners { db: self }
    }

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
