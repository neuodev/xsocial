//! Claude Code, run by the app as xsocial's agent: it writes the engagement proposals. It runs on
//! the user's own Claude plan, through the `claude` command they installed and signed in to,
//! so the app holds no Anthropic API key.
//!
//! Each question is one run of `claude -p` (print mode: answer once, then exit), shut off from
//! everything but the question itself and what the user gave it to know them by:
//!
//! - no tools but the three that read (`--tools "Read,Grep,Glob"`), and those only when there
//!   is material about the user to read; no MCP servers (`--strict-mcp-config`). Claude Code
//!   lets them read only the folder it runs in and the folders added with `--add-dir`, and
//!   print mode refuses anything else rather than ask, so they reach nothing but the material;
//! - none of the user's settings, hooks or CLAUDE.md files (`--setting-sources ""`, and run from
//!   the app's knowledge folder rather than a project);
//! - our own system prompt in place of Claude Code's coding one, read from a file
//!   (`--system-prompt-file`, [`PromptFile`]), as it can outgrow Windows' command line;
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
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, Command};

use crate::images::Picture;
use crate::models::messages::Compacted;
use crate::models::settings::Engine;

/// How long one answer may take before it is abandoned. A few proposals take well under a
/// minute; this only stops a run that hangs.
const TIMEOUT: Duration = Duration::from_secs(5 * 60);

/// What Claude may read while it answers: the material about the user (src/knowledge.rs).
pub struct Reading<'a> {
    /// The folder Claude runs in, which it may read: the app's knowledge folder. Always the
    /// same, since Claude Code keeps a chat's session under the folder it started in.
    pub workspace: &'a Path,
    /// The user's own folders, which it may read too.
    pub folders: &'a [PathBuf],
    /// Whether it gets the tools that read; false when there is nothing to read, which saves
    /// it looking.
    pub tools: bool,
}

/// The tools that read files, and nothing else: no Bash, no Write, no Edit, no web.
const READ_TOOLS: &str = "Read,Grep,Glob";

/// Those, and Bash, to run a skill's scripts: only ever with its sandbox (src/skills/sandbox.rs).
const READ_AND_RUN_TOOLS: &str = "Read,Grep,Glob,Bash";

impl Reading<'_> {
    /// The tools Claude gets: the three that read, or none. E.g. `["Read", "Grep", "Glob"]`.
    pub fn tool_names(&self) -> Vec<&'static str> {
        if !self.tools {
            return Vec::new();
        }
        READ_TOOLS.split(',').collect()
    }

    // The arguments that give Claude these tools and folders, and Bash too when it `runs`
    // (sandboxed: `turn_arguments`), whether or not there is anything else to read.
    //
    // | tools | runs | --tools              |
    // | ----- | ---- | -------------------- |
    // | no    | no   | ""                   |
    // | yes   | no   | "Read,Grep,Glob"     |
    // | any   | yes  | "Read,Grep,Glob,Bash"|
    fn arguments(&self, runs: bool) -> Vec<String> {
        let tools = match (self.tools, runs) {
            (_, true) => READ_AND_RUN_TOOLS,
            (true, false) => READ_TOOLS,
            (false, false) => "",
        };
        let folders = self
            .folders
            .iter()
            .flat_map(|folder| ["--add-dir".to_string(), folder.display().to_string()]);
        ["--tools".to_string(), tools.to_string()]
            .into_iter()
            .chain(folders)
            .collect()
    }
}

/// The arguments that pick the model and how hard it thinks (Settings), e.g.
/// `["--model", "claude-sonnet-5-5", "--effort", "high"]`.
fn engine_arguments(engine: Engine) -> [String; 4] {
    [
        "--model",
        engine.model.as_str(),
        "--effort",
        engine.effort.as_str(),
    ]
    .map(str::to_string)
}

/// One question for Claude.
pub struct Request<'a> {
    /// The model it answers with and how hard it thinks.
    pub engine: Engine,
    /// Who Claude is and how it works: the prompt's sections (src/prompt.rs).
    pub system: &'a str,
    /// The question itself, with its context.
    pub prompt: &'a str,
    /// Images Claude sees with the question, after its text: the post's (src/images.rs).
    pub images: &'a [Picture],
    /// The JSON Schema the answer must match.
    pub schema: &'a Value,
    pub reading: Reading<'a>,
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
    // Shown to the user, so it says what to do about it, and calls Claude Code what the window
    // calls it: Xsocial's AI engine.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotInstalled => write!(f, "The AI engine is not installed: see Settings"),
            Self::Launch(error) => write!(f, "The AI engine could not start: {error}"),
            Self::TimedOut => write!(f, "The AI engine took too long to answer"),
            Self::Failed(reason) => write!(f, "The AI engine failed: {reason}"),
            Self::Unreadable(reason) => {
                write!(f, "The AI engine's answer was unreadable: {reason}")
            }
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

