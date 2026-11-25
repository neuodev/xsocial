//! Gives every kind of id its own type, as the TypeScript side's branded ids do
//! (packages/common/src/ids.ts), so the compiler refuses an `OrgId` where a `UserId` is expected,
//! or a plain string where either is.
//!
//! An id's text isn't checked beyond not being empty. The app and the API make every id (mostly
//! UUIDs), and a check that turned one down would fail the whole answer it came in. The only way
//! to an id from text is [`OrgId::parse`] and its kin, at the edge where the text enters: a
//! route's path, a row, a request's body.
//!
//! In JSON and SQLite an id is its text: `OrgId` "acme" is stored and sent as `"acme"`.
//!
//! Kinds are added as code comes to use them, each with one line of [`branded_id!`].

use std::fmt;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Declares an id type named `$name`, holding its text, never empty.
///
/// It reads and writes as a plain string in JSON (serde), describes itself to MCP clients as a
/// non-empty string (schemars), and, with the `sqlite` feature, stores as text in SQLite. Reading
/// an empty string as an id is an error everywhere.
macro_rules! branded_id {
    ($(#[$doc:meta])* $name:ident) => {
        $(#[$doc])*
        #[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
        pub struct $name(String);

        impl $name {
            /// Parses `text` as this kind of id. Returns `None` for an empty text, the only one
            /// refused: `parse("6f1c3a2e-…")` is an id, `parse("")` is `None`.
            pub fn parse(text: &str) -> Option<Self> {
                (!text.is_empty()).then(|| Self(text.to_string()))
            }

            /// Returns the id's text, as it is stored and sent.
            pub fn as_str(&self) -> &str {
                &self.0
            }
        }

        impl fmt::Display for $name {
            /// Writes the id's text, as in a log line or an error.
            fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str(&self.0)
            }
        }

        impl Serialize for $name {
            fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                serializer.serialize_str(&self.0)
            }
        }

        impl<'de> Deserialize<'de> for $name {
            /// Reads the id from its text, refusing an empty one.
            fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
                let text = String::deserialize(deserializer)?;
                if text.is_empty() {
                    return Err(serde::de::Error::custom("an id is never empty"));
                }
                Ok(Self(text))
            }
        }

        impl JsonSchema for $name {
            fn schema_name() -> std::borrow::Cow<'static, str> {
                concat!("xsocial_core::ids::", stringify!($name)).into()
            }

            /// Describes the id to MCP clients: `{"type": "string", "minLength": 1}`.
            fn json_schema(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
                schemars::json_schema!({ "type": "string", "minLength": 1 })
            }
        }

        #[cfg(feature = "sqlite")]
        impl rusqlite::types::ToSql for $name {
            fn to_sql(&self) -> rusqlite::Result<rusqlite::types::ToSqlOutput<'_>> {
                Ok(self.0.as_str().into())
            }
        }

        #[cfg(feature = "sqlite")]
        impl rusqlite::types::FromSql for $name {
            /// Reads the id from a text column, refusing an empty one.
            fn column_result(
                value: rusqlite::types::ValueRef<'_>,
            ) -> rusqlite::types::FromSqlResult<Self> {
                Self::parse(value.as_str()?).ok_or(rusqlite::types::FromSqlError::InvalidType)
            }
        }
    };
}

branded_id!(
    /// An org: the team whose leads, content and settings its members share.
    OrgId
);
branded_id!(
    /// A person with an Xsocial account, across all their orgs.
    UserId
);
branded_id!(
    /// A LinkedIn profile the org follows.
    LeadId
);
branded_id!(
    /// One LinkedIn page a member's account viewed (docs/visits.md). The extension makes it.
    VisitId
);
branded_id!(
    /// A conversation in an org's chat: a channel or a DM (docs/chat.md).
    ConversationId
);
branded_id!(
    /// A message in a conversation, or a reply in a thread.
    MessageId
);
branded_id!(
    /// A file sent with a message, its bytes in R2.
    MessageFileId
);

/// A user's membership of an org: whose settings, visits or other data in that org a query is
/// about. It is the `members` table's key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Membership {
    pub org: OrgId,
    pub member: UserId,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_any_text_but_an_empty_one() {
        assert_eq!(
            OrgId::parse("acme").map(|org| org.as_str().to_string()),
            Some("acme".to_string())
        );
        assert_eq!(OrgId::parse(""), None);
    }

    #[test]
    fn reads_and_writes_as_its_text_in_json() {
        let parse_user = |json| serde_json::from_value::<UserId>(json);

        assert_eq!(
            serde_json::to_value(UserId::parse("jane").unwrap()).unwrap(),
            "jane"
        );
        assert_eq!(
            parse_user(serde_json::json!("jane")).unwrap().as_str(),
            "jane"
        );
        assert!(parse_user(serde_json::json!("")).is_err(), "an empty id");
        assert!(parse_user(serde_json::json!(7)).is_err(), "not text");
    }

    #[test]
    fn describes_itself_as_a_non_empty_string() {
        let schema = serde_json::to_value(schemars::schema_for!(LeadId)).unwrap();

        assert_eq!(schema["type"], "string");
        assert_eq!(schema["minLength"], 1);
        assert_eq!(schema["title"], "xsocial_core::ids::LeadId");
    }

    // Only with the `sqlite` feature, which the desktop app turns on for the workspace's tests.
    #[cfg(feature = "sqlite")]
    #[test]
    fn stores_and_reads_its_text_in_sqlite() {
        let connection = rusqlite::Connection::open_in_memory().unwrap();
        let select_lead = |sql: &str| connection.query_row(sql, [], |row| row.get::<_, LeadId>(0));

        let stored_text: String = connection
            .query_row("SELECT ?1", [LeadId::parse("lead-1").unwrap()], |row| {
                row.get(0)
            })
            .unwrap();

        assert_eq!(stored_text, "lead-1");
        assert_eq!(select_lead("SELECT 'lead-1'").unwrap().as_str(), "lead-1");
        assert!(select_lead("SELECT ''").is_err(), "an empty id");
    }
}
