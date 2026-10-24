//! The Xsocial Chrome extension, shipped inside the app so the user can install it without a
//! store: the app bundles its channel's copy (a Tauri resource: `extension/dist` in
//! tauri.conf.json, `extension/dist-dev` in tauri.dev.conf.json) and copies it into their
//! Downloads folder on request, where Chrome loads it from chrome://extensions → Developer mode
//! → "Load unpacked".
//!
//! The copy always lands in the same folder, `~/Downloads/Xsocial Extension` (`Xsocial Dev
//! Extension` for the dev build), so downloading again after an app update replaces the files
//! Chrome already points at; pressing reload on the extension's card then runs the new version,
//! with no second install.
//!
//! The app works with the one extension version it bundles: the `version` in the bundled
//! manifest.json (extension/manifest.json). Each time the extension's panel connects it
//! reports its own version ([`Extension::report`]); any other version, older or newer, is
//! outdated, and the panel asks the user to download the bundled one.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use schemars::JsonSchema;
use serde::Serialize;

use crate::channel::CURRENT;

/// The folder the extension is copied to, inside Downloads: `Xsocial Extension`, or
/// `Xsocial Dev Extension` for the dev build's dev extension (channel.rs), so downloading one
/// never replaces the files Chrome loads the other from.
const FOLDER: &str = CURRENT.extension_folder();

/// The bundled extension and where to copy it.
pub struct Extension {
    /// The built extension inside the app: `<resources>/extension`, holding manifest.json.
    bundled: PathBuf,
    /// The user's Downloads folder.
    downloads: PathBuf,
    /// The version the extension in Chrome last reported, since the app started; `None` until
    /// its panel first connects.
    installed: Mutex<Option<String>>,
}

/// The extension version the app bundles and the one installed in Chrome, side by side.
///
/// | bundled   | installed | current |                                         |
/// | --------- | --------- | ------- | --------------------------------------- |
/// | `"1.2.0"` | `"1.2.0"` | true    | the panel works                         |
/// | `"1.2.0"` | `"1.1.0"` | false   | an older extension: download again      |
/// | `"1.2.0"` | `"1.3.0"` | false   | built for a newer app: update the app   |
/// | `"1.2.0"` | null      | false   | not seen since the app started          |
/// | null      | any       | false   | this build of the app bundles none      |
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Versions {
    pub bundled: Option<String>,
    pub installed: Option<String>,
    pub current: bool,
}

impl Extension {
    pub fn new(bundled: PathBuf, downloads: PathBuf) -> Self {
        Self {
            bundled,
            downloads,
            installed: Mutex::new(None),
        }
    }

    /// The user's Downloads folder, where the extension is copied to; the library's files are
    /// saved there too (state/assets.rs, `download_asset`).
    pub fn downloads(&self) -> &Path {
        &self.downloads
    }

    /// The bundled and installed versions, as known now: current only when Chrome reported one,
    /// and it is the bundled one.
    pub fn versions(&self) -> Versions {
        let installed = self
            .installed
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone();
        let bundled = version_of(&self.bundled);
        let current = installed.is_some() && installed == bundled;
        Versions {
            bundled,
            installed,
            current,
        }
    }

    /// Records the version the extension in Chrome reports, and compares it with the bundled
    /// one. True in `changed` when it differs from the last report, so the window refreshes.
    pub fn report(&self, version: &str) -> (Versions, bool) {
        // Kept under the lock, which is let go before the versions are read again: "1.1.0" after
        // "1.1.0" is no change; "1.2.0" after it, or after none, is.
        let changed = {
            let mut installed = self
                .installed
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            let changed = installed.as_deref() != Some(version);
            *installed = Some(version.to_string());
            changed
        };
        (self.versions(), changed)
    }

    /// Copies the extension to `~/Downloads/Xsocial Extension` and returns that folder,
    /// replacing an earlier copy. Refuses when the app has no extension bundled (a build made
    /// before `pnpm extension build`), or when a folder of that name holds something else: it is
    /// the user's, and never deleted.
    pub fn download(&self) -> io::Result<PathBuf> {
        if !self.bundled.join("manifest.json").is_file() {
            return Err(io::Error::other(
                "this build of Xsocial has no Chrome extension in it",
            ));
        }
        // An earlier copy of ours is replaced in place, so Chrome's "reload" finds the new
        // version; a folder of that name holding anything else is left alone, and refused.
        let target = self.downloads.join(FOLDER);
        if target.exists() {
            if !is_xsocial_extension(&target) {
                return Err(io::Error::other(format!(
                    "{} already holds something else; move it, then try again",
                    target.display()
                )));
            }
            fs::remove_dir_all(&target)?;
        }
        copy_folder(&self.bundled, &target)?;
        Ok(target)
    }
}

// Whether a folder is an earlier copy of this extension: its manifest names it as this channel
// names it, "Xsocial" (or "Xsocial Dev" in the dev build).
//
// | folder holds (prod build)                 | ours  |
// | ----------------------------------------- | ----- |
// | manifest.json with "name": "Xsocial"      | yes   |
// | manifest.json with "name": "Xsocial Dev"  | no    |
// | manifest.json of another extension        | no    |
// | no manifest.json (the user's own files)   | no    |
fn is_xsocial_extension(folder: &Path) -> bool {
    manifest(folder).is_some_and(|manifest| manifest["name"] == CURRENT.name())
}

