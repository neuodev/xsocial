//! Claude Code, run by the app as xsocial's agent: it writes the engagement proposals. It runs on
//! the user's own Claude plan, through the `claude` command they installed and signed in to,
//! so the app holds no Anthropic API key.
//!
//! Each question is one run of `claude -p` (print mode: answer once, then exit), shut off from
//! everything but the question itself:
//!
//! - no tools (`--tools ""`) and no MCP servers (`--strict-mcp-config`), so it can only write;
//! - none of the user's settings, hooks or CLAUDE.md files (`--setting-sources ""`, and run from
//!   the system's temporary folder rather than a project);
//! - our own system prompt (`--system-prompt`) in place of Claude Code's coding one;
//! - an answer that must match a JSON Schema (`--json-schema`), which Claude Code checks, so it
//!   arrives as data rather than prose to pick apart.
//!
//! Finding `claude` and reading its answer are pure functions ([`candidates`], [`arguments`],
//! [`read`]), tested without running anything.

use std::ffi::OsStr;
use std::fmt;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::io::AsyncWriteExt;
use tokio::process::Command;

/// How long one answer may take before it is abandoned. A few proposals take well under a
/// minute; this only stops a run that hangs.
const TIMEOUT: Duration = Duration::from_secs(5 * 60);

/// One question for Claude.
pub struct Request<'a> {
    /// Who Claude is and how it works: the prompt's sections (src/prompt.rs).
    pub system: &'a str,
    /// The question itself, with its context.
    pub prompt: &'a str,
    /// The JSON Schema the answer must match.
    pub schema: &'a Value,
}

/// Why Claude did not answer.
#[derive(Debug)]
pub enum Error {
    /// No `claude` command in any of the [`candidates`].
    NotInstalled,
    /// `claude` could not be started or talked to.
    Launch(io::Error),
    /// It took longer than [`TIMEOUT`].
    TimedOut,
    /// Claude Code ran but reported an error, in its own words, e.g. "Not logged in · Please
    /// run /login".
    Failed(String),
    /// It answered something we cannot read: not Claude Code's JSON, or no structured answer.
    Unreadable(String),
}

impl fmt::Display for Error {
    // Shown to the user, so it says what to do about it.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotInstalled => write!(f, "Claude Code is not installed: see Settings"),
            Self::Launch(error) => write!(f, "Claude Code could not start: {error}"),
            Self::TimedOut => write!(f, "Claude Code took too long to answer"),
            Self::Failed(reason) => write!(f, "Claude Code failed: {reason}"),
            Self::Unreadable(reason) => write!(f, "Claude Code's answer was unreadable: {reason}"),
        }
    }
}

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
pub fn candidates(path: Option<&OsStr>, home: Option<&Path>, windows: bool) -> Vec<PathBuf> {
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
    let system = if windows {
        vec![]
    } else {
        vec![
            PathBuf::from("/opt/homebrew/bin").join(name),
            PathBuf::from("/usr/local/bin").join(name),
        ]
    };
    on_path.chain(in_home).chain(system).collect()
}

