//! A pull request's changed files in the order to read them (docs/pulls.md): a **diff** is one
//! build of them at one head commit. When it starts, the API keeps a snapshot of the files GitHub
//! lists ([`Snapshot`]) and copies the repository's layers; a member's desktop then has Claude
//! place each file that isn't a test ([`is_test`]) in one of those layers, or in Other, and order
//! the files within each, with a line on why each changed ([`Group`]). Code checks Claude's
//! answer ([`check`]) before it is kept: nothing judges the code, it is only ordered.
//!
//! Building one is leased to one desktop of the member who started it ([`claimable`], with
//! [`LEASE_MS`] and its heartbeat); any member may start over, superseding it.

use std::collections::HashSet;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::layers::Layer;
use crate::text_enum;

/// How long a desktop holds a diff it is building after it was last heard from: one that slept
/// or quit holds it up this long at most, then another of its member's desktops takes it over.
pub const LEASE_MS: i64 = 2 * 60 * 1000;

/// How often a desktop building a diff says it still is: four times a lease, so losing one or two
/// to the network keeps it.
pub const HEARTBEAT_MS: i64 = 30 * 1000;

/// How many leases a diff is built under before it fails: one whose lease ran out three times is
/// stuck on something no desktop gets past.
pub const MAX_ATTEMPTS: u32 = 3;

/// The most files GitHub lists of a pull request: past this, a snapshot says it holds only them.
pub const MAX_FILES: usize = 3_000;

/// The longest line on why a file changed, in characters.
pub const MAX_WHY_CHARS: usize = 200;

/// Where a diff stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Status {
    /// Started, its snapshot kept; no desktop builds it yet.
    Waiting,
    /// A desktop holds its lease and builds it (or held it, its lease since run out).
    Building,
    /// Its files placed and ordered, each with its why.
    Built,
    /// It couldn't be built: its error says why.
    Failed,
    /// A member started over on the same pull request: the newer diff is the one built.
    Superseded,
}

text_enum!(Status {
    Waiting => "waiting",
    Building => "building",
    Built => "built",
    Failed => "failed",
    Superseded => "superseded",
});

/// A changed file, as GitHub's files API lists it. In JSON:
/// `{ "path": "api/src/lib.rs", "status": "modified", "additions": 12, "deletions": 3,
/// "patch": "@@ -1,4 +1,5 @@ …", "previous": null }`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct File {
    pub path: String,
    /// GitHub's word for the change: `added`, `modified`, `removed`, `renamed`, `copied`,
    /// `changed` or `unchanged`.
    pub status: String,
    pub additions: u32,
    pub deletions: u32,
    /// Its patch, a unified diff's hunks; none for a binary file, or one too large for GitHub to
    /// show.
    pub patch: Option<String>,
    /// Its path before, for a file renamed or copied.
    pub previous: Option<String>,
}

/// The files a diff reads, kept in R2 as GitHub listed them when it started, never changing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub files: Vec<File>,
    /// Whether GitHub listed [`MAX_FILES`] and stopped: the pull request has more than these.
    pub truncated: bool,
}

/// A changed file placed in a layer, and why it changed: "Adds the `diffs` table." In JSON:
/// `{ "path": "api/migrations/0047_diffs.sql", "why": "Adds the diffs table." }`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Placed {
    pub path: String,
    /// One line, 1 to 200 characters, on why it was created or changed, never a verdict.
    pub why: String,
}

/// One layer of a built diff and its files, in the order to read them: a layer by its id (as the
/// diff copied it), or Other (`layer` null), last, for what fits none. In JSON:
/// `{ "layer": "…", "files": [ { "path": "…", "why": "…" } ] }`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Group {
    pub layer: Option<String>,
    pub files: Vec<Placed>,
}

/// One build of a pull request's changed files, as the API answers it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Diff {
    pub id: String,
    /// The org's repository the pull request is on, and its number.
    pub repository_id: String,
    pub number: u32,
    /// The commits it read: the branch's head, and what it merges into.
    pub head_sha: String,
    pub base_sha: String,
    pub status: Status,
    /// The member whose desktops build it.
    pub started_by: String,
    /// The device building it, or that last did: "Ahmed's MacBook"; none before one leased it.
    pub leased_on: Option<String>,
    /// When its desktop was last heard from, and until when it holds its lease.
    pub heard_at: Option<i64>,
    pub lease_until: Option<i64>,
    /// How many leases it was built under.
    pub attempts: u32,
    /// The repository's layers when it started, in their order: what its files are placed in.
    pub layers: Vec<Layer>,
    /// Once built, its groups: each layer's files in order, then Other's.
    pub groups: Option<Vec<Group>>,
    /// How many files its snapshot holds, and whether GitHub listed only the first [`MAX_FILES`].
    pub files: u32,
    pub truncated: bool,
    /// Why it couldn't be built, once failed.
    pub error: Option<String>,
    /// The diff that superseded it, once a member started over.
    pub superseded_by: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
}

