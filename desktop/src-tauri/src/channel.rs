//! Which copy of Xsocial this is, so the installed app and the one being developed can run on the
//! same machine without touching each other. Every name another program or the operating system
//! knows the app by comes from here:
//!
//! | what                                   | prod                               | dev                                     |
//! | -------------------------------------- | ---------------------------------- | --------------------------------------- |
//! | name (window, tray, login item)        | Xsocial                            | Xsocial Dev                             |
//! | identifier (data folder, socket, pipe) | net.neuodev.xsocial                | net.neuodev.xsocial.dev                 |
//! | Chrome native host                     | net.neuodev.xsocial                | net.neuodev.xsocial.dev                 |
//! | extension allowed to start it          | eiacjjbonifgbhcgljdmgoigkidjgnmc   | ppeanbfnemnagaifoodbpaolgkpgmbcn        |
//! | entry in Claude Desktop's config       | xsocial                            | xsocial-dev                             |
//! | extension download folder              | ~/Downloads/Xsocial Extension      | ~/Downloads/Xsocial Dev Extension       |
//! | starts at login                        | when the setting is on             | never                                   |
//! | started by Claude or the extension     | yes, hidden in the menu bar        | never: start it with `pnpm dev`         |
//! | extension it works with                | the copy it bundles                | the repo's extension/dist-dev, live     |
//! | updates itself to each GitHub release  | yes                                | never                                   |
//! | the API it talks to                    | https://api.xsocial.ahmedghait.com | http://127.0.0.1:8787 (`pnpm api dev`)  |
//! | where its session token is kept        | Keychain / Credential Manager      | a file only the user reads, in its data folder |
//! | offers a mocked Publora in Settings    | no                                 | yes (the local API allows it)           |
//!
//! The build decides: a debug build (`pnpm dev`, which runs `tauri dev`) is dev, a
//! release build (`pnpm desktop bundle`) is prod. Tauri's own copy of the name and identifier
//! comes from tauri.conf.json, which `pnpm dev` patches with tauri.dev.conf.json; the
//! tests below keep the two files and this table in step, and the app refuses to start when
//! they disagree (lib.rs), as with a debug build started without the dev config.
//!
//! The extension's half of the table is extension/src/channel.ts.

/// One copy of the app.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Channel {
    /// The installed app, built for release.
    Prod,
    /// The app under development, a debug build.
    Dev,
}

/// Where a copy keeps its session with the API (vault.rs).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionStore {
    /// The operating system's credential store: macOS Keychain, Windows Credential Manager.
    Keychain,
    /// A file in the copy's data folder, readable and writable by the user alone.
    File,
}

/// The channel of this build.
pub const CURRENT: Channel = if cfg!(debug_assertions) {
    Channel::Dev
} else {
    Channel::Prod
};

