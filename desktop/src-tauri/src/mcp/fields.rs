//! Answers cut to the fields Claude asks for. Every tool takes an optional `fields`, a list of
//! dotted paths, and its answer keeps only those, so a list of 50 leads Claude only needs the
//! names of costs their names, not their headlines, pictures and dates. The server takes `fields`
//! out of the call before the tool sees it ([`take`]), cuts the answer after ([`select`]), and
//! lists every tool with it ([`advertised`]); no tool's own code knows of it.
//!
//! ```text
//!   list_companies { "fields": ["name", "leadCount"] }
//!   → { "companies": [{ "name": "Neuodev", "leadCount": 3 }, …], "total": 12, "next": "…" }
//! ```

use std::sync::Arc;

use rmcp::model::{CallToolResponse, ContentBlock, JsonObject, Tool};
use serde_json::{Map, Value, json};

/// The argument's name, beside each tool's own.
pub const ARGUMENT: &str = "fields";

/// What the argument says it is, in every tool's input schema.
const DESCRIPTION: &str = "Keep only these fields of the answer, by dotted path: [\"name\"], [\"leads.name\", \"total\"]. On a list, each item keeps them; a page keeps its own next and total. Leave it out for the whole answer.";

/// What a `fields` that is no list of texts is told.
const NOT_PATHS: &str = "`fields` is a list of dotted paths, e.g. [\"name\", \"leads.name\"].";

/// The paths a call asks for, taken out of its arguments so the tool, which takes no field it
/// doesn't know, never sees them; `None` when it asks for none (no `fields`, or an empty list),
/// and why not for a `fields` that is no list of texts.
///
/// | arguments                             | taken                 | left            |
/// | ------------------------------------- | --------------------- | --------------- |
/// | `{ "id": "c", "fields": ["name"] }`   | `Some(["name"])`      | `{ "id": "c" }` |
/// | `{ "id": "c" }`                       | `None`                | `{ "id": "c" }` |
/// | `{ "fields": [] }`                    | `None`                | `{}`            |
/// | `{ "fields": "name" }`                | the error             | `{}`            |
pub fn take(arguments: &mut Option<JsonObject>) -> Result<Option<Vec<String>>, String> {
    let Some(given) = arguments
        .as_mut()
        .and_then(|object| object.remove(ARGUMENT))
    else {
        return Ok(None);
    };
    let paths: Vec<String> = serde_json::from_value(given).map_err(|_| NOT_PATHS.to_string())?;
    if paths.is_empty() {
        return Ok(None);
    }
    Ok(Some(paths))
}

/// A tool's answer cut to `paths` (see [`select`]): its structured content, and the text beside
/// it, which is that content as JSON. Left whole when no path is asked for, when the tool failed
/// (its error stays readable), and when it answered no structured content (a picture, a page's
/// text).
pub fn cut(response: CallToolResponse, paths: Option<&[String]>) -> CallToolResponse {
    let Some(paths) = paths else {
        return response;
    };
    let CallToolResponse::Complete(mut result) = response else {
        return response;
    };
    if result.is_error == Some(true) {
        return CallToolResponse::Complete(result);
    }
    if let Some(content) = &result.structured_content {
        let kept = select(content, paths);
        result.content = vec![ContentBlock::text(kept.to_string())];
        result.structured_content = Some(kept);
    }
    CallToolResponse::Complete(result)
}

/// `value` with only the fields of `paths` kept. A path names a field, and a dotted one a field
/// inside it ("lead.name"), inside each item of a list it meets. At the top of the answer, a path
/// naming no field there is each listed item's: a page's lists keep those fields of each of their
/// items, and its own values that are no list nor object (`next`, `total`) stay.
///
/// | value                                               | paths             | kept                                      |
/// | --------------------------------------------------- | ----------------- | ----------------------------------------- |
/// | `{ id, name, headline }`                            | `name`            | `{ name }`                                |
/// | `{ lead: { id, name } }`                            | `lead.name`       | `{ lead: { name } }`                      |
/// | `{ leads: [{ id, name }], total, next }`            | `name`            | `{ leads: [{ name }], total, next }`      |
/// | `{ cards: [{ activity: { text, url } }], next }`    | `activity.text`   | `{ cards: [{ activity: { text } }], next }` |
/// | `{ leads: [{ id, name }], total }`                  | `leads`           | `{ leads: [{ id, name }] }`               |
pub fn select(value: &Value, paths: &[String]) -> Value {
    // "leads.name" → ["leads", "name"]; an empty step ("leads..name", ".") is no step.
    let split: Vec<Vec<&str>> = paths
        .iter()
        .map(|path| path.split('.').filter(|step| !step.is_empty()).collect())
        .filter(|steps: &Vec<&str>| !steps.is_empty())
        .collect();
    picked(value, &split, true)
}

