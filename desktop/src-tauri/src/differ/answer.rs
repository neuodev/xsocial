//! Claude's answers to each pass (prompt.rs), read and checked before they go on: a refused one
//! says the first problem found, for Claude to be asked again with it (prompt.rs, `again`).
//! Wherever an answer holds whys, core's `check` reads it, as the API does when the diff is
//! answered, so the desktop never sends what the API would refuse, and says it in the same
//! words. Pure.

use std::collections::HashSet;

use serde::Deserialize;
use serde_json::Value;
use xsocial_core::diffs::{Group, Placed, check, ordered};
use xsocial_core::layers::Layer;

use super::plan::{Order, Placement};

/// The one pass's answer, as its schema shapes it.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Whole {
    groups: Vec<Group>,
}

/// The placing pass's answer.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Place {
    placed: Vec<Placing>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Placing {
    path: String,
    layer: Option<String>,
}

/// An ordering pass's answer.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Ordered {
    files: Vec<Placed>,
}

/// `answer` read as `T`; the problem, in words for Claude, when it isn't shaped so.
fn shaped<T: for<'de> Deserialize<'de>>(answer: Value) -> Result<T, String> {
    serde_json::from_value(answer).map_err(|error| format!("it isn't shaped as asked ({error})"))
}

/// The one pass's `answer` for a diff of `layers` whose changed files are at `paths` (tests
/// among them, set apart): its groups, checked (core's `check`), in the layers' order.
pub fn read_whole(answer: Value, layers: &[Layer], paths: &[String]) -> Result<Vec<Group>, String> {
    let whole: Whole = shaped(answer)?;
    let paths: Vec<&str> = paths.iter().map(String::as_str).collect();
    if let Some(problem) = check(&whole.groups, layers, &paths) {
        return Err(problem);
    }
    Ok(ordered(whole.groups, layers))
}

/// The placing pass's `answer` for the files at `paths` (none a test), in a diff of `layers`:
/// where each was placed, in the order of `paths`. Refused for a layer the diff hasn't, a path
/// not among them, one placed twice, or one left out.
///
/// | answer                          | result                                   |
/// | ------------------------------- | ---------------------------------------- |
/// | each path once, in `l1` or null | the placements, in the order of `paths`  |
/// | a layer `zz`                    | "there is no layer zz: …"                |
/// | `x.rs`, not among them          | "`x.rs` isn't one of the files given"    |
/// | `a.rs` twice                    | "`a.rs` is placed twice"                 |
/// | `b.rs` left out                 | "`b.rs` is placed in no layer"           |
pub fn read_place(
    answer: Value,
    layers: &[Layer],
    paths: &[String],
) -> Result<Vec<Placement>, String> {
    let place: Place = shaped(answer)?;

    // Each placement in one of the diff's layers or Other, of a path given, once.
    let given: HashSet<&str> = paths.iter().map(String::as_str).collect();
    let mut seen: HashSet<&str> = HashSet::new();
    for placing in &place.placed {
        if let Some(id) = &placing.layer
            && !layers.iter().any(|layer| layer.id == *id)
        {
            return Err(format!(
                "there is no layer {id}: place files in the layers given, by id, or in Other (null)"
            ));
        }
        let path = placing.path.as_str();
        if !given.contains(path) {
            return Err(format!("`{path}` isn't one of the files given"));
        }
        if !seen.insert(path) {
            return Err(format!("`{path}` is placed twice"));
        }
    }

    // Every path placed, read back in the order given, which keeps each folder together.
    paths
        .iter()
        .map(|path| {
            place
                .placed
                .iter()
                .find(|placing| placing.path == *path)
                .map(|placing| Placement {
                    path: path.clone(),
                    layer: placing.layer.clone(),
                })
                .ok_or_else(|| format!("`{path}` is placed in no layer"))
        })
        .collect()
}

