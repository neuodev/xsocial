//! One module per table: its row type, its enums and its queries: `db.leads().list()?`.
//!
//! A model holds only a reference to the database; each of its methods locks the connection for
//! its own query and releases it before returning. So any number of model calls can share one
//! expression, e.g. `Status { running: db.runs().running()?, recent: db.runs().recent(20)? }`.
//! (A model that held the lock itself would keep it until the end of that statement, and the
//! second call would wait for ever on its own thread.)

pub mod activities;
pub mod blocklist;
pub mod chats;
pub mod engagements;
pub mod folders;
pub mod images;
pub mod leads;
pub mod links;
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
pub mod tags;
pub mod transcripts;
pub mod usage;
pub mod viewings;

use crate::db::Database;

impl Database {
    pub fn activities(&self) -> activities::Activities<'_> {
        activities::Activities::new(self)
    }

    pub fn blocklist(&self) -> blocklist::Blocklist<'_> {
        blocklist::Blocklist::new(self)
    }

    pub fn chats(&self) -> chats::Chats<'_> {
        chats::Chats::new(self)
    }

    pub fn engagements(&self) -> engagements::Engagements<'_> {
        engagements::Engagements::new(self)
    }

    pub fn folders(&self) -> folders::Folders<'_> {
        folders::Folders::new(self)
    }

    pub fn images(&self) -> images::Images<'_> {
        images::Images::new(self)
    }

    pub fn leads(&self) -> leads::Leads<'_> {
        leads::Leads::new(self)
    }

    pub fn links(&self) -> links::Links<'_> {
        links::Links::new(self)
    }

    pub fn messages(&self) -> messages::Messages<'_> {
        messages::Messages::new(self)
    }

    pub fn notes(&self) -> notes::Notes<'_> {
        notes::Notes::new(self)
    }

    pub fn proposals(&self) -> proposals::Proposals<'_> {
        proposals::Proposals::new(self)
    }

    pub fn refs(&self) -> refs::Refs<'_> {
        refs::Refs::new(self)
    }

    pub fn researches(&self) -> researches::Researches<'_> {
        researches::Researches::new(self)
    }

    pub fn responses(&self) -> responses::Responses<'_> {
        responses::Responses::new(self)
    }

    pub fn runs(&self) -> runs::Runs<'_> {
        runs::Runs::new(self)
    }

    pub fn schedules(&self) -> schedules::Schedules<'_> {
        schedules::Schedules::new(self)
    }

    pub fn scrapes(&self) -> scrapes::Scrapes<'_> {
        scrapes::Scrapes::new(self)
    }

    pub fn settings(&self) -> settings::Settings<'_> {
        settings::Settings::new(self)
    }

    pub fn tags(&self) -> tags::Tags<'_> {
        tags::Tags::new(self)
    }

    pub fn transcripts(&self) -> transcripts::Transcripts<'_> {
        transcripts::Transcripts::new(self)
    }

    pub fn usage(&self) -> usage::Usages<'_> {
        usage::Usages::new(self)
    }

    pub fn viewings(&self) -> viewings::Viewings<'_> {
        viewings::Viewings::new(self)
    }
}

/// Stores an enum as the kebab-case text its column's `CHECK` allows, and sends it to and reads
/// it from the window as that same text. Each variant's text is written once, for all four:
///
/// ```ignore
/// pub enum Trigger { Scheduled, Manual }
/// text_enum!(Trigger { Scheduled => "scheduled", Manual => "manual" });
///
/// Trigger::Manual.as_str()  // "manual"
/// // binds as the TEXT 'manual', reads 'manual' back as Trigger::Manual, and goes to and from
/// // JSON as "manual"; any other text (a value the CHECK would have refused) is an error.
/// ```
macro_rules! text_enum {
    ($name:ident { $($variant:ident => $text:literal),+ $(,)? }) => {
        impl $name {
            pub fn as_str(self) -> &'static str {
                match self {
                    $(Self::$variant => $text,)+
                }
            }
        }

        impl rusqlite::types::ToSql for $name {
            fn to_sql(&self) -> rusqlite::Result<rusqlite::types::ToSqlOutput<'_>> {
                Ok(self.as_str().into())
            }
        }

        impl rusqlite::types::FromSql for $name {
            fn column_result(
                value: rusqlite::types::ValueRef<'_>,
            ) -> rusqlite::types::FromSqlResult<Self> {
                match value.as_str()? {
                    $($text => Ok(Self::$variant),)+
                    _ => Err(rusqlite::types::FromSqlError::InvalidType),
                }
            }
        }

        impl serde::Serialize for $name {
            fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                serializer.serialize_str(self.as_str())
            }
        }

        // For MCP clients: a string limited to these values, e.g.
        // {"type": "string", "enum": ["scheduled", "manual"]}. Named after its module too
        // ("xsocial_lib::models::proposals::Kind"): a schema that holds two enums of one name,
        // such as a proposal's Kind and its activity's, would otherwise define them as one, and
        // check one's values against the other's.
        impl schemars::JsonSchema for $name {
            fn schema_name() -> std::borrow::Cow<'static, str> {
                concat!(module_path!(), "::", stringify!($name)).into()
            }

            fn json_schema(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
                schemars::json_schema!({ "type": "string", "enum": [$($text),+] })
            }
        }

        impl<'de> serde::Deserialize<'de> for $name {
            fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
                let text = String::deserialize(deserializer)?;
                match text.as_str() {
                    $($text => Ok(Self::$variant),)+
                    _ => Err(serde::de::Error::unknown_variant(&text, &[$($text),+])),
                }
            }
        }
    };
}

pub(crate) use text_enum;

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
            values("xsocial_lib::models::proposals::kinds::Kind"),
            serde_json::json!(["comment", "reply"])
        );
        assert_eq!(
            values("xsocial_lib::models::activities::Kind"),
            serde_json::json!(["post", "comment", "reaction"])
        );
    }

    // The status command's shape. Before models locked per query, this hung for ever: the first
    // model kept the lock until the end of the statement and the second waited for it.
    #[test]
    fn several_model_calls_share_one_statement() {
        let db = Database::open_in_memory().unwrap();

        let (running, recent, leads) = (
            db.runs().running().unwrap(),
            db.runs().recent(5).unwrap(),
            db.leads().list().unwrap(),
        );

        assert_eq!((running, recent.len(), leads.len()), (None, 0, 0));
    }
}
