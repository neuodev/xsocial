//! Holds the code the desktop app (desktop/src-tauri) and the API (api/) share, so the two can
//! never disagree about it (see docs/cloud.md).
//!
//! It contains two things:
//!
//! - The enums the data is made of, such as a run's status. Each is written in lower kebab-case
//!   text (`in-progress`), and lists the only values the code accepts: the databases have no
//!   `CHECK` constraints to do it. The window's zod schemas accept the same values.
//! - The pure rules both sides apply, such as when to run, how to pace and how to rank. A rule
//!   moves here when the API first needs it.
//!
//! It is built for WebAssembly too, where the API runs, so it never reads a clock, a file or the
//! network. Reading and writing SQLite is behind the `sqlite` feature, which only the desktop
//! turns on.
//!
//! There is one module per table, as in the desktop's `models/`, so a run's status is
//! `xsocial_core::runs::Status`.

pub mod activities;
pub mod annotations;
pub mod assets;
pub mod changes;
pub mod channels;
pub mod comments;
pub mod companies;
pub mod conversations;
pub mod diffs;
pub mod edits;
pub mod engagements;
pub mod github;
pub mod given;
pub mod graphql;
pub mod ideas;
pub mod ids;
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
pub mod retagging;
pub mod runs;
pub mod schedules;
pub mod scrapes;
pub mod settings;
pub mod skills;
pub mod strategy;
pub mod tagging;
pub mod tags;
pub mod visits;

/// Re-exports the crates the code `text_enum!` writes depends on (serde, schemars, rusqlite).
///
/// The macro refers to them through this crate, as `$crate::__private::serde`, so a crate that
/// uses the macro doesn't have to depend on them itself. This module is for the macro only: it
/// is hidden from the docs, and what it contains may change.
#[doc(hidden)]
pub mod __private {
    #[cfg(feature = "sqlite")]
    pub use rusqlite;
    pub use schemars;
    pub use serde;
}

/// Gives an enum a lower kebab-case text for each of its variants, written once and used
/// everywhere the enum is stored or sent:
///
/// - in JSON, through serde;
/// - in the JSON Schema that MCP clients read, through schemars;
/// - in SQLite columns, through rusqlite, when the `sqlite` feature is on.
///
/// Reading accepts only those exact texts: anything else, even with different capitals, is an
/// error.
///
/// ```
/// #[derive(Debug, Clone, Copy, PartialEq, Eq)]
/// pub enum Trigger { Scheduled, Manual }
/// xsocial_core::text_enum!(Trigger { Scheduled => "scheduled", Manual => "manual" });
///
/// assert_eq!(Trigger::Manual.as_str(), "manual");
/// assert_eq!(serde_json::to_string(&Trigger::Manual).unwrap(), r#""manual""#);
/// assert_eq!(serde_json::from_str::<Trigger>(r#""manual""#).unwrap(), Trigger::Manual);
/// // Any other text is an error, in JSON and in SQLite alike.
/// assert!(serde_json::from_str::<Trigger>(r#""Manual""#).is_err());
/// ```
///
/// Each enum's schema is named with its module's path, such as "xsocial_core::runs::Status".
/// Two enums can share a name, such as a proposal's `Kind` and an activity's `Kind`. Named only
/// "Kind", a schema holding both would treat them as one, and check one's values against the
/// other's.
#[macro_export]
macro_rules! text_enum {
    ($name:ident { $($variant:ident => $text:literal),+ $(,)? }) => {
        impl $name {
            /// Returns the variant's text, the one value that is stored, sent and accepted
            /// for it.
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

        // Describes the enum to MCP clients as a string that may only be one of its texts, for
        // example {"type": "string", "enum": ["scheduled", "manual"]}.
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

/// Writes the SQLite part of `text_enum!`: it stores the enum in a column as its text, and reads
/// it back from that text.
///
/// This macro is defined twice, and which one exists is decided when this crate is built: this
/// one with the `sqlite` feature, and an empty one without it. The choice can't be made inside
/// `text_enum!` with a `#[cfg]`, because a macro's `#[cfg]` is checked against the features of
/// the crate using the macro, which has no `sqlite` feature of its own.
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

/// Writes nothing: without the `sqlite` feature, enums have no SQLite part.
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
        let parse_colour = |text: &str| serde_json::from_value::<Colour>(text.into());

        assert_eq!(parse_colour("dark-blue").unwrap(), Colour::DarkBlue);
        assert!(parse_colour("DarkBlue").is_err());
        assert!(parse_colour("green").is_err());
    }

    #[test]
    fn describes_itself_as_a_string_of_its_texts() {
        let schema = serde_json::to_value(schemars::schema_for!(Colour)).unwrap();

        assert_eq!(schema["enum"], serde_json::json!(["red", "dark-blue"]));
        assert_eq!(schema["title"], "xsocial_core::tests::Colour");
    }

    // Runs only with the `sqlite` feature on. `cargo test --workspace` turns it on, because the
    // desktop app, which is part of the workspace, needs it.
    #[cfg(feature = "sqlite")]
    #[test]
    fn stores_and_reads_its_text_in_sqlite() {
        let connection = rusqlite::Connection::open_in_memory().unwrap();
        let select_colour =
            |sql: &str| connection.query_row(sql, [], |row| row.get::<_, Colour>(0));

        let stored_text: String = connection
            .query_row("SELECT ?1", [Colour::DarkBlue], |row| row.get(0))
            .unwrap();

        assert_eq!(stored_text, "dark-blue");
        assert_eq!(select_colour("SELECT 'red'").unwrap(), Colour::Red);
        assert!(select_colour("SELECT 'green'").is_err());
    }
}
