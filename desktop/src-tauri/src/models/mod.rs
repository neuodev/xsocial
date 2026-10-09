//! One module per table: its row type, its enums and its queries. Each model borrows the
//! database's connection for as long as it lives, so take one, call it, and let it go:
//! `db.leads().list()?`. Holding a model across a slow call (a network request) would block
//! every other query until it is dropped.

pub mod activities;
pub mod leads;
pub mod runs;
pub mod scrapes;
pub mod settings;

use crate::db::Database;

impl Database {
    pub fn activities(&self) -> activities::Activities<'_> {
        activities::Activities::new(self.connection())
    }

    pub fn leads(&self) -> leads::Leads<'_> {
        leads::Leads::new(self.connection())
    }

    pub fn runs(&self) -> runs::Runs<'_> {
        runs::Runs::new(self.connection())
    }

    pub fn scrapes(&self) -> scrapes::Scrapes<'_> {
        scrapes::Scrapes::new(self.connection())
    }

    pub fn settings(&self) -> settings::Settings<'_> {
        settings::Settings::new(self.connection())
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
