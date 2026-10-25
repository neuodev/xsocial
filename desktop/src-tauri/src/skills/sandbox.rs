//! Where the agent runs a skill's scripts: Claude Code's own sandbox around its Bash tool, Seatbelt
//! on macOS, bubblewrap on Linux, set for each chat reply with `--settings` (src/agent.rs). Its
//! commands run without asking, and nowhere but there:
//!
//! - they write only to the chat's scratch folder, `<app data>/scratch/<chat id>`;
//! - they read the app's folders (knowledge, skills), the user's own and the toolchains under
//!   their home (Python's and Node's packages), and nothing else of it;
//! - they reach no network at all;
//! - a command that can't run sandboxed is refused, and Claude Code stops if the sandbox can't
//!   start, rather than run anything bare.
//!
//! Windows has no such sandbox in Claude Code, and Linux needs bubblewrap and socat: where it
//! can't run ([`available`]), the agent gets no Bash, and only reads the scripts. The proposals'
//! writer never runs them, as no one watches it.
//!
//! What the settings are ([`settings`]) and where the sandbox runs ([`supported`]) are pure.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};

/// The scratch folders' folder in the app's data folder: `<app data>/scratch`, one per chat in it.
pub const FOLDER: &str = "scratch";

/// What a script may read under the user's home besides the app's folders and the user's own:
/// where Python's, Node's and Rust's tools and the packages they installed live, which a script
/// needs to start (`import pypdf`), and nothing personal.
const TOOLCHAINS: [&str; 12] = [
    "~/.local",
    "~/Library/Python",
    "~/.pyenv",
    "~/.cache/uv",
    "~/.nvm",
    "~/.npm",
    "~/.volta",
    "~/.bun",
    "~/.deno",
    "~/.cargo",
    "~/.rustup",
    "~/.asdf",
];

/// Where a chat's commands may go: where they write, and what they read without writing.
pub struct Fence<'a> {
    /// The chat's scratch folder, the one place they write.
    pub scratch: &'a Path,
    /// The app's knowledge folder, the skills' folder and the user's own folders.
    pub readable: &'a [PathBuf],
}

/// Claude Code's settings for a sandboxed Bash fenced by `fence`, as `--settings` takes them. For
/// a scratch folder `/s` and readable `/k`:
///
/// ```json
/// { "sandbox": {
///     "enabled": true, "autoAllowBashIfSandboxed": true,
///     "allowUnsandboxedCommands": false, "failIfUnavailable": true,
///     "network": { "allowedDomains": [], "strictAllowlist": true },
///     "filesystem": { "allowWrite": ["/s"], "denyWrite": ["/k"], "denyRead": ["~/"],
///                     "allowRead": ["/k", "/s", "~/.local", …] } } }
/// ```
///
/// The working folder and every `--add-dir` folder are writable by default, so each readable one
/// is denied writing; the home is denied reading, and its narrower allowed folders win over it.
pub fn settings(fence: &Fence) -> Value {
    let shown = |path: &Path| path.display().to_string();
    let readable: Vec<String> = fence.readable.iter().map(|path| shown(path)).collect();
    let allow_read: Vec<String> = readable
        .iter()
        .cloned()
        .chain(std::iter::once(shown(fence.scratch)))
        .chain(TOOLCHAINS.iter().map(|path| path.to_string()))
        .collect();
    json!({
        "sandbox": {
            "enabled": true,
            "autoAllowBashIfSandboxed": true,
            "allowUnsandboxedCommands": false,
            "failIfUnavailable": true,
            "network": { "allowedDomains": [], "strictAllowlist": true },
            "filesystem": {
                "allowWrite": [shown(fence.scratch)],
                "denyWrite": readable,
                "denyRead": ["~/"],
                "allowRead": allow_read,
            },
        },
    })
}

/// Whether Claude Code's sandbox runs on `os` (Rust's `std::env::consts::OS`), with the programs
/// `on_path` finds.
///
/// | os        | needs                 |
/// | --------- | --------------------- |
/// | `macos`   | nothing: Seatbelt is the system's |
/// | `linux`   | `bwrap` and `socat`   |
/// | `windows` | never: it has none    |
pub fn supported(os: &str, on_path: impl Fn(&str) -> bool) -> bool {
    match os {
        "macos" => true,
        "linux" => on_path("bwrap") && on_path("socat"),
        _ => false,
    }
}

/// Whether the sandbox runs on this computer, so the agent may run scripts in it.
pub fn available() -> bool {
    let path = std::env::var_os("PATH");
    let on_path = |program: &str| {
        path.as_deref()
            .map(std::env::split_paths)
            .into_iter()
            .flatten()
            .any(|folder| folder.join(program).is_file())
    };
    supported(std::env::consts::OS, on_path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_only_to_the_scratch_folder_reads_the_fenced_ones_and_reaches_nothing() {
        let readable = [
            PathBuf::from("/app/knowledge"),
            PathBuf::from("/app/skills"),
        ];
        let fence = Fence {
            scratch: Path::new("/app/scratch/c1"),
            readable: &readable,
        };

        let settings = settings(&fence);
        let sandbox = &settings["sandbox"];

        assert_eq!(sandbox["enabled"], true);
        assert_eq!(sandbox["allowUnsandboxedCommands"], false);
        assert_eq!(sandbox["failIfUnavailable"], true);
        assert_eq!(sandbox["network"]["allowedDomains"], json!([]));
        assert_eq!(sandbox["network"]["strictAllowlist"], true);
        let files = &sandbox["filesystem"];
        assert_eq!(files["allowWrite"], json!(["/app/scratch/c1"]));
        assert_eq!(files["denyWrite"], json!(["/app/knowledge", "/app/skills"]));
        assert_eq!(files["denyRead"], json!(["~/"]));
        let allowed = files["allowRead"].as_array().unwrap();
        assert_eq!(
            allowed[..3],
            [
                json!("/app/knowledge"),
                json!("/app/skills"),
                json!("/app/scratch/c1")
            ]
        );
        assert!(allowed.contains(&json!("~/Library/Python")));
    }

    #[test]
    fn runs_on_macos_on_linux_with_bubblewrap_and_never_on_windows() {
        let all = |_: &str| true;
        let none = |_: &str| false;

        assert!(supported("macos", none));
        assert!(supported("linux", all));
        assert!(
            !supported("linux", |program| program == "bwrap"),
            "socat too"
        );
        assert!(!supported("windows", all));
    }
}
