//! Adding Xsocial to Claude Desktop (chat and Cowork) with one click: an `xsocial` entry in
//! Claude's `claude_desktop_config.json` (`xsocial-dev` for the dev build) that starts this
//! executable with `--mcp` (src/bridge.rs). Claude reads the file when it starts, so it takes
//! effect after Claude restarts.
//!
//! The file is Claude's, so only this copy's entry is ever touched: every other server and
//! setting, the other copy's entry among them, is kept as it was, in its order, and a file that
//! is not valid JSON is left alone rather than overwritten.

use std::fs;
use std::io;
use std::path::PathBuf;

use schemars::JsonSchema;
use serde::Serialize;
use serde_json::{Map, Value, json};

use crate::{bridge, channel};

/// The entry's name in Claude's config, which Claude shows as the server's name: `xsocial`, or
/// `xsocial-dev` for the dev build (channel.rs), so Claude can have both copies at once and
/// adding one never replaces the other.
const NAME: &str = channel::CURRENT.claude_server();

/// Where Xsocial stands in Claude Desktop, for the Settings screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Setup {
    /// Claude Desktop looks installed (its settings folder exists).
    pub installed: bool,
    /// The config has this copy's entry (`xsocial`, or `xsocial-dev` for the dev build).
    pub added: bool,
    /// That entry starts this copy of the app, at its current path. False after the app moved
    /// (installed somewhere else, say) until it is updated.
    pub current: bool,
}

/// Where Claude Desktop keeps its settings: ~/Library/Application Support/Claude on macOS,
/// %APPDATA%\Claude on Windows, ~/.config/Claude elsewhere.
fn folder() -> io::Result<PathBuf> {
    let var = |name: &str| std::env::var_os(name).map(PathBuf::from);
    let base = if cfg!(target_os = "macos") {
        var("HOME").map(|home| home.join("Library/Application Support"))
    } else if cfg!(windows) {
        var("APPDATA")
    } else {
        var("XDG_CONFIG_HOME").or_else(|| var("HOME").map(|home| home.join(".config")))
    };
    let base = base.ok_or_else(|| io::Error::other("could not find the user's settings folder"))?;
    Ok(base.join("Claude"))
}

fn config_path() -> io::Result<PathBuf> {
    Ok(folder()?.join("claude_desktop_config.json"))
}

/// The entry that starts this executable with `--mcp`.
pub fn entry() -> io::Result<Value> {
    let command = std::env::current_exe()?;
    Ok(json!({ "command": command, "args": [bridge::FLAG] }))
}

/// Where Xsocial stands in Claude Desktop. A config that cannot be read counts as not added.
pub fn setup() -> io::Result<Setup> {
    let installed = folder()?.is_dir();
    let config = read().unwrap_or_else(|_| json!({}));
    Ok(state(&config, NAME, &entry()?, installed))
}

/// Adds the entry, or brings it up to date, and saves the config. Fails without writing anything
/// when Claude Desktop is not installed or its config is not valid JSON.
pub fn add() -> io::Result<Setup> {
    if !folder()?.is_dir() {
        return Err(io::Error::other(
            "Claude Desktop does not seem to be installed. Install it from claude.ai/download, open it once, then try again.",
        ));
    }
    let config = with_entry(read()?, NAME, entry()?)?;
    write(&config)?;
    setup()
}

/// Takes the entry out of the config, keeping everything else.
pub fn remove() -> io::Result<Setup> {
    if config_path()?.exists() {
        write(&without_entry(read()?, NAME))?;
    }
    setup()
}

/// At launch: if Claude has this copy's entry starting another path (the app moved), points it
/// here. Never adds the entry: that is the user's choice.
pub fn refresh() -> io::Result<()> {
    let config = read()?;
    let entry = entry()?;
    if state(&config, NAME, &entry, true)
        == (Setup {
            installed: true,
            added: true,
            current: false,
        })
    {
        write(&with_entry(config, NAME, entry)?)?;
    }
    Ok(())
}

// The config as it is now: `{}` when there is no file yet (Claude creates it only once a
// setting is changed), an error when the file is not valid JSON.
fn read() -> io::Result<Value> {
    let path = config_path()?;
    if !path.exists() {
        return Ok(json!({}));
    }
    serde_json::from_str(&fs::read_to_string(&path)?).map_err(|_| {
        io::Error::other(format!(
            "Claude Desktop's config ({}) is not valid JSON, so it was left as it is. Fix or remove it, then try again.",
            path.display()
        ))
    })
}

// Saves the config by writing a new file and moving it over the old one, so a crash part-way
// can never leave Claude a half-written config.
fn write(config: &Value) -> io::Result<()> {
    let path = config_path()?;
    let next = path.with_extension("json.xsocial");
    let text = serde_json::to_string_pretty(config).map_err(io::Error::other)?;
    fs::write(&next, format!("{text}\n"))?;
    fs::rename(&next, &path)
}

/// Where Xsocial stands given the config, the entry's name and the entry this copy would write,
/// and whether Claude looks installed.
fn state(config: &Value, name: &str, entry: &Value, installed: bool) -> Setup {
    let existing = config
        .get("mcpServers")
        .and_then(|servers| servers.get(name));
    Setup {
        installed,
        added: existing.is_some(),
        current: existing == Some(entry),
    }
}

