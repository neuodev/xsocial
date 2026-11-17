//! One message of a chat with the Xsocial agent (src/assistant.rs), which Claude answers calling
//! the app's tools through its MCP server, in a session that remembers the chat so far.

use super::conversation::{Conversation, SystemPromptFile, run_conversation, stdin_message};
use super::engine::engine_arguments;
use super::error::{Error, explained_by_stderr};
use super::events::{Event, read_events};
use super::reading::Reading;
use super::watch;
use crate::images::Picture;
use crate::models::messages::Compacted;
use crate::models::settings::Engine;

/// Which Claude Code session a chat message goes to: a new one, under an id the app chose and
/// keeps, or the chat's existing one, which remembers the conversation so far.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Session<'a> {
    Start(&'a str),
    Resume(&'a str),
}

/// One message of a chat with the Xsocial agent, for Claude to answer, using the app's tools.
pub struct Turn<'a> {
    /// The session it goes to.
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
    /// What it may read while it answers.
    pub reading: Reading<'a>,
    /// The sandbox it may run a skill's scripts in, as Claude Code's settings JSON
    /// (src/skills/sandbox.rs); with one, it gets Bash, which runs nowhere else. `None`: no Bash.
    pub sandbox: Option<&'a str>,
}

/// The MCP server's name in [`Turn::mcp_config`]. Allowing it allows every one of its tools,
/// which Claude Code names `mcp__xsocial__<tool>`.
pub const SERVER: &str = "xsocial";

/// The command-line arguments for one chat message. Like a question's
/// (`question::question_arguments`): only the built-in tools that read the material, none of
/// the user's settings, the system prompt read from `system`, its file (`SystemPromptFile`),
/// and the message on stdin as one JSON line (`stdin_message`), so it can carry images. Unlike
/// it: the app's MCP server, every one of its tools allowed without asking, and a session that
/// persists, so the next message continues the conversation; and, with a sandbox, Bash, its
/// commands run in it without asking (`--settings`).
pub(super) fn turn_arguments(turn: &Turn, system: &str) -> Vec<String> {
    let session = match turn.session {
        Session::Start(id) => ["--session-id", id],
        Session::Resume(id) => ["--resume", id],
    };
    // One JSON event per line as it happens (each tool call, then the answer), which print mode
    // only streams with --verbose; and each piece of the answer and its thinking as it is
    // written (`--include-partial-messages`), every one a heartbeat (`watch`), so a long answer
    // never looks like a hang. `read_events` reads those pieces as no event.
    let streaming = [
        "--print",
        "--input-format",
        "stream-json",
        "--output-format",
        "stream-json",
        "--verbose",
        "--include-partial-messages",
    ];
    let allowed = format!("mcp__{SERVER}");
    // The app's MCP server alone, all its tools allowed, none of the user's settings, and our
    // own system prompt.
    let tools_and_prompt = [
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
        .chain(turn.reading.reading_arguments(turn.sandbox.is_some()))
        .chain(
            tools_and_prompt
                .into_iter()
                .chain(sandbox)
                .chain(session)
                .map(str::to_string),
        )
        .collect()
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
    let hear_line = |line: &str| match read_events(line) {
        Ok(events) => events.into_iter().for_each(|event| match event {
            Event::Answered(text) => answer = Some(text),
            Event::Compacted(compacted) => compaction = Some(compacted),
            Event::Summarized(text) => summary = Some(text),
            event => on_event(event),
        }),
        Err(error) => failed = Some(error),
    };
    // The system prompt in its file, kept until Claude Code has ended.
    let system = SystemPromptFile::write(turn.system)
        .await
        .map_err(Error::Launch)?;
    let conversation = Conversation {
        arguments: &turn_arguments(turn, &system.path_argument()),
        stdin: &stdin_message(turn.prompt, turn.images),
        workspace: turn.reading.workspace,
        limits: watch::CHAT,
    };
    let stderr = run_conversation(&conversation, hear_line).await?;
    if let Some(error) = failed {
        return Err(error);
    }
    turn_reply(answer, compaction, summary).ok_or_else(|| {
        explained_by_stderr(
            Error::Unreadable("it ended without answering".to_string()),
            &stderr,
        )
    })
}

/// What a turn came to, from what its stream held: its answer, when it gave one; else the chat
/// compacted, with the summary it left; else nothing to show (no answer, or a compaction
/// without its summary).
///
/// | answer | compacted       | summary        | reply                         |
/// | ------ | --------------- | -------------- | ----------------------------- |
/// | "Hi."  | none            | none           | `Answer("Hi.")`               |
/// | none   | 26666 → 6760    | "1. Primary…"  | `Compacted { "1. Primary…" }` |
/// | none   | 26666 → 6760    | none           | none                          |
fn turn_reply(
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent::reading::nothing_to_read;
    use crate::models::settings::{Effort, Model};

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
            reading: nothing_to_read(),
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
                "--include-partial-messages",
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
            reading: nothing_to_read(),
            sandbox: Some(r#"{"sandbox":{"enabled":true}}"#),
        };

        let arguments = turn_arguments(&turn, "/tmp/xsocial-prompt-1.md");

        let value_after = |flag: &str| {
            let at = arguments
                .iter()
                .position(|argument| argument == flag)
                .unwrap();
            arguments.get(at + 1).map(String::as_str)
        };
        assert_eq!(value_after("--tools"), Some("Read,Grep,Glob,Bash"));
        assert_eq!(
            value_after("--settings"),
            Some(r#"{"sandbox":{"enabled":true}}"#)
        );
    }

    #[test]
    fn replies_with_the_answer_else_the_chat_compacted() {
        let tokens = Compacted {
            before: 26_666,
            after: 6_760,
        };

        assert_eq!(
            turn_reply(Some("Hi.".into()), None, None),
            Some(Reply::Answer("Hi.".into()))
        );
        assert_eq!(
            turn_reply(None, Some(tokens), Some("1. Primary…".into())),
            Some(Reply::Compacted {
                summary: "1. Primary…".into(),
                compacted: tokens
            })
        );
        assert_eq!(turn_reply(None, Some(tokens), None), None, "no summary");
        assert_eq!(turn_reply(None, None, None), None);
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
