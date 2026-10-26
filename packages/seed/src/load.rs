//! `xsocial-seed load` (`pnpm seed`): this worktree's local API made anew from the data files,
//! and the dev app signed in to it, so `pnpm dev` opens on the seeded org:
//!
//! 1. refused while the local API is serving, whose database it replaces;
//! 2. the local database (and the orgs' objects' state) removed, then migrated afresh, to this
//!    branch's latest migration;
//! 3. every row loaded, each table in the manifest's order, with only the columns this branch's
//!    tables have, its times moved to now ([`crate::shift`]), and the dev session for the org's
//!    first admin ([`crate::session`]), in one batch: all or none, its foreign keys checked at
//!    its end;
//! 4. the dev app's folder told so ([`crate::app`]).
//!
//! Only this worktree's `api/.wrangler/state` and the dev app's two files change: nothing of
//! another worktree's, nothing deployed.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::net::{SocketAddr, TcpStream};
use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde_json::Value;

use crate::Paths;
use crate::app;
use crate::data::{self, Manifest};
use crate::error::{Error, failed};
use crate::scrub::{DEV_PASSWORD, Row};
use crate::session;
use crate::shift::{Shift, shifted};
use crate::sql::insert;
use crate::wrangler::{migrate_local, read_local_each, run_local_file};

/// Where `pnpm api dev` serves the local API (api/wrangler.jsonc, `dev.port`), checked so the
/// database isn't replaced under it.
const LOCAL_API: &str = "127.0.0.1:8797";

/// The folders of `api/.wrangler/state/v3` the seed makes anew: the database, and the orgs'
/// objects (their sockets, the publisher's alarms), which would point at rows no longer there.
const STATE: [&str; 2] = ["d1", "do"];

/// The batch's first statement: its foreign keys checked once every row is in, rather than row
/// by row, so a row may come before the one it points to: a sub-issue moved under an issue made
/// after it is exported (by rowid) before its parent. A row pointing nowhere still fails the batch.
const DEFER_FOREIGN_KEYS: &str = "PRAGMA defer_foreign_keys = on;";

/// The tables and columns of a database: "tags" → {"id", "org_id", "name", …}.
type Columns = HashMap<String, HashSet<String>>;

/// Loads the seed into this worktree's local API, and signs the dev app in to it.
pub fn run(paths: &Paths) -> Result<(), Error> {
    refuse_while_serving()?;
    let manifest = data::read_manifest(&paths.data)?;
    let tables = read_tables(&paths.data, &manifest)?;

    // The local database anew, at this branch's latest migration.
    reset(&paths.api)?;
    migrate_local(&paths.api)?;
    let columns = local_columns(&paths.api, &manifest.tables)?;

    // Every row, its times moved by how long ago it was exported and its days by as many days,
    // then the dev session for the org's first admin, run as one batch from a file.
    let now = now();
    let admin = first_admin(&tables)
        .ok_or_else(|| Error("the seed has no admin to sign in as".to_string()))?;
    let shift = Shift::between(manifest.exported_at, now);
    let mut statements = statements(&tables, &columns, shift)?;
    statements.push(session::insert(&admin, now));
    run_statements(&paths.api, &statements)?;

    // The dev app, signed in to the seeded org, its data already in the cloud.
    let folder = app::folder(&app::identifier(&paths.dev_config)?)?;
    app::sign_in(&folder, &manifest.org.id)?;

    say_done(&manifest, &tables, &admin);
    Ok(())
}

/// Refused while something serves at [`LOCAL_API`]: `pnpm dev`, or `pnpm api dev`, whose
/// database the seed replaces.
fn refuse_while_serving() -> Result<(), Error> {
    let address: SocketAddr = LOCAL_API
        .parse()
        .map_err(|error| failed(LOCAL_API, error))?;
    if TcpStream::connect_timeout(&address, Duration::from_millis(300)).is_ok() {
        return Err(Error(format!(
            "the local API is running at {LOCAL_API}: stop `pnpm dev` (or `pnpm api dev`) first, \
             then seed, then start it again"
        )));
    }
    Ok(())
}

