//! What Claude is asked to order a diff's files (docs/pulls.md, §6.1), in the sections of
//! src/prompt.rs: the system prompt, the same for every pass ([`system`]); each pass's question
//! ([`whole`], [`place`], [`order`]), with the repository, its layers and the index of the files
//! it reads; and each pass's JSON Schema, which Claude Code holds its answer to. Pure: the
//! patches are files the differ writes (differ.rs), which Claude opens from the index.
//!
//! Nothing here judges the code: Claude orders the files and says why each changed, never
//! whether it is right.

use serde_json::{Map, Value, json};
use xsocial_core::diffs::{File, MAX_WHY_CHARS};
use xsocial_core::github::Repository;
use xsocial_core::layers::Layer;

use crate::prompt::{Section, compose, render, section};

section! {
    /// Who Claude is here: it orders, never reviews.
    struct Identity {
        body: "
            You put a pull request's changed files in the order a teammate should read them, so
            each change makes sense by the time they reach it, and say in one line why each file
            was created or changed. You never review the code: no verdicts, no suggestions, no
            praise, no worries. You only order it and explain it.
        ",
    }
}

section! {
    /// How the files are ordered: by layer, then by what builds on what.
    struct Ordering {
        title: "The order",
        body: "
            The repository's layers are given in their order, from its base to its top, each
            with what belongs in it. Place each file in the one layer its change belongs to by
            that description, or in Other when it fits none (by its layer `null`). Tests are set
            apart and never given.

            Within a layer, number its files in the order to read them, 1 first, by how their
            changes build on each other: a file before the files whose changes use it. A helper
            before its callers, a type before what uses it, a schema before the code reading it,
            a module before the file that declares or exports it, a route or export table last.
            Files whose changes don't touch each other keep their order in the index.

            Answer every file under its own path, as the index writes it: each one is asked
            for, and no other.
        ",
    }
}

section! {
    /// What each file's line says.
    struct Whys {
        title: "Why each changed",
        body: "
            For each file, one line of at most {max} characters on why it was created or changed
            in this pull request: what its change does, for what. Present tense, starting with
            a verb, naming what the reader will meet in its patch.

            - Good: \"Adds the `diffs` table, one row per build of a PR's files.\"
            - Good: \"Leases a diff to one desktop, fenced by its lease id.\"
            - Never: \"Looks good.\", \"Should validate the input.\", \"Updated file.\"
        ",
        max: usize => |max: &usize| max.to_string(),
    }
}

section! {
    /// Where the changes are, and how to read them.
    struct Reading {
        title: "Reading the changes",
        body: "
            The index lists each changed file: its path, how it changed, its lines added and
            removed, and the file holding its patch (a unified diff), relative to the folder you
            run in. Open the patches you need with Read; grep them when looking for a name. A file
            with no patch is binary, or too large for GitHub to show: place it by its path.
        ",
    }
}

/// The system prompt of every pass: who Claude is, how it orders, what each why says, and
/// where the patches are.
pub fn system() -> String {
    compose(&[
        &Identity {},
        &Ordering {},
        &Whys { max: MAX_WHY_CHARS },
        &Reading {},
    ])
}

section! {
    /// The repository the pull request is on, and what to know when reading it.
    struct About<'a> {
        title: "The repository",
        body: "
            {name}: {description}

            {context}
        ",
        name: String => render::text,
        description: &'a str => render::text,
        context: Option<&'a str> => render::or("(Nothing more is said of it.)"),
    }
}

section! {
    /// The layers a file is placed in, in their order.
    struct Layers<'a> {
        title: "Its layers, from its base to its top",
        body: "
            {layers}
        ",
        layers: &'a [Layer] => render::list(layer, "(It has none: place every file in Other.)"),
    }
}

/// A layer as the prompt shows it: its name, its id to answer with, then its description.
///
///   "## Schema (id `a108…`)\n\nSQL migrations."
fn layer(layer: &Layer) -> String {
    format!(
        "## {} (id `{}`)\n\n{}\n",
        layer.name, layer.id, layer.description
    )
}

section! {
    /// The files a pass reads, and where their patches are.
    struct Index<'a> {
        title: "The changed files",
        body: "
            {entries}
        ",
        entries: &'a [Entry] => render::list(Entry::line, "(none)"),
    }
}