/// The `claude` command on this computer, or `None` when it is not installed.
pub fn locate() -> Option<PathBuf> {
    let path = std::env::var_os("PATH");
    let home = std::env::home_dir();
    candidates(path.as_deref(), home.as_deref(), cfg!(windows))
        .into_iter()
        .find(|candidate| candidate.is_file())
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

/// Where Claude Code stands on this computer: installed or not, signed in or not.
pub async fn setup() -> Setup {
    let Some(program) = locate() else {
        return Setup {
            version: None,
            signed_in: false,
        };
    };
    let version = run(&program, &["--version"])
        .await
        .map(|text| text.trim().to_string())
        .filter(|text| !text.is_empty());
    let signed_in = run(&program, &["auth", "status", "--json"])
        .await
        .is_some_and(|text| read_signed_in(&text));
    Setup { version, signed_in }
}

// What a quick `claude` command printed, or `None` when it could not run or failed.
async fn run(program: &Path, args: &[&str]) -> Option<String> {
    let output = Command::new(program)
        .args(args)
        .current_dir(std::env::temp_dir())
        .kill_on_drop(true)
        .output()
        .await
        .ok()?;
    let text = String::from_utf8(output.stdout).ok()?;
    output.status.success().then_some(text)
}

/// Whether `claude auth status --json` says it is signed in.
///
/// | output                                          | signed in |
/// | ----------------------------------------------- | --------- |
/// | `{"loggedIn": true, "authMethod": "claude.ai"}` | yes       |
/// | `{"loggedIn": false, "authMethod": "none"}`     | no        |
/// | anything else                                   | no        |
pub fn read_signed_in(stdout: &str) -> bool {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct AuthStatus {
        logged_in: bool,
    }
    serde_json::from_str::<AuthStatus>(stdout).is_ok_and(|status| status.logged_in)
}

/// The command-line arguments for one question; the prompt itself goes in on stdin, which has
/// no length limit (Windows caps a command line at 32,767 characters).
pub fn arguments(request: &Request) -> Vec<String> {
    [
        "--print",
        "--output-format",
        "json",
        "--tools",
        "",
        "--strict-mcp-config",
        "--setting-sources",
        "",
        "--no-session-persistence",
        "--system-prompt",
        request.system,
        "--json-schema",
    ]
    .into_iter()
    .map(str::to_string)
    .chain([request.schema.to_string()])
    .collect()
}

/// What Claude Code prints in `--output-format json`; serde ignores its many other fields
/// (usage, cost, timings).
#[derive(Deserialize)]
struct Outcome {
    is_error: bool,
    /// The answer as text, or, when `is_error`, what went wrong.
    result: Option<String>,
    /// The answer as data, already checked against the schema; absent on an error.
    structured_output: Option<Value>,
}

/// Reads Claude Code's output into the answer the schema asked for.
///
/// | output                                                     | result                    |
/// | ---------------------------------------------------------- | ------------------------- |
/// | `{"is_error": false, "structured_output": {"text": "hi"}}` | `Ok({"text": "hi"})`      |
/// | `{"is_error": true, "result": "Not logged in"}`            | `Err(Failed("Not logged in"))` |
/// | `{"is_error": false, "result": "hi"}` (no structured answer) | `Err(Unreadable)`       |
/// | `Error: unknown option` (not JSON)                         | `Err(Unreadable)`         |
pub fn read(stdout: &[u8]) -> Result<Value, Error> {
    let outcome: Outcome = serde_json::from_slice(stdout).map_err(|error| {
        let text = String::from_utf8_lossy(stdout);
        Error::Unreadable(format!("{error}: {}", text.trim()))
    })?;
    if outcome.is_error {
        let reason = outcome
            .result
            .unwrap_or_else(|| "no reason given".to_string());
        return Err(Error::Failed(reason));
    }
    outcome
        .structured_output
        .ok_or_else(|| Error::Unreadable("it answered in text, not the JSON asked for".to_string()))
}

/// Asks Claude one question and returns its answer, which matches `request.schema`.
pub async fn ask(request: &Request<'_>) -> Result<Value, Error> {
    let program = locate().ok_or(Error::NotInstalled)?;
    let mut child = Command::new(program)
        .args(arguments(request))
        .current_dir(std::env::temp_dir())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        // Abandoning the answer (the timeout below) also stops the process.
        .kill_on_drop(true)
        .spawn()
        .map_err(Error::Launch)?;

    // Claude Code reads the whole prompt before it answers, so writing it all first cannot
    // deadlock on a full output pipe. Dropping stdin closes it: the end of the prompt.
    let mut stdin = child
        .stdin
        .take()
        .ok_or_else(|| Error::Launch(io::Error::other("no stdin to write the prompt to")))?;
    stdin
        .write_all(request.prompt.as_bytes())
        .await
        .map_err(Error::Launch)?;
    drop(stdin);

    let output = tokio::time::timeout(TIMEOUT, child.wait_with_output())
        .await
        .map_err(|_| Error::TimedOut)?
        .map_err(Error::Launch)?;
    // Claude Code reports its own errors as JSON on stdout; stderr only says more when it did
    // not get that far (a crash, a bad option).
    read(&output.stdout).map_err(|error| match error {
        Error::Unreadable(_) if !output.stderr.is_empty() => {
            Error::Failed(String::from_utf8_lossy(&output.stderr).trim().to_string())
        }
        error => error,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn looks_on_the_path_first_then_where_the_installers_put_it() {
        let path = std::env::join_paths(["/usr/bin", "/bin"]).unwrap();

        let found = candidates(Some(&path), Some(Path::new("/Users/jane")), false);

        assert_eq!(
            found,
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

        let found = candidates(None, Some(&home), true);

        let native = home.join(".local").join("bin").join("claude.exe");
        let winget = home
            .join("AppData")
            .join("Local")
            .join("Microsoft")
            .join("WinGet")
            .join("Links")
            .join("claude.exe");
        assert_eq!(found, [native, winget]);
    }

    #[test]
    fn looks_only_in_system_folders_without_a_path_or_home() {
        assert_eq!(
            candidates(None, None, false),
            ["/opt/homebrew/bin/claude", "/usr/local/bin/claude"].map(PathBuf::from)
        );
        assert!(candidates(None, None, true).is_empty());
    }

    #[test]
    fn asks_for_a_structured_answer_with_no_tools_and_no_settings() {
        let schema = json!({ "type": "object" });
        let request = Request {
            system: "You write comments.",
            prompt: "unused here",
            schema: &schema,
        };

        assert_eq!(
            arguments(&request),
            [
                "--print",
                "--output-format",
                "json",
                "--tools",
                "",
                "--strict-mcp-config",
                "--setting-sources",
                "",
                "--no-session-persistence",
                "--system-prompt",
                "You write comments.",
                "--json-schema",
                r#"{"type":"object"}"#,
            ]
        );
    }

    #[test]
    fn reads_whether_it_is_signed_in() {
        // Trimmed from a real `claude auth status --json`.
        assert!(read_signed_in(
            r#"{"loggedIn": true, "authMethod": "claude.ai", "subscriptionType": "max"}"#
        ));
        assert!(!read_signed_in(
            r#"{"loggedIn": false, "authMethod": "none"}"#
        ));
        assert!(!read_signed_in("error: unknown command 'auth'"));
    }

    #[test]
    fn reads_the_structured_answer() {
        // Trimmed from a real run of Claude Code 2.1.285.
        let stdout = br#"{"type":"result","subtype":"success","is_error":false,
            "result":"{\"text\":\"hi\"}","session_id":"600b19f8","total_cost_usd":0.003,
            "structured_output":{"text":"hi"}}"#;

        assert_eq!(read(stdout).unwrap(), json!({ "text": "hi" }));
    }

    #[test]
    fn reports_claude_codes_own_error() {
        let stdout = br#"{"is_error":true,"result":"Not logged in \u00b7 Please run /login"}"#;

        let error = read(stdout).unwrap_err();

        assert_eq!(
            error.to_string(),
            "Claude Code failed: Not logged in · Please run /login"
        );
    }

    #[test]
    fn refuses_an_answer_in_text_or_not_json() {
        let text = br#"{"is_error":false,"result":"hi"}"#;
        assert!(matches!(read(text), Err(Error::Unreadable(_))));

        let garbage = b"error: unknown option '--json-schema'";
        assert!(matches!(read(garbage), Err(Error::Unreadable(_))));
    }

    // Runs the real `claude`, on the plan of whoever runs it, so it is left out of `cargo test`.
    // Run it after upgrading Claude Code: `cargo test agent -- --ignored`.
    #[tokio::test]
    #[ignore = "runs the installed Claude Code"]
    async fn asks_the_installed_claude_code() {
        let schema = json!({
            "type": "object",
            "properties": { "word": { "type": "string" } },
            "required": ["word"],
            "additionalProperties": false,
        });
        let request = Request {
            system: "You answer with one word.",
            prompt: "Name a colour.",
            schema: &schema,
        };

        let answer = ask(&request).await.unwrap();

        assert!(answer["word"].is_string(), "{answer}");
    }
}
