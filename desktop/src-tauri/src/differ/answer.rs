//! Claude's answers to each pass (prompt.rs), read and checked before they go on. Each answer is
//! keyed by file (`{ "files": { "<path>": … } }`), every file asked for a required key and no
//! other allowed (prompt.rs, `keyed`), so Claude can't forget one or make one up; within a
//! layer, files are read in the order of their numbers, ties in the index's order.
//!
//! Each answer is still checked, as the schema's hold is Claude Code's, not ours: a refused one
//! says the first problem found, for Claude to be asked again with it (prompt.rs, `again`).
//! Wherever an answer holds whys, core's `check` reads the groups made of it, as the API does
//! when the diff is answered, so the desktop never sends what the API would refuse. Pure.

use std::collections::BTreeMap;

use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::Value;
use xsocial_core::diffs::{Group, Placed, check};
use xsocial_core::layers::Layer;

use super::plan::{Order, Placement};

/// An answer keyed by file, each path's value read as `T`; sorted by path, so the first problem
/// named is always the same one.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Keyed<T> {
    files: BTreeMap<String, T>,
}

/// A file in the one pass's answer: its layer, its place in it, why it changed.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Whole {
    layer: Option<String>,
    order: u32,
    why: String,
}

/// A file in the placing pass's answer: its layer.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Place {
    layer: Option<String>,
}

/// A file in an ordering pass's answer: its place in its layer, why it changed.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Ordered {
    order: u32,
    why: String,
}

/// `answer` read as a keyed answer of `T`s; the problem, in words for Claude, when it isn't
/// shaped so, or names a file not among `paths`.
fn keyed<T: DeserializeOwned>(
    answer: Value,
    paths: &[String],
) -> Result<BTreeMap<String, T>, String> {
    let keyed: Keyed<T> = serde_json::from_value(answer)
        .map_err(|error| format!("it isn't shaped as asked ({error})"))?;
    match keyed.files.keys().find(|path| !paths.contains(path)) {
        Some(path) => Err(format!("`{path}` isn't one of the files given")),
        None => Ok(keyed.files),
    }
}

/// Why `layer` can't be kept: it isn't one of the diff's `layers` (Other, `None`, always is).
fn unknown_layer(layer: Option<&String>, layers: &[Layer]) -> Option<String> {
    let id = layer?;
    if layers.iter().any(|known| known.id == *id) {
        return None;
    }
    Some(format!(
        "there is no layer {id}: place files in the layers given, by id, or in Other (null)"
    ))
}

/// The files at `paths` that `keyed` answers, as `pick` reads each (`None` leaving it out), in
/// the order of their numbers, ties in the order of `paths`.
///
///   paths [a, b, c]; numbers a 2, b 1, c 2 → [b, a, c]
fn numbered<T>(
    paths: &[String],
    keyed: &BTreeMap<String, T>,
    pick: impl Fn(&T) -> Option<(u32, String)>,
) -> Vec<Placed> {
    let mut picked: Vec<(u32, usize, Placed)> = paths
        .iter()
        .enumerate()
        .filter_map(|(index, path)| {
            let (order, why) = keyed.get(path).and_then(&pick)?;
            Some((
                order,
                index,
                Placed {
                    path: path.clone(),
                    why,
                },
            ))
        })
        .collect();
    picked.sort_by_key(|(order, index, _)| (*order, *index));
    picked.into_iter().map(|(_, _, placed)| placed).collect()
}

/// The one pass's `answer` for the files at `paths` (none a test), in a diff of `layers`: its
/// groups, each layer's files in their numbers' order, the layers in their order then Other,
/// checked (core's `check`).
///
///   a.tsx UI 1, b.sql Schema 1, c.tsx UI 2 → [Schema [b.sql], UI [a.tsx, c.tsx]]
pub fn read_whole(answer: Value, layers: &[Layer], paths: &[String]) -> Result<Vec<Group>, String> {
    let keyed: BTreeMap<String, Whole> = keyed(answer, paths)?;
    if let Some(problem) = keyed
        .values()
        .find_map(|file| unknown_layer(file.layer.as_ref(), layers))
    {
        return Err(problem);
    }

    // Each layer's files, in the layers' order then Other; none for an empty layer.
    let order = layers
        .iter()
        .map(|layer| Some(layer.id.clone()))
        .chain([None]);
    let groups: Vec<Group> = order
        .map(|layer| {
            let files = numbered(paths, &keyed, |file| {
                (file.layer == layer).then(|| (file.order, file.why.clone()))
            });
            Group { layer, files }
        })
        .filter(|group| !group.files.is_empty())
        .collect();

    let asked: Vec<&str> = paths.iter().map(String::as_str).collect();
    match check(&groups, layers, &asked) {
        Some(problem) => Err(problem),
        None => Ok(groups),
    }
}

/// The placing pass's `answer` for the files at `paths` (none a test), in a diff of `layers`:
/// where each was placed, in the order of `paths`.
///
/// | answer                          | result                                   |
/// | ------------------------------- | ---------------------------------------- |
/// | each path, in `l1` or null      | the placements, in the order of `paths`  |
/// | a layer `zz`                    | "there is no layer zz: …"                |
/// | `x.rs`, not among them          | "`x.rs` isn't one of the files given"    |
/// | `b.rs` left out                 | "`b.rs` is placed in no layer"           |
pub fn read_place(
    answer: Value,
    layers: &[Layer],
    paths: &[String],
) -> Result<Vec<Placement>, String> {
    let keyed: BTreeMap<String, Place> = keyed(answer, paths)?;
    if let Some(problem) = keyed
        .values()
        .find_map(|file| unknown_layer(file.layer.as_ref(), layers))
    {
        return Err(problem);
    }
    paths
        .iter()
        .map(|path| match keyed.get(path) {
            Some(file) => Ok(Placement {
                path: path.clone(),
                layer: file.layer.clone(),
            }),
            None => Err(format!("`{path}` is placed in no layer")),
        })
        .collect()
}

