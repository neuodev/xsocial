//! Where this device keeps its session with the API (docs/cloud.md, §3): the token the API gave
//! it at sign-in, and the org it last worked in, never in the database or the window. In a file
//! in the copy's data folder only the user can read ([`SessionFile`]): each copy (prod, dev) its
//! own, as each has its own data folder; and in the dev build, each checkout of the repo (each
//! git worktree) its own, so signing in or out in one worktree's `pnpm dev` leaves the others'.
//!
//! Not the macOS Keychain: the app is signed ad hoc (tauri.conf.json, not with an Apple
//! Developer ID), so each update is a new binary to the Keychain, which let into the session only
//! the exact one the user allowed and asked for their password again after every update. The
//! file asks nothing; any app running as the user could read it, as it could the user's other
//! files.
//!
//! Behind the [`Vault`] trait, so the account's rules (account.rs) are tested with [`Memory`],
//! without touching the machine's real file.

use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::channel::{self, Channel};
use crate::state::Error;

/// What the device keeps: the session's token, and the org it works in (`None` before it picks
/// one). Stored as one JSON text:
///
/// ```json
/// { "token": "q3Z…", "org": "0d6b0e8e-…" }
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Saved {
    pub token: String,
    pub org: Option<String>,
}

/// A place to keep [`Saved`].
pub trait Vault: Send + Sync {
    /// What is kept; `None` when signed out.
    fn load(&self) -> Result<Option<Saved>, Error>;
    /// Keeps `saved`, in place of anything before.
    fn save(&self, saved: &Saved) -> Result<(), Error>;
    /// Forgets it: signed out.
    fn clear(&self) -> Result<(), Error>;
}

/// The installed app's session file, in its data folder.
const INSTALLED_SESSION_FILE: &str = "session.json";

/// This copy's vault: its session file in `dir`, its data folder
/// (`~/Library/Application Support/net.neuodev.xsocial/session.json` for the installed app on a
/// Mac), named for the checkout it was built from in the dev build ([`session_file_name`]).
pub fn of_this_copy(dir: &Path) -> Box<dyn Vault> {
    let file_name = session_file_name(channel::CURRENT, Path::new(BUILT_FROM));
    Box::new(SessionFile::at(dir.join(file_name)))
}

/// The checkout of the repo this build was compiled from: the folder two above this crate's
/// (`desktop/src-tauri`), fixed at compile time: `/Users/jane/code/xsocial`, or a worktree of it,
/// `/Users/jane/worktrees/xsocial/round-thistle/xsocial`.
const BUILT_FROM: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

/// The session file's name in the copy's data folder: the installed app's `session.json`; in the
/// dev build, one per checkout of the repo the build came from (each git worktree's), so each
/// worktree's `pnpm dev` signs in on its own, though all share the dev data folder. The
/// checkout's path, its folders joined by `-`, names it:
///
/// | channel | built from                                   | session file                                 |
/// | ------- | -------------------------------------------- | -------------------------------------------- |
/// | prod    | any                                          | `session.json`                               |
/// | dev     | `/Users/jane/code/xsocial`                   | `session-Users-jane-code-xsocial.json`       |
/// | dev     | `/Users/jane/worktrees/xsocial/round-thistle/xsocial` | `session-Users-jane-worktrees-xsocial-round-thistle-xsocial.json` |
/// | dev     | `C:\Users\jane\code\xsocial`                 | `session-C-Users-jane-code-xsocial.json`     |
///
/// `..` in the path (`BUILT_FROM` ends in `/../..`) is resolved first, so the name is the
/// checkout's own; a path that can't be resolved (the checkout moved since the build) is named
/// as it was built.
fn session_file_name(channel: Channel, built_from: &Path) -> String {
    if channel == Channel::Prod {
        return INSTALLED_SESSION_FILE.to_string();
    }
    let checkout = dunce::canonicalize(built_from).unwrap_or_else(|_| built_from.to_path_buf());
    let checkout_name = checkout
        .to_string_lossy()
        .split(|character: char| !character.is_ascii_alphanumeric())
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("-");
    format!("session-{checkout_name}.json")
}

/// A file holding [`Saved`] as its JSON text, which only the user can read or write: 0600 on
/// macOS and Linux; on Windows, the data folder in the user's own profile keeps others out. At
/// `<app data>/session.json`.
pub struct SessionFile {
    path: PathBuf,
}

impl SessionFile {
    pub fn at(path: PathBuf) -> Self {
        Self { path }
    }
}

impl Vault for SessionFile {
    fn load(&self) -> Result<Option<Saved>, Error> {
        let text = match fs::read_to_string(&self.path) {
            Ok(text) => text,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(file_failed(&self.path, error)),
        };
        // A file this version can't read (left by another, or damaged) is no session: the user
        // signs in again, rather than the app failing at every start.
        Ok(serde_json::from_str(&text).ok())
    }

    /// Writes it beside the file, then renames it over, so an app stopped mid-write leaves the
    /// session as it was rather than half of one.
    fn save(&self, saved: &Saved) -> Result<(), Error> {
        let text = serde_json::to_string(saved).map_err(|error| Error(error.to_string()))?;
        let partial = self.path.with_extension("json.partial");
        write_private(&partial, &text)
            .and_then(|()| fs::rename(&partial, &self.path))
            .map_err(|error| file_failed(&self.path, error))
    }

