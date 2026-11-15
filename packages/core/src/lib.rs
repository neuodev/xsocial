//! What the desktop app (desktop/src-tauri) and the API (api/) share, so the two can never
//! disagree on it (see docs/cloud.md): for now the kebab-case enums their data is made of, with
//! the values the database's `CHECK`s allow and the window's zod schemas parse. The pure rules
//! (when to run, how to pace, how to rank) move here with the first domain the API takes on
//! that needs them.
//!
//! It builds for WebAssembly, where the API runs, so it reads no clock, file or network. SQLite
//! support is the `sqlite` feature, which only the desktop turns on.
//!
//! One module per table, as the desktop's `models/` are: `xsocial_core::runs::Status`.

pub mod activities;
pub mod annotations;
pub mod assets;
pub mod boosting;
pub mod changes;
pub mod channels;
pub mod comments;
pub mod companies;
pub mod diffs;
pub mod edits;
pub mod engagements;
pub mod github;
pub mod given;
pub mod graphql;
pub mod ideas;
pub mod imports;
pub mod insights;
pub mod issues;
pub mod layers;
pub mod leads;
pub mod limits;
pub mod live;
pub mod media;
pub mod messages;
pub mod metrics;
pub mod pacing;
pub mod priority;
pub mod proposals;
pub mod publications;
pub mod publora;
pub mod pulls;
pub mod refs;
pub mod runs;
pub mod schedules;
pub mod scrapes;
pub mod settings;
pub mod skills;
pub mod strategy;
pub mod tagging;
pub mod tags;

/// The crates `text_enum!` writes its impls with, reached through this crate
/// (`$crate::__private::serde`), so a crate using the macro needs no imports of its own for it.
/// Not part of the API: hidden from the docs, and its contents may change.
#[doc(hidden)]
pub mod __private {
    #[cfg(feature = "sqlite")]
    pub use rusqlite;
    pub use schemars;
    pub use serde;
}

/// Gives an enum its lower kebab-case text, written once per variant and used everywhere: in
/// JSON (serde), in the JSON Schema MCP clients read (schemars), and with the `sqlite` feature,
/// in SQLite columns whose `CHECK` allows exactly those texts (rusqlite).
///
/// ```
/// #[derive(Debug, Clone, Copy, PartialEq, Eq)]
/// pub enum Trigger { Scheduled, Manual }
/// xsocial_core::text_enum!(Trigger { Scheduled => "scheduled", Manual => "manual" });
///
/// assert_eq!(Trigger::Manual.as_str(), "manual");
/// assert_eq!(serde_json::to_string(&Trigger::Manual).unwrap(), r#""manual""#);
/// assert_eq!(serde_json::from_str::<Trigger>(r#""manual""#).unwrap(), Trigger::Manual);
/// // Any other text (a value the CHECK would have refused) is an error, in JSON and SQLite.
/// assert!(serde_json::from_str::<Trigger>(r#""Manual""#).is_err());
/// ```
///
/// The schema is named after the enum's module ("xsocial_core::runs::Status"): a schema holding
/// two enums of one name, such as a proposal's `Kind` and its activity's, would otherwise define
/// them as one, and check one's values against the other's.
#[macro_export]
macro_rules! text_enum {
    ($name:ident { $($variant:ident => $text:literal),+ $(,)? }) => {
        impl $name {
            /// Its text: the value stored, sent and accepted.
            pub fn as_str(self) -> &'static str {
                match self {
                    $(Self::$variant => $text,)+
                }
            }
        }

        impl $crate::__private::serde::Serialize for $name {
            fn serialize<S: $crate::__private::serde::Serializer>(
                &self,
                serializer: S,
            ) -> ::core::result::Result<S::Ok, S::Error> {
                serializer.serialize_str(self.as_str())
            }
        }

        impl<'de> $crate::__private::serde::Deserialize<'de> for $name {
            fn deserialize<D: $crate::__private::serde::Deserializer<'de>>(
                deserializer: D,
            ) -> ::core::result::Result<Self, D::Error> {
                let text = <::std::string::String as $crate::__private::serde::Deserialize>::deserialize(
                    deserializer,
                )?;
                match text.as_str() {
                    $($text => Ok(Self::$variant),)+
                    _ => Err(<D::Error as $crate::__private::serde::de::Error>::unknown_variant(
                        &text,
                        &[$($text),+],
                    )),
                }
            }
        }

        // For MCP clients: a string limited to these values, e.g.
        // {"type": "string", "enum": ["scheduled", "manual"]}.
        impl $crate::__private::schemars::JsonSchema for $name {
            fn schema_name() -> ::std::borrow::Cow<'static, str> {
                concat!(module_path!(), "::", stringify!($name)).into()
            }

            fn json_schema(
                _: &mut $crate::__private::schemars::SchemaGenerator,
            ) -> $crate::__private::schemars::Schema {
                $crate::__private::schemars::json_schema!({ "type": "string", "enum": [$($text),+] })
            }
        }

        $crate::__sqlite_text!($name { $($variant => $text),+ });
    };
}