/// `value` with `paths` kept; `top` for the answer itself, whose loose paths go to its lists.
fn picked(value: &Value, paths: &[Vec<&str>], top: bool) -> Value {
    match value {
        Value::Array(items) => Value::Array(
            items
                .iter()
                .map(|item| picked(item, paths, false))
                .collect(),
        ),
        Value::Object(object) => Value::Object(object_picked(object, paths, top)),
        other => other.clone(),
    }
}

/// An object's fields that `paths` keep (see [`select`]): each field a path starts with, whole
/// when the path ends there, else with the rest of the paths kept inside it; and, at the top,
/// for the paths starting with no field of it, its lists with those kept in each item, and its
/// plain values as they are.
fn object_picked(
    object: &Map<String, Value>,
    paths: &[Vec<&str>],
    top: bool,
) -> Map<String, Value> {
    // The paths starting with no field here: at the top, each listed item's.
    let loose: Vec<Vec<&str>> = paths
        .iter()
        .filter(|steps| {
            steps
                .first()
                .is_some_and(|head| !object.contains_key(*head))
        })
        .cloned()
        .collect();
    let mut kept = Map::new();
    for (key, value) in object {
        if let Some(chosen) = chosen(key, value, paths) {
            kept.insert(key.clone(), chosen);
        } else if top
            && !loose.is_empty()
            && let Some(listed) = listed(value, &loose)
        {
            kept.insert(key.clone(), listed);
        }
    }
    kept
}

/// The field `key` as the paths starting with it keep it: whole when one ends at it, else with
/// their rest kept inside; `None` when no path starts with it.
///
///   key "lead", paths [lead.name, lead.id] → lead with { name, id }; paths [lead] → lead whole
fn chosen(key: &str, value: &Value, paths: &[Vec<&str>]) -> Option<Value> {
    let rests: Vec<Vec<&str>> = paths
        .iter()
        .filter(|steps| steps.first() == Some(&key))
        .map(|steps| steps.iter().skip(1).copied().collect())
        .collect();
    if rests.is_empty() {
        return None;
    }
    if rests.iter().any(Vec::is_empty) {
        return Some(value.clone());
    }
    Some(picked(value, &rests, false))
}

/// A field of the answer that no path names, as the loose paths keep it: a list with them kept in
/// each item, a plain value (a page's `next`, its `total`) as it is; an object, none.
fn listed(value: &Value, loose: &[Vec<&str>]) -> Option<Value> {
    match value {
        Value::Array(_) => Some(picked(value, loose, false)),
        Value::Object(_) => None,
        plain => Some(plain.clone()),
    }
}

/// `tool` as the server lists it: with `fields` among its inputs, and its output schema's fields
/// all optional, so an answer cut to some of them still matches it, as clients check.
pub fn advertised(mut tool: Tool) -> Tool {
    let mut input = (*tool.input_schema).clone();
    with_fields(&mut input);
    tool.input_schema = Arc::new(input);
    if let Some(output) = &tool.output_schema {
        let mut schema = Value::Object((**output).clone());
        unrequired(&mut schema);
        if let Value::Object(object) = schema {
            tool.output_schema = Some(Arc::new(object));
        }
    }
    tool
}

/// An input schema with `fields` among its properties.
fn with_fields(schema: &mut JsonObject) {
    let field =
        json!({ "type": "array", "items": { "type": "string" }, "description": DESCRIPTION });
    let properties = schema
        .entry("properties")
        .or_insert_with(|| Value::Object(Map::new()));
    if let Value::Object(properties) = properties {
        properties.insert(ARGUMENT.to_string(), field);
    }
}

