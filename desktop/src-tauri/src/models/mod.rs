//! One module per table: its row type, its enums and its queries: `db.leads().list()?`.
//!
//! A model holds only a reference to the database; each of its methods locks the connection for
//! its own query and releases it before returning. So any number of model calls can share one
//! expression, e.g. `Status { running: db.runs().running()?, recent: db.runs().recent(20)? }`.
//! (A model that held the lock itself would keep it until the end of that statement, and the
//! second call would wait for ever on its own thread.)

pub mod activities;
pub mod feedback;
pub mod leads;
pub mod proposals;
pub mod runs;
pub mod scrapes;
pub mod settings;

use crate::db::Database;

impl Database {
    pub fn activities(&self) -> activities::Activities<'_> {
        activities::Activities::new(self)
    }

    pub fn feedback(&self) -> feedback::Feedback<'_> {
        feedback::Feedback::new(self)
    }

    pub fn leads(&self) -> leads::Leads<'_> {
        leads::Leads::new(self)
    }

    pub fn proposals(&self) -> proposals::Proposals<'_> {
        proposals::Proposals::new(self)
    }

    pub fn runs(&self) -> runs::Runs<'_> {
        runs::Runs::new(self)
    }

    pub fn scrapes(&self) -> scrapes::Scrapes<'_> {
        scrapes::Scrapes::new(self)
    }

    pub fn settings(&self) -> settings::Settings<'_> {
        settings::Settings::new(self)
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
        // {"type": "string", "enum": ["scheduled", "manual"]}.
        impl schemars::JsonSchema for $name {
            fn schema_name() -> std::borrow::Cow<'static, str> {
                stringify!($name).into()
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