/// An ordering pass's `answer` for `order`'s files, in a diff of `layers`: its files in their
/// numbers' order, each with its why, checked as one group of its layer (core's `check`).
pub fn read_order(answer: Value, order: &Order, layers: &[Layer]) -> Result<Vec<Placed>, String> {
    let keyed: BTreeMap<String, Ordered> = keyed(answer, &order.paths)?;
    let group = Group {
        layer: order.layer.clone(),
        files: numbered(&order.paths, &keyed, |file| {
            Some((file.order, file.why.clone()))
        }),
    };
    let asked: Vec<&str> = order.paths.iter().map(String::as_str).collect();
    if let Some(problem) = check(std::slice::from_ref(&group), layers, &asked) {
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

    fn paths_of(files: &[Placed]) -> Vec<&str> {
        files.iter().map(|file| file.path.as_str()).collect()
    }

    #[test]
    fn reads_the_one_pass_in_the_layers_order_and_each_layers_numbers() {
        let answer = json!({ "files": {
            "a.tsx": { "layer": "ui", "order": 2, "why": "Shows it." },
            "b.sql": { "layer": "schema", "order": 1, "why": "Adds it." },
            "c.tsx": { "layer": "ui", "order": 1, "why": "Adds the row." },
            "d.md": { "layer": null, "order": 1, "why": "Says how." },
        } });
        let paths = named(&["a.tsx", "b.sql", "c.tsx", "d.md"]);

        let groups = read_whole(answer, &layers(), &paths).unwrap();

        let shown: Vec<(Option<&str>, Vec<&str>)> = groups
            .iter()
            .map(|group| (group.layer.as_deref(), paths_of(&group.files)))
            .collect();
        assert_eq!(
            shown,
            [
                (Some("schema"), vec!["b.sql"]),
                (Some("ui"), vec!["c.tsx", "a.tsx"]),
                (None, vec!["d.md"]),
            ]
        );
    }

    #[test]
    fn keeps_the_index_order_on_a_tie() {
        let answer = json!({ "files": {
            "b.rs": { "layer": null, "order": 1, "why": "Changes it." },
            "a.rs": { "layer": null, "order": 1, "why": "Changes it." },
        } });

        let groups = read_whole(answer, &layers(), &named(&["a.rs", "b.rs"])).unwrap();

        assert_eq!(paths_of(&groups[0].files), ["a.rs", "b.rs"]);
    }

    #[test]
    fn refuses_a_one_pass_answer_it_cannot_keep() {
        let paths = named(&["a.rs", "b.rs"]);
        let refused =
            |files: Value| read_whole(json!({ "files": files }), &layers(), &paths).unwrap_err();
        let file = |layer: Value| json!({ "layer": layer, "order": 1, "why": "Changes it." });

        assert_eq!(
            refused(json!({ "a.rs": file(Value::Null) })),
            "`b.rs` is placed in no layer"
        );
        assert_eq!(
            refused(
                json!({ "a.rs": file(Value::Null), "b.rs": file(Value::Null), "x.rs": file(Value::Null) })
            ),
            "`x.rs` isn't one of the files given"
        );
        assert!(
            refused(json!({ "a.rs": file(json!("zz")), "b.rs": file(Value::Null) }))
                .starts_with("there is no layer zz")
        );
        assert!(refused(json!([])).starts_with("it isn't shaped as asked"));
        let blank = json!({ "layer": null, "order": 1, "why": "" });
        assert!(
            refused(json!({ "a.rs": blank, "b.rs": file(Value::Null) }))
                .starts_with("the why of `a.rs`")
        );
    }

    #[test]
    fn reads_where_each_file_was_placed_in_the_order_given() {
        let paths = named(&["a/x.rs", "a/y.rs", "b/z.md"]);
        let answer = json!({ "files": {
            "b/z.md": { "layer": null },
            "a/y.rs": { "layer": "ui" },
            "a/x.rs": { "layer": "schema" },
        } });

        let placed = read_place(answer, &layers(), &paths).unwrap();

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
            |files: Value| read_place(json!({ "files": files }), &layers(), &paths).unwrap_err();

        assert!(
            refused(json!({ "a.rs": { "layer": "zz" }, "b.rs": { "layer": null } }))
                .starts_with("there is no layer zz")
        );
        assert_eq!(
            refused(json!({ "x.rs": { "layer": null } })),
            "`x.rs` isn't one of the files given"
        );
        assert_eq!(
            refused(json!({ "a.rs": { "layer": null } })),
            "`b.rs` is placed in no layer"
        );
    }

    #[test]
    fn reads_an_ordering_pass_in_its_numbers_order() {
        let order = Order {
            layer: Some("ui".to_string()),
            paths: named(&["a.tsx", "b.tsx"]),
        };
        let answer = |files: Value| read_order(json!({ "files": files }), &order, &layers());

        let files = answer(json!({
            "a.tsx": { "order": 2, "why": "Lists the rows." },
            "b.tsx": { "order": 1, "why": "Adds the row." },
        }))
        .unwrap();

        assert_eq!(paths_of(&files), ["b.tsx", "a.tsx"]);
        assert_eq!(
            answer(json!({ "b.tsx": { "order": 1, "why": "Adds the row." } })),
            Err("`a.tsx` is placed in no layer".to_string())
        );
    }
}