// The `version` in a folder's manifest.json, e.g. "0.2.0"; `None` without a readable one.
fn version_of(folder: &Path) -> Option<String> {
    manifest(folder)?["version"].as_str().map(str::to_string)
}

// A folder's manifest.json, parsed; `None` when it is missing or not JSON.
fn manifest(folder: &Path) -> Option<serde_json::Value> {
    let text = fs::read_to_string(folder.join("manifest.json")).ok()?;
    serde_json::from_str(&text).ok()
}

// Copies a folder and everything in it, creating `to`. The standard library copies single
// files only.
fn copy_folder(from: &Path, to: &Path) -> io::Result<()> {
    fs::create_dir_all(to)?;
    // Each entry in turn: a folder copied whole, into one of its name; a file, as it is.
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let destination = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_folder(&entry.path(), &destination)?;
        } else {
            fs::copy(entry.path(), &destination)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    // A manifest.json of this channel's extension at a version: under `cargo test` (a debug
    // build) `{"name":"Xsocial Dev","version":"1.2.0"}`.
    fn manifest_named(version: &str) -> String {
        serde_json::json!({ "name": CURRENT.name(), "version": version }).to_string()
    }

    // A bundled extension (a manifest and a nested asset) and an empty Downloads folder, both
    // under a fresh temporary folder.
    fn setup() -> (Extension, PathBuf) {
        let root = std::env::temp_dir().join(format!("xsocial-extension-{}", crate::db::new_id()));
        let bundled = root.join("bundled");
        let downloads = root.join("Downloads");
        fs::create_dir_all(bundled.join("assets")).unwrap();
        fs::create_dir_all(&downloads).unwrap();
        fs::write(bundled.join("manifest.json"), manifest_named("1.2.0")).unwrap();
        fs::write(bundled.join("assets/panel.js"), "v2").unwrap();
        (Extension::new(bundled, downloads.clone()), downloads)
    }

    #[test]
    fn copies_the_extension_into_downloads() {
        let (extension, downloads) = setup();

        let folder = extension.download().unwrap();

        assert_eq!(folder, downloads.join(FOLDER));
        assert!(folder.join("manifest.json").is_file());
        assert_eq!(
            fs::read_to_string(folder.join("assets/panel.js")).unwrap(),
            "v2"
        );
    }

    #[test]
    fn replaces_an_earlier_copy_whole() {
        let (extension, downloads) = setup();
        let earlier = downloads.join(FOLDER);
        fs::create_dir_all(earlier.join("assets")).unwrap();
        fs::write(earlier.join("manifest.json"), manifest_named("1.1.0")).unwrap();
        fs::write(earlier.join("assets/old.js"), "v1").unwrap();

        extension.download().unwrap();

        assert!(!earlier.join("assets/old.js").exists(), "stale files go");
        assert!(earlier.join("assets/panel.js").exists());
    }

    #[test]
    fn leaves_a_folder_of_the_same_name_that_is_not_ours() {
        let (extension, downloads) = setup();
        let theirs = downloads.join(FOLDER);
        fs::create_dir_all(&theirs).unwrap();
        fs::write(theirs.join("notes.txt"), "mine").unwrap();

        assert!(extension.download().is_err());
        assert_eq!(
            fs::read_to_string(theirs.join("notes.txt")).unwrap(),
            "mine"
        );
    }

    // A folder holding the other channel's extension is not this one's to replace: the dev app
    // never overwrites the installed app's extension, nor the other way round.
    #[test]
    fn leaves_the_other_channels_extension() {
        let (extension, downloads) = setup();
        let other = downloads.join(FOLDER);
        fs::create_dir_all(&other).unwrap();
        let manifest = r#"{"name":"Xsocial","version":"1.1.0"}"#;
        fs::write(other.join("manifest.json"), manifest).unwrap();

        // Under `cargo test`, a dev build, "Xsocial" is the installed app's extension.
        assert!(extension.download().is_err());
        assert_eq!(
            fs::read_to_string(other.join("manifest.json")).unwrap(),
            manifest
        );
    }

    #[test]
    fn refuses_when_nothing_is_bundled() {
        let (_, downloads) = setup();
        let extension = Extension::new(downloads.join("missing"), downloads.clone());

        assert!(extension.download().is_err());
        assert!(!downloads.join(FOLDER).exists());
    }

    #[test]
    fn knows_no_installed_version_until_the_extension_reports() {
        let (extension, _) = setup();

        assert_eq!(
            extension.versions(),
            Versions {
                bundled: Some("1.2.0".into()),
                installed: None,
                current: false,
            }
        );
    }

    #[test]
    fn only_the_bundled_version_is_current() {
        let (extension, _) = setup();

        let older = extension.report("1.1.0").0;
        let newer = extension.report("1.3.0").0;
        let same = extension.report("1.2.0").0;

        assert_eq!(older.installed.as_deref(), Some("1.1.0"));
        assert!(!older.current);
        assert!(!newer.current);
        assert!(same.current);
    }

    #[test]
    fn says_when_the_installed_version_changed() {
        let (extension, _) = setup();

        assert!(extension.report("1.1.0").1, "first report");
        assert!(!extension.report("1.1.0").1, "same again");
        assert!(extension.report("1.2.0").1, "updated");
    }

    #[test]
    fn nothing_is_current_without_a_bundled_extension() {
        let (_, downloads) = setup();
        let extension = Extension::new(downloads.join("missing"), downloads.clone());

        let (versions, _) = extension.report("1.2.0");

        assert_eq!(versions.bundled, None);
        assert!(!versions.current);
    }
}