// A command that runs `claude`, the one way it is started. On Windows, a console program started
// by a windowed app (ours: `windows_subsystem = "windows"` in main.rs) gets a console window of
// its own, flashing up titled "claude" for every run; CREATE_NO_WINDOW starts it without one,
// its output still piped to us. macOS and Linux open no window, so they need nothing.
fn command(program: &Path) -> Command {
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

// What a quick `claude` command printed, or `None` when it could not run or failed.
async fn run(program: &Path, args: &[&str]) -> Option<String> {
    let output = command(program)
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

/// The command-line arguments for one question. Windows caps a command line at 32,767
/// characters, so what grows with the user's settings stays off it: the system prompt is read
/// from `system`, its file ([`PromptFile`]), and the question goes in on stdin, which has no
/// length limit, as one JSON message ([`input`]), so it can carry images. Only the schema stays
/// inline, as `--json-schema` takes no file.
pub fn arguments(request: &Request, system: &str) -> Vec<String> {
    // A question never runs anything: no Bash, whatever its skills hold.
    let reading = request.reading.arguments(false);
    let rest = [
        "--strict-mcp-config",
        "--setting-sources",
        "",
        "--no-session-persistence",
        "--system-prompt-file",
        system,
        "--json-schema",
    ]
    .map(str::to_string);
    // Streamed, one JSON message per line, so every message and tool call is kept ([`ask`]),
    // not only the answer; print mode streams only with `--verbose`. The question goes in the
    // same way, as a message rather than plain text.
    [
        "--print",
        "--input-format",
        "stream-json",
        "--output-format",
        "stream-json",
        "--verbose",
    ]
    .map(str::to_string)
    .into_iter()
    .chain(engine_arguments(request.engine))
    .chain(reading)
    .chain(rest)
    .chain([request.schema.to_string()])
    .collect()
}

/// A question as Claude Code reads it on stdin with `--input-format stream-json`: one user
/// message, its text then each image, as the Anthropic API takes them, ending the line.
///
/// ```json
/// {"type":"user","message":{"role":"user","content":[
///   {"type":"text","text":"# The lead …"},
///   {"type":"image","source":{"type":"base64","media_type":"image/jpeg","data":"/9j/4AAQ…"}}]}}
/// ```
pub fn input(prompt: &str, images: &[Picture]) -> String {
    let text = json!({ "type": "text", "text": prompt });
    let images = images.iter().map(|picture| {
        json!({
            "type": "image",
            "source": { "type": "base64", "media_type": picture.media_type, "data": picture.data },
        })
    });
    let content: Vec<Value> = std::iter::once(text).chain(images).collect();
    let message = json!({ "type": "user", "message": { "role": "user", "content": content } });
    format!("{message}\n")
}

/// The last message Claude Code streams, `{"type": "result", …}`; serde ignores its many other
/// fields (usage, cost, timings).
#[derive(Deserialize)]
struct Outcome {
    is_error: bool,
    /// The answer as text, or, when `is_error`, what went wrong.
    result: Option<String>,
    /// The answer as data, already checked against the schema; absent on an error.
    structured_output: Option<Value>,
}

/// One line Claude Code streamed, as kept: its JSON message, or, for a line that is not JSON (a
/// stray warning), the line as a string, so nothing it said is lost.
///
/// | line                                 | kept as                                  |
/// | ------------------------------------ | ---------------------------------------- |
/// | `{"type":"system","subtype":"init"}` | `{"type": "system", "subtype": "init"}`  |
/// | `Warning: low disk space`            | `"Warning: low disk space"`              |
pub fn message(line: &str) -> Value {
    serde_json::from_str(line).unwrap_or_else(|_| Value::String(line.to_string()))
}

/// Reads the streamed messages into the answer the schema asked for, from the last `result`
/// message, which ends every run Claude Code finishes.
///
/// | last `result` message                                        | answer                         |
/// | ------------------------------------------------------------ | ------------------------------ |
/// | `{"is_error": false, "structured_output": {"text": "hi"}}`   | `Ok({"text": "hi"})`           |
/// | `{"is_error": true, "result": "Not logged in"}`              | `Err(Failed("Not logged in"))` |
/// | `{"is_error": false, "result": "hi"}` (no structured answer) | `Err(Unreadable)`              |
/// | none: it stopped early, or printed no JSON                   | `Err(Unreadable)`              |
pub fn read(messages: &[Value]) -> Result<Value, Error> {
    let last = messages
        .iter()
        .rfind(|message| message["type"] == "result")
        .ok_or_else(|| Error::Unreadable("it ended without a result".to_string()))?;
    let outcome = Outcome::deserialize(last)
        .map_err(|error| Error::Unreadable(format!("{error}: {last}")))?;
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

/// One question asked: Claude's answer, which matches `request.schema`, or why there is none;
/// and every message it streamed on the way (its setup, its text, each tool it called and what
/// that returned, and the result), kept whatever the outcome, for the user to see what it did.
pub struct Asked {
    pub answer: Result<Value, Error>,
    pub messages: Vec<Value>,
}

/// Asks Claude one question. Each message is kept as it streams ([`converse`]), so a question
/// that times out still has everything Claude did until then.
pub async fn ask(request: &Request<'_>) -> Asked {
    ask_watching(request, |_| {}).await
}

/// Asks Claude one question as [`ask`] does, showing `watch` each message as it streams: the
/// differ counts the patches Claude reads with it, so the window shows how far it is.
pub async fn ask_watching(request: &Request<'_>, watch: impl Fn(&Value)) -> Asked {
    // The system prompt in its file, kept until Claude Code has ended; a file that cannot be
    // written fails the question as one Claude Code could not start.
    let system = match PromptFile::write(request.system).await {
        Ok(system) => system,
        Err(error) => {
            return Asked {
                answer: Err(Error::Launch(error)),
                messages: Vec::new(),
            };
        }
    };
    let mut messages = Vec::new();
    let keep = |line: &str| {
        let streamed = message(line);
        watch(&streamed);
        messages.push(streamed);
    };
    let ended = converse(
        &arguments(request, &system.argument()),
        &input(request.prompt, request.images),
        request.reading.workspace,
        keep,
    )
    .await;
    let answer =
        ended.and_then(|stderr| read(&messages).map_err(|error| with_stderr(error, &stderr)));
    Asked { answer, messages }
}

/// Which Claude Code session a chat message goes to: a new one, under an id the app chose and
/// keeps, or the chat's existing one, which remembers the conversation so far.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Session<'a> {
    Start(&'a str),
    Resume(&'a str),
}

/// One message of a chat with the Xsocial agent, for Claude to answer, using the app's tools.
pub struct Turn<'a> {
    pub session: Session<'a>,
    /// The model the agent answers with and how hard it thinks.
    pub engine: Engine,
    /// Who the agent is and how it works (src/assistant.rs).
    pub system: &'a str,
    /// What the user wrote.
    pub prompt: &'a str,
    /// The images the user sent with it, which Claude sees after the text.
    pub images: &'a [Picture],
    /// The MCP config that gives Claude the app's tools, as JSON: the `xsocial --mcp` bridge
    /// (src/bridge.rs) into this running app.
    pub mcp_config: &'a str,
    pub reading: Reading<'a>,
    /// The sandbox it may run a skill's scripts in, as Claude Code's settings JSON
    /// (src/skills/sandbox.rs); with one, it gets Bash, which runs nowhere else. `None`: no Bash.
    pub sandbox: Option<&'a str>,
}

/// The MCP server's name in [`Turn::mcp_config`]. Allowing it allows every one of its tools,
/// which Claude Code names `mcp__xsocial__<tool>`.
pub const SERVER: &str = "xsocial";

/// The command-line arguments for one chat message. Like a question's ([`arguments`]): only the
/// built-in tools that read the material, none of the user's settings, the system prompt read
/// from `system`, its file ([`PromptFile`]), and the prompt on stdin as one JSON message
/// ([`input`]), so it can carry images. Unlike it: the app's MCP server, every one of its tools
/// allowed without asking, and a session that persists, so the next message continues the
/// conversation; and, with a sandbox, Bash, its commands run in it without asking (`--settings`).
pub fn turn_arguments(turn: &Turn, system: &str) -> Vec<String> {
    let session = match turn.session {
        Session::Start(id) => ["--session-id", id],
        Session::Resume(id) => ["--resume", id],
    };
    // One JSON event per line as it happens (each tool call, then the answer), which print mode
    // only streams with --verbose.
    let streaming = [
        "--print",
        "--input-format",
        "stream-json",
        "--output-format",
        "stream-json",
        "--verbose",
    ];
    let allowed = format!("mcp__{SERVER}");
    let rest = [
        "--strict-mcp-config",
        "--mcp-config",
        turn.mcp_config,
        "--allowedTools",
        &allowed,
        "--setting-sources",
        "",
        "--system-prompt-file",
        system,
    ];
    // The sandbox's settings, which apply though the user's own are left out (they come from
    // the command line, not a settings file).
    let sandbox = turn
        .sandbox
        .into_iter()
        .flat_map(|settings| ["--settings", settings]);
    streaming
        .map(str::to_string)
        .into_iter()
        .chain(engine_arguments(turn.engine))
        .chain(turn.reading.arguments(turn.sandbox.is_some()))
        .chain(
            rest.into_iter()
                .chain(sandbox)
                .chain(session)
                .map(str::to_string),
        )
        .collect()
}

/// Something that happened while the agent answered, as Claude Code streamed it.
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    /// It called a tool: Claude Code's id for the call, the tool's name without its server
    /// prefix ("list_proposals"), and what it gave it.
    ToolStarted {
        call: String,
        name: String,
        input: Value,
    },
    /// The call with that id returned: whether it reported an error, and what it returned, as
    /// text (the tool's JSON, or its error).
    ToolFinished {
        call: String,
        failed: bool,
        output: String,
    },
    /// Its answer.
    Answered(String),
    /// The chat compacted (`/compact`): how many tokens it held before and after.
    Compacted(Compacted),
    /// The summary a compaction left, which the agent goes on from in place of the chat so far.
    Summarized(String),
}

/// What a chat message came to: the agent's answer; or, for `/compact`, the chat compacted, the
/// summary it goes on from and the tokens before and after.
#[derive(Debug, Clone, PartialEq)]
pub enum Reply {
    Answer(String),
    Compacted {
        summary: String,
        compacted: Compacted,
    },
}

/// One line of Claude Code's `stream-json` output, read into what happened. A line can hold
/// several tool calls, or none of interest (its thinking, a rate-limit note), which reads as no
/// event; a line that is not JSON too, rather than failing an answer over a stray line.
///
/// | line                                                                      | events                      |
/// | ------------------------------------------------------------------------- | --------------------------- |
/// | `{"type":"assistant","message":{"content":[{"type":"tool_use","id":"t1","name":"mcp__xsocial__list_leads","input":{}}]}}` | `ToolStarted { t1, list_leads, {} }` |
/// | `{"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"t1","content":"{…}"}]}}` | `ToolFinished { t1, failed: false }` |
/// | `{"type":"result","is_error":false,"result":"3 leads."}`                  | `Answered("3 leads.")`      |
/// | `{"type":"result","is_error":true,"result":"Not logged in"}`              | `Err(Failed("Not logged in"))` |
/// | `{"type":"assistant","message":{"content":[{"type":"thinking"}]}}`, `oops` | none                       |
///
/// `/compact` streams the chat compacted, then its summary, then an empty result:
///
/// | line                                                                      | events                      |
/// | ------------------------------------------------------------------------- | --------------------------- |
/// | `{"type":"system","subtype":"compact_boundary","compact_metadata":{"pre_tokens":26666,"post_tokens":6760}}` | `Compacted { 26666, 6760 }` |
/// | `{"type":"user","isSynthetic":true,"message":{"content":"This session is being continued…"}}` | `Summarized("This session…")` |
/// | `{"type":"result","is_error":false,"result":"","local_command":"compact"}` | none                       |
pub fn read_events(line: &str) -> Result<Vec<Event>, Error> {
    let Ok(event) = serde_json::from_str::<Value>(line) else {
        return Ok(Vec::new());
    };
    match event["type"].as_str() {
        Some("system") if event["subtype"] == "compact_boundary" => {
            Ok(compacted(&event["compact_metadata"])
                .map(Event::Compacted)
                .into_iter()
                .collect())
        }
        // The summary a compaction left: a message Claude Code wrote itself (`isSynthetic`) as
        // the user's, its content one text.
        Some("user") if event["isSynthetic"] == true => Ok(event["message"]["content"]
            .as_str()
            .map(|summary| Event::Summarized(summary.trim().to_string()))
            .into_iter()
            .collect()),
        Some("result") => {
            let text = event["result"]
                .as_str()
                .unwrap_or_default()
                .trim()
                .to_string();
            if event["is_error"].as_bool() == Some(true) {
                // A run that failed before answering leaves `result` out and lists why in
                // `errors`: "No conversation found with session ID: …".
                let errors = event["errors"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_str)
                    .collect::<Vec<_>>()
                    .join("; ");
                let reason = [text, errors]
                    .into_iter()
                    .find(|reason| !reason.is_empty())
                    .unwrap_or_else(|| "no reason given".to_string());
                return Err(Error::Failed(reason));
            }
            // `/compact` answers nothing once it compacted, its events telling what it did; and
            // "Not enough messages to compact." when there was nothing to, an answer as any other.
            if text.is_empty() && event["local_command"] == "compact" {
                return Ok(Vec::new());
            }
            if text.is_empty() {
                return Err(Error::Unreadable("it answered nothing".to_string()));
            }
            Ok(vec![Event::Answered(text)])
        }
        Some("assistant" | "user") => Ok(blocks(&event).filter_map(block_event).collect()),
        _ => Ok(Vec::new()),
    }
}

// A compaction's tokens, from its `compact_metadata`; none where they are missing or past what
// a u32 holds (no context window comes near 4,294,967,295).
//
//   {"pre_tokens": 26666, "post_tokens": 6760} → { before: 26666, after: 6760 }
fn compacted(metadata: &Value) -> Option<Compacted> {
    let tokens = |key: &str| u32::try_from(metadata[key].as_u64()?).ok();
    Some(Compacted {
        before: tokens("pre_tokens")?,
        after: tokens("post_tokens")?,
    })
}

// The content blocks of a streamed message.
fn blocks(event: &Value) -> impl Iterator<Item = &Value> {
    event["message"]["content"].as_array().into_iter().flatten()
}

// A tool call starting (a `tool_use` block) or returning (a `tool_result` block); nothing for
// text or thinking.
fn block_event(block: &Value) -> Option<Event> {
    match block["type"].as_str()? {
        "tool_use" => {
            let name = block["name"].as_str()?;
            Some(Event::ToolStarted {
                call: block["id"].as_str()?.to_string(),
                name: name
                    .strip_prefix(&format!("mcp__{SERVER}__"))
                    .unwrap_or(name)
                    .to_string(),
                input: block["input"].clone(),
            })
        }
        "tool_result" => {
            // Its text, or, for a read Claude Code refused, the app's words for it.
            let text = result_text(&block["content"]);
            Some(Event::ToolFinished {
                call: block["tool_use_id"].as_str()?.to_string(),
                failed: block["is_error"].as_bool() == Some(true),
                output: refused_read(&text).unwrap_or(text),
            })
        }
        _ => None,
    }
}

/// A read Claude Code refused, outside the folders it may read (src/knowledge.rs), said as
/// something the user can act on: Claude Code asks them to grant a permission, which nothing in
/// Xsocial can. `None` for any other text.
///
/// | Claude Code says                                                                       | shown                                        |
/// | -------------------------------------------------------------------------------------- | -------------------------------------------- |
/// | `Claude requested permissions to read from C:\Bio\cv.md, but you haven't granted it yet.` | `Xsocial can't read C:\Bio\cv.md: …`         |
/// | `Claude requested permissions to search /Talks, but you haven't granted it yet.`        | `Xsocial can't read /Talks: …`               |
/// | `{"leads": []}`                                                                        | `None`                                       |
fn refused_read(text: &str) -> Option<String> {
    // What it asked for, between Claude Code's fixed words: "read from C:\Bio\cv.md".
    let asked = text
        .trim()
        .strip_prefix("Claude requested permissions to ")?
        .strip_suffix(", but you haven't granted it yet.")?;

    // The path: after "read from ", or else after the verb ("search /Talks" → "/Talks").
    let path = asked
        .strip_prefix("read from ")
        .or_else(|| asked.split_once(' ').map(|(_, path)| path))
        .unwrap_or(asked);
    Some(format!(
        "Xsocial can't read {path}: it reads only your folders and the files you uploaded. To \
         let it, add its folder under Settings → Your folders, or upload the file there."
    ))
}

// A tool result's content as text: a string, or a list of text blocks joined.
fn result_text(content: &Value) -> String {
    match content {
        Value::String(text) => text.clone(),
        Value::Array(parts) => parts
            .iter()
            .filter_map(|part| part["text"].as_str())
            .collect::<Vec<_>>()
            .join("\n"),
        _ => String::new(),
    }
}

/// Has the agent answer one chat message, and returns its answer, or, for `/compact`, the chat
/// compacted. It may call the app's tools while answering, which change the app as it goes;
/// `on_event` hears of each call as it starts and ends, so the window can show the work as it
/// happens.
pub async fn reply(turn: &Turn<'_>, mut on_event: impl FnMut(Event)) -> Result<Reply, Error> {
    // What the stream held: the answer, a compaction and its summary, or Claude Code's own
    // error, reported once it ends.
    let mut answer = None;
    let mut compaction = None;
    let mut summary = None;
    let mut failed = None;
    let hear = |line: &str| match read_events(line) {
        Ok(events) => events.into_iter().for_each(|event| match event {
            Event::Answered(text) => answer = Some(text),
            Event::Compacted(compacted) => compaction = Some(compacted),
            Event::Summarized(text) => summary = Some(text),
            event => on_event(event),
        }),
        Err(error) => failed = Some(error),
    };
    // The system prompt in its file, kept until Claude Code has ended.
    let system = PromptFile::write(turn.system)
        .await
        .map_err(Error::Launch)?;
    let stderr = converse(
        &turn_arguments(turn, &system.argument()),
        &input(turn.prompt, turn.images),
        turn.reading.workspace,
        hear,
    )
    .await?;
    if let Some(error) = failed {
        return Err(error);
    }
    replied(answer, compaction, summary).ok_or_else(|| {
        with_stderr(
            Error::Unreadable("it ended without answering".to_string()),
            &stderr,
        )
    })
}

// What a turn came to, from what its stream held: its answer, when it gave one; else the chat
// compacted, with the summary it left; else nothing to show (no answer, or a compaction without
// its summary).
//
// | answer | compacted       | summary        | reply                         |
// | ------ | --------------- | -------------- | ----------------------------- |
// | "Hi."  | none            | none           | `Answer("Hi.")`               |
// | none   | 26666 → 6760    | "1. Primary…"  | `Compacted { "1. Primary…" }` |
// | none   | 26666 → 6760    | none           | none                          |
fn replied(
    answer: Option<String>,
    compaction: Option<Compacted>,
    summary: Option<String>,
) -> Option<Reply> {
    if let Some(text) = answer {
        return Some(Reply::Answer(text));
    }
    let summary = summary.filter(|summary| !summary.is_empty())?;
    compaction.map(|compacted| Reply::Compacted { summary, compacted })
}

// The one place `claude` is talked to, for a question ([`ask`]) and a chat reply ([`reply`])
// alike, at most TIMEOUT: starts it with these arguments, writes `prompt` to it, hands `on_line`
// each line it prints as it prints it (a question keeps them; a reply turns them into events),
// and waits for it to end. Returns what it wrote to stderr, which only says more when it failed
// before printing its JSON (see `with_stderr`). Giving up on a timeout drops the process, which
// stops it (`kill_on_drop`).
async fn converse(
    arguments: &[String],
    prompt: &str,
    workspace: &Path,
    mut on_line: impl FnMut(&str),
) -> Result<Vec<u8>, Error> {
    let mut child = spawn(arguments, prompt, workspace).await?;
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| Error::Launch(io::Error::other("no stdout to read the answer from")))?;
    let mut lines = BufReader::new(stdout).lines();
    let streamed = async {
        while let Some(line) = lines.next_line().await? {
            on_line(&line);
        }
        Ok::<(), io::Error>(())
    };
    tokio::time::timeout(TIMEOUT, streamed)
        .await
        .map_err(|_| Error::TimedOut)?
        .map_err(Error::Launch)?;
    let output = child.wait_with_output().await.map_err(Error::Launch)?;
    Ok(output.stderr)
}

// Starts `claude` with these arguments and writes `prompt` to its stdin, for `converse` to read
// its output as it streams. From the app's knowledge folder (`workspace`), so no project's files
// or CLAUDE.md come in and the only files at hand are the material; a chat's sessions are kept
// under that folder, which stays put between runs.
async fn spawn(arguments: &[String], prompt: &str, workspace: &Path) -> Result<Child, Error> {
    let program = locate().ok_or(Error::NotInstalled)?;
    let mut child = command(&program)
        .args(arguments)
        .current_dir(workspace)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        // Abandoning the answer (a timeout) also stops the process.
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
        .write_all(prompt.as_bytes())
        .await
        .map_err(Error::Launch)?;
    drop(stdin);
    Ok(child)
}

/// A system prompt in a file of its own, which Claude Code reads with `--system-prompt-file`
/// instead of taking it as an argument. Windows caps a whole command line at 32,767 characters,
/// and a strategy, its skills and the list of the user's material can pass that alone, failing
/// every run with "The filename or extension is too long. (os error 206)".
///
/// Each run gets its own file, e.g. `/var/folders/…/T/xsocial-prompt-6f1c…e2.md`, in the
/// system's temporary folder. On macOS and Linux only this user can read it (Windows' temporary
/// folder is the user's own already). The file is removed when this is dropped, after the run.
struct PromptFile {
    path: PathBuf,
}

impl PromptFile {
    async fn write(text: &str) -> io::Result<Self> {
        let path = std::env::temp_dir().join(format!("xsocial-prompt-{}.md", uuid::Uuid::new_v4()));

        // A new file, never one already there under the name (`create_new`), so nothing planted
        // there is written through; 0600 on macOS and Linux, where /tmp may be shared.
        let mut options = tokio::fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        options.mode(0o600);
        let mut file = options.open(&path).await?;

        // Held from here, so a write that fails still removes the file on its way out.
        let prompt = Self { path };
        file.write_all(text.as_bytes()).await?;
        file.flush().await?;
        Ok(prompt)
    }

    /// The file's path as Claude Code takes it after `--system-prompt-file`.
    fn argument(&self) -> String {
        self.path.display().to_string()
    }
}

impl Drop for PromptFile {
    // Best effort: a file left behind sits in the temporary folder, which the system clears.
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

// Claude Code reports its own errors as JSON on stdout; stderr only says more when it did not
// get that far (a crash, a bad option), and then says it better than "unreadable".
fn with_stderr(error: Error, stderr: &[u8]) -> Error {
    match error {
        Error::Unreadable(_) if !stderr.is_empty() => {
            Error::Failed(String::from_utf8_lossy(stderr).trim().to_string())
        }
        error => error,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::settings::{Effort, Model};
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

    // Nothing to read: no tools, and no folder besides the one it runs in.
    fn nothing<'a>() -> Reading<'a> {
        Reading {
            workspace: Path::new("/app/knowledge"),
            folders: &[],
            tools: false,
        }
    }

    #[test]
    fn asks_for_a_structured_answer_with_no_tools_and_no_settings() {
        let schema = json!({ "type": "object" });
        let request = Request {
            engine: Engine::default(),
            system: "You write comments.",
            prompt: "unused here",
            images: &[],
            schema: &schema,
            reading: nothing(),
        };

        assert_eq!(
            arguments(&request, "/tmp/xsocial-prompt-1.md"),
            [
                "--print",
                "--input-format",
                "stream-json",
                "--output-format",
                "stream-json",
                "--verbose",
                "--model",
                "claude-sonnet-5-5",
                "--effort",
                "high",
                "--tools",
                "",
                "--strict-mcp-config",
                "--setting-sources",
                "",
                "--no-session-persistence",
                "--system-prompt-file",
                "/tmp/xsocial-prompt-1.md",
                "--json-schema",
                r#"{"type":"object"}"#,
            ]
        );
    }

    #[test]
    fn reads_only_with_the_tools_that_read_and_only_in_the_users_folders() {
        let schema = json!({ "type": "object" });
        let folders = [
            PathBuf::from("/Users/jane/Notes"),
            PathBuf::from("/Users/jane/Talks"),
        ];
        let request = Request {
            engine: Engine::default(),
            system: "You write comments.",
            prompt: "unused here",
            images: &[],
            schema: &schema,
            reading: Reading {
                workspace: Path::new("/app/knowledge"),
                folders: &folders,
                tools: true,
            },
        };

        let found = arguments(&request, "/tmp/xsocial-prompt-1.md");

        // After the six that stream, and the four that pick the model and its effort.
        assert_eq!(
            found.get(10..17),
            Some(
                [
                    "--tools",
                    "Read,Grep,Glob",
                    "--add-dir",
                    "/Users/jane/Notes",
                    "--add-dir",
                    "/Users/jane/Talks",
                    "--strict-mcp-config",
                ]
                .map(String::from)
                .as_slice()
            )
        );
    }

    // A prompt past Windows' 32,767-character command line, as a strategy in Arabic and a long
    // list of material make it: written whole, readable by this user only, removed once dropped.
    #[tokio::test]
    async fn keeps_the_system_prompt_in_a_file_only_while_it_runs() {
        let text = "اكتب بإيجاز. ".repeat(4_000);
        assert!(text.chars().count() > 32_767);

        let prompt = PromptFile::write(&text).await.unwrap();
        let path = PathBuf::from(prompt.argument());

        assert_eq!(std::fs::read_to_string(&path).unwrap(), text);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&path).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
        }
        drop(prompt);
        assert!(!path.exists());
    }

    #[test]
    fn sends_the_question_as_one_message_its_text_then_its_images() {
        let photo = Picture {
            media_type: "image/jpeg",
            data: "/9j/4AAQ".to_string(),
        };

        let line = input("# The lead", &[photo]);

        assert!(line.ends_with('\n'));
        assert_eq!(
            serde_json::from_str::<Value>(&line).unwrap(),
            json!({ "type": "user", "message": { "role": "user", "content": [
                { "type": "text", "text": "# The lead" },
                { "type": "image", "source":
                    { "type": "base64", "media_type": "image/jpeg", "data": "/9j/4AAQ" } },
            ] } })
        );
    }

    #[test]
    fn starts_a_chat_session_then_resumes_it_with_every_app_tool_allowed() {
        // Opus thinking at its most, as the user may pick in Settings.
        let engine = Engine {
            model: Model::Opus,
            effort: Effort::Max,
        };
        let turn = |session| Turn {
            session,
            engine,
            system: "You are the Xsocial agent.",
            prompt: "unused here",
            images: &[],
            mcp_config: r#"{"mcpServers":{}}"#,
            reading: nothing(),
            sandbox: None,
        };

        let first = turn_arguments(&turn(Session::Start("s-1")), "/tmp/xsocial-prompt-1.md");
        let next = turn_arguments(&turn(Session::Resume("s-1")), "/tmp/xsocial-prompt-1.md");

        assert_eq!(
            first,
            [
                "--print",
                "--input-format",
                "stream-json",
                "--output-format",
                "stream-json",
                "--verbose",
                "--model",
                "claude-opus-5-5",
                "--effort",
                "max",
                "--tools",
                "",
                "--strict-mcp-config",
                "--mcp-config",
                r#"{"mcpServers":{}}"#,
                "--allowedTools",
                "mcp__xsocial",
                "--setting-sources",
                "",
                "--system-prompt-file",
                "/tmp/xsocial-prompt-1.md",
                "--session-id",
                "s-1",
            ]
        );
        assert_eq!(next.last().map(String::as_str), Some("s-1"));
        assert_eq!(
            next.get(next.len() - 2).map(String::as_str),
            Some("--resume")
        );
        assert!(!first.contains(&"--no-session-persistence".to_string()));
        assert!(
            !first.contains(&"--settings".to_string()),
            "no sandbox, no Bash"
        );
    }

    // With a sandbox, Bash comes with the tools that read, even with nothing else to read, and
    // the sandbox's settings with it.
    #[test]
    fn gives_bash_only_with_its_sandbox() {
        let turn = Turn {
            session: Session::Start("s-1"),
            engine: Engine::default(),
            system: "You are the Xsocial agent.",
            prompt: "unused here",
            images: &[],
            mcp_config: "{}",
            reading: nothing(),
            sandbox: Some(r#"{"sandbox":{"enabled":true}}"#),
        };

        let found = turn_arguments(&turn, "/tmp/xsocial-prompt-1.md");

        let after = |flag: &str| {
            let at = found.iter().position(|each| each == flag).unwrap();
            found.get(at + 1).map(String::as_str)
        };
        assert_eq!(after("--tools"), Some("Read,Grep,Glob,Bash"));
        assert_eq!(after("--settings"), Some(r#"{"sandbox":{"enabled":true}}"#));
    }

    // Lines trimmed from a real Claude Code 2.1.285 stream.
    #[test]
    fn reads_tool_calls_and_the_answer_from_the_stream() {
        let started = r#"{"type":"assistant","message":{"content":[{"type":"tool_use","id":"t1","name":"mcp__xsocial__get_status","input":{"recent":5}}]}}"#;
        let finished = r#"{"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"t1","content":[{"type":"text","text":"{\"leads\":3}"}]}]}}"#;
        let failed = r#"{"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"t2","is_error":true,"content":"no proposal"}]}}"#;
        let answered =
            r#"{"type":"result","subtype":"success","is_error":false,"result":" **3 leads** "}"#;

        assert_eq!(
            read_events(started).unwrap(),
            [Event::ToolStarted {
                call: "t1".to_string(),
                name: "get_status".to_string(),
                input: serde_json::json!({ "recent": 5 }),
            }]
        );
        assert_eq!(
            read_events(finished).unwrap(),
            [Event::ToolFinished {
                call: "t1".to_string(),
                failed: false,
                output: r#"{"leads":3}"#.to_string(),
            }]
        );
        assert!(matches!(
            read_events(failed).unwrap().as_slice(),
            [Event::ToolFinished { failed: true, .. }]
        ));
        assert_eq!(
            read_events(answered).unwrap(),
            [Event::Answered("**3 leads**".to_string())]
        );
    }

    // A read Claude Code refused, outside the folders it may read (a line trimmed from Claude
    // Code 2.1.308), shows what to do in Xsocial instead of a permission no one can grant there;
    // any other failure shows as it was.
    #[test]
    fn says_how_to_let_it_read_what_claude_code_refused() {
        let refused = r#"{"type":"user","message":{"content":[{"type":"tool_result","content":"Claude requested permissions to read from C:\\Users\\jane\\Bio\\cv.md, but you haven't granted it yet.","is_error":true,"tool_use_id":"t1"}]}}"#;

        assert_eq!(
            read_events(refused).unwrap(),
            [Event::ToolFinished {
                call: "t1".to_string(),
                failed: true,
                output: r"Xsocial can't read C:\Users\jane\Bio\cv.md: it reads only your folders and the files you uploaded. To let it, add its folder under Settings → Your folders, or upload the file there.".to_string(),
            }]
        );
        assert!(
            refused_read(
                "Claude requested permissions to search /Talks, but you haven't granted it yet."
            )
            .is_some_and(|said| said.starts_with("Xsocial can't read /Talks: "))
        );
        assert_eq!(refused_read("no proposal"), None);
        assert_eq!(refused_read(r#"{"leads":3}"#), None);
    }

    #[test]
    fn skips_what_is_not_a_tool_call_or_an_answer() {
        let thinking =
            r#"{"type":"assistant","message":{"content":[{"type":"thinking","thinking":"…"}]}}"#;
        let init = r#"{"type":"system","subtype":"init"}"#;

        assert!(read_events(thinking).unwrap().is_empty());
        assert!(read_events(init).unwrap().is_empty());
        assert!(read_events("oops").unwrap().is_empty());
    }

    #[test]
    fn reports_an_answer_that_failed_or_said_nothing() {
        let failed = r#"{"type":"result","is_error":true,"result":"Not logged in"}"#;
        let lost = r#"{"type":"result","is_error":true,"errors":["No conversation found with session ID: s-1"]}"#;
        let empty = r#"{"type":"result","is_error":false,"result":"  "}"#;

        assert_eq!(
            read_events(failed).unwrap_err().to_string(),
            "The AI engine failed: Not logged in"
        );
        assert_eq!(
            read_events(lost).unwrap_err().to_string(),
            "The AI engine failed: No conversation found with session ID: s-1"
        );
        assert!(matches!(read_events(empty), Err(Error::Unreadable(_))));
    }

    // Lines trimmed from a real `/compact` in Claude Code 2.1.308: the chat compacted, the
    // summary it left, the empty result, which is no failure; and the answer when there was
    // nothing to compact.
    #[test]
    fn reads_a_chat_compacted_and_its_summary() {
        let boundary = r#"{"type":"system","subtype":"compact_boundary","compact_metadata":{"trigger":"manual","pre_tokens":26666,"post_tokens":6760}}"#;
        let summary = r#"{"type":"user","message":{"role":"user","content":"This session is being continued. Summary: the colours."},"isReplay":false,"isSynthetic":true}"#;
        let stdout = r#"{"type":"user","message":{"role":"user","content":"<local-command-stdout>Compacted </local-command-stdout>"},"isReplay":true}"#;
        let done = r#"{"type":"result","is_error":false,"result":"","local_command":"compact"}"#;
        let nothing = r#"{"type":"result","is_error":false,"result":"Not enough messages to compact.","local_command":"compact"}"#;
        let tokens = Compacted {
            before: 26_666,
            after: 6_760,
        };

        assert_eq!(read_events(boundary).unwrap(), [Event::Compacted(tokens)]);
        assert_eq!(
            read_events(summary).unwrap(),
            [Event::Summarized(
                "This session is being continued. Summary: the colours.".to_string()
            )]
        );
        assert!(read_events(stdout).unwrap().is_empty(), "not the summary");
        assert!(read_events(done).unwrap().is_empty(), "no failure");
        assert_eq!(
            read_events(nothing).unwrap(),
            [Event::Answered(
                "Not enough messages to compact.".to_string()
            )]
        );
    }

    #[test]
    fn replies_with_the_answer_else_the_chat_compacted() {
        let tokens = Compacted {
            before: 26_666,
            after: 6_760,
        };

        assert_eq!(
            replied(Some("Hi.".into()), None, None),
            Some(Reply::Answer("Hi.".into()))
        );
        assert_eq!(
            replied(None, Some(tokens), Some("1. Primary…".into())),
            Some(Reply::Compacted {
                summary: "1. Primary…".into(),
                compacted: tokens
            })
        );
        assert_eq!(replied(None, Some(tokens), None), None, "no summary");
        assert_eq!(replied(None, None, None), None);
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
    fn keeps_each_streamed_line_as_its_message() {
        assert_eq!(
            message(r#"{"type":"system","subtype":"init"}"#),
            json!({ "type": "system", "subtype": "init" })
        );
        assert_eq!(
            message("Warning: low disk space"),
            json!("Warning: low disk space")
        );
    }

    #[test]
    fn reads_the_structured_answer_from_the_last_result() {
        // Trimmed from a real run of Claude Code: the setup, the answer as a tool call, then
        // the result.
        let messages = [
            message(r#"{"type":"system","subtype":"init","tools":[]}"#),
            message(
                r#"{"type":"assistant","message":{"content":[{"type":"tool_use","name":"StructuredOutput","input":{"text":"hi"}}]}}"#,
            ),
            message(
                r#"{"type":"result","subtype":"success","is_error":false,"total_cost_usd":0.003,"structured_output":{"text":"hi"}}"#,
            ),
        ];

        assert_eq!(read(&messages).unwrap(), json!({ "text": "hi" }));
    }

    #[test]
    fn reports_claude_codes_own_error() {
        let stdout = r#"{"type":"result","is_error":true,"result":"Not logged in \u00b7 Please run /login"}"#;

        let error = read(&[message(stdout)]).unwrap_err();

        assert_eq!(
            error.to_string(),
            "The AI engine failed: Not logged in · Please run /login"
        );
    }

    #[test]
    fn refuses_an_answer_in_text_or_a_run_without_a_result() {
        let text = [message(
            r#"{"type":"result","is_error":false,"result":"hi"}"#,
        )];
        assert!(matches!(read(&text), Err(Error::Unreadable(_))));

        let cut_short = [
            message(r#"{"type":"system","subtype":"init"}"#),
            message("error: unknown option '--json-schema'"),
        ];
        assert!(matches!(read(&cut_short), Err(Error::Unreadable(_))));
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
            engine: Engine::default(),
            system: "You answer with one word.",
            prompt: "Name a colour.",
            images: &[],
            schema: &schema,
            reading: Reading {
                workspace: &std::env::temp_dir(),
                folders: &[],
                tools: false,
            },
        };

        let asked = ask(&request).await;
        let answer = asked.answer.unwrap();

        assert!(answer["word"].is_string(), "{answer}");
        // Every message was kept, from the setup to the result.
        assert_eq!(
            asked.messages.first().map(|first| &first["type"]),
            Some(&json!("system"))
        );
        assert_eq!(
            asked.messages.last().map(|last| &last["type"]),
            Some(&json!("result"))
        );
    }

    // Runs the real `claude` with the sandbox the agent gets (src/skills/sandbox.rs), on the plan
    // of whoever runs it, so it is left out of `cargo test`: a skill's script runs, writing in
    // the scratch folder, and writing in the knowledge folder or reaching the network is refused.
    // Run it after upgrading Claude Code: `cargo test agent -- --ignored`.
    #[tokio::test]
    #[ignore = "runs the installed Claude Code"]
    async fn runs_a_skills_script_in_the_sandbox_with_the_installed_claude_code() {
        use crate::skills::sandbox::{Fence, settings};

        // The app's folders, in one of the system's temporary folders: a skill with a script.
        let app = std::env::temp_dir().join(format!("xsocial-sandbox-{}", crate::db::new_id()));
        let (knowledge, skills, scratch) = (
            app.join("knowledge"),
            app.join("skills"),
            app.join("scratch"),
        );
        std::fs::create_dir_all(skills.join("demo/scripts")).unwrap();
        std::fs::create_dir_all(&knowledge).unwrap();
        std::fs::create_dir_all(&scratch).unwrap();
        let script = skills.join("demo/scripts/hi.py");
        std::fs::write(&script, "print('from the skill')\n").unwrap();
        let readable = [knowledge.clone(), skills.clone()];
        let sandbox = settings(&Fence {
            scratch: &scratch,
            readable: &readable,
        })
        .to_string();
        let folders = [skills.clone(), scratch.clone()];
        let session = crate::db::new_id();
        let prompt = format!(
            "Run each as its own Bash command and say what each printed: \
             1) python3 {script} > {out} && cat {out} \
             2) echo bad > {bad} \
             3) curl -sS -m 5 https://example.com",
            script = script.display(),
            out = scratch.join("out.txt").display(),
            bad = knowledge.join("bad.txt").display(),
        );
        let turn = Turn {
            session: Session::Start(&session),
            engine: Engine {
                model: Model::Haiku,
                effort: Effort::Low,
            },
            system: "You run the commands you are asked to, one Bash call each.",
            prompt: &prompt,
            images: &[],
            mcp_config: r#"{"mcpServers":{}}"#,
            reading: Reading {
                workspace: &knowledge,
                folders: &folders,
                tools: true,
            },
            sandbox: Some(&sandbox),
        };

        let mut outputs = Vec::new();
        let answer = reply(&turn, |event| {
            if let Event::ToolFinished { output, .. } = event {
                outputs.push(output);
            }
        })
        .await;

        assert!(answer.is_ok(), "{answer:?}");
        let said = outputs.join("\n");
        assert!(said.contains("from the skill"), "{said}");
        assert!(
            scratch.join("out.txt").is_file(),
            "the script wrote in the scratch folder"
        );
        assert!(
            !knowledge.join("bad.txt").exists(),
            "nor in the knowledge folder: {said}"
        );
        assert!(said.contains("not permitted"), "{said}");
        assert!(!said.contains("Example Domain"), "no network: {said}");
        std::fs::remove_dir_all(app).unwrap();
    }
}