/// The files of a diff the member marked viewed, as its page and Zed's tree check them, those
/// whose change is still the one marked: `{ "paths": ["api/src/lib.rs"] }`, in the diff's order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Viewed {
    pub paths: Vec<String>,
}

/// A repository's file at one commit, for a pull request's page to draw (an SVG, before and
/// after): `{ "text": "<svg …>…</svg>" }`; `{ "text": null }` where the commit has no such file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Content {
    pub text: Option<String>,
}

/// A pull request's changed files as GitHub lists them now, in its order, before any diff orders
/// them, at the head and base commits read: what its page shows until it is prepared for review.
/// In JSON: `{ "headSha": "9f3c…", "baseSha": "1d5f…", "files": [ … ], "truncated": false }`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PullFiles {
    pub head_sha: String,
    pub base_sha: String,
    pub files: Vec<File>,
    /// Whether GitHub listed [`MAX_FILES`] and stopped: the pull request has more than these.
    pub truncated: bool,
}

/// A pull request's diffs, newest first: `{ "diffs": [ … ] }`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Diffs {
    pub diffs: Vec<Diff>,
}

/// The folders whose files are tests, whatever the language.
const TEST_FOLDERS: [&str; 5] = ["tests", "test", "__tests__", "spec", "__snapshots__"];

/// Whether the file at `path` is a test, by its path alone, in any language: in a test folder,
/// or named as tests are. Tests are set apart, never placed in a layer. A test module inside a
/// source file stays with it.
///
/// | path                                   | test |
/// | -------------------------------------- | ---- |
/// | `api/tests/drafts.rs`                  | yes  |
/// | `web/test/components/row.test.tsx`     | yes  |
/// | `desktop/src/days.test.ts`             | yes  |
/// | `src/button.spec.js`                   | yes  |
/// | `server/handler_test.go`               | yes  |
/// | `app/test_models.py`                   | yes  |
/// | `src/main/java/UserServiceTest.java`   | yes  |
/// | `ui/__snapshots__/x.snap`, `a/b.snap`  | yes  |
/// | `src/testing.rs`, `api/tests.sh`       | no   |
/// | `packages/testing/src/lib.rs`          | no   |
pub fn is_test(path: &str) -> bool {
    let mut parts = path.rsplit('/');
    let name = parts.next().unwrap_or_default();

    // In a test folder: any folder on its way, never its own name ("api/tests.sh" is no test).
    if parts.any(|folder| TEST_FOLDERS.contains(&folder)) {
        return true;
    }

    // Named as tests are, by language.
    name.contains(".test.")
        || name.contains(".spec.")
        || name.ends_with("_test.go")
        || (name.starts_with("test_") && name.ends_with(".py"))
        || name.ends_with("Test.java")
        || name.ends_with("Tests.java")
        || name.ends_with(".snap")
}

