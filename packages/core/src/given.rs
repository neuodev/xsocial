//! A field that may be taken off, told apart from one left out: what a change sends for a note,
//! an assignee or a due day, where `null` means "none from now on" and leaving it out "as it is".
//!
//! ```text
//!   {}                     → None              stays
//!   { "assigneeId": null } → Some(None)        taken off
//!   { "assigneeId": "u" }  → Some(Some("u"))   set
//! ```
//!
//! Declared on an `Option<Option<T>>` field as
//! `#[serde(default, deserialize_with = "crate::given::given", skip_serializing_if = "Option::is_none")]`
//! (from outside core, `xsocial_core::given::given`): serde calls it only for a field that is
//! there, and gives one left out its default, `None`; written back, `Some(None)` is `null`.

use serde::{Deserialize, Deserializer};

/// Reads a field that is there, `null` included, as given: `Some(None)` for `null`.
pub fn given<'de, D: Deserializer<'de>, T: Deserialize<'de>>(
    deserializer: D,
) -> Result<Option<Option<T>>, D::Error> {
    Option::<T>::deserialize(deserializer).map(Some)
}

#[cfg(test)]
mod tests {
    use serde::{Deserialize, Serialize};

    #[derive(Debug, PartialEq, Deserialize, Serialize)]
    struct Change {
        #[serde(
            default,
            deserialize_with = "crate::given::given",
            skip_serializing_if = "Option::is_none"
        )]
        note: Option<Option<String>>,
    }

    #[test]
    fn tells_a_field_left_out_from_one_taken_off() {
        let read = |json: &str| serde_json::from_str::<Change>(json).unwrap().note;

        assert_eq!(read("{}"), None);
        assert_eq!(read(r#"{ "note": null }"#), Some(None));
        assert_eq!(read(r#"{ "note": "a" }"#), Some(Some("a".to_string())));
    }

    #[test]
    fn writes_one_taken_off_as_null_and_leaves_out_one_left() {
        let write = |note| serde_json::to_string(&Change { note }).unwrap();

        assert_eq!(write(None), "{}");
        assert_eq!(write(Some(None)), r#"{"note":null}"#);
    }
}