impl Channel {
    /// The name people see: the window's title, the tray's menu, the login item.
    pub const fn name(self) -> &'static str {
        match self {
            Channel::Prod => "Xsocial",
            Channel::Dev => "Xsocial Dev",
        }
    }

    /// The bundle identifier (`identifier` in tauri.conf.json). It names the data folder, the
    /// private channel to the MCP server (ipc.rs) and the Chrome native messaging host
    /// (chrome.rs), which the extension of the same channel connects to.
    pub const fn identifier(self) -> &'static str {
        match self {
            Channel::Prod => "net.neuodev.xsocial",
            Channel::Dev => "net.neuodev.xsocial.dev",
        }
    }

    /// The ID of the Chrome extension of the same channel, the only one allowed to start the
    /// native messaging host. Fixed by the `key` in extension/src/channel.ts.
    pub const fn extension_id(self) -> &'static str {
        match self {
            Channel::Prod => "eiacjjbonifgbhcgljdmgoigkidjgnmc",
            Channel::Dev => "ppeanbfnemnagaifoodbpaolgkpgmbcn",
        }
    }

    /// The server's name in Claude Desktop's config, which Claude shows: two names, so Claude
    /// can have both copies at once.
    pub const fn claude_server(self) -> &'static str {
        match self {
            Channel::Prod => "xsocial",
            Channel::Dev => "xsocial-dev",
        }
    }

    /// Whether this copy may start when the user logs in. Never the dev build: it runs from
    /// target/debug and changes with every rebuild, so logging in would start a stale
    /// development copy beside the installed app.
    pub const fn starts_at_login(self) -> bool {
        match self {
            Channel::Prod => true,
            Channel::Dev => false,
        }
    }

    /// Whether Claude's bridge or the Chrome extension's host starts this copy when it is not
    /// running (bridge.rs). Never the dev build: its window loads from the Vite server that
    /// `pnpm dev` runs, so a copy started without it shows a blank window, and, holding the
    /// single-instance lock, makes the next `pnpm dev` hand over to it and stop.
    pub const fn starts_on_demand(self) -> bool {
        match self {
            Channel::Prod => true,
            Channel::Dev => false,
        }
    }

    /// Whether this copy updates itself to each GitHub release (updates.rs). Never the dev
    /// build: it is rebuilt from the code, and installing a release over it would replace the
    /// copy being developed with the installed one.
    pub const fn updates_itself(self) -> bool {
        match self {
            Channel::Prod => true,
            Channel::Dev => false,
        }
    }

    /// Where this copy's API is (api/, cloud.rs): the dev build talks to the one `pnpm api dev`
    /// serves on this machine (`pnpm dev` starts it too), with its own local D1, so
    /// developing never touches real accounts; the installed app to the deployed one.
    pub const fn api_url(self) -> &'static str {
        match self {
            Channel::Prod => "https://api.xsocial.ahmedghait.com",
            Channel::Dev => "http://127.0.0.1:8787",
        }
    }

    /// Where this copy keeps its session (vault.rs). The installed app keeps it in the operating
    /// system's credential store. The dev build keeps it in a file in its data folder that only
    /// the user can read: its binary is signed anew by every rebuild, and macOS lets into a
    /// Keychain item only the exact binary the user allowed, so the Keychain asked again after
    /// each one.
    pub const fn session_store(self) -> SessionStore {
        match self {
            Channel::Prod => SessionStore::Keychain,
            Channel::Dev => SessionStore::File,
        }
    }

    /// Whether this copy offers the mocked Publora (api/src/mock.rs) in Settings. Only the dev
    /// build: its API is the local one, which allows it; the deployed one would refuse it.
    pub const fn offers_mocks(self) -> bool {
        match self {
            Channel::Prod => false,
            Channel::Dev => true,
        }
    }

    /// The service the session token is kept under in the operating system's credential store
    /// (vault.rs): the identifier, so each copy signs in on its own.
    pub const fn vault_service(self) -> &'static str {
        self.identifier()
    }

    /// The folder in Downloads the bundled extension is copied to (extension.rs).
    pub const fn extension_folder(self) -> &'static str {
        match self {
            Channel::Prod => "Xsocial Extension",
            Channel::Dev => "Xsocial Dev Extension",
        }
    }

    /// Where this copy reads the extension it works with from (extension.rs), when not the copy
    /// bundled inside it. The dev build reads the repo's `extension/dist-dev`, which
    /// `pnpm dev` keeps rebuilding (it runs `pnpm extension dev` too) and
    /// Chrome loads unpacked, so a rebuilt extension and the app agree on its version at once,
    /// with no copy to download. The installed app reads the copy it bundles.
    pub const fn extension_source(self) -> Option<&'static str> {
        match self {
            Channel::Prod => None,
            Channel::Dev => Some(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../../extension/dist-dev"
            )),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // tauri.conf.json is the prod app's config; tauri.dev.conf.json the changes `tauri dev`
    // applies on top of it for the dev app.
    fn config(file: &str) -> serde_json::Value {
        let text = std::fs::read_to_string(format!("{}/{file}", env!("CARGO_MANIFEST_DIR")));
        serde_json::from_str(&text.unwrap()).unwrap()
    }

    #[test]
    fn matches_the_tauri_configs() {
        let configs = [
            (Channel::Prod, config("tauri.conf.json")),
            (Channel::Dev, config("tauri.dev.conf.json")),
        ];
        for (channel, config) in configs {
            assert_eq!(config["identifier"], channel.identifier());
            assert_eq!(config["productName"], channel.name());
        }
    }

    #[test]
    fn gives_each_copy_its_own_names() {
        let (prod, dev) = (Channel::Prod, Channel::Dev);
        assert_ne!(prod.name(), dev.name());
        assert_ne!(prod.identifier(), dev.identifier());
        assert_ne!(prod.extension_id(), dev.extension_id());
        assert_ne!(prod.claude_server(), dev.claude_server());
        assert_ne!(prod.extension_folder(), dev.extension_folder());
        assert_ne!(prod.api_url(), dev.api_url());
        assert_ne!(prod.vault_service(), dev.vault_service());
    }

    // The dev build only ever talks to an API on this machine, so developing can't touch real
    // accounts; the installed app only over TLS.
    #[test]
    fn talks_to_a_local_api_in_dev_and_over_https_in_prod() {
        assert!(Channel::Dev.api_url().starts_with("http://127.0.0.1:"));
        assert!(Channel::Prod.api_url().starts_with("https://"));
    }

    // Only the installed app is started by Claude or the extension; the dev build needs the
    // Vite server `pnpm dev` runs.
    #[test]
    fn starts_only_the_installed_copy_on_demand() {
        assert!(Channel::Prod.starts_on_demand());
        assert!(!Channel::Dev.starts_on_demand());
    }

    // The dev build reads the repo's built dev extension, which every cargo command needs built
    // first (AGENTS.md); the installed app, the copy it bundles.
    #[test]
    fn reads_the_dev_extension_from_the_repo() {
        let source = Channel::Dev.extension_source().unwrap();
        let manifest = std::path::Path::new(source).join("manifest.json");
        let text = std::fs::read_to_string(manifest).unwrap();
        let manifest: serde_json::Value = serde_json::from_str(&text).unwrap();

        assert_eq!(manifest["name"], "Xsocial Dev");
        assert_eq!(Channel::Prod.extension_source(), None);
    }

    #[test]
    fn is_dev_in_a_debug_build() {
        // `cargo test` builds with debug assertions, like `tauri dev`.
        assert_eq!(CURRENT, Channel::Dev);
    }
}
