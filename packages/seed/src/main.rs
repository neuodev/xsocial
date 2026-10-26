//! The dev app's data: a small subset of one real org, kept as JSON in this crate (`data/`),
//! committed, so every worktree's local API can start from the same org and the app opens on
//! something alive rather than empty.
//!
//! ```text
//! pnpm seed:export   export Xhire     reads the org from the deployed API (read-only), writes data/
//! pnpm seed          load             loads data/ into this worktree's local API, signed in
//! ```
//!
//! What is exported is [`subset`]'s (which rows of which tables) after [`scrub`] (what changes in
//! them: no secret, session or password leaves the API). What is loaded is moved to now
//! ([`shift`]), with the dev session ([`session`]). Each part is pure and tested; [`wrangler`],
//! [`data`] and [`app`] (the dev app's folder) are the effects.

mod app;
mod data;
mod error;
mod export;
mod load;
mod scrub;
mod session;
mod shift;
mod sql;
mod subset;
mod wrangler;

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use error::Error;

/// How to run it, said when it is run otherwise.
const USAGE: &str = "usage: xsocial-seed load | xsocial-seed export <org name>";

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let arguments: Vec<&str> = arguments.iter().map(String::as_str).collect();
    let done = match arguments.as_slice() {
        ["load"] => load::run(&Paths::of_this_repo()),
        ["export", org] => export::run(&Paths::of_this_repo(), org),
        _ => Err(Error(USAGE.to_string())),
    };
    match done {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

/// Where the seed reads and writes, in the repository it was built in.
pub struct Paths {
    /// The API's folder, where wrangler runs, with its config: `<repo>/api`.
    pub api: PathBuf,
    /// The data files: `<repo>/packages/seed/data`.
    pub data: PathBuf,
    /// The dev build's config, naming its data folder: `<repo>/desktop/src-tauri/tauri.dev.conf.json`.
    pub dev_config: PathBuf,
}

impl Paths {
    /// This repository's, from where this crate is: `<repo>/packages/seed`, two folders down.
    fn of_this_repo() -> Self {
        let crate_folder = Path::new(env!("CARGO_MANIFEST_DIR"));
        let repo = crate_folder.join("../..");
        Self {
            api: repo.join("api"),
            data: crate_folder.join("data"),
            dev_config: repo.join("desktop/src-tauri/tauri.dev.conf.json"),
        }
    }
}