/// The config with the entry `name` set, everything else kept (the other copy's entry
/// included). An error when the config, or its `mcpServers`, is something other than an object,
/// which Claude would not read either.
///
/// name "xsocial": `{"globalShortcut": "…"}` -> `{"globalShortcut": "…", "mcpServers": {"xsocial": {…}}}`
fn with_entry(mut config: Value, name: &str, entry: Value) -> io::Result<Value> {
    let not_an_object = || {
        io::Error::other(
            "Claude Desktop's config is not laid out as expected, so it was left as it is.",
        )
    };
    let object = config.as_object_mut().ok_or_else(not_an_object)?;
    let servers = object
        .entry("mcpServers")
        .or_insert_with(|| Value::Object(Map::new()))
        .as_object_mut()
        .ok_or_else(not_an_object)?;
    servers.insert(name.to_string(), entry);
    Ok(config)
}

/// The config without the entry `name`, everything else kept, `mcpServers` included even when
/// it is left empty.
fn without_entry(mut config: Value, name: &str) -> Value {
    if let Some(servers) = config.get_mut("mcpServers").and_then(Value::as_object_mut) {
        servers.remove(name);
    }
    config
}

#[cfg(test)]
mod tests {
    use super::*;

    // The installed app's entry, under its name `xsocial`; the dev build's is `xsocial-dev`.
    const PROD: &str = "xsocial";
    const DEV: &str = "xsocial-dev";

    fn ours() -> Value {
        json!({ "command": "/Applications/Xsocial.app/Contents/MacOS/xsocial", "args": ["--mcp"] })
    }

    fn dev_build() -> Value {
        json!({ "command": "/repo/desktop/src-tauri/target/debug/xsocial", "args": ["--mcp"] })
    }

    #[test]
    fn adds_the_entry_to_an_empty_config() {
        let config = with_entry(json!({}), PROD, ours()).unwrap();

        assert_eq!(config, json!({ "mcpServers": { "xsocial": ours() } }));
    }

    #[test]
    fn keeps_other_servers_and_settings_in_their_order() {
        let before = json!({
            "globalShortcut": "Alt+Space",
            "mcpServers": { "files": { "command": "npx", "args": ["files"] } },
            "theme": "dark"
        });

        let after = with_entry(before, PROD, ours()).unwrap();

        let keys: Vec<&String> = after.as_object().unwrap().keys().collect();
        assert_eq!(keys, ["globalShortcut", "mcpServers", "theme"]);
        let servers: Vec<&String> = after["mcpServers"].as_object().unwrap().keys().collect();
        assert_eq!(servers, ["files", "xsocial"]);
        assert_eq!(after["mcpServers"]["files"]["command"], "npx");
    }

    #[test]
    fn replaces_an_outdated_entry() {
        let old = json!({ "mcpServers": { "xsocial": { "command": "/old/xsocial", "args": ["--mcp"] } } });

        let config = with_entry(old, PROD, ours()).unwrap();

        assert_eq!(config["mcpServers"]["xsocial"], ours());
    }

    // Adding the dev build leaves the installed app's entry as it was, and removing it takes
    // only its own: Claude keeps both servers, `xsocial` and `xsocial-dev`.
    #[test]
    fn keeps_the_installed_app_beside_the_dev_build() {
        let installed = json!({ "mcpServers": { "xsocial": ours() } });

        let both = with_entry(installed.clone(), DEV, dev_build()).unwrap();

        assert_eq!(
            both,
            json!({ "mcpServers": { "xsocial": ours(), "xsocial-dev": dev_build() } })
        );
        assert_eq!(without_entry(both, DEV), installed);
    }

    #[test]
    fn refuses_a_config_laid_out_otherwise() {
        assert!(with_entry(json!([]), PROD, ours()).is_err());
        assert!(with_entry(json!({ "mcpServers": "none" }), PROD, ours()).is_err());
    }

    #[test]
    fn removes_only_the_entry() {
        let config = json!({ "mcpServers": { "files": {}, "xsocial": ours() }, "theme": "dark" });

        assert_eq!(
            without_entry(config, PROD),
            json!({ "mcpServers": { "files": {} }, "theme": "dark" })
        );
        assert_eq!(without_entry(json!({}), PROD), json!({}));
    }

    #[test]
    fn tells_added_current_and_outdated_apart() {
        let absent = json!({});
        let current = json!({ "mcpServers": { "xsocial": ours() } });
        let outdated =
            json!({ "mcpServers": { "xsocial": { "command": "/old", "args": ["--mcp"] } } });

        let setup = |config: &Value| state(config, PROD, &ours(), true);
        assert_eq!(
            setup(&absent),
            Setup {
                installed: true,
                added: false,
                current: false
            }
        );
        assert_eq!(
            setup(&current),
            Setup {
                installed: true,
                added: true,
                current: true
            }
        );
        assert_eq!(
            setup(&outdated),
            Setup {
                installed: true,
                added: true,
                current: false
            }
        );
    }

    #[test]
    fn starts_this_executable_with_the_bridge_flag() {
        let entry = entry().unwrap();

        assert_eq!(entry["args"], json!(["--mcp"]));
        assert_eq!(
            entry["command"],
            std::env::current_exe().unwrap().to_string_lossy().as_ref()
        );
    }
}
