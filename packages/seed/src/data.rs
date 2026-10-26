//! The data files, committed in `packages/seed/data/`: one per table, `leads.json`, an array of its
//! rows as the API had them (scrubbed), and `manifest.json`, saying what they are:
//!
//! ```json
//! { "org": { "id": "c5fb…", "name": "Xhire" }, "exportedAt": 1793000000000,
//!   "migration": "0033_folders.sql", "tables": ["users", "orgs", "members", …] }
//! ```
//!
//! `exportedAt` is when they were read, which loading shifts every time by (they are moved to
//! now); `migration`, the deployed API's latest then, from which the local one migrates on.

use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::error::{Error, failed};
use crate::scrub::Row;

/// The manifest's file, beside the tables'.
const MANIFEST: &str = "manifest.json";

/// What the data files are.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Manifest {
    pub org: Org,
    /// When they were read from the API, in milliseconds since 1970.
    pub exported_at: i64,
    /// The deployed API's latest migration then: "0033_folders.sql".
    pub migration: String,
    /// The tables, in the order they load, each after those it refers to.
    pub tables: Vec<String>,
}

/// The org exported, by its id and name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Org {
    pub id: String,
    pub name: String,
}

/// Empties `folder` of the data files of a previous export, so a table no longer exported leaves
/// none behind; makes it when it isn't there.
pub fn clear(folder: &Path) -> Result<(), Error> {
    fs::create_dir_all(folder).map_err(|error| failed(folder.display(), error))?;
    let entries = fs::read_dir(folder).map_err(|error| failed(folder.display(), error))?;
    for entry in entries {
        let path = entry
            .map_err(|error| failed(folder.display(), error))?
            .path();
        if path
            .extension()
            .is_some_and(|extension| extension == "json")
        {
            fs::remove_file(&path).map_err(|error| failed(path.display(), error))?;
        }
    }
    Ok(())
}

/// Writes `rows` as `<table>.json` in `folder`, one row per line, so a diff of two exports reads
/// row by row.
pub fn write_table(folder: &Path, table: &str, rows: &[Row]) -> Result<(), Error> {
    let lines: Vec<String> = rows
        .iter()
        .map(|row| serde_json::to_string(row).map(|line| format!("  {line}")))
        .collect::<Result<_, _>>()
        .map_err(|error| failed(table, error))?;
    let text = match lines.as_slice() {
        [] => "[]\n".to_string(),
        _ => format!("[\n{}\n]\n", lines.join(",\n")),
    };
    write(&folder.join(format!("{table}.json")), &text)
}

/// Writes the manifest in `folder`.
pub fn write_manifest(folder: &Path, manifest: &Manifest) -> Result<(), Error> {
    let text = serde_json::to_string_pretty(manifest).map_err(|error| failed(MANIFEST, error))?;
    write(&folder.join(MANIFEST), &format!("{text}\n"))
}

/// The manifest in `folder`.
pub fn read_manifest(folder: &Path) -> Result<Manifest, Error> {
    read(&folder.join(MANIFEST))
}

/// The rows of `<table>.json` in `folder`.
pub fn read_table(folder: &Path, table: &str) -> Result<Vec<Row>, Error> {
    read(&folder.join(format!("{table}.json")))
}

/// The JSON file at `path`, read as `T`.
fn read<T: serde::de::DeserializeOwned>(path: &Path) -> Result<T, Error> {
    let text = fs::read_to_string(path).map_err(|error| failed(path.display(), error))?;
    serde_json::from_str(&text).map_err(|error| failed(path.display(), error))
}

fn write(path: &Path, text: &str) -> Result<(), Error> {
    fs::write(path, text).map_err(|error| failed(path.display(), error))
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;

    fn folder() -> std::path::PathBuf {
        let folder = std::env::temp_dir().join(format!("xsocial-seed-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        folder
    }

    #[test]
    fn writes_a_table_one_row_a_line_that_reads_back() {
        let folder = folder();
        let rows: Vec<Row> = [json!({ "id": "a", "name": "Jane" }), json!({ "id": "b" })]
            .into_iter()
            .filter_map(|row| row.as_object().cloned())
            .collect();

        write_table(&folder, "leads", &rows).unwrap();
        write_table(&folder, "notes", &[]).unwrap();

        let text = fs::read_to_string(folder.join("leads.json")).unwrap();
        assert_eq!(
            text,
            "[\n  {\"id\":\"a\",\"name\":\"Jane\"},\n  {\"id\":\"b\"}\n]\n"
        );
        let read: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(read[1]["id"], "b");
        assert_eq!(read_table(&folder, "leads").unwrap(), rows);
        let empty = fs::read_to_string(folder.join("notes.json")).unwrap();
        assert_eq!(empty, "[]\n");

        clear(&folder).unwrap();
        assert!(!folder.join("leads.json").exists());
    }
}
