//! One question for Claude, answered as data matching a JSON Schema (`--json-schema`), which
//! Claude Code checks: a proposal (src/engagement.rs), a diff's notes (src/differ/build.rs).

use serde::Deserialize;
use serde_json::Value;

use super::conversation::{Conversation, SystemPromptFile, run_conversation, stdin_message};
use super::engine::engine_arguments;
use super::error::{Error, explained_by_stderr};
use super::reading::Reading;
use super::watch;
use crate::images::Picture;
use crate::models::settings::Engine;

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
    /// What it may read while it answers.
    pub reading: Reading<'a>,
}

/// The command-line arguments for one question. Windows caps a command line at 32,767
/// characters, so what grows with the user's settings stays off it: the system prompt is read
/// from `system`, its file (`SystemPromptFile`), and the question goes in on stdin, which has
/// no length limit, as one JSON message (`stdin_message`), so it can carry images. Only the
/// schema stays inline, as `--json-schema` takes no file.
pub(super) fn question_arguments(request: &Request, system: &str) -> Vec<String> {
    // A question never runs anything: no Bash, whatever its skills hold.
    let reading = request.reading.reading_arguments(false);
    // Shut off from MCP servers, the user's settings and any session to resume, with our own
    // system prompt; then the schema, given last.
    let isolation = [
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
    .chain(isolation)
    .chain([request.schema.to_string()])
    .collect()
}

/// The last message Claude Code streams, `{"type": "result", …}`; serde ignores its many other
/// fields (usage, cost, timings).
#[derive(Deserialize)]
struct ResultMessage {
    /// Whether it failed rather than answered.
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
fn streamed_message(line: &str) -> Value {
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
fn structured_answer(messages: &[Value]) -> Result<Value, Error> {
    let last = messages
        .iter()
        .rfind(|message| message["type"] == "result")
        .ok_or_else(|| Error::Unreadable("it ended without a result".to_string()))?;
    let result = ResultMessage::deserialize(last)
        .map_err(|error| Error::Unreadable(format!("{error}: {last}")))?;
    if result.is_error {
        let reason = result
            .result
            .unwrap_or_else(|| "no reason given".to_string());
        return Err(Error::Failed(reason));
    }
    result
        .structured_output
        .ok_or_else(|| Error::Unreadable("it answered in text, not the JSON asked for".to_string()))
}

/// One question asked: Claude's answer, which matches `request.schema`, or why there is none;
/// and every message it streamed on the way (its setup, its text, each tool it called and what
/// that returned, and the result), kept whatever the outcome, for the user to see what it did.
pub struct Asked {
    /// The answer, matching the schema, or why there is none.
    pub answer: Result<Value, Error>,
    /// Every message it streamed, in order ([`streamed_message`]).
    pub messages: Vec<Value>,
}

/// Asks Claude one question. Each message is kept as it streams (`run_conversation`), so a
/// question that is stopped still has everything Claude did until then.
pub async fn ask(request: &Request<'_>) -> Asked {
    ask_watching(request, |_| {}).await
}

/// Asks Claude one question as [`ask`] does, showing `on_message` each message as it streams:
/// the differ counts the patches Claude reads with it, so the window shows how far it is.
pub async fn ask_watching(request: &Request<'_>, on_message: impl Fn(&Value)) -> Asked {
    // The system prompt in its file, kept until Claude Code has ended; a file that cannot be
    // written fails the question as one Claude Code could not start.
    let system = match SystemPromptFile::write(request.system).await {
        Ok(system) => system,
        Err(error) => {
            return Asked {
                answer: Err(Error::Launch(error)),
                messages: Vec::new(),
            };
        }
    };
    let mut messages = Vec::new();
    let record_line = |line: &str| {
        let message = streamed_message(line);
        on_message(&message);
        messages.push(message);
    };
    let conversation = Conversation {
        arguments: &question_arguments(request, &system.path_argument()),
        stdin: &stdin_message(request.prompt, request.images),
        workspace: request.reading.workspace,
        limits: watch::QUESTION,
    };
    // What `claude` wrote to stderr once it ended, or why it did not end well.
    let ended = run_conversation(&conversation, record_line).await;
    let answer = ended.and_then(|stderr| {
        structured_answer(&messages).map_err(|error| explained_by_stderr(error, &stderr))
    });
    Asked { answer, messages }
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use serde_json::json;

    use super::*;
    use crate::agent::reading::nothing_to_read;

    #[test]
    fn asks_for_a_structured_answer_with_no_tools_and_no_settings() {
        let schema = json!({ "type": "object" });
        let request = Request {
            engine: Engine::default(),
            system: "You write comments.",
            prompt: "unused here",
            images: &[],
            schema: &schema,
            reading: nothing_to_read(),
        };

        assert_eq!(
            question_arguments(&request, "/tmp/xsocial-prompt-1.md"),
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

        let arguments = question_arguments(&request, "/tmp/xsocial-prompt-1.md");

        // After the six that stream, and the four that pick the model and its effort.
        assert_eq!(
            arguments.get(10..17),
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

    #[test]
    fn keeps_each_streamed_line_as_its_message() {
        assert_eq!(
            streamed_message(r#"{"type":"system","subtype":"init"}"#),
            json!({ "type": "system", "subtype": "init" })
        );
        assert_eq!(
            streamed_message("Warning: low disk space"),
            json!("Warning: low disk space")
        );
    }

    #[test]
    fn reads_the_structured_answer_from_the_last_result() {
        // Trimmed from a real run of Claude Code: the setup, the answer as a tool call, then
        // the result.
        let messages = [
            streamed_message(r#"{"type":"system","subtype":"init","tools":[]}"#),
            streamed_message(
                r#"{"type":"assistant","message":{"content":[{"type":"tool_use","name":"StructuredOutput","input":{"text":"hi"}}]}}"#,
            ),
            streamed_message(
                r#"{"type":"result","subtype":"success","is_error":false,"total_cost_usd":0.003,"structured_output":{"text":"hi"}}"#,
            ),
        ];

        assert_eq!(
            structured_answer(&messages).unwrap(),
            json!({ "text": "hi" })
        );
    }

    #[test]
    fn reports_claude_codes_own_error() {
        // Claude Code escapes the middle dot as JSON does, a backslash (`\x5c`) then `u00b7`,
        // read back as "·".
        let stdout = concat!(
            r#"{"type":"result","is_error":true,"result":"Not logged in "#,
            "\x5c",
            r#"u00b7 Please run /login"}"#
        );

        let error = structured_answer(&[streamed_message(stdout)]).unwrap_err();

        assert_eq!(
            error.to_string(),
            "The AI engine failed: Not logged in · Please run /login"
        );
    }

    #[test]
    fn refuses_an_answer_in_text_or_a_run_without_a_result() {
        let text = [streamed_message(
            r#"{"type":"result","is_error":false,"result":"hi"}"#,
        )];
        assert!(matches!(
            structured_answer(&text),
            Err(Error::Unreadable(_))
        ));

        let cut_short = [
            streamed_message(r#"{"type":"system","subtype":"init"}"#),
            streamed_message("error: unknown option '--json-schema'"),
        ];
        assert!(matches!(
            structured_answer(&cut_short),
            Err(Error::Unreadable(_))
        ));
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
}