/// A schema with no field required anywhere in it, its definitions included.
///
///   { "required": ["id"], "properties": { "lead": { "required": ["name"] } } }
///     → { "properties": { "lead": {} } }
fn unrequired(schema: &mut Value) {
    match schema {
        Value::Object(object) => {
            object.remove("required");
            object.values_mut().for_each(unrequired);
        }
        Value::Array(items) => items.iter_mut().for_each(unrequired),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paths(given: &[&str]) -> Vec<String> {
        given.iter().map(|path| path.to_string()).collect()
    }

    #[test]
    fn takes_the_paths_out_of_the_arguments() {
        let mut arguments = json!({ "id": "c", "fields": ["name"] })
            .as_object()
            .cloned();

        assert_eq!(take(&mut arguments), Ok(Some(paths(&["name"]))));
        assert_eq!(arguments, json!({ "id": "c" }).as_object().cloned());

        let mut none = json!({ "id": "c" }).as_object().cloned();
        assert_eq!(take(&mut none), Ok(None));
        let mut empty = json!({ "fields": [] }).as_object().cloned();
        assert_eq!(take(&mut empty), Ok(None));
        let mut wrong = json!({ "fields": "name" }).as_object().cloned();
        assert_eq!(take(&mut wrong), Err(NOT_PATHS.to_string()));
        assert_eq!(take(&mut None), Ok(None));
    }

    #[test]
    fn keeps_an_objects_fields_and_those_inside_them() {
        let lead = json!({ "id": "l", "name": "Jane", "headline": "CTO" });
        assert_eq!(select(&lead, &paths(&["name"])), json!({ "name": "Jane" }));

        let found = json!({ "lead": { "id": "l", "name": "Jane" }, "found": true });
        assert_eq!(
            select(&found, &paths(&["lead.name"])),
            json!({ "lead": { "name": "Jane" } })
        );
    }

    #[test]
    fn keeps_each_listed_items_fields_and_the_pages_own() {
        let page = json!({
            "companies": [{ "id": "a", "name": "Acme", "leadCount": 2 }, { "id": "n", "name": "Neuodev", "leadCount": 3 }],
            "total": 2,
            "next": null,
        });

        assert_eq!(
            select(&page, &paths(&["name"])),
            json!({ "companies": [{ "name": "Acme" }, { "name": "Neuodev" }], "total": 2, "next": null })
        );
        assert_eq!(
            select(&page, &paths(&["companies"])),
            json!({ "companies": page["companies"] }),
            "a list named whole, alone"
        );
    }

    #[test]
    fn goes_inside_each_items_objects() {
        let page = json!({
            "cards": [{ "activity": { "text": "Hiring", "url": "u" }, "proposal": { "id": "p" } }],
            "next": "c2",
        });

        assert_eq!(
            select(&page, &paths(&["activity.text"])),
            json!({ "cards": [{ "activity": { "text": "Hiring" } }], "next": "c2" })
        );
    }

    #[test]
    fn ignores_empty_steps() {
        let lead = json!({ "name": "Jane", "id": "l" });
        assert_eq!(
            select(&lead, &paths(&[".name.", ""])),
            json!({ "name": "Jane" })
        );
    }

    #[test]
    fn lists_every_tool_with_fields_and_its_output_unrequired() {
        let input = json!({ "type": "object", "properties": { "id": { "type": "string" } }, "additionalProperties": false });
        let output = json!({ "type": "object", "required": ["id"], "properties": { "lead": { "required": ["name"] } } });
        let tool = Tool::new(
            "get_lead",
            "One lead.",
            Arc::new(input.as_object().cloned().unwrap()),
        )
        .with_raw_output_schema(Arc::new(output.as_object().cloned().unwrap()));

        let listed = advertised(tool);

        assert_eq!(listed.input_schema["properties"][ARGUMENT]["type"], "array");
        assert_eq!(listed.input_schema["properties"]["id"]["type"], "string");
        let schema = Value::Object((*listed.output_schema.unwrap()).clone());
        assert_eq!(
            schema,
            json!({ "type": "object", "properties": { "lead": {} } })
        );
    }
}