    fn clear(&self) -> Result<(), Error> {
        match fs::remove_file(&self.path) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(file_failed(&self.path, error)),
        }
    }
}

/// Writes `text` to `path`, readable and writable by the user alone, whatever the file allowed
/// before (on macOS and Linux; Windows has no such mode).
fn write_private(path: &Path, text: &str) -> io::Result<()> {
    let mut options = OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let mut file = options.open(path)?;
    #[cfg(unix)]
    file.set_permissions(std::os::unix::fs::PermissionsExt::from_mode(0o600))?;
    file.write_all(text.as_bytes())
}

fn file_failed(path: &Path, error: io::Error) -> Error {
    Error(format!(
        "the session file {} failed: {error}",
        path.display()
    ))
}

/// A vault in memory, for tests: empty (signed out) by default, or [`Memory::holding`] a session.
#[cfg(test)]
#[derive(Default)]
pub struct Memory(std::sync::Mutex<Option<Saved>>);

#[cfg(test)]
impl Memory {
    pub fn holding(saved: Saved) -> Self {
        Self(std::sync::Mutex::new(Some(saved)))
    }
}

#[cfg(test)]
impl Vault for Memory {
    fn load(&self) -> Result<Option<Saved>, Error> {
        Ok(self.0.lock().expect("the vault's lock").clone())
    }

    fn save(&self, saved: &Saved) -> Result<(), Error> {
        *self.0.lock().expect("the vault's lock") = Some(saved.clone());
        Ok(())
    }

    fn clear(&self) -> Result<(), Error> {
        *self.0.lock().expect("the vault's lock") = None;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn saved(org: Option<&str>) -> Saved {
        Saved {
            token: "q3Z".into(),
            org: org.map(str::to_string),
        }
    }

    #[test]
    fn keeps_what_it_is_given_until_cleared() {
        let vault = Memory::default();
        assert_eq!(vault.load().unwrap(), None);

        vault.save(&saved(None)).unwrap();
        vault.save(&saved(Some("acme"))).unwrap();
        assert_eq!(vault.load().unwrap(), Some(saved(Some("acme"))));

        vault.clear().unwrap();
        assert_eq!(vault.load().unwrap(), None);
    }

    /// A session file in a folder of its own, removed with the test's temp folder by the OS.
    fn session_file() -> (SessionFile, PathBuf) {
        let dir = std::env::temp_dir().join(format!("xsocial-vault-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("session.json");
        (SessionFile::at(path.clone()), path)
    }

    #[test]
    fn keeps_a_session_in_its_file_until_cleared() {
        let (vault, path) = session_file();
        assert_eq!(vault.load().unwrap(), None, "no file yet");

        vault.save(&saved(None)).unwrap();
        vault.save(&saved(Some("acme"))).unwrap();
        assert_eq!(vault.load().unwrap(), Some(saved(Some("acme"))));
        assert!(!path.with_extension("json.partial").exists());

        vault.clear().unwrap();
        assert!(!path.exists());
        assert_eq!(vault.load().unwrap(), None);
        vault.clear().unwrap();
    }

    #[test]
    fn reads_a_file_it_cannot_parse_as_signed_out() {
        let (vault, path) = session_file();
        fs::write(&path, "not json").unwrap();

        assert_eq!(vault.load().unwrap(), None);
    }

    #[cfg(unix)]
    #[test]
    fn lets_only_the_user_read_the_file() {
        use std::os::unix::fs::PermissionsExt;
        let (vault, path) = session_file();
        // Left by something else, readable by all: saving makes it the user's alone.
        fs::write(path.with_extension("json.partial"), "{}").unwrap();
        fs::set_permissions(
            path.with_extension("json.partial"),
            fs::Permissions::from_mode(0o644),
        )
        .unwrap();

        vault.save(&saved(Some("acme"))).unwrap();

        let mode = fs::metadata(&path).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }

    #[test]
    fn names_the_dev_session_file_after_its_checkout() {
        let main_checkout = Path::new("/Users/jane/code/xsocial");
        let worktree = Path::new("/Users/jane/worktrees/xsocial/round-thistle/xsocial");
        assert_eq!(session_file_name(Channel::Prod, worktree), "session.json");
        assert_eq!(
            session_file_name(Channel::Dev, main_checkout),
            "session-Users-jane-code-xsocial.json"
        );
        assert_eq!(
            session_file_name(Channel::Dev, worktree),
            "session-Users-jane-worktrees-xsocial-round-thistle-xsocial.json"
        );
        assert_eq!(
            session_file_name(Channel::Dev, Path::new(r"C:\Users\jane\code\xsocial")),
            "session-C-Users-jane-code-xsocial.json"
        );
    }

    // This build's own checkout: `..` resolved, so the name is the repo's folder, not the crate's.
    #[test]
    fn names_this_builds_session_file_after_the_repos_folder() {
        let repo = dunce::canonicalize(BUILT_FROM).unwrap();
        assert!(repo.join("desktop").join("src-tauri").is_dir());
        let file_name = session_file_name(Channel::Dev, Path::new(BUILT_FROM));
        assert!(!file_name.contains("src-tauri"), "{file_name}");
    }

    #[test]
    fn keeps_the_session_as_one_json_text() {
        let text = serde_json::to_string(&saved(Some("acme"))).unwrap();

        assert_eq!(text, r#"{"token":"q3Z","org":"acme"}"#);
    }
}
