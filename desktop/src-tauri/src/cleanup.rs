//! What the removed in-app browser left on disk, removed once at launch: its own cookies and
//! storage, the user's LinkedIn session among them. It is idempotent: once removed, its folder
//! is gone, and the next launch finds nothing to do. Each copy's data folder (channel.rs,
//! copies.rs) held its own, so each copy cleans its own as it starts:
//!
//! ```text
//!   ~/…/net.neuodev.xsocial/browser/                  the installed app
//!   ~/…/net.neuodev.xsocial.dev/accounts/2/browser/   the dev app's account 2
//!     address    the last page open
//!     store      macOS 14+: the UUID of its WebKit data store, which holds its cookies
//!     webview/   Windows and Linux: the webview's own data folder, its cookies inside
//! ```
//!
//! On macOS the cookies live outside that folder, in the browser's own WebKit data store
//! (`~/Library/WebKit/`), named by the UUID in `store`. It goes first, through WebKit
//! (cleanup/webkit.rs), and the folder only once WebKit says it went, so a failure keeps
//! `store` to try again next launch. Below macOS 14 the browser shared the window's store
//! instead; no Mac that ran it was that old, so that case is not handled.
//!
//! What to remove is a pure rule ([`removal`]), tested without a disk; the rest reads the disk and
//! removes what the rule says. Once a release has shipped this, it can go, and the objc2 crates
//! with it (Cargo.toml).

use std::fs;
use std::path::Path;

use serde_json::json;
use uuid::Uuid;

use crate::logs::{self, Level};

#[cfg(target_os = "macos")]
mod webkit;

/// The browser's folder in a copy's data folder: `<copy's data folder>/browser`.
const BROWSER_FOLDER: &str = "browser";

/// The file in it holding the UUID of the browser's own WebKit data store (macOS 14+).
const STORE_FILE: &str = "store";

/// Removes what the browser left in the copy whose data folder is `copy_dir`, as [`removal`]
/// says; nothing when it left nothing. Called from `setup()`, on the main thread, which WebKit's
/// calls need. A failure is logged and leaves the folder, so the next launch tries again; it
/// never stops the app from starting.
pub fn remove_browser_leftovers(copy_dir: &Path) {
    let folder = copy_dir.join(BROWSER_FOLDER);
    match removal(&leftover_in(&folder)) {
        Removal::Nothing => {}
        Removal::Folder => remove_folder(&folder),
        #[cfg(target_os = "macos")]
        Removal::StoreThenFolder(store_id) => webkit::remove_store(store_id, folder),
        // Never off a Mac, which alone wrote `store`, but every case needs an arm.
        #[cfg(not(target_os = "macos"))]
        Removal::StoreThenFolder(_) => remove_folder(&folder),
    }
}

/// What the browser left at `folder`: nothing when there is no folder, else the folder with
/// its `store` file's text (none when there is no such file, or it can't be read).
fn leftover_in(folder: &Path) -> Leftover {
    if !folder.is_dir() {
        return Leftover::Nothing;
    }
    let store = fs::read_to_string(folder.join(STORE_FILE)).ok();
    Leftover::Folder { store }
}

/// Removes the browser's folder and all it holds; a failure is logged.
fn remove_folder(folder: &Path) {
    if let Err(error) = fs::remove_dir_all(folder) {
        log_failure("browser-folder-not-removed", &error.to_string(), folder);
    }
}

/// Logs that removing what the browser left at `folder` failed, and why: `{"event":
/// "browser-folder-not-removed", "message": "Permission denied", "context": {"folder": "…"}}`.
fn log_failure(event: &str, message: &str, folder: &Path) {
    let context = json!({ "folder": folder.display().to_string() });
    logs::record(Level::Warn, event, message, context);
}

/// What the browser left in a copy's data folder, as read from disk.
#[derive(Debug, Clone, PartialEq)]
pub enum Leftover {
    /// No `browser` folder: the browser never opened in this copy, or it was cleaned already.
    Nothing,
    /// The `browser` folder, with what its `store` file says (none without one).
    Folder { store: Option<String> },
}