/// Why `groups`, Claude's answer for a diff of `layers` whose changed files are at `paths`, can't
/// be kept, or `None` when it can: every file that isn't a test placed exactly once, in one of the diff's layers or
/// Other, each layer once, no test and no path the snapshot doesn't hold, and each why 1 to 200
/// characters on one line. The first problem found is said, for Claude to be asked again with it.
///
/// | answer                                       | result                                       |
/// | -------------------------------------------- | -------------------------------------------- |
/// | each file once, in Schema or Other           | `None`                                       |
/// | `api/src/lib.rs` in no group                 | "`api/src/lib.rs` is placed in no layer"      |
/// | `api/src/lib.rs` in two groups               | "`api/src/lib.rs` is placed twice"            |
/// | a path not changed                           | "`x.rs` isn't one of the changed files"       |
/// | `api/tests/a.rs`                             | "`api/tests/a.rs` is a test: tests are set apart" |
/// | a layer `zz` the diff doesn't have           | "there is no layer zz: …"                     |
/// | Schema twice                                 | "the layer schema has two groups: …"          |
/// | a why `""`, over 200 characters or two lines | "the why of `a.rs` is …"                      |
pub fn check(groups: &[Group], layers: &[Layer], paths: &[&str]) -> Option<String> {
    // Each group's layer one of the diff's, or Other, each once.
    for (index, group) in groups.iter().enumerate() {
        if let Some(id) = &group.layer
            && !layers.iter().any(|layer| layer.id == *id)
        {
            return Some(format!(
                "there is no layer {id}: place files in the diff's layers, by id, or in Other (null)"
            ));
        }
        if groups[..index]
            .iter()
            .any(|before| before.layer == group.layer)
        {
            let name = group.layer.as_deref().unwrap_or("Other");
            return Some(format!(
                "the layer {name} has two groups: give each layer one, its files in order"
            ));
        }
    }

    // Each file placed: one changed, not a test, not twice, with its why. Sets, as a large PR's
    // 3,000 files each looked up in a list of 3,000 would be 9 million comparisons.
    let changed: HashSet<&str> = paths.iter().copied().collect();
    let mut placed: HashSet<&str> = HashSet::new();
    for file in groups.iter().flat_map(|group| &group.files) {
        let path = file.path.as_str();
        if !changed.contains(path) {
            return Some(format!("`{path}` isn't one of the changed files"));
        }
        if is_test(path) {
            return Some(format!(
                "`{path}` is a test: tests are set apart, never placed"
            ));
        }
        // `insert` is false when it was there already.
        if !placed.insert(path) {
            return Some(format!("`{path}` is placed twice"));
        }
        if let Some(problem) = why_problem(file) {
            return Some(problem);
        }
    }

    // And every file that isn't a test, somewhere: the first one left out, in GitHub's order.
    paths
        .iter()
        .find(|path| !is_test(path) && !placed.contains(*path))
        .map(|path| format!("`{path}` is placed in no layer"))
}

/// Why a placed file's why won't do, or `None`: 1 to 200 characters, trimmed, on one line.
fn why_problem(file: &Placed) -> Option<String> {
    let why = file.why.trim();
    let length = why.chars().count();
    if length == 0 || length > MAX_WHY_CHARS || why.contains(['\n', '\r']) {
        return Some(format!(
            "the why of `{}` is one line of 1 to {MAX_WHY_CHARS} characters, on why it changed",
            file.path
        ));
    }
    None
}

/// `groups` in the diff's order: each layer's in the order of `layers`, then Other's, last; a
/// group with no files left out. The files in each stay in Claude's order.
///
///   layers [Schema, UI]; groups [Other: [a], UI: [b], Schema: []] → [UI: [b], Other: [a]]
pub fn ordered(groups: Vec<Group>, layers: &[Layer]) -> Vec<Group> {
    let place = |group: &Group| match &group.layer {
        Some(id) => layers
            .iter()
            .position(|layer| layer.id == *id)
            .unwrap_or(layers.len()),
        None => layers.len(),
    };
    let mut kept: Vec<Group> = groups
        .into_iter()
        .filter(|group| !group.files.is_empty())
        .collect();
    kept.sort_by_key(place);
    kept
}

/// Whether a desktop may lease a diff that is `status`, held until `lease_until`, built under
/// `attempts` leases so far, at `now`: one waiting, or one building whose lease ran out (its
/// desktop went quiet) under fewer than [`MAX_ATTEMPTS`] leases; past them, it is failed instead
/// ([`stuck`]). The API's lease statement says the same in SQL (models/diffs.rs, `lease`).
///
/// | status     | lease_until | attempts | now  | claimable |
/// | ---------- | ----------- | -------- | ---- | --------- |
/// | waiting    | none        | 0        | any  | yes       |
/// | building   | 2000        | 1        | 1000 | no        |
/// | building   | 2000        | 1        | 2000 | yes       |
/// | building   | 2000        | 3        | 2000 | no: stuck |
/// | built      | none        | 1        | any  | no        |
pub fn claimable(status: Status, lease_until: Option<i64>, attempts: u32, now: i64) -> bool {
    match status {
        Status::Waiting => true,
        Status::Building => attempts < MAX_ATTEMPTS && lease_until.is_none_or(|until| until <= now),
        Status::Built | Status::Failed | Status::Superseded => false,
    }
}

