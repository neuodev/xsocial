//! More accounts on this machine, in the dev build only: to try what the org's members do
//! together (live editing, docs/live.md) with one person and one computer, as many as wanted.
//! Any dev copy's tray "Open another account" starts this executable again in the next free
//! slot ([`ARG`] and its number): a copy of the dev app of its own, its own window and tray
//! named after its slot ([`name`]), its own session, database and log ([`folder`]), so it signs
//! in as another member, all of them on the same local API and its D1.
//!
//! ```text
//!   Xsocial Dev               ~/…/net.neuodev.xsocial.dev              jane@acme.dev
//!   Xsocial Dev · account 2   ~/…/net.neuodev.xsocial.dev/accounts/2   omar@acme.dev
//!   Xsocial Dev · account 3   ~/…/net.neuodev.xsocial.dev/accounts/3   lina@acme.dev
//! ```
//!
//! A copy holds its slot's lock file while it runs ([`hold`]), so the next free slot is the
//! first whose lock can be taken, and one whose copy ended (or crashed) is free again at once.
//! What the machine has once stays the first copy's: the single-instance lock (which the others
//! skip, or they would only show its window), the MCP socket Claude and the extension reach,
//! Chrome's native host and Claude Desktop's entry, and the login item. The installed app has
//! none of this: one person, one account.

use std::fs::{self, File, TryLockError};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

use crate::channel::{self, Channel};

/// What another account's copy is started with: `xsocial --account 2`.
pub const ARG: &str = "--account";

/// Where the slots' folders are, inside the dev copy's data folder: `accounts/2`, `accounts/3`.
const FOLDER: &str = "accounts";

/// The lock file a running copy holds in its slot's folder.
const LOCK: &str = "running.lock";

/// The first slot another account takes: the first copy is slot 1, in the data folder itself.
const FIRST: u32 = 2;

/// How many slots are looked through for a free one: far past what anyone opens.
const LAST: u32 = 99;

/// The slot's lock, held for the copy's life once taken.
static HELD: OnceLock<File> = OnceLock::new();

/// This copy's slot: `Some(2)` for one started `--account 2` in the dev build; `None` for the
/// first copy (and always for the installed app).
pub fn slot() -> Option<u32> {
    slot_of(channel::CURRENT, std::env::args())
}

/// The slot a process of `channel` started with `args` is in.
///
/// | channel | args                   | slot    |
/// | ------- | ---------------------- | ------- |
/// | dev     | xsocial --account 3    | Some(3) |
/// | dev     | xsocial --hidden       | None    |
/// | dev     | xsocial --account x    | None    |
/// | prod    | xsocial --account 3    | None    |
fn slot_of(channel: Channel, args: impl Iterator<Item = String>) -> Option<u32> {
    if channel != Channel::Dev {
        return None;
    }
    let args: Vec<String> = args.collect();
    // The number right after `--account`: ["xsocial", "--account", "3"] → "3".
    let at = args.iter().position(|arg| arg == ARG)?;
    let number: u32 = args.get(at + 1)?.parse().ok()?;
    (number >= FIRST).then_some(number)
}

/// The copy's data folder, in the channel's (`dir`): the first copy's is `dir` itself; another
/// account's, its slot's: `dir/accounts/3`.
pub fn folder(dir: &Path, slot: Option<u32>) -> PathBuf {
    match slot {
        None => dir.to_path_buf(),
        Some(number) => dir.join(FOLDER).join(number.to_string()),
    }
}

/// What the copy is called, in its title bar and its tray: "Xsocial Dev", and another
/// account's "Xsocial Dev · account 3", so the windows are never taken for each other.
pub fn name(channel_name: &str, slot: Option<u32>) -> String {
    match slot {
        None => channel_name.to_string(),
        Some(number) => format!("{channel_name} · account {number}"),
    }
}

/// Holds this copy's slot (its folder made, its lock taken) for as long as it runs; refused when
/// another copy holds it already (one started by hand twice).
pub fn hold(folder: &Path) -> Result<(), String> {
    fs::create_dir_all(folder).map_err(|error| error.to_string())?;
    let lock = File::create(folder.join(LOCK)).map_err(|error| error.to_string())?;
    lock.try_lock()
        .map_err(|_| "Another copy runs in this account's slot already.".to_string())?;
    let _ = HELD.set(lock);
    Ok(())
}

/// Starts another account's copy, in the first free slot under `dir` (the channel's data
/// folder): this executable again, with `--account <n>`. The dev build loads its window from
/// the Vite server `pnpm dev` runs, as every copy.
pub fn start(dir: &Path) -> Result<(), String> {
    let slot = (FIRST..=LAST)
        .find(|&number| free(&folder(dir, Some(number))))
        .ok_or_else(|| format!("Every slot to {LAST} has a copy running."))?;
    let executable = std::env::current_exe().map_err(|error| error.to_string())?;
    Command::new(executable)
        .args([ARG, &slot.to_string()])
        .spawn()
        .map_err(|error| format!("Account {slot}'s copy didn't start: {error}"))?;
    Ok(())
}

/// Whether no copy runs in the slot at `folder`: its lock is there to take (taken and let go
/// at once), or it was never made.
fn free(folder: &Path) -> bool {
    let Ok(lock) = File::open(folder.join(LOCK)) else {
        return true;
    };
    match lock.try_lock() {
        Ok(()) => true,
        Err(TryLockError::WouldBlock) => false,
        Err(TryLockError::Error(_)) => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> impl Iterator<Item = String> {
        list.iter()
            .map(|arg| arg.to_string())
            .collect::<Vec<_>>()
            .into_iter()
    }

    #[test]
    fn reads_the_slot_only_in_the_dev_build() {
        assert_eq!(slot_of(Channel::Dev, args(&["xsocial", ARG, "3"])), Some(3));
        assert_eq!(slot_of(Channel::Dev, args(&["xsocial", "--hidden"])), None);
        assert_eq!(slot_of(Channel::Dev, args(&["xsocial", ARG, "x"])), None);
        assert_eq!(
            slot_of(Channel::Dev, args(&["xsocial", ARG, "1"])),
            None,
            "1 is the first's"
        );
        assert_eq!(slot_of(Channel::Prod, args(&["xsocial", ARG, "3"])), None);
    }

    #[test]
    fn keeps_each_accounts_data_in_its_slots_folder() {
        let dir = Path::new("/data/net.neuodev.xsocial.dev");
        assert_eq!(folder(dir, None), dir);
        assert_eq!(folder(dir, Some(3)), dir.join("accounts").join("3"));
    }

    #[test]
    fn names_each_copy_after_its_slot() {
        assert_eq!(name("Xsocial Dev", None), "Xsocial Dev");
        assert_eq!(name("Xsocial Dev", Some(2)), "Xsocial Dev · account 2");
    }

    #[test]
    fn finds_a_slot_free_until_a_copy_holds_it() {
        let dir = std::env::temp_dir().join(format!("xsocial-copies-{}", std::process::id()));
        let slot = folder(&dir, Some(2));
        assert!(free(&slot), "never made");

        // A copy holds it: its lock taken, as `hold` takes it.
        fs::create_dir_all(&slot).unwrap();
        let held = File::create(slot.join(LOCK)).unwrap();
        held.try_lock().unwrap();
        assert!(!free(&slot), "held");

        // The copy ends: the lock goes with it.
        drop(held);
        assert!(free(&slot), "let go");
        let _ = fs::remove_dir_all(&dir);
    }
}