/// Each of the manifest's tables, by name, with its rows, in its order.
fn read_tables(folder: &Path, manifest: &Manifest) -> Result<Vec<(String, Vec<Row>)>, Error> {
    manifest
        .tables
        .iter()
        .map(|table| Ok((table.clone(), data::read_table(folder, table)?)))
        .collect()
}

/// Removes this worktree's local database and orgs' objects ([`STATE`]), when there are any.
fn reset(api: &Path) -> Result<(), Error> {
    let state = api.join(".wrangler/state/v3");
    for folder in STATE {
        let path = state.join(folder);
        if path.exists() {
            fs::remove_dir_all(&path).map_err(|error| failed(path.display(), error))?;
        }
    }
    Ok(())
}

/// The columns of `tables` in the local database, as this branch's migrations made them, asked
/// in one call, a `PRAGMA table_info` each (D1 lets no query read `pragma_table_info()`); a
/// table this branch doesn't have is left out. Refused for a name that is no table's.
fn local_columns(api: &Path, tables: &[String]) -> Result<Columns, Error> {
    if let Some(odd) = tables.iter().find(|table| !is_table_name(table)) {
        return Err(Error(format!(
            "the manifest names {odd:?}, no table's name"
        )));
    }
    let sql: Vec<String> = tables
        .iter()
        .map(|table| format!("PRAGMA table_info({table});"))
        .collect();
    let each = read_local_each(api, &sql.join(" "))?;

    // Each table with the `name` of every column its PRAGMA answered, when it answered any.
    let columns = tables
        .iter()
        .zip(each)
        .filter(|(_, info)| !info.is_empty())
        .map(|(table, info)| {
            let names = info
                .iter()
                .filter_map(|column| column.get("name").and_then(Value::as_str))
                .map(str::to_string)
                .collect();
            (table.clone(), names)
        })
        .collect();
    Ok(columns)
}

/// Whether `name` can be a table's here: lower-case letters and underscores, "member_settings".
fn is_table_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .chars()
            .all(|character| character.is_ascii_lowercase() || character == '_')
}

/// The statements loading `tables`, in their order, each row's times and days moved by `shift`;
/// refused for a table this branch doesn't have.
///
/// | tables                                  | columns here   | statements                                    |
/// | --------------------------------------- | -------------- | --------------------------------------------- |
/// | tags: `[{ "id": "t1", "gone": 1 }]`     | tags: id       | `INSERT INTO tags (id) VALUES ('t1');`        |
/// | tags: `[]`                              | tags: id       | none                                          |
/// | zebras: `[{ "id": "z1" }]`              | (no zebras)    | refused: "this branch has no table zebras"    |
fn statements(
    tables: &[(String, Vec<Row>)],
    columns: &Columns,
    shift: Shift,
) -> Result<Vec<String>, Error> {
    let mut statements = Vec::new();
    for (table, rows) in tables {
        let Some(here) = columns.get(table) else {
            return Err(Error(format!(
                "this branch has no table {table}: export the seed again (pnpm seed:export)"
            )));
        };
        statements.extend(
            rows.iter()
                .filter_map(|row| insert(table, here, &shifted(row.clone(), shift))),
        );
    }
    Ok(statements)
}

/// The org's first admin, by when they joined, whom the dev app signs in as: `members` rows `{
/// "user_id": "u1", "role": "admin", "created_at": … }`.
fn first_admin(tables: &[(String, Vec<Row>)]) -> Option<String> {
    let (_, members) = tables.iter().find(|(table, _)| table == "members")?;
    members
        .iter()
        .filter(|member| member.get("role").and_then(Value::as_str) == Some("admin"))
        .min_by_key(|member| member.get("created_at").and_then(Value::as_i64))
        .and_then(|member| member.get("user_id").and_then(Value::as_str))
        .map(str::to_string)
}