/// An ordering pass's `answer` for `order`'s files, in a diff of `layers`: its files in the order
/// to read them, each with its why, checked as one group of its layer (core's `check`).
pub fn read_order(answer: Value, order: &Order, layers: &[Layer]) -> Result<Vec<Placed>, String> {
    let ordered: Ordered = shaped(answer)?;
    let group = Group {
        layer: order.layer.clone(),
        files: ordered.files,
    };
    let paths: Vec<&str> = order.paths.iter().map(String::as_str).collect();
    if let Some(problem) = check(std::slice::from_ref(&group), layers, &paths) {
        return Err(problem);
    }
    Ok(group.files)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn layers() -> Vec<Layer> {
        ["schema", "ui"]
            .map(|id| Layer {
                id: id.to_string(),
                name: id.to_uppercase(),
                description: "x".to_string(),
            })
            .to_vec()
    }

    fn named(paths: &[&str]) -> Vec<String> {
        paths.iter().map(|path| path.to_string()).collect()
    }

    #[test]
    fn reads_the_one_pass_in_the_layers_order() {
        let answer = json!({ "groups": [
            { "layer": "ui", "files": [ { "path": "a.tsx", "why": "Shows it." } ] },
            { "layer": "schema", "files": [ { "path": "b.sql", "why": "Adds it." } ] },
        ] });
        let paths = named(&["a.tsx", "b.sql", "tests/c.rs"]);

        let groups = read_whole(answer, &layers(), &paths).unwrap();

        let order: Vec<Option<&str>> = groups.iter().map(|group| group.layer.as_deref()).collect();
        assert_eq!(order, [Some("schema"), Some("ui")]);
        assert_eq!(
            read_whole(json!({ "groups": [] }), &layers(), &paths),
            Err("`a.tsx` is placed in no layer".to_string())
        );
        assert!(
            read_whole(json!({ "files": [] }), &layers(), &paths)
                .unwrap_err()
                .starts_with("it isn't shaped as asked")
        );
    }

    #[test]
    fn reads_where_each_file_was_placed_in_the_order_given() {
        let paths = named(&["a/x.rs", "a/y.rs", "b/z.md"]);
        let answer = |placed: Value| read_place(json!({ "placed": placed }), &layers(), &paths);

        let placed = answer(json!([
            { "path": "b/z.md", "layer": null },
            { "path": "a/y.rs", "layer": "ui" },
            { "path": "a/x.rs", "layer": "schema" },
        ]))
        .unwrap();

        let shown: Vec<(&str, Option<&str>)> = placed
            .iter()
            .map(|placement| (placement.path.as_str(), placement.layer.as_deref()))
            .collect();
        assert_eq!(
            shown,
            [
                ("a/x.rs", Some("schema")),
                ("a/y.rs", Some("ui")),
                ("b/z.md", None)
            ]
        );
    }

    #[test]
    fn refuses_a_placing_it_cannot_keep() {
        let paths = named(&["a.rs", "b.rs"]);
        let refused =
            |placed: Value| read_place(json!({ "placed": placed }), &layers(), &paths).unwrap_err();

        assert!(
            refused(json!([{ "path": "a.rs", "layer": "zz" }])).starts_with("there is no layer zz")
        );
        assert_eq!(
            refused(json!([{ "path": "x.rs", "layer": null }])),
            "`x.rs` isn't one of the files given"
        );
        assert_eq!(
            refused(json!([
                { "path": "a.rs", "layer": null },
                { "path": "a.rs", "layer": "ui" },
            ])),
            "`a.rs` is placed twice"
        );
        assert_eq!(
            refused(json!([{ "path": "a.rs", "layer": null }])),
            "`b.rs` is placed in no layer"
        );
    }

    #[test]
    fn reads_an_ordering_pass_as_one_group_of_its_layer() {
        let order = Order {
            layer: Some("ui".to_string()),
            paths: named(&["a.tsx", "b.tsx"]),
        };
        let answer = |files: Value| read_order(json!({ "files": files }), &order, &layers());

        let files = answer(json!([
            { "path": "b.tsx", "why": "Adds the row." },
            { "path": "a.tsx", "why": "Lists the rows." },
        ]))
        .unwrap();

        let paths: Vec<&str> = files.iter().map(|file| file.path.as_str()).collect();
        assert_eq!(paths, ["b.tsx", "a.tsx"], "in Claude's order");
        assert_eq!(
            answer(json!([{ "path": "b.tsx", "why": "Adds the row." }])),
            Err("`a.tsx` is placed in no layer".to_string())
        );
    }
}