/// A changed file as the index lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub path: String,
    pub status: String,
    pub additions: u32,
    pub deletions: u32,
    /// Its path before, for a file renamed or copied.
    pub previous: Option<String>,
    /// The file holding its patch, relative to the folder Claude runs in: `patches/0007.diff`;
    /// none for a file GitHub gave none.
    pub patch: Option<String>,
}

impl Entry {
    /// Its line in the index.
    ///
    /// | file                                   | line                                                        |
    /// | -------------------------------------- | ----------------------------------------------------------- |
    /// | api/src/lib.rs, modified, its patch 7  | `- api/src/lib.rs · modified · +12 −3 · patches/0007.diff`  |
    /// | renamed from old.rs                    | `- new.rs · renamed from old.rs · +0 −0 · patches/0002.diff`|
    /// | logo.png, no patch                     | `- logo.png · added · +0 −0 · no patch`                     |
    fn line(&self) -> String {
        let status = match &self.previous {
            Some(previous) => format!("{} from {previous}", self.status),
            None => self.status.clone(),
        };
        let patch = self.patch.as_deref().unwrap_or("no patch");
        format!(
            "- {} · {status} · +{} −{} · {patch}",
            self.path, self.additions, self.deletions
        )
    }
}

/// Where the patch of the `n`th file of a snapshot (from 0) is written, relative to the folder
/// Claude runs in, its number padded so they list in order: 7 → `patches/0007.diff`.
pub fn patch_file(n: usize) -> String {
    format!("patches/{n:04}.diff")
}

/// The index of the files at `paths` among `files` (a diff's snapshot), in the order of
/// `paths`, each pointing to its patch file by its place in the snapshot ([`patch_file`]).
pub fn entries(files: &[File], paths: &[String]) -> Vec<Entry> {
    // Each path's file with its place in the snapshot, which numbers its patch file.
    paths
        .iter()
        .filter_map(|path| {
            files
                .iter()
                .enumerate()
                .find(|(_, file)| file.path == *path)
        })
        .map(|(n, file)| Entry {
            path: file.path.clone(),
            status: file.status.clone(),
            additions: file.additions,
            deletions: file.deletions,
            previous: file.previous.clone(),
            patch: file.patch.as_ref().map(|_| patch_file(n)),
        })
        .collect()
}

section! {
    /// The task of the one pass: every file placed, ordered and explained.
    struct WholeTask {
        title: "Your task",
        body: "
            Answer every file of the index under its path: the layer it belongs in, by its id,
            or `null` for Other; its place in that layer's order, 1 first; and why it changed.
        ",
    }
}

section! {
    /// The task of the placing pass: each file in a layer, from the index.
    struct PlaceTask {
        title: "Your task",
        body: "
            This pull request is large, so it is read in passes: this one only places files.
            Answer every file of the index under its path with the layer it belongs in, by its
            id, or `null` for Other, by its path and what the layers hold; open a patch only when
            its path can't tell. The files are ordered and explained after, layer by layer.
        ",
    }
}

section! {
    /// The task of an ordering pass: one layer's files ordered and explained.
    struct OrderTask<'a> {
        title: "Your task",
        body: "
            This pull request is large, so it is read in passes: these files were placed in
            {layer}. Answer every one of them under its path with its place in the order to read
            them, 1 first, and why it changed.
        ",
        layer: Option<&'a Layer> => |layer: &Option<&Layer>| match layer {
            Some(layer) => format!("the layer {}", layer.name),
            None => "Other, as they fit no layer".to_string(),
        },
    }
}

/// The repository's section, as [`About`] shows it: "acme/app: The app".
fn about(repository: &Repository) -> About<'_> {
    About {
        name: format!("{}/{}", repository.owner, repository.name),
        description: &repository.description,
        context: repository.context.as_deref(),
    }
}

/// The question of the one pass: the repository, its layers, every file, and the task.
pub fn whole(repository: &Repository, layers: &[Layer], entries: &[Entry]) -> String {
    compose(&[
        &about(repository),
        &Layers { layers },
        &Index { entries },
        &WholeTask {},
    ])
}

/// The question of the placing pass: the repository, its layers, every file, and the task.
pub fn place(repository: &Repository, layers: &[Layer], entries: &[Entry]) -> String {
    compose(&[
        &about(repository),
        &Layers { layers },
        &Index { entries },
        &PlaceTask {},
    ])
}

