//! Ordering one diff's files with Claude (docs/pulls.md, §6.1): its passes (plan.rs) asked in
//! turn (prompt.rs), each answer read and checked (answer.rs), a refused one asked once more with
//! the problem, then joined into the diff's groups. Claude is behind [`Asker`], so the tests
//! answer for it; the app's is [`Claude`], Claude Code on the member's own plan (src/agent.rs).
//!
//! ```text
//!   Whole:     whole ─────────────────────────────> groups
//!   InPasses:  place ─> order (layer 1) ─> order (layer 2) ─> … ─> joined ─> groups
//! ```

use std::future::Future;
use std::path::Path;

use serde_json::Value;
use xsocial_core::diffs::{File, Group, Placed, ordered};
use xsocial_core::github::Repository;
use xsocial_core::layers::Layer;

use super::answer::{read_order, read_place, read_whole};
use super::plan::{MAX_PASS_FILES, MAX_PLACE_FILES, Placement, Plan, joined, orders, parts, plan};
use super::progress::Tracker;
use super::prompt::{
    again, entries, order, order_schema, place, place_schema, system, whole, whole_schema,
};
use crate::agent::{self, Reading, Request};
use crate::models::settings::Engine;

/// How many times a pass is asked before its refused answer fails the diff: a second try, told
/// the problem, usually passes, and more would spend the member's plan on one that keeps failing.
pub const ATTEMPTS: usize = 2;

/// One question to Claude: who it is, what it is asked, and the JSON Schema its answer matches.
pub struct Question<'a> {
    pub system: &'a str,
    pub prompt: &'a str,
    pub schema: &'a Value,
}

/// Who answers the passes: Claude Code in the app, a script in the tests. Its answer matches
/// the question's schema; an error says why there is none (not installed, timed out), which
/// asking again wouldn't change.
pub trait Asker {
    fn ask(&self, question: Question<'_>) -> impl Future<Output = Result<Value, String>> + Send;
}

/// Claude Code with the member's engine, run in the diff's working folder, where the patches are,
/// with the tools that read and nothing else (src/agent.rs); each patch it reads counted on
/// `tracker`, as it streams, for the window to show how far it is.
pub struct Claude<'a> {
    pub engine: Engine,
    pub folder: &'a Path,
    pub tracker: &'a Tracker<'a>,
}

impl Asker for Claude<'_> {
    async fn ask(&self, question: Question<'_>) -> Result<Value, String> {
        let request = Request {
            engine: self.engine,
            system: question.system,
            prompt: question.prompt,
            images: &[],
            schema: question.schema,
            reading: Reading {
                workspace: self.folder,
                folders: &[],
                tools: true,
            },
        };
        agent::ask_watching(&request, |message| self.tracker.saw(message))
            .await
            .answer
            .map_err(|error| error.to_string())
    }
}

/// What a diff is ordered from: the repository it is on, the layers it copied, and its files.
pub struct Material<'a> {
    pub repository: &'a Repository,
    pub layers: &'a [Layer],
    pub files: &'a [File],
}

/// The groups of `material`'s files, as `asker` orders them, in the layers' order: in one pass,
/// or placed then ordered layer by layer for a large pull request. Why it couldn't be, in words
/// for the member, when Claude couldn't answer or kept answering what can't be kept. Each pass
/// sets its step on `tracker` as it starts.
pub async fn build(
    asker: &impl Asker,
    material: &Material<'_>,
    tracker: &Tracker<'_>,
) -> Result<Vec<Group>, String> {
    let system = system();
    match plan(material.files) {
        Plan::Whole(paths) => {
            tracker.step("Ordering the files");
            let question = whole(
                material.repository,
                material.layers,
                &entries(material.files, &paths),
            );
            let schema = whole_schema(material.layers, &paths);
            asked(asker, (&system, &question, &schema), |answer| {
                read_whole(answer, material.layers, &paths)
            })
            .await
        }
        Plan::InPasses(paths) => in_passes(asker, (&system, tracker), material, &paths).await,
    }
}

