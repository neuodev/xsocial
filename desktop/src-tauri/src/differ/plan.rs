//! How a diff is cut into Claude's passes (docs/pulls.md, §6.1), so no answer outgrows Claude's
//! context however large the pull request. Pure: what to ask, never the asking.
//!
//! ```text
//!   ≤ 150 files not tests:  Whole ── every file placed in a layer, ordered, each with its why
//!   more:                   Place ── each file in a layer, from the index alone (in parts of
//!                             │       300 at most, by folder)
//!                             └─> Order, one per layer (a layer over 150 split by folder)
//!                                 ── its files ordered, each with its why
//! ```
//!
//! The tests are never asked about: they are set apart (core's `is_test`).

use xsocial_core::diffs::{File, Group, Placed, is_test};
use xsocial_core::layers::Layer;

/// The most files one pass reads: above it, a pull request is placed first, then ordered layer
/// by layer, and a layer above it is ordered in parts.
pub const MAX_PASS_FILES: usize = 150;

/// The most files one placing pass places: each costs its answer a line, and its schema a key
/// (prompt.rs, `keyed`), which Claude Code takes on the command line; above it, they are placed
/// in parts, by folder ([`parts`]). 300 paths of 60 characters with only a layer each make a
/// schema of about 300 × (60 + 30) × 2 ≈ 54,000 characters: within macOS's and Linux's limits.
pub const MAX_PLACE_FILES: usize = 300;

/// How a diff's files are asked about first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Plan {
    /// In one pass: few enough files for one answer to place, order and explain them all.
    Whole(Vec<String>),
    /// Placed first, then ordered by layer ([`orders`]).
    InPasses(Vec<String>),
}

/// Where the placing pass put a file: in a layer by its id, or in Other (`None`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Placement {
    pub path: String,
    pub layer: Option<String>,
}

/// One ordering pass: the files of one layer (or of a part of one), in GitHub's order, for
/// Claude to put in the order to read them, each with its why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Order {
    pub layer: Option<String>,
    pub paths: Vec<String>,
}

/// How to ask about `files`: the paths of those that aren't tests, in GitHub's order, in one
/// pass when there are at most [`MAX_PASS_FILES`], else in passes.
///
/// | files not tests | plan                    |
/// | --------------- | ----------------------- |
/// | 14              | `Whole` (14 paths)      |
/// | 150             | `Whole` (150 paths)     |
/// | 151             | `InPasses` (151 paths)  |
pub fn plan(files: &[File]) -> Plan {
    let paths: Vec<String> = files
        .iter()
        .filter(|file| !is_test(&file.path))
        .map(|file| file.path.clone())
        .collect();
    if paths.len() <= MAX_PASS_FILES {
        Plan::Whole(paths)
    } else {
        Plan::InPasses(paths)
    }
}

/// The ordering passes after the placing one: one per layer holding files, in the layers' order
/// then Other, each layer's files in GitHub's order, a layer of more than `max` files cut by
/// folder ([`parts`]).
///
///   layers [Schema, UI]; placed a.tsx → UI, b.sql → Schema, c.md → Other
///     → [Order Schema [b.sql], Order UI [a.tsx], Order Other [c.md]]
pub fn orders(placements: &[Placement], layers: &[Layer], max: usize) -> Vec<Order> {
    // The layers' ids in order, then Other.
    let order = layers
        .iter()
        .map(|layer| Some(layer.id.clone()))
        .chain([None]);

    // Each layer's paths as placed, in GitHub's order, cut into parts; none for an empty layer.
    order
        .flat_map(|layer| {
            let paths: Vec<String> = placements
                .iter()
                .filter(|placement| placement.layer == layer)
                .map(|placement| placement.path.clone())
                .collect();
            parts(paths, max).into_iter().map(move |paths| Order {
                layer: layer.clone(),
                paths,
            })
        })
        .collect()
}

/// `paths` (in GitHub's order, which keeps a folder's files together) cut into parts of at most
/// `max`, whole folders kept together where they fit: each folder joins the part before while
/// it fits, else starts the next; a folder larger than `max` is cut in `max`s.
///
///   max 150; folders a/ 100, b/ 80, c/ 30 → [a/ 100], [b/ 80 + c/ 30]
///   max 150; folder a/ 320                → [150], [150], [20]
pub fn parts(paths: Vec<String>, max: usize) -> Vec<Vec<String>> {
    let mut parts: Vec<Vec<String>> = Vec::new();
    for folder in folders(paths) {
        // A folder too large for any part: cut on its own, after what came before.
        if folder.len() > max {
            parts.extend(folder.chunks(max).map(<[String]>::to_vec));
            continue;
        }
        // Else with the part before, while it fits.
        match parts.last_mut() {
            Some(last) if last.len() + folder.len() <= max => last.extend(folder),
            _ => parts.push(folder),
        }
    }
    parts
}

