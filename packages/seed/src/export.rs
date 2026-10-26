//! `xsocial-seed export <org name>` (`pnpm seed:export`): reads the org's subset from the deployed
//! API's database (only ever reading), scrubs it, and writes it as the data files, in place of the
//! last export's. Run it when the seed should look like the org does now, then commit `data/`.

use std::collections::HashSet;
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::Value;

use crate::Paths;
use crate::data::{self, Manifest, Org};
use crate::error::Error;
use crate::scrub::{Context, DEV_PASSWORD, Row, emails, scrub};
use crate::sql::quoted;
use crate::subset::{query, tables};
use crate::wrangler::read_remote;

/// Exports the org named `name`, saying what it read: "users: 2 rows", "leads: 214 rows", ….
/// Every table is read before anything is written, so an export that fails midway (the network
/// dropped) leaves the last one's files as they were.
pub fn run(paths: &Paths, name: &str) -> Result<(), Error> {
    let org = org_named(paths, name)?;
    let migration = latest_migration(paths)?;
    let exported_at = now();

    // Each table in turn, in the order they load. The users come first: their emails, as they
    // are read, are put in place of wherever a later text names them. The activities' ids too,
    // for the refs after them, which may point only to one of them.
    let mut members = Vec::new();
    let mut activities = HashSet::new();
    let mut read = Vec::new();
    for table in tables() {
        let rows = read_remote(&paths.api, &query(&table, &org.id)?)?;
        match table.name {
            "users" => members = emails(&org.name, &rows),
            "activities" => activities = ids(&rows),
            _ => {}
        }
        let context = Context {
            org: &org.name,
            activities: &activities,
            emails: &members,
        };
        let rows = scrub(table.name, rows, &context);
        println!("{}: {} rows", table.name, rows.len());
        read.push((table.name, rows));
    }

    // All read: the last export's files give way to these.
    data::clear(&paths.data)?;
    for (table, rows) in &read {
        data::write_table(&paths.data, table, rows)?;
    }
    let names = read.iter().map(|(table, _)| table.to_string()).collect();
    data::write_manifest(
        &paths.data,
        &Manifest {
            org,
            exported_at,
            migration,
            tables: names,
        },
    )?;
    println!("Written to {}", paths.data.display());
    println!("Its members sign in as member1@…, member2@…, with the password {DEV_PASSWORD}.");
    Ok(())
}

/// The org named `name` on the deployed API; refused for none, or more than one of that name.
fn org_named(paths: &Paths, name: &str) -> Result<Org, Error> {
    let sql = format!("SELECT id, name FROM orgs WHERE name = {}", quoted(name));
    let rows = read_remote(&paths.api, &sql)?;
    let [row] = rows.as_slice() else {
        return Err(Error(format!(
            "the deployed API has {} orgs named {name:?}: name one it has once",
            rows.len()
        )));
    };
    Ok(Org {
        id: text(row, "id")?,
        name: text(row, "name")?,
    })
}

/// The deployed database's latest migration: "0033_folders.sql".
fn latest_migration(paths: &Paths) -> Result<String, Error> {
    let sql = "SELECT name FROM d1_migrations ORDER BY id DESC LIMIT 1";
    let rows = read_remote(&paths.api, sql)?;
    let row = rows
        .first()
        .ok_or_else(|| Error("the deployed database has no migration".to_string()))?;
    text(row, "name")
}

/// The ids of `rows`.
fn ids(rows: &[Row]) -> HashSet<String> {
    rows.iter()
        .filter_map(|row| row.get("id").and_then(Value::as_str))
        .map(str::to_string)
        .collect()
}

/// `row`'s text `column`; refused when it has none.
fn text(row: &Row, column: &str) -> Result<String, Error> {
    row.get(column)
        .and_then(Value::as_str)
        .map(str::to_string)
        .ok_or_else(|| Error(format!("a row has no text {column}: {row:?}")))
}

/// Now, in milliseconds since 1970, as the API keeps times.
fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_millis() as i64)
}