/// The question of an ordering pass: the repository, the files of `layer` (Other when `None`)
/// it orders, and the task.
pub fn order(repository: &Repository, layer: Option<&Layer>, entries: &[Entry]) -> String {
    compose(&[&about(repository), &Index { entries }, &OrderTask { layer }])
}

section! {
    /// Why the last answer was refused, for Claude to answer again.
    struct Refused<'a> {
        title: "Your last answer",
        body: "
            It was refused: {problem}. Answer again, the whole answer, fixing that.
        ",
        problem: &'a str => render::text,
    }
}

/// `question` asked again, after an answer refused for `problem`:
/// "…\n\n# Your last answer\n\nIt was refused: `a.rs` is placed twice. Answer again, …".
pub fn again(question: &str, problem: &str) -> String {
    format!("{question}\n\n{}", Refused { problem }.render())
}

/// What a layer is answered with: one of the diff's layers by its id, or `null` for Other.
fn layer_schema(layers: &[Layer]) -> Value {
    let ids = layers
        .iter()
        .map(|layer| Value::String(layer.id.clone()))
        .chain([Value::Null]);
    json!({ "enum": ids.collect::<Vec<_>>() })
}

/// A file's place in its layer's order: 1 first.
fn order_value() -> Value {
    json!({ "type": "integer", "minimum": 1 })
}

/// Why a file changed: one line of 1 to 200 characters.
fn why_value() -> Value {
    json!({ "type": "string", "minLength": 1, "maxLength": MAX_WHY_CHARS })
}

/// An answer keyed by file, so none is forgotten or made up: `{ "files": { "<path>": … } }`,
/// every one of `paths` a required key, no other key allowed, each matching `value`. `value` is
/// written once, under `$defs`, each path pointing to it, so each file costs the schema one
/// short line: Claude Code takes it on the command line, which Windows caps at 32,767
/// characters (150 paths of 60 characters ≈ 150 × (60 + 30) × 2 ≈ 27,000, the required list
/// included).
///
///   ["a.rs", "b.rs"] → { "$defs": { "file": value }, "properties": { "files": { "properties":
///     { "a.rs": { "$ref": "#/$defs/file" }, "b.rs": { … } }, "required": ["a.rs", "b.rs"],
///     "additionalProperties": false } }, … }
fn keyed(paths: &[String], value: Value) -> Value {
    let each = json!({ "$ref": "#/$defs/file" });
    let properties: Map<String, Value> = paths
        .iter()
        .map(|path| (path.clone(), each.clone()))
        .collect();
    json!({
        "type": "object",
        "$defs": { "file": value },
        "properties": {
            "files": {
                "type": "object",
                "properties": properties,
                "required": paths,
                "additionalProperties": false,
            },
        },
        "required": ["files"],
        "additionalProperties": false,
    })
}

/// The one pass's answer, each file at `paths` keyed:
/// `{ "files": { "<path>": { "layer": "<id>" or null, "order": 1, "why": "…" } } }`.
pub fn whole_schema(layers: &[Layer], paths: &[String]) -> Value {
    let value = json!({
        "type": "object",
        "properties": {
            "layer": layer_schema(layers),
            "order": order_value(),
            "why": why_value(),
        },
        "required": ["layer", "order", "why"],
        "additionalProperties": false,
    });
    keyed(paths, value)
}

/// The placing pass's answer, each file at `paths` keyed:
/// `{ "files": { "<path>": { "layer": "<id>" or null } } }`.
pub fn place_schema(layers: &[Layer], paths: &[String]) -> Value {
    let value = json!({
        "type": "object",
        "properties": { "layer": layer_schema(layers) },
        "required": ["layer"],
        "additionalProperties": false,
    });
    keyed(paths, value)
}