/// `paths` grouped by their folder, the runs of consecutive paths sharing one, in order:
/// `["a/x", "a/y", "b/z", "top.md"]` → `[["a/x", "a/y"], ["b/z"], ["top.md"]]`.
fn folders(paths: Vec<String>) -> Vec<Vec<String>> {
    let folder = |path: &str| path.rsplit_once('/').map(|(folder, _)| folder.to_string());
    let mut grouped: Vec<Vec<String>> = Vec::new();
    for path in paths {
        let same = grouped
            .last()
            .and_then(|last| last.first())
            .is_some_and(|first| folder(first) == folder(&path));
        match grouped.last_mut() {
            Some(last) if same => last.push(path),
            _ => grouped.push(vec![path]),
        }
    }
    grouped
}

/// The ordering passes' answers joined into the diff's groups: each pass's files, in its order,
/// the parts of one layer one after the other, as [`orders`] made them.
///
///   [(Schema, [b.sql]), (UI, [a.tsx]), (UI, [c.tsx])] → [Schema [b.sql], UI [a.tsx, c.tsx]]
pub fn joined(answers: Vec<(Option<String>, Vec<Placed>)>) -> Vec<Group> {
    let mut groups: Vec<Group> = Vec::new();
    for (layer, files) in answers {
        match groups.last_mut() {
            Some(last) if last.layer == layer => last.files.extend(files),
            _ => groups.push(Group { layer, files }),
        }
    }
    groups
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(path: &str) -> File {
        File {
            path: path.to_string(),
            status: "modified".to_string(),
            additions: 1,
            deletions: 0,
            patch: None,
            previous: None,
        }
    }

    fn layer(id: &str) -> Layer {
        Layer {
            id: id.to_string(),
            name: id.to_uppercase(),
            description: "x".to_string(),
        }
    }

    fn named(paths: &[&str]) -> Vec<String> {
        paths.iter().map(|path| path.to_string()).collect()
    }

    fn placed(path: &str) -> Placed {
        Placed {
            path: path.to_string(),
            why: "Changes it.".to_string(),
        }
    }

    #[test]
    fn asks_about_a_pull_request_in_one_pass_up_to_150_files_not_tests() {
        let many = |count: usize| -> Vec<File> {
            (0..count)
                .map(|n| file(&format!("src/{n}.rs")))
                .chain([file("tests/a.rs")])
                .collect()
        };

        assert!(matches!(plan(&many(150)), Plan::Whole(paths) if paths.len() == 150));
        assert!(matches!(plan(&many(151)), Plan::InPasses(paths) if paths.len() == 151));
        assert_eq!(
            plan(&[file("a.rs"), file("tests/a.rs")]),
            Plan::Whole(named(&["a.rs"]))
        );
    }

    #[test]
    fn orders_each_layer_in_its_order_then_other() {
        let placement = |path: &str, layer: Option<&str>| Placement {
            path: path.to_string(),
            layer: layer.map(str::to_string),
        };
        let placements = [
            placement("a.tsx", Some("ui")),
            placement("c.md", None),
            placement("b.sql", Some("schema")),
            placement("d.tsx", Some("ui")),
        ];

        let passes = orders(
            &placements,
            &[layer("schema"), layer("ui"), layer("api")],
            150,
        );

        let shown: Vec<(Option<&str>, Vec<&str>)> = passes
            .iter()
            .map(|order| {
                let paths = order.paths.iter().map(String::as_str).collect();
                (order.layer.as_deref(), paths)
            })
            .collect();
        assert_eq!(
            shown,
            [
                (Some("schema"), vec!["b.sql"]),
                (Some("ui"), vec!["a.tsx", "d.tsx"]),
                (None, vec!["c.md"]),
            ],
            "api holds nothing"
        );
    }

    #[test]
    fn cuts_a_large_layer_by_folder() {
        let folder = |name: &str, count: usize| -> Vec<String> {
            (0..count).map(|n| format!("{name}/{n}.rs")).collect()
        };
        let sizes =
            |parts: Vec<Vec<String>>| -> Vec<usize> { parts.iter().map(Vec::len).collect() };

        let three = [folder("a", 10), folder("b", 8), folder("c", 3)].concat();
        assert_eq!(sizes(parts(three, 15)), [10, 11], "b/ and c/ share a part");
        assert_eq!(sizes(parts(folder("a", 32), 15)), [15, 15, 2]);
        assert_eq!(sizes(parts(Vec::new(), 15)), Vec::<usize>::new());
        assert_eq!(
            parts(named(&["a/x", "b/y", "top.md"]), 2),
            [named(&["a/x", "b/y"]), named(&["top.md"])]
        );
    }

    #[test]
    fn joins_a_layers_parts_into_one_group() {
        let answers = vec![
            (Some("schema".to_string()), vec![placed("b.sql")]),
            (Some("ui".to_string()), vec![placed("a.tsx")]),
            (Some("ui".to_string()), vec![placed("c.tsx")]),
            (None, vec![placed("d.md")]),
        ];

        let groups = joined(answers);

        let shown: Vec<(Option<&str>, usize)> = groups
            .iter()
            .map(|group| (group.layer.as_deref(), group.files.len()))
            .collect();
        assert_eq!(shown, [(Some("schema"), 1), (Some("ui"), 2), (None, 1)]);
    }
}
