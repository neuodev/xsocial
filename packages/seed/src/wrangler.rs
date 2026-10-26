//! The D1 database `xsocial`, reached through wrangler, run from the API's folder (its config,
//! its `node_modules`) as `pnpm api …` runs it: the deployed one (`--remote`), signed in as
//! whoever ran `wrangler login`, only ever read here; and this worktree's local one (`--local`,
//! in `api/.wrangler/state`), which `pnpm api dev` serves, migrated and loaded by the seed.

use std::path::Path;
use std::process::{Command, Output};
use std::thread;
use std::time::Duration;

use serde_json::Value;

use crate::error::{Error, failed};
use crate::scrub::Row;

/// The database's name in api/wrangler.jsonc.
const DATABASE: &str = "xsocial";

/// How many times a read is tried before its failure is the export's: a dropped connection
/// ("fetch failed") passes; a query D1 refuses fails each time, quickly.
const ATTEMPTS: u32 = 3;

/// How long to wait before trying a read again.
const RETRY_AFTER: Duration = Duration::from_secs(2);

/// The rows `sql` reads from the deployed database, tried up to [`ATTEMPTS`] times, as reading
/// twice reads the same.
pub fn read_remote(api: &Path, sql: &str) -> Result<Vec<Row>, Error> {
    let mut attempt = 1;
    loop {
        match read_remote_once(api, sql) {
            Err(error) if attempt < ATTEMPTS => {
                eprintln!("{error}; trying again");
                thread::sleep(RETRY_AFTER);
                attempt += 1;
            }
            answered => return answered,
        }
    }
}

/// The rows `sql` reads from the deployed database, asked once.
fn read_remote_once(api: &Path, sql: &str) -> Result<Vec<Row>, Error> {
    let output = wrangler(
        api,
        &[
            "d1",
            "execute",
            DATABASE,
            "--remote",
            "--json",
            "--command",
            sql,
        ],
    )?;
    answered_rows(&output)
}

/// The rows `sql` reads from this worktree's local database.
/// The rows each statement of `sql` reads from this worktree's local database, in their order:
/// `PRAGMA table_info(tags); PRAGMA table_info(leads);` → the tags' columns, then the leads'.
pub fn read_local_each(api: &Path, sql: &str) -> Result<Vec<Vec<Row>>, Error> {
    let output = wrangler(
        api,
        &[
            "d1",
            "execute",
            DATABASE,
            "--local",
            "--json",
            "--command",
            sql,
        ],
    )?;
    results_of(&answer_of(&output)?)
}

/// Runs the statements of the file at `file` on this worktree's local database, all or none, as
/// wrangler runs a file in one batch.
pub fn run_local_file(api: &Path, file: &Path) -> Result<(), Error> {
    let file = file.to_string_lossy();
    let output = wrangler(
        api,
        &[
            "d1", "execute", DATABASE, "--local", "--json", "--file", &file,
        ],
    )?;
    answered_rows(&output).map(|_| ())
}

/// Applies the migrations this worktree has (api/migrations) to its local database, as
/// `pnpm api migrate:local` does; `CI` keeps wrangler from asking first.
pub fn migrate_local(api: &Path) -> Result<(), Error> {
    let output = Command::new("pnpm")
        .args([
            "exec",
            "wrangler",
            "d1",
            "migrations",
            "apply",
            DATABASE,
            "--local",
        ])
        .env("CI", "true")
        .current_dir(api)
        .output()
        .map_err(|error| failed("wrangler can't be started (is pnpm installed?)", error))?;
    if !output.status.success() {
        return Err(Error(format!(
            "the local migrations failed: {}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        )));
    }
    Ok(())
}

/// Runs `pnpm exec wrangler <arguments>` in the API's folder; what it printed, whatever its
/// status (its JSON says how it went).
fn wrangler(api: &Path, arguments: &[&str]) -> Result<Output, Error> {
    Command::new("pnpm")
        .args(["exec", "wrangler"])
        .args(arguments)
        .current_dir(api)
        .output()
        .map_err(|error| failed("wrangler can't be started (is pnpm installed?)", error))
}

/// The rows of the first statement of what wrangler printed.
fn answered_rows(output: &Output) -> Result<Vec<Row>, Error> {
    rows_of(&answer_of(output)?)
}

/// What wrangler printed, as JSON. It answers `--json` with one result per statement: `[{
/// "results": [{ "id": "…", … }], "success": true, "meta": { … } }, …]`; or, refused, `{ "error":
/// { "text": "…", "notes": [{ "text": "no such column: x" }] } }`.
fn answer_of(output: &Output) -> Result<Value, Error> {
    let stdout = String::from_utf8_lossy(&output.stdout);
    serde_json::from_str(&stdout).map_err(|_| {
        let stderr = String::from_utf8_lossy(&output.stderr);
        Error(format!("wrangler answered no JSON: {stdout}{stderr}"))
    })
}

/// The rows of the answer's first statement, or what it refused with.
fn rows_of(answer: &Value) -> Result<Vec<Row>, Error> {
    let mut results = results_of(answer)?.into_iter();
    results
        .next()
        .ok_or_else(|| Error(format!("wrangler answered no results: {answer}")))
}

/// The rows of each of the answer's statements, in their order, or what it refused with.
fn results_of(answer: &Value) -> Result<Vec<Vec<Row>>, Error> {
    if let Some(error) = answer.get("error") {
        return Err(Error(format!("wrangler refused: {}", refusal_of(error))));
    }
    let statements = answer
        .as_array()
        .ok_or_else(|| Error(format!("wrangler answered no results: {answer}")))?;
    statements
        .iter()
        .map(|statement| {
            let rows = statement
                .get("results")
                .and_then(Value::as_array)
                .ok_or_else(|| Error(format!("wrangler answered no results: {statement}")))?;
            Ok(rows.iter().filter_map(Value::as_object).cloned().collect())
        })
        .collect()
}

/// What a refusal says: its text, then its notes'. `{ "text": "A request failed.", "notes": [{
/// "text": "no such column: x" }] }` → "A request failed. no such column: x".
fn refusal_of(error: &Value) -> String {
    let notes = error
        .get("notes")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|note| note.get("text").and_then(Value::as_str));
    error
        .get("text")
        .and_then(Value::as_str)
        .into_iter()
        .chain(notes)
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn reads_the_rows_of_an_answer() {
        let answer = json!([{ "results": [{ "id": "a" }, { "id": "b" }], "success": true }]);

        let rows = rows_of(&answer).unwrap();

        assert_eq!(rows.len(), 2);
        assert_eq!(rows[1]["id"], "b");
    }

    #[test]
    fn reads_each_statements_rows_in_their_order() {
        let answer = json!([
            { "results": [{ "name": "id" }], "success": true },
            { "results": [], "success": true },
        ]);

        let each = results_of(&answer).unwrap();

        assert_eq!(each.len(), 2);
        assert_eq!(each[0][0]["name"], "id");
        assert!(each[1].is_empty());
    }

    #[test]
    fn says_what_a_refusal_says() {
        let answer = json!({ "error": {
            "text": "A request failed.",
            "notes": [{ "text": "no such column: x" }],
        } });

        let error = rows_of(&answer).unwrap_err();

        assert_eq!(
            error.0,
            "wrangler refused: A request failed. no such column: x"
        );
    }
}
