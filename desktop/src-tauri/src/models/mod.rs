//! One module per table: its row type and its enums, which the app also reads the org's data
//! from the API into (remote/), and, for the little the device keeps for itself (its settings,
//! the user's folders), its queries: `db.settings().launch_at_login()?`. The rest of the tables
//! are only read, whole, by the move to the cloud (backup.rs).
//!
//! A model holds only a reference to the database; each of its methods locks the connection for
//! its own query and releases it before returning. So any number of model calls can share one
//! expression, e.g. `(db.settings().launch_at_login()?, db.folders().list()?)`. (A model that
//! held the lock itself would keep it until the end of that statement, and the second call would
//! wait for ever on its own thread.)

pub mod activities;
pub mod blocklist;
pub mod chats;
pub mod companies;
pub mod engagements;
pub mod folders;
pub mod images;
pub mod keys;
pub mod leads;
pub mod links;
pub mod lookups;
pub mod messages;
pub mod notes;
pub mod proposals;
pub mod refs;
pub mod researches;
pub mod responses;
pub mod runs;
pub mod schedules;
pub mod scrapes;
pub mod settings;
pub mod socials;
pub mod tagging;
pub mod tags;
pub mod viewings;

use crate::db::Database;

impl Database {
    /// The user's knowledge folders as the device kept them before the API did, read once to
    /// move them to the member's settings (knowledge.rs, `sync_folders`).
    pub fn folders(&self) -> folders::Folders<'_> {
        folders::Folders::new(self)
    }

    /// The device's own settings: launch at login, and those the move to the cloud reads.
    pub fn settings(&self) -> settings::Settings<'_> {
        settings::Settings::new(self)
    }
}

/// Stores an enum as its kebab-case text, which the code alone checks (no `CHECK`), and sends it
/// to and reads it from the window as that same text (packages/core, `xsocial_core::text_enum!`,
/// which the `sqlite` feature this app turns on gives its SQLite half). For the app's own enums;
/// those it shares with the API are declared in packages/core and re-exported by their models.
pub(crate) use xsocial_core::text_enum;

#[cfg(test)]
mod tests {
    use crate::db::Database;

    // list_proposals returns a proposal (its kind: comment or reply) with its activity (its kind:
    // post, comment or reaction). Both enums are called Kind; their schemas must stay apart, or
    // MCP clients refuse every answer whose activity is a post.
    #[test]
    fn keeps_the_schemas_of_two_enums_of_one_name_apart() {
        let schema =
            serde_json::to_value(schemars::schema_for!(crate::state::ProposalCard)).unwrap();
        let defs = schema["$defs"].as_object().unwrap();
        let values = |name: &str| defs[name]["enum"].clone();

        assert_eq!(
            values("xsocial_core::proposals::Kind"),
            serde_json::json!(["comment", "reply"])
        );
        assert_eq!(
            values("xsocial_core::activities::Kind"),
            serde_json::json!(["post", "comment", "reaction"])
        );
    }

    // The status command's shape. Before models locked per query, this hung for ever: the first
    // model kept the lock until the end of the statement and the second waited for it.
    #[test]
    fn several_model_calls_share_one_statement() {
        let db = Database::open_in_memory().unwrap();

        let (at_login, folders) = (
            db.settings().launch_at_login().unwrap(),
            db.folders().list().unwrap(),
        );

        assert_eq!((at_login, folders.len()), (true, 0));
    }
}
