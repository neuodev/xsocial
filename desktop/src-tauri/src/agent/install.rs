//! Claude Code on this computer: where its `claude` command is, the one way it is started, its
//! version and whether it is signed in, for Settings to guide the user through what is missing.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use tokio::process::Command;

/// Where `claude` may be, in the order to look: each folder on the `PATH`, then where its
/// installers put it. The app is started from the Dock or the Start menu, not a terminal, so on
/// macOS its `PATH` is usually just the system's (`/usr/bin:/bin:…`) and misses the install
/// folders; they are listed explicitly for that reason.
///
/// | platform | after the `PATH`                                                    |
/// | -------- | ------------------------------------------------------------------- |
/// | macOS    | `~/.local/bin/claude` (the native installer), `~/.claude/local/claude` (older installs), `/opt/homebrew/bin/claude` (Homebrew on Apple silicon), `/usr/local/bin/claude` (Homebrew on Intel, npm) |
/// | Windows  | `%USERPROFILE%\.local\bin\claude.exe` (the native installer), `%LOCALAPPDATA%\Microsoft\WinGet\Links\claude.exe` (WinGet) |
///
/// npm's Windows install is a `claude.cmd` script, which cannot be started directly, so it is
/// not looked for: the native installer is the one Settings recommends.
pub fn claude_paths_to_try(
    path: Option<&OsStr>,
    home: Option<&Path>,
    windows: bool,
) -> Vec<PathBuf> {
    let name = if windows { "claude.exe" } else { "claude" };
    let on_path = path
        .map(|path| std::env::split_paths(path).collect::<Vec<_>>())
        .unwrap_or_default()
        .into_iter()
        .map(|folder| folder.join(name));
    let in_home = home
        .map(|home| {
            if windows {
                vec![
                    home.join(".local").join("bin").join(name),
                    home.join("AppData")
                        .join("Local")
                        .join("Microsoft")
                        .join("WinGet")
                        .join("Links")
                        .join(name),
                ]
            } else {
                vec![
                    home.join(".local/bin").join(name),
                    home.join(".claude/local").join(name),
                ]
            }
        })
        .unwrap_or_default();
    let in_system = if windows {
        vec![]
    } else {
        vec![
            PathBuf::from("/opt/homebrew/bin").join(name),
            PathBuf::from("/usr/local/bin").join(name),
        ]
    };
    on_path.chain(in_home).chain(in_system).collect()
}

/// The `claude` command on this computer, or `None` when it is not installed.
pub fn find_claude() -> Option<PathBuf> {
    let path = std::env::var_os("PATH");
    let home = std::env::home_dir();
    claude_paths_to_try(path.as_deref(), home.as_deref(), cfg!(windows))
        .into_iter()
        .find(|path_to_try| path_to_try.is_file())
}

/// Whether Claude Code is ready to write proposals, for Settings to guide the user through
/// what is missing.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Setup {
    /// The installed version, "2.1.285 (Claude Code)"; `None` when it is not installed.
    pub version: Option<String>,
    /// Signed in to a Claude account; false when it is not installed.
    pub signed_in: bool,
}

/// Checks where Claude Code stands on this computer: installed or not, signed in or not.
pub async fn check_setup() -> Setup {
    let Some(program) = find_claude() else {
        return Setup {
            version: None,
            signed_in: false,
        };
    };
    let version = claude_output(&program, &["--version"])
        .await
        .map(|text| text.trim().to_string())
        .filter(|text| !text.is_empty());
    let signed_in = claude_output(&program, &["auth", "status", "--json"])
        .await
        .is_some_and(|text| says_signed_in(&text));
    Setup { version, signed_in }
}

/// A command that runs `claude`, the one way it is started. On Windows, a console program
/// started by a windowed app (ours: `windows_subsystem = "windows"` in main.rs) gets a console
/// window of its own, flashing up titled "claude" for every run; CREATE_NO_WINDOW starts it
/// without one, its output still piped to us. macOS and Linux open no window, so they need
/// nothing.
pub(super) fn claude_command(program: &Path) -> Command {
    // Changed only on Windows, so elsewhere its `mut` goes unused.
    #[cfg_attr(not(windows), allow(unused_mut))]
    let mut command = Command::new(program);
    #[cfg(windows)]
    {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
}

/// What a quick `claude` command printed (`claude --version`), or `None` when it could not run
/// or failed.
async fn claude_output(program: &Path, args: &[&str]) -> Option<String> {
    let output = claude_command(program)
        .args(args)
        .current_dir(std::env::temp_dir())
        .kill_on_drop(true)
        .output()
        .await
        .ok()?;
    let text = String::from_utf8(output.stdout).ok()?;
    output.status.success().then_some(text)
}

/// Whether `claude auth status --json` printed that it is signed in.
///
/// | output                                          | signed in |
/// | ----------------------------------------------- | --------- |
/// | `{"loggedIn": true, "authMethod": "claude.ai"}` | yes       |
/// | `{"loggedIn": false, "authMethod": "none"}`     | no        |
/// | anything else                                   | no        |
pub fn says_signed_in(stdout: &str) -> bool {
    /// The one field of the status read here.
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct AuthStatus {
        logged_in: bool,
    }
    serde_json::from_str::<AuthStatus>(stdout).is_ok_and(|status| status.logged_in)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn looks_on_the_path_first_then_where_the_installers_put_it() {
        let path = std::env::join_paths(["/usr/bin", "/bin"]).unwrap();

        let paths = claude_paths_to_try(Some(&path), Some(Path::new("/Users/jane")), false);

        assert_eq!(
            paths,
            [
                "/usr/bin/claude",
                "/bin/claude",
                "/Users/jane/.local/bin/claude",
                "/Users/jane/.claude/local/claude",
                "/opt/homebrew/bin/claude",
                "/usr/local/bin/claude",
            ]
            .map(PathBuf::from)
        );
    }

    #[test]
    fn looks_where_the_windows_installers_put_it() {
        let home = PathBuf::from("C:/Users/jane");

        let paths = claude_paths_to_try(None, Some(&home), true);

        let native = home.join(".local").join("bin").join("claude.exe");
        let winget = home
            .join("AppData")
            .join("Local")
            .join("Microsoft")
            .join("WinGet")
            .join("Links")
            .join("claude.exe");
        assert_eq!(paths, [native, winget]);
    }

    #[test]
    fn looks_only_in_system_folders_without_a_path_or_home() {
        assert_eq!(
            claude_paths_to_try(None, None, false),
            ["/opt/homebrew/bin/claude", "/usr/local/bin/claude"].map(PathBuf::from)
        );
        assert!(claude_paths_to_try(None, None, true).is_empty());
    }

    #[test]
    fn reads_whether_it_is_signed_in() {
        // Trimmed from a real `claude auth status --json`.
        assert!(says_signed_in(
            r#"{"loggedIn": true, "authMethod": "claude.ai", "subscriptionType": "max"}"#
        ));
        assert!(!says_signed_in(
            r#"{"loggedIn": false, "authMethod": "none"}"#
        ));
        assert!(!says_signed_in("error: unknown command 'auth'"));
    }
}
