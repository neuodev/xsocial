//! Values written into SQL text, for the queries wrangler runs: the seed's own SQL, never what a
//! user typed, but quoted all the same, as a lead's name or a post holds quotes.

use std::collections::HashSet;

use serde_json::Value;

use crate::scrub::Row;

/// The statement putting `row` in `table`, with only its columns the table has here, by name (the
/// same statement whatever order serde_json keeps a row's columns in); `None` when it has none
/// of them. A column the deployed API had and this branch doesn't
/// (or no longer) is left out, and one this branch added takes its default:
///
/// | table has         | row                                    | statement                                         |
/// | ----------------- | -------------------------------------- | ------------------------------------------------- |
/// | id, name          | `{ "id": "t1", "name": "Job's" }`      | `INSERT INTO tags (id, name) VALUES ('t1', 'Job''s');` |
/// | id                | `{ "id": "t1", "gone": 1 }`            | `INSERT INTO tags (id) VALUES ('t1');`            |
/// | id                | `{ "other": 1 }`                       | `None`                                            |
pub fn insert(table: &str, columns: &HashSet<String>, row: &Row) -> Option<String> {
    let mut kept: Vec<(&String, &Value)> = row
        .iter()
        .filter(|(column, _)| columns.contains(column.as_str()))
        .collect();
    kept.sort_by_key(|(column, _)| *column);
    if kept.is_empty() {
        return None;
    }
    let names: Vec<&str> = kept.iter().map(|(column, _)| column.as_str()).collect();
    let values: Vec<String> = kept.iter().map(|(_, value)| literal(value)).collect();
    Some(format!(
        "INSERT INTO {table} ({}) VALUES ({});",
        names.join(", "),
        values.join(", ")
    ))
}

/// A JSON value as an SQL literal, as D1 had it: null as `NULL`, a number as it is, a boolean as
/// 1 or 0, a text quoted; an array or object (which D1 answers as text) as its JSON, quoted.
///
/// | value          | literal       |
/// | -------------- | ------------- |
/// | `null`         | `NULL`        |
/// | `3`, `0.002`   | `3`, `0.002`  |
/// | `true`         | `1`           |
/// | `"Jane's"`     | `'Jane''s'`   |
/// | `["a"]`        | `'["a"]'`     |
fn literal(value: &Value) -> String {
    match value {
        Value::Null => "NULL".to_string(),
        Value::Bool(flag) => u8::from(*flag).to_string(),
        Value::Number(number) => number.to_string(),
        Value::String(text) => quoted(text),
        Value::Array(_) | Value::Object(_) => quoted(&value.to_string()),
    }
}

/// `text` as an SQL string literal, its single quotes doubled: `Jane's` → `'Jane''s'`.
pub fn quoted(text: &str) -> String {
    format!("'{}'", text.replace('\'', "''"))
}

/// Whether `id` is an id as the API makes them, a UUID's letters, digits and hyphens, so it can
/// stand in a query as it is: "c5fb9015-ba30-463a-8558-133b3a9bdab2" → true; "x' OR 1" → false.
pub fn is_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .chars()
            .all(|character| character.is_ascii_hexdigit() || character == '-')
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn columns(names: &[&str]) -> HashSet<String> {
        names.iter().map(|name| name.to_string()).collect()
    }

    fn row(value: Value) -> Row {
        value.as_object().cloned().unwrap()
    }

    #[test]
    fn inserts_only_the_columns_the_table_has() {
        let tags = columns(&["id", "name", "priority"]);

        assert_eq!(
            insert(
                "tags",
                &tags,
                &row(json!({ "id": "t1", "name": "Job's", "priority": null, "gone": 1 }))
            )
            .as_deref(),
            Some("INSERT INTO tags (id, name, priority) VALUES ('t1', 'Job''s', NULL);")
        );
        assert_eq!(insert("tags", &tags, &row(json!({ "gone": 1 }))), None);
    }

    #[test]
    fn writes_each_value_as_d1_had_it() {
        assert_eq!(literal(&json!(null)), "NULL");
        assert_eq!(literal(&json!(3)), "3");
        assert_eq!(literal(&json!(0.002)), "0.002");
        assert_eq!(literal(&json!(true)), "1");
        assert_eq!(literal(&json!(["a"])), "'[\"a\"]'");
    }

    #[test]
    fn quotes_a_text_doubling_its_quotes() {
        assert_eq!(quoted("Xhire"), "'Xhire'");
        assert_eq!(quoted("Jane's 'post'"), "'Jane''s ''post'''");
    }

    #[test]
    fn takes_only_an_ids_characters() {
        assert!(is_id("c5fb9015-ba30-463a-8558-133b3a9bdab2"));
        assert!(!is_id(""));
        assert!(!is_id("x' OR 1"));
    }
}