/// What to remove, in its order: the cookies outside the folder first, the folder last.
#[derive(Debug, Clone, PartialEq)]
pub enum Removal {
    /// Nothing left.
    Nothing,
    /// The folder alone, the cookies inside it (Windows, Linux; or a Mac with no store named).
    Folder,
    /// The browser's own WebKit data store, then the folder (macOS 14+).
    StoreThenFolder(Uuid),
}

/// What to remove of `leftover`. Only a Mac wrote `store` (the old browser/profile.rs wrote it
/// under `cfg(target_os = "macos")` alone), so the file says the system too:
///
/// | leftover                       | removal                     |
/// | ------------------------------ | --------------------------- |
/// | nothing                        | nothing                     |
/// | the folder, no `store`         | the folder                  |
/// | the folder, `store` a UUID     | that store, then the folder |
/// | the folder, `store` not a UUID | the folder                  |
///
/// A `store` that isn't a UUID, or is the nil one (which WebKit refuses), names no store to
/// remove, so the folder goes alone.
pub fn removal(leftover: &Leftover) -> Removal {
    match leftover {
        Leftover::Nothing => Removal::Nothing,
        Leftover::Folder { store: None } => Removal::Folder,
        Leftover::Folder { store: Some(store) } => match Uuid::parse_str(store.trim()) {
            Ok(store_id) if !store_id.is_nil() => Removal::StoreThenFolder(store_id),
            _ => Removal::Folder,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The UUID a Mac's `store` held, as the browser wrote it.
    const STORE_ID: &str = "6f1c2b9e-4d3a-4f7e-9b2c-1a2b3c4d5e6f";

    /// The folder, with `store` holding `text`.
    fn folder_with_store(text: &str) -> Leftover {
        Leftover::Folder {
            store: Some(text.to_string()),
        }
    }

    #[test]
    fn removes_nothing_without_the_folder() {
        assert_eq!(removal(&Leftover::Nothing), Removal::Nothing);
    }

    /// Windows and Linux, whose cookies are inside the folder, and a Mac's that named no store.
    #[test]
    fn removes_only_the_folder_without_store() {
        let no_store = Leftover::Folder { store: None };
        assert_eq!(removal(&no_store), Removal::Folder);
    }

    #[test]
    fn removes_the_browsers_own_store_first_when_store_names_it() {
        // The file as written, and with the line end an editor may have added.
        let expected = Removal::StoreThenFolder(Uuid::parse_str(STORE_ID).unwrap());
        assert_eq!(removal(&folder_with_store(STORE_ID)), expected);
        let with_newline = format!("{STORE_ID}\n");
        assert_eq!(removal(&folder_with_store(&with_newline)), expected);
    }

    #[test]
    fn removes_only_the_folder_when_store_names_no_store() {
        let nil = Uuid::nil().to_string();
        assert_eq!(removal(&folder_with_store("garbled")), Removal::Folder);
        assert_eq!(removal(&folder_with_store(&nil)), Removal::Folder);
    }

    /// The effect itself, off a Mac (where the folder holds every cookie): the folder and what
    /// it holds go, the copy's other files stay, and a second launch finds nothing to do.
    #[cfg(not(target_os = "macos"))]
    #[test]
    fn removes_the_folder_once_and_keeps_the_rest() {
        let copy_dir = std::env::temp_dir().join(format!("xsocial-cleanup-{}", std::process::id()));
        let webview_folder = copy_dir.join(BROWSER_FOLDER).join("webview");
        fs::create_dir_all(&webview_folder).unwrap();
        fs::write(webview_folder.join("Cookies"), "li_at=…").unwrap();
        fs::write(copy_dir.join("xsocial.db"), "").unwrap();

        remove_browser_leftovers(&copy_dir);
        assert!(!copy_dir.join(BROWSER_FOLDER).exists());
        assert!(copy_dir.join("xsocial.db").exists());

        // The next launch: nothing left, nothing done, nothing failing.
        remove_browser_leftovers(&copy_dir);
        assert!(copy_dir.join("xsocial.db").exists());
        fs::remove_dir_all(&copy_dir).unwrap();
    }
}