/// Whether a diff that is `status`, held until `lease_until`, built under `attempts` leases, is
/// stuck at `now`: its last lease ran out, and it had [`MAX_ATTEMPTS`]. The next lease asked for
/// fails it, its reason [`STUCK`], rather than giving it a fourth.
///
/// | status   | lease_until | attempts | now  | stuck |
/// | -------- | ----------- | -------- | ---- | ----- |
/// | building | 2000        | 3        | 2000 | yes   |
/// | building | 2000        | 3        | 1000 | no    |
/// | building | 2000        | 2        | 2000 | no    |
pub fn stuck(status: Status, lease_until: Option<i64>, attempts: u32, now: i64) -> bool {
    status == Status::Building
        && attempts >= MAX_ATTEMPTS
        && lease_until.is_none_or(|until| until <= now)
}

/// Why a stuck diff failed.
pub const STUCK: &str = "Its build stopped 3 times without an answer: start over to try again.";

/// A diff leased to a desktop: the lease, its fencing token, which every write it makes carries;
/// until when it holds it unless heard from again; and the diff to build. In JSON:
/// `{ "lease": "…", "until": 1793379600000, "diff": { … } }`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Leased {
    pub lease: String,
    pub until: i64,
    pub diff: Diff,
}

/// Why a desktop's write to `diff` under a lease it no longer holds is refused (a 409), by where
/// the diff stands now: its desktop stops Claude at once and drops its work.
///
/// | diff now                          | why                                                          |
/// | --------------------------------- | ------------------------------------------------------------ |
/// | superseded                        | "A member started over on this pull request: …"              |
/// | building on "Omar's MacBook"      | "Omar's MacBook took this diff over when this lease ran out." |
/// | built                             | "This diff is built already."                                |
/// | failed "Claude timed out"         | "This diff failed already: Claude timed out"                 |
pub fn fenced(diff: &Diff) -> String {
    match (
        diff.status,
        diff.leased_on.as_deref(),
        diff.error.as_deref(),
    ) {
        (Status::Superseded, ..) => {
            "A member started over on this pull request: its newer diff is \
                                     built instead."
                .to_string()
        }
        (Status::Building, Some(device), _) => {
            format!("{device} took this diff over when this lease ran out.")
        }
        (Status::Building, None, _) => {
            "Another desktop took this diff over when this lease ran out.".to_string()
        }
        (Status::Built, ..) => "This diff is built already.".to_string(),
        (Status::Failed, _, Some(error)) => format!("This diff failed already: {error}"),
        (Status::Failed, _, None) => "This diff failed already.".to_string(),
        (Status::Waiting, ..) => "This desktop doesn't hold this diff's lease.".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layer(id: &str) -> Layer {
        Layer {
            id: id.to_string(),
            name: id.to_uppercase(),
            description: "x".to_string(),
        }
    }

    fn group(layer: Option<&str>, paths: &[&str]) -> Group {
        Group {
            layer: layer.map(str::to_string),
            files: paths
                .iter()
                .map(|path| Placed {
                    path: path.to_string(),
                    why: format!("Changes {path}."),
                })
                .collect(),
        }
    }

    #[test]
    fn tells_a_test_by_its_path_in_any_language() {
        for path in [
            "api/tests/drafts.rs",
            "web/test/components/row.test.tsx",
            "desktop/src/days.test.ts",
            "src/button.spec.js",
            "server/handler_test.go",
            "app/test_models.py",
            "src/main/java/UserServiceTest.java",
            "ui/__snapshots__/x.snap",
            "a/b.snap",
            "src/__tests__/a.js",
        ] {
            assert!(is_test(path), "{path}");
        }
        for path in [
            "src/testing.rs",
            "api/tests.sh",
            "packages/testing/src/lib.rs",
            "src/contest.rs",
            "README.md",
        ] {
            assert!(!is_test(path), "{path}");
        }
    }

    #[test]
    fn keeps_an_answer_placing_every_file_once() {
        let paths = ["schema.sql", "ui.tsx", "README.md", "tests/a.rs"];
        let layers = [layer("schema"), layer("ui")];
        let groups = [
            group(Some("schema"), &["schema.sql"]),
            group(Some("ui"), &["ui.tsx"]),
            group(None, &["README.md"]),
        ];

        assert_eq!(check(&groups, &layers, &paths), None);
    }

    #[test]
    fn refuses_an_answer_it_cannot_keep() {
        let paths = ["a.rs", "b.rs", "tests/t.rs"];
        let layers = [layer("schema")];
        let problem = |groups: &[Group]| check(groups, &layers, &paths).expect("refused");

        assert_eq!(
            problem(&[group(Some("schema"), &["a.rs"])]),
            "`b.rs` is placed in no layer"
        );
        assert_eq!(
            problem(&[group(Some("schema"), &["a.rs", "b.rs", "a.rs"])]),
            "`a.rs` is placed twice"
        );
        assert_eq!(
            problem(&[group(None, &["a.rs", "b.rs", "c.rs"])]),
            "`c.rs` isn't one of the changed files"
        );
        assert!(problem(&[group(None, &["a.rs", "b.rs", "tests/t.rs"])]).ends_with("never placed"));
        assert!(problem(&[group(Some("zz"), &["a.rs"])]).starts_with("there is no layer zz"));
        assert!(
            problem(&[group(None, &["a.rs"]), group(None, &["b.rs"])])
                .starts_with("the layer Other has two groups")
        );
        let mut long = group(None, &["a.rs", "b.rs"]);
        long.files[0].why = "x".repeat(MAX_WHY_CHARS + 1);
        assert!(problem(&[long]).starts_with("the why of `a.rs`"));
        let mut lines = group(None, &["a.rs", "b.rs"]);
        lines.files[1].why = "Adds\nit".to_string();
        assert!(problem(&[lines]).starts_with("the why of `b.rs`"));
    }

    #[test]
    fn puts_the_groups_in_the_layers_order_then_other_dropping_empty_ones() {
        let layers = [layer("schema"), layer("ui")];
        let groups = vec![
            group(None, &["README.md"]),
            group(Some("ui"), &["b.tsx", "a.tsx"]),
            group(Some("schema"), &[]),
        ];

        let kept = ordered(groups, &layers);

        let shown: Vec<(Option<&str>, Vec<&str>)> = kept
            .iter()
            .map(|group| {
                let paths = group.files.iter().map(|file| file.path.as_str()).collect();
                (group.layer.as_deref(), paths)
            })
            .collect();
        assert_eq!(
            shown,
            [
                (Some("ui"), vec!["b.tsx", "a.tsx"]),
                (None, vec!["README.md"])
            ]
        );
    }

    #[test]
    fn lets_a_desktop_lease_a_diff_waiting_or_left_by_a_quiet_one() {
        assert!(claimable(Status::Waiting, None, 0, 1_000));
        assert!(!claimable(Status::Building, Some(2_000), 1, 1_000));
        assert!(claimable(Status::Building, Some(2_000), 1, 2_000));
        assert!(!claimable(Status::Built, None, 1, 1_000));
        assert!(!claimable(Status::Superseded, None, 0, 1_000));
    }

    /// A diff of acme/app#118, `status`, last leased on `device`, failed with `error`.
    fn diff(status: Status, device: Option<&str>, error: Option<&str>) -> Diff {
        Diff {
            id: "d1".to_string(),
            repository_id: "r1".to_string(),
            number: 118,
            head_sha: "9f3c1d2".to_string(),
            base_sha: "1d5fe91".to_string(),
            status,
            started_by: "omar".to_string(),
            leased_on: device.map(str::to_string),
            heard_at: None,
            lease_until: None,
            attempts: 1,
            layers: Vec::new(),
            groups: None,
            files: 3,
            truncated: false,
            error: error.map(str::to_string),
            superseded_by: None,
            created_at: 1_000,
            updated_at: 1_000,
        }
    }

    #[test]
    fn says_why_a_write_under_a_lease_no_longer_held_is_refused() {
        let why = |status, device, error| fenced(&diff(status, device, error));

        assert!(why(Status::Superseded, None, None).starts_with("A member started over"));
        assert_eq!(
            why(Status::Building, Some("Omar's MacBook"), None),
            "Omar's MacBook took this diff over when this lease ran out."
        );
        assert_eq!(
            why(Status::Built, None, None),
            "This diff is built already."
        );
        assert_eq!(
            why(Status::Failed, None, Some("Claude timed out")),
            "This diff failed already: Claude timed out"
        );
    }

    #[test]
    fn fails_a_diff_left_by_a_quiet_desktop_three_times() {
        assert!(!claimable(Status::Building, Some(2_000), 3, 2_000));
        assert!(stuck(Status::Building, Some(2_000), 3, 2_000));
        assert!(
            !stuck(Status::Building, Some(2_000), 3, 1_000),
            "still held"
        );
        assert!(
            !stuck(Status::Building, Some(2_000), 2, 2_000),
            "one more lease"
        );
        assert!(!stuck(Status::Waiting, None, 3, 2_000));
    }
}