/// Runs `statements` on the local database as one file, its foreign keys deferred
/// ([`DEFER_FOREIGN_KEYS`]), removed after.
fn run_statements(api: &Path, statements: &[String]) -> Result<(), Error> {
    let file = std::env::temp_dir().join(format!("xsocial-seed-{}.sql", std::process::id()));
    let text = format!("{DEFER_FOREIGN_KEYS}\n{}", statements.join("\n"));
    fs::write(&file, text).map_err(|error| failed(file.display(), error))?;
    let ran = run_local_file(api, &file);
    // The file goes whatever happened; one left behind only takes room in the temp folder.
    let _ = fs::remove_file(&file);
    ran
}

/// Says what was seeded and how to sign in again: "Seeded Xhire: 277 leads, 206 activities, …".
fn say_done(manifest: &Manifest, tables: &[(String, Vec<Row>)], admin: &str) {
    let count = |name: &str| {
        tables
            .iter()
            .find(|(table, _)| table == name)
            .map_or(0, |(_, rows)| rows.len())
    };
    let email = tables
        .iter()
        .find(|(table, _)| table == "users")
        .and_then(|(_, users)| {
            users
                .iter()
                .find(|user| user.get("id").and_then(Value::as_str) == Some(admin))
        })
        .and_then(|user| user.get("email").and_then(Value::as_str))
        .unwrap_or("the org's first admin");
    println!(
        "Seeded {}: {} leads, {} activities, {} schedules, {} chats, {} issues.",
        manifest.org.name,
        count("leads"),
        count("activities"),
        count("schedules"),
        count("chats"),
        count("issues")
    );
    println!(
        "Start the app (pnpm dev): it opens signed in as {email}; its password is {DEV_PASSWORD}."
    );
}

/// Now, in milliseconds since 1970, as the API keeps times.
fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_millis() as i64)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn rows(values: Vec<Value>) -> Vec<Row> {
        values
            .into_iter()
            .filter_map(|value| value.as_object().cloned())
            .collect()
    }

    fn columns(table: &str, names: &[&str]) -> Columns {
        let names = names.iter().map(|name| name.to_string()).collect();
        Columns::from([(table.to_string(), names)])
    }

    #[test]
    fn loads_each_row_with_the_columns_here_its_times_and_days_moved() {
        let tables = vec![(
            "issues".to_string(),
            rows(vec![json!({
                "id": "i1",
                "created_at": 1_793_000_000_000_i64,
                "due_on": "2026-10-28",
                "gone": 1,
            })]),
        )];
        let here = columns("issues", &["id", "created_at", "due_on"]);
        let shift = Shift { by: 5, days: 1 };

        let statements = statements(&tables, &here, shift).unwrap();

        assert_eq!(
            statements,
            [
                "INSERT INTO issues (created_at, due_on, id) VALUES (1793000000005, '2026-10-29', 'i1');"
            ]
        );
    }

    #[test]
    fn refuses_a_table_this_branch_doesnt_have() {
        let tables = vec![("zebras".to_string(), rows(vec![json!({ "id": "z1" })]))];
        let still = Shift { by: 0, days: 0 };

        let error = statements(&tables, &columns("tags", &["id"]), still).unwrap_err();

        assert!(error.0.contains("no table zebras"), "{error}");
    }

    #[test]
    fn takes_only_a_tables_name() {
        assert!(is_table_name("member_settings"));
        assert!(!is_table_name(""));
        assert!(!is_table_name("tags); DROP TABLE leads"));
    }

    #[test]
    fn signs_in_as_the_first_admin_to_join() {
        let tables = vec![(
            "members".to_string(),
            rows(vec![
                json!({ "user_id": "u3", "role": "admin", "created_at": 30 }),
                json!({ "user_id": "u1", "role": "member", "created_at": 10 }),
                json!({ "user_id": "u2", "role": "admin", "created_at": 20 }),
            ]),
        )];

        assert_eq!(first_admin(&tables).as_deref(), Some("u2"));
        assert_eq!(first_admin(&[]), None);
    }
}
