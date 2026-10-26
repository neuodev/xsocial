//! The dev app's data folder, shared by every worktree (it is named by the dev build's identifier,
//! `tauri.dev.conf.json`'s, not by where the app was built), and the two files the seed writes
//! there for the app to open signed in to the seeded org:
//!
//! | file           | holds                                         | as the app reads it            |
//! | -------------- | --------------------------------------------- | ------------------------------ |
//! | `session.json` | `{ "token": "xsocial-dev-seed-…", "org": "c5fb…" }` | the dev vault (vault.rs) |
//! | `cloud.json`   | `{ "stage": "moved", "copy": null }`          | its data moved to the cloud already (backup.rs): nothing to import |
//!
//! Everything else in the folder (the app's logs, knowledge, skills) stays as it was.

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use crate::error::{Error, failed};
use crate::session::TOKEN;

/// Where the dev app keeps its data, as Tauri names its app data folder for `identifier`:
///
/// | system  | folder                                                  |
/// | ------- | ------------------------------------------------------- |
/// | macOS   | `~/Library/Application Support/net.neuodev.xsocial.dev` |
/// | Windows | `%APPDATA%\net.neuodev.xsocial.dev`                     |
/// | Linux   | `$XDG_DATA_HOME/…`, or `~/.local/share/…`               |
pub fn folder(identifier: &str) -> Result<PathBuf, Error> {
    let var = |name: &str| std::env::var_os(name).map(PathBuf::from);
    let base = if cfg!(target_os = "macos") {
        var("HOME").map(|home| home.join("Library/Application Support"))
    } else if cfg!(windows) {
        var("APPDATA")
    } else {
        var("XDG_DATA_HOME").or_else(|| var("HOME").map(|home| home.join(".local/share")))
    };
    let base = base.ok_or_else(|| Error("no home folder to find the dev app's in".to_string()))?;
    Ok(base.join(identifier))
}

/// The dev build's identifier, from its config: "net.neuodev.xsocial.dev".
pub fn identifier(dev_config: &Path) -> Result<String, Error> {
    let text =
        fs::read_to_string(dev_config).map_err(|error| failed(dev_config.display(), error))?;
    let config: Value =
        serde_json::from_str(&text).map_err(|error| failed(dev_config.display(), error))?;
    config
        .get("identifier")
        .and_then(Value::as_str)
        .map(str::to_string)
        .ok_or_else(|| Error(format!("{} names no identifier", dev_config.display())))
}

/// Signs the dev app in to `org` with the dev session, its data already in the cloud, in
/// `folder` (made if it isn't there): the two files at the top.
pub fn sign_in(folder: &Path, org: &str) -> Result<(), Error> {
    fs::create_dir_all(folder).map_err(|error| failed(folder.display(), error))?;
    let session = json!({ "token": TOKEN, "org": org });
    write_private(&folder.join("session.json"), &session.to_string())?;
    let marker = json!({ "stage": "moved", "copy": null });
    let path = folder.join("cloud.json");
    fs::write(&path, marker.to_string()).map_err(|error| failed(path.display(), error))
}

/// Writes `text` at `path` readable by its user alone (0600), as the dev vault keeps its file.
fn write_private(path: &Path, text: &str) -> Result<(), Error> {
    fs::write(path, text).map_err(|error| failed(path.display(), error))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o600))
            .map_err(|error| failed(path.display(), error))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let folder =
            std::env::temp_dir().join(format!("xsocial-seed-app-{name}-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        folder
    }

    #[test]
    fn reads_the_dev_builds_identifier() {
        let folder = temp("config");
        let config = folder.join("tauri.dev.conf.json");
        fs::write(
            &config,
            r#"{ "productName": "Xsocial Dev", "identifier": "net.x.dev" }"#,
        )
        .unwrap();

        assert_eq!(identifier(&config).unwrap(), "net.x.dev");
        assert!(identifier(&folder.join("missing.json")).is_err());
    }

    #[test]
    fn signs_the_app_in_to_the_org_its_data_moved() {
        let folder = temp("sign-in").join("net.x.dev");

        sign_in(&folder, "o1").unwrap();

        let session: Value =
            serde_json::from_str(&fs::read_to_string(folder.join("session.json")).unwrap())
                .unwrap();
        assert_eq!(session, json!({ "token": TOKEN, "org": "o1" }));
        let marker: Value =
            serde_json::from_str(&fs::read_to_string(folder.join("cloud.json")).unwrap()).unwrap();
        assert_eq!(marker, json!({ "stage": "moved", "copy": null }));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(folder.join("session.json"))
                .unwrap()
                .permissions()
                .mode();
            assert_eq!(mode & 0o777, 0o600);
        }
    }

    #[test]
    fn names_the_folder_after_the_identifier() {
        let folder = folder("net.x.dev").unwrap();

        assert!(folder.ends_with("net.x.dev"));
    }
}