/// An ordering pass's answer, each file at `paths` keyed:
/// `{ "files": { "<path>": { "order": 1, "why": "…" } } }`.
pub fn order_schema(paths: &[String]) -> Value {
    let value = json!({
        "type": "object",
        "properties": { "order": order_value(), "why": why_value() },
        "required": ["order", "why"],
        "additionalProperties": false,
    });
    keyed(paths, value)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(path: &str, patch: bool) -> File {
        File {
            path: path.to_string(),
            status: "modified".to_string(),
            additions: 12,
            deletions: 3,
            patch: patch.then(|| "@@ -1 +1 @@".to_string()),
            previous: None,
        }
    }

    fn app() -> Repository {
        Repository {
            id: "r1".to_string(),
            owner: "acme".to_string(),
            name: "app".to_string(),
            description: "The app".to_string(),
            context: None,
            created_at: 0,
            updated_at: 0,
        }
    }

    fn schema() -> Layer {
        Layer {
            id: "l1".to_string(),
            name: "Schema".to_string(),
            description: "SQL migrations.".to_string(),
        }
    }

    #[test]
    fn lists_each_file_with_where_its_patch_is() {
        let files = [
            file("tests/a.rs", true),
            file("api/src/lib.rs", true),
            file("logo.png", false),
        ];
        let paths = ["api/src/lib.rs".to_string(), "logo.png".to_string()];

        let lines: Vec<String> = entries(&files, &paths).iter().map(Entry::line).collect();

        assert_eq!(
            lines,
            [
                "- api/src/lib.rs · modified · +12 −3 · patches/0001.diff",
                "- logo.png · modified · +12 −3 · no patch",
            ],
            "numbered by their place in the snapshot"
        );
        let mut renamed = entries(&files, &paths[..1]).remove(0);
        renamed.previous = Some("api/src/old.rs".to_string());
        assert!(renamed.line().contains("modified from api/src/old.rs"));
    }

    #[test]
    fn asks_each_pass_with_the_repository_its_layers_and_files() {
        let files = [file("db/0047.sql", true)];
        let index = entries(&files, &["db/0047.sql".to_string()]);

        let whole = whole(&app(), &[schema()], &index);
        let place = place(&app(), &[], &index);
        let order = order(&app(), None, &index);

        assert!(whole.starts_with("# The repository\n\nacme/app: The app"));
        assert!(whole.contains("## Schema (id `l1`)\n\nSQL migrations."));
        assert!(whole.contains("- db/0047.sql · modified · +12 −3 · patches/0000.diff"));
        assert!(place.contains("(It has none: place every file in Other.)"));
        assert!(place.contains("this one only places files"));
        assert!(order.contains("Other, as they fit no layer"));
        assert!(
            !order.contains("Its layers"),
            "an ordering pass reads no layers"
        );
    }

    #[test]
    fn says_why_the_last_answer_was_refused() {
        let asked = again("# Your task\n\nOrder them.", "`a.rs` is placed twice");

        assert!(asked.ends_with(
            "# Your last answer\n\nIt was refused: `a.rs` is placed twice. Answer again, the \
             whole answer, fixing that."
        ));
    }

    #[test]
    fn asks_for_every_file_by_its_path_and_no_other() {
        let paths = ["db/0047.sql".to_string(), "web/page.tsx".to_string()];

        let schema = whole_schema(&[schema()], &paths);

        let files = &schema["properties"]["files"];
        assert_eq!(files["required"], json!(["db/0047.sql", "web/page.tsx"]));
        assert_eq!(files["additionalProperties"], json!(false));
        assert_eq!(
            files["properties"]["web/page.tsx"],
            json!({ "$ref": "#/$defs/file" })
        );
        let value = &schema["$defs"]["file"];
        assert_eq!(value["required"], json!(["layer", "order", "why"]));
        assert_eq!(value["properties"]["layer"]["enum"], json!(["l1", null]));
    }

    #[test]
    fn asks_each_pass_for_what_it_answers() {
        let paths = ["a.rs".to_string()];

        let place = place_schema(&[], &paths);
        let order = order_schema(&paths);

        assert_eq!(
            place["$defs"]["file"]["properties"]["layer"]["enum"],
            json!([null])
        );
        assert_eq!(place["$defs"]["file"]["required"], json!(["layer"]));
        assert_eq!(order["$defs"]["file"]["required"], json!(["order", "why"]));
        assert_eq!(
            order["$defs"]["file"]["properties"]["why"]["maxLength"],
            200
        );
    }

    #[test]
    fn tells_claude_it_orders_and_never_reviews() {
        let system = system();

        assert!(system.contains("You never review the code"));
        assert!(system.contains("# Why each changed"));
        assert!(system.contains("at most 200 characters"));
    }
}
