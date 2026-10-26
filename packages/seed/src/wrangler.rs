//! The D1 database `xsocial`, reached through wrangler, run from the API's folder (its config,
//! its `node_modules`) as `pnpm api …` runs it: the deployed one (`--remote`), signed in as
//! whoever ran `wrangler login`, only ever read here.

use std::path::Path;
use std::process::Command;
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

/// The rows `sql` reads, asked once. wrangler answers `--json` with one result per statement:
/// `[{ "results": [{ "id": "…", … }], "success": true, "meta": { … } }]`; or, refused, `{ "error":
/// { "text": "…", "notes": [{ "text": "no such column: x" }] } }`.
fn read_remote_once(api: &Path, sql: &str) -> Result<Vec<Row>, Error> {
    let output = Command::new("pnpm")
        .args([
            "exec", "wrangler", "d1", "execute", DATABASE, "--remote", "--json",
        ])
        .args(["--command", sql])
        .current_dir(api)
        .output()
        .map_err(|error| failed("wrangler can't be started (is pnpm installed?)", error))?;
    let stdout = String::from_utf8_lossy(&output.stdout);
    let answer: Value = serde_json::from_str(&stdout).map_err(|_| {
        let stderr = String::from_utf8_lossy(&output.stderr);
        Error(format!("wrangler answered no JSON: {stdout}{stderr}"))
    })?;
    rows_of(&answer)
}

/// The rows of wrangler's answer, or what it refused with, as above.
fn rows_of(answer: &Value) -> Result<Vec<Row>, Error> {
    if let Some(error) = answer.get("error") {
        return Err(Error(format!("wrangler refused: {}", refusal_of(error))));
    }
    let results = answer
        .get(0)
        .and_then(|first| first.get("results"))
        .and_then(Value::as_array)
        .ok_or_else(|| Error(format!("wrangler answered no results: {answer}")))?;
    Ok(results
        .iter()
        .filter_map(Value::as_object)
        .cloned()
        .collect())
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