/// `text_enum!`'s SQLite half: binds the enum as its text, and reads it back from that text. Two
/// definitions, picked when this crate is built: this one with the `sqlite` feature, an empty one
/// without. A `#[cfg]` inside `text_enum!` itself would be checked against the features of the
/// crate using the macro instead, which has no such feature.
#[cfg(feature = "sqlite")]
#[doc(hidden)]
#[macro_export]
macro_rules! __sqlite_text {
    ($name:ident { $($variant:ident => $text:literal),+ }) => {
        impl $crate::__private::rusqlite::types::ToSql for $name {
            fn to_sql(
                &self,
            ) -> $crate::__private::rusqlite::Result<$crate::__private::rusqlite::types::ToSqlOutput<'_>> {
                Ok(self.as_str().into())
            }
        }

        impl $crate::__private::rusqlite::types::FromSql for $name {
            fn column_result(
                value: $crate::__private::rusqlite::types::ValueRef<'_>,
            ) -> $crate::__private::rusqlite::types::FromSqlResult<Self> {
                match value.as_str()? {
                    $($text => Ok(Self::$variant),)+
                    _ => Err($crate::__private::rusqlite::types::FromSqlError::InvalidType),
                }
            }
        }
    };
}

/// Without the `sqlite` feature, `text_enum!` writes no SQLite impls.
#[cfg(not(feature = "sqlite"))]
#[doc(hidden)]
#[macro_export]
macro_rules! __sqlite_text {
    ($($input:tt)*) => {};
}

#[cfg(test)]
mod tests {
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    enum Colour {
        Red,
        DarkBlue,
    }

    text_enum!(Colour {
        Red => "red",
        DarkBlue => "dark-blue",
    });

    #[test]
    fn writes_each_variant_as_its_text() {
        assert_eq!(Colour::DarkBlue.as_str(), "dark-blue");
        assert_eq!(serde_json::to_value(Colour::Red).unwrap(), "red");
    }

    #[test]
    fn reads_only_the_texts_it_writes() {
        let read = |text: &str| serde_json::from_value::<Colour>(text.into());

        assert_eq!(read("dark-blue").unwrap(), Colour::DarkBlue);
        assert!(read("DarkBlue").is_err());
        assert!(read("green").is_err());
    }

    #[test]
    fn describes_itself_as_a_string_of_its_texts() {
        let schema = serde_json::to_value(schemars::schema_for!(Colour)).unwrap();

        assert_eq!(schema["enum"], serde_json::json!(["red", "dark-blue"]));
        assert_eq!(schema["title"], "xsocial_core::tests::Colour");
    }

    // Only with the `sqlite` feature, which `cargo test --workspace` turns on through the
    // desktop app.
    #[cfg(feature = "sqlite")]
    #[test]
    fn stores_and_reads_its_text_in_sqlite() {
        let db = rusqlite::Connection::open_in_memory().unwrap();
        let read = |sql: &str| db.query_row(sql, [], |row| row.get::<_, Colour>(0));

        let stored: String = db
            .query_row("SELECT ?1", [Colour::DarkBlue], |row| row.get(0))
            .unwrap();

        assert_eq!(stored, "dark-blue");
        assert_eq!(read("SELECT 'red'").unwrap(), Colour::Red);
        assert!(read("SELECT 'green'").is_err());
    }
}