/// A large pull request's files at `paths` (none a test): each placed in a layer, 300 at most a
/// pass, then each layer's ordered, a pass each, then joined in the layers' order.
async fn in_passes(
    asker: &impl Asker,
    (system, tracker): (&str, &Tracker<'_>),
    material: &Material<'_>,
    paths: &[String],
) -> Result<Vec<Group>, String> {
    // Each file placed, a part of them at a time, from the index of that part: "Placing files
    // 2 of 3" for the second of three parts.
    let mut placements: Vec<Placement> = Vec::new();
    let parts = parts(paths.to_vec(), MAX_PLACE_FILES);
    let count = parts.len();
    for (at, part) in parts.into_iter().enumerate() {
        tracker.step(format!("Placing files {} of {count}", at + 1));
        let question = place(
            material.repository,
            material.layers,
            &entries(material.files, &part),
        );
        let schema = place_schema(material.layers, &part);
        let placed = asked(asker, (system, &question, &schema), |answer| {
            read_place(answer, material.layers, &part)
        })
        .await?;
        placements.extend(placed);
    }

    // Then each layer's files ordered, in turn, from the index of its own.
    let mut answers: Vec<(Option<String>, Vec<Placed>)> = Vec::new();
    for pass in orders(&placements, material.layers, MAX_PASS_FILES) {
        let layer = pass
            .layer
            .as_ref()
            .and_then(|id| material.layers.iter().find(|layer| layer.id == *id));
        // "Ordering Schema", or "Ordering Other" for the files no layer holds.
        tracker.step(format!(
            "Ordering {}",
            layer.map_or("Other", |layer| layer.name.as_str())
        ));
        let question = order(
            material.repository,
            layer,
            &entries(material.files, &pass.paths),
        );
        let schema = order_schema(&pass.paths);
        let files = asked(asker, (system, &question, &schema), |answer| {
            read_order(answer, &pass, material.layers)
        })
        .await?;
        answers.push((pass.layer.clone(), files));
    }
    Ok(ordered(joined(answers), material.layers))
}

/// Asks `asker` the question `(system, prompt, schema)` until `read` keeps its answer, at most
/// [`ATTEMPTS`] times, the second told why the first was refused. Claude not answering at all
/// stops at once.
///
///   1st answer refused "`a.rs` is placed twice" → asked again with it → 2nd kept → Ok
///   both refused → Err("Claude's answer was refused twice: …")
async fn asked<T>(
    asker: &impl Asker,
    (system, prompt, schema): (&str, &str, &Value),
    read: impl Fn(Value) -> Result<T, String>,
) -> Result<T, String> {
    let mut asking = prompt.to_string();
    let mut problem = String::new();
    for _ in 0..ATTEMPTS {
        let question = Question {
            system,
            prompt: &asking,
            schema,
        };
        match read(asker.ask(question).await?) {
            Ok(kept) => return Ok(kept),
            Err(refused) => {
                asking = again(prompt, &refused);
                problem = refused;
            }
        }
    }
    Err(format!("Claude's answer was refused twice: {problem}"))
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use serde_json::json;

    use super::*;

    /// Answers each question with what `answer` makes of it, keeping every prompt asked.
    struct Scripted<F> {
        answer: F,
        asked: Mutex<Vec<String>>,
    }

    impl<F: Fn(&Question) -> Result<Value, String> + Sync> Asker for Scripted<F> {
        async fn ask(&self, question: Question<'_>) -> Result<Value, String> {
            self.asked
                .lock()
                .expect("the prompts are writable")
                .push(question.prompt.to_string());
            (self.answer)(&question)
        }
    }

    fn scripted<F: Fn(&Question) -> Result<Value, String> + Sync>(answer: F) -> Scripted<F> {
        Scripted {
            answer,
            asked: Mutex::new(Vec::new()),
        }
    }

    /// `material`'s groups as `asker` orders them, the steps it took kept in order.
    async fn built(
        asker: &impl Asker,
        material: &Material<'_>,
    ) -> (Result<Vec<Group>, String>, Vec<String>) {
        let steps = Mutex::new(Vec::new());
        let send = |progress: super::super::progress::Progress| {
            steps.lock().unwrap().push(progress.step);
        };
        let tracker = Tracker::new("d1", material.files.len(), &send);
        let groups = build(asker, material, &tracker).await;
        (groups, steps.into_inner().unwrap())
    }

    fn file(path: &str) -> File {
        File {
            path: path.to_string(),
            status: "modified".to_string(),
            additions: 1,
            deletions: 0,
            patch: Some("@@ -1 +1 @@".to_string()),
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

    fn layers() -> Vec<Layer> {
        ["schema", "ui"]
            .map(|id| Layer {
                id: id.to_string(),
                name: id.to_uppercase(),
                description: "x".to_string(),
            })
            .to_vec()
    }

    /// The paths a question's index lists: its lines `- <path> · …`.
    fn listed(prompt: &str) -> Vec<String> {
        prompt
            .lines()
            .filter_map(|line| line.strip_prefix("- "))
            .filter_map(|line| line.split_once(" · ").map(|(path, _)| path.to_string()))
            .collect()
    }

    /// Where the script places `path`: `.sql` in Schema, `.tsx` in UI, the rest in Other.
    fn layer_of(path: &str) -> Value {
        if path.ends_with(".sql") {
            json!("schema")
        } else if path.ends_with(".tsx") {
            json!("ui")
        } else {
            Value::Null
        }
    }

    /// A file of the one pass's answer: in `layer`, `order`th in it.
    fn whole_file(layer: Value, order: u32, path: &str) -> Value {
        json!({ "layer": layer, "order": order, "why": format!("Changes {path}.") })
    }

    /// The paths a question's schema asks for, its `files`' required keys.
    fn asked_for(question: &Question) -> Vec<String> {
        question.schema["properties"]["files"]["required"]
            .as_array()
            .map(|paths| {
                paths
                    .iter()
                    .filter_map(|path| path.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default()
    }

    #[tokio::test]
    async fn orders_a_small_pull_request_in_one_pass() {
        let files = [
            file("web/page.tsx"),
            file("db/0047.sql"),
            file("tests/a.rs"),
        ];
        let material = Material {
            repository: &app(),
            layers: &layers(),
            files: &files,
        };
        // Asked for the two files that aren't tests, by path; UI's given first.
        let asker = scripted(|question: &Question| {
            assert_eq!(asked_for(question), ["web/page.tsx", "db/0047.sql"]);
            Ok(json!({ "files": {
                "web/page.tsx": whole_file(json!("ui"), 1, "web/page.tsx"),
                "db/0047.sql": whole_file(json!("schema"), 1, "db/0047.sql"),
            } }))
        });

        let (groups, steps) = built(&asker, &material).await;
        let groups = groups.unwrap();

        let order: Vec<Option<&str>> = groups.iter().map(|group| group.layer.as_deref()).collect();
        assert_eq!(order, [Some("schema"), Some("ui")]);
        assert_eq!(steps, ["Ordering the files"]);
        let asked = asker.asked.lock().unwrap();
        assert_eq!(asked.len(), 1);
        assert_eq!(
            listed(&asked[0]),
            ["web/page.tsx", "db/0047.sql"],
            "the test left out"
        );
    }

    #[tokio::test]
    async fn asks_once_more_with_the_problem_then_gives_up() {
        let files = [file("a.rs"), file("b.rs")];
        let material = Material {
            repository: &app(),
            layers: &layers(),
            files: &files,
        };
        // Always leaves b.rs out, as Claude Code would refuse to: the code checks still.
        let asker = scripted(|_: &Question| {
            Ok(json!({ "files": { "a.rs": whole_file(Value::Null, 1, "a.rs") } }))
        });

        let (failed, _) = built(&asker, &material).await;

        assert_eq!(
            failed,
            Err("Claude's answer was refused twice: `b.rs` is placed in no layer".to_string())
        );
        let asked = asker.asked.lock().unwrap();
        assert_eq!(asked.len(), 2);
        assert!(asked[1].ends_with(
            "It was refused: `b.rs` is placed in no layer. Answer again, the whole answer, fixing \
             that."
        ));
    }

    #[tokio::test]
    async fn stops_at_once_when_claude_cannot_answer() {
        let files = [file("a.rs")];
        let material = Material {
            repository: &app(),
            layers: &layers(),
            files: &files,
        };
        let asker = scripted(|_: &Question| Err("The AI engine is not installed".to_string()));

        assert_eq!(
            built(&asker, &material).await.0,
            Err("The AI engine is not installed".to_string())
        );
        assert_eq!(asker.asked.lock().unwrap().len(), 1);
    }

    #[tokio::test]
    async fn places_a_large_pull_request_then_orders_it_layer_by_layer() {
        // 330 files not tests: 180 migrations, 140 screens, 10 docs. Placed in two parts (db/,
        // then web/ and docs/), then ordered: Schema in two parts of 150 and 30, UI, Other.
        let paths: Vec<String> = (0..180)
            .map(|n| format!("db/{n:03}.sql"))
            .chain((0..140).map(|n| format!("web/{n:03}.tsx")))
            .chain((0..10).map(|n| format!("docs/{n:03}.md")))
            .collect();
        let files: Vec<File> = paths.iter().map(|path| file(path)).collect();
        let material = Material {
            repository: &app(),
            layers: &layers(),
            files: &files,
        };
        // Places each file asked for by its extension; numbers each part's files backwards.
        let asker = scripted(|question: &Question| {
            let paths = asked_for(question);
            let placing = question.schema["$defs"]["file"]["required"] == json!(["layer"]);
            let count = u32::try_from(paths.len()).unwrap();
            let files: serde_json::Map<String, Value> = (0..)
                .zip(&paths)
                .map(|(n, path)| {
                    let value = if placing {
                        json!({ "layer": layer_of(path) })
                    } else {
                        json!({ "order": count - n, "why": format!("Changes {path}.") })
                    };
                    (path.clone(), value)
                })
                .collect();
            Ok(json!({ "files": files }))
        });

        let (groups, steps) = built(&asker, &material).await;
        let groups = groups.unwrap();

        // Placed in two parts, then each layer ordered, Other last.
        assert_eq!(steps[..2], ["Placing files 1 of 2", "Placing files 2 of 2"]);
        assert!(steps.contains(&"Ordering SCHEMA".to_string()));
        assert_eq!(steps.last().map(String::as_str), Some("Ordering Other"));
        let shown: Vec<(Option<&str>, usize, &str)> = groups
            .iter()
            .map(|group| {
                let first = group.files.first().map_or("", |file| file.path.as_str());
                (group.layer.as_deref(), group.files.len(), first)
            })
            .collect();
        assert_eq!(
            shown,
            [
                (Some("schema"), 180, "db/149.sql"),
                (Some("ui"), 140, "web/139.tsx"),
                (None, 10, "docs/009.md"),
            ]
        );
        let asked = asker.asked.lock().unwrap();
        let sizes: Vec<usize> = asked.iter().map(|prompt| listed(prompt).len()).collect();
        assert_eq!(
            sizes,
            [180, 150, 150, 30, 140, 10],
            "placed in two parts, then Schema in two, UI, Other"
        );
    }
}
