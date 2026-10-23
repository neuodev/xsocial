//! A proposal's transcript, read for people: what src/engagement.rs keeps (`transcript`), the
//! system prompt, the question, the schema and every message Claude Code streamed, turned into
//! the steps of each attempt: what Claude wrote, what it thought, each tool it called with what it
//! gave the tool and what the tool returned, and how the attempt ended. Pure, so each shape of
//! Claude Code's stream is a test; the window only renders what this gives it.

use std::collections::HashMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// A transcript as engagement::transcript stores it.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Stored {
    system: String,
    prompt: String,
    /// Absent from transcripts kept before images were attached: none were.
    #[serde(default)]
    images: Vec<String>,
    schema: Value,
    tools: Vec<String>,
    folders: Vec<String>,
    attempts: Vec<StoredAttempt>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct StoredAttempt {
    outcome: Outcome,
    reason: Option<String>,
    messages: Vec<Value>,
}

/// How one attempt ended: its answer `accepted`, `refused` (it broke a rule; `reason` says
/// which), or `failed` (Claude did not answer; `reason` says why).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Outcome {
    Accepted,
    Refused,
    Failed,
}

/// A transcript as the window shows it.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct Transcript {
    /// The system prompt, as Markdown.
    pub system: String,
    /// The question: the lead and what they posted or commented, as Markdown.
    pub prompt: String,
    /// The links of the post's images attached to the question, in order; one whose download
    /// failed is listed but was not attached.
    pub images: Vec<String>,
    /// The JSON Schema Claude's answer had to match.
    pub schema: Value,
    /// The tools Claude could use, e.g. `["Read", "Grep", "Glob"]`, and the user's folders it
    /// could read with them.
    pub tools: Vec<String>,
    pub folders: Vec<String>,
    pub attempts: Vec<Attempt>,
}

#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct Attempt {
    pub outcome: Outcome,
    pub reason: Option<String>,
    /// The model that answered, from Claude Code's setup message; `None` if it never started.
    pub model: Option<String>,
    /// What Claude did, in order.
    pub steps: Vec<Step>,
    /// How it ended; `None` when it was cut short (it took too long) or never started.
    pub end: Option<End>,
    /// Every message as Claude Code streamed it, for what the steps leave out.
    pub messages: Vec<Value>,
}

/// One thing Claude did. A JSON union tagged by `kind`:
///
/// ```json
/// { "kind": "text", "text": "Let me look at their recent posts." }
/// { "kind": "thinking", "text": "The post is about hiring…" }
/// { "kind": "tool", "name": "Grep", "input": { "pattern": "Aguru" },
///   "output": "notes/aguru.md", "failed": false }
/// ```
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum Step {
    Text {
        text: String,
    },
    Thinking {
        text: String,
    },
    /// A tool it called, what it gave it, and what the tool returned (its text, which may be
    /// JSON); `output` is `None` when the attempt ended before the tool answered.
    Tool {
        name: String,
        input: Value,
        output: Option<String>,
        failed: bool,
    },
}

/// How an attempt ended, from Claude Code's last message.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct End {
    /// Its answer, as the schema asked; `None` when it gave none.
    pub answer: Option<Value>,
    /// Claude Code's own error, when it reported one.
    pub error: Option<String>,
    pub cost_usd: Option<f64>,
    pub duration_ms: Option<i64>,
    pub turns: Option<i64>,
}

/// The tool Claude Code answers through when an answer must match a schema: its input is the
/// answer itself, shown once as the attempt's `end`, so it is not listed as a step.
const ANSWER_TOOL: &str = "StructuredOutput";

/// Reads a stored transcript for the window. `None` when it is not the shape
/// engagement::transcript writes, which would be a bug: the caller says so rather than guesses.
pub fn read(stored: Value) -> Option<Transcript> {
    let stored: Stored = serde_json::from_value(stored).ok()?;
    Some(Transcript {
        system: stored.system,
        prompt: stored.prompt,
        images: stored.images,
        schema: stored.schema,
        tools: stored.tools,
        folders: stored.folders,
        attempts: stored.attempts.into_iter().map(attempt).collect(),
    })
}

fn attempt(stored: StoredAttempt) -> Attempt {
    Attempt {
        outcome: stored.outcome,
        reason: stored.reason,
        model: model(&stored.messages),
        steps: steps(&stored.messages),
        end: end(&stored.messages),
        messages: stored.messages,
    }
}

// The model named in Claude Code's setup message: `{"type":"system","subtype":"init",
// "model":"claude-opus-5-5", …}`.
fn model(messages: &[Value]) -> Option<String> {
    messages
        .iter()
        .find(|message| message["type"] == "system" && message["subtype"] == "init")
        .and_then(|init| init["model"].as_str())
        .map(str::to_string)
}

/// What Claude did, in order, from its streamed messages: each block of an `assistant` message
/// is a step (its text, its thinking, or a tool call), and each `tool_result` block of a `user`
/// message is the output of the call with its `tool_use_id`. The answer tool and anything else
/// (the setup, rate limits, the result) are not steps.
///
/// | messages                                                                  | steps |
/// | ------------------------------------------------------------------------- | ----- |
/// | assistant `text` "Looking."                                               | text "Looking." |
/// | assistant `tool_use` t1 Grep `{pattern: "x"}`, then user `tool_result` t1 "a.md" | tool Grep, output "a.md" |
/// | assistant `tool_use` t1 Read, and no result (it timed out)                | tool Read, no output |
/// | user `tool_result` t1 with `is_error: true` "No such file"                | that call failed |
/// | assistant `tool_use` StructuredOutput                                     | none: it is the answer |
/// | assistant `thinking` "" with a `signature` (print mode hides the text)    | none: nothing to read |
pub fn steps(messages: &[Value]) -> Vec<Step> {
    let results: HashMap<&str, (String, bool)> = messages
        .iter()
        .filter(|message| message["type"] == "user")
        .flat_map(blocks)
        .filter(|block| block["type"] == "tool_result")
        .filter_map(|block| {
            let id = block["tool_use_id"].as_str()?;
            let failed = block["is_error"].as_bool() == Some(true);
            Some((id, (result_text(&block["content"]), failed)))
        })
        .collect();
    messages
        .iter()
        .filter(|message| message["type"] == "assistant")
        .flat_map(blocks)
        .filter_map(|block| step(block, &results))
        .collect()
}

// The content blocks of a streamed message.
fn blocks(message: &Value) -> impl Iterator<Item = &Value> {
    message["message"]["content"]
        .as_array()
        .into_iter()
        .flatten()
}

// One block of what Claude said, as a step; `None` for the answer tool and blocks of no kind
// shown here.
fn step(block: &Value, results: &HashMap<&str, (String, bool)>) -> Option<Step> {
    match block["type"].as_str()? {
        "text" => Some(Step::Text {
            text: block["text"].as_str()?.to_string(),
        }),
        // Claude Code streams its thinking signed but, in print mode, without the text (an empty
        // `thinking`): a step with nothing to read is left out.
        "thinking" => block["thinking"]
            .as_str()
            .filter(|text| !text.trim().is_empty())
            .map(|text| Step::Thinking {
                text: text.to_string(),
            }),
        "tool_use" => {
            let name = block["name"].as_str()?;
            if name == ANSWER_TOOL {
                return None;
            }
            let result = block["id"].as_str().and_then(|id| results.get(id));
            Some(Step::Tool {
                name: name.to_string(),
                input: block["input"].clone(),
                output: result.map(|(text, _)| text.clone()),
                failed: result.is_some_and(|(_, failed)| *failed),
            })
        }
        _ => None,
    }
}

// A tool result's content as text: a string, or its text blocks joined.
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

// How it ended, from the last `result` message; `None` without one.
fn end(messages: &[Value]) -> Option<End> {
    let result = messages
        .iter()
        .rfind(|message| message["type"] == "result")?;
    let failed = result["is_error"].as_bool() == Some(true);
    Some(End {
        answer: result.get("structured_output").cloned(),
        error: result["result"]
            .as_str()
            .filter(|_| failed)
            .map(str::to_string),
        cost_usd: result["total_cost_usd"].as_f64(),
        duration_ms: result["duration_ms"].as_i64(),
        turns: result["num_turns"].as_i64(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn said(content: Value) -> Value {
        json!({ "type": "assistant", "message": { "content": [content] } })
    }

    fn returned(id: &str, content: Value, failed: bool) -> Value {
        json!({ "type": "user", "message": { "content": [
            { "type": "tool_result", "tool_use_id": id, "content": content, "is_error": failed }
        ] } })
    }

    #[test]
    fn pairs_each_tool_call_with_what_it_returned() {
        let messages = [
            json!({ "type": "system", "subtype": "init", "model": "claude-opus-5-5" }),
            said(json!({ "type": "thinking", "thinking": "A hiring post." })),
            said(json!({ "type": "text", "text": "Looking at your notes." })),
            said(
                json!({ "type": "tool_use", "id": "t1", "name": "Grep", "input": { "pattern": "Aguru" } }),
            ),
            returned(
                "t1",
                json!([{ "type": "text", "text": "notes/aguru.md" }]),
                false,
            ),
            said(
                json!({ "type": "tool_use", "id": "t2", "name": "Read", "input": { "file_path": "x" } }),
            ),
            returned("t2", json!("No such file"), true),
            said(
                json!({ "type": "tool_use", "id": "t3", "name": "StructuredOutput", "input": { "pick": 1 } }),
            ),
        ];

        assert_eq!(model(&messages).as_deref(), Some("claude-opus-5-5"));
        assert_eq!(
            steps(&messages),
            [
                Step::Thinking {
                    text: "A hiring post.".to_string()
                },
                Step::Text {
                    text: "Looking at your notes.".to_string()
                },
                Step::Tool {
                    name: "Grep".to_string(),
                    input: json!({ "pattern": "Aguru" }),
                    output: Some("notes/aguru.md".to_string()),
                    failed: false,
                },
                Step::Tool {
                    name: "Read".to_string(),
                    input: json!({ "file_path": "x" }),
                    output: Some("No such file".to_string()),
                    failed: true,
                },
            ]
        );
    }

    #[test]
    fn leaves_out_thinking_it_was_not_shown() {
        // As Claude Code streams it in print mode: signed, without the text.
        let messages = [said(
            json!({ "type": "thinking", "thinking": "", "signature": "EqoBCkgIBxAB…" }),
        )];

        assert_eq!(steps(&messages), []);
    }

    #[test]
    fn keeps_a_call_that_never_returned() {
        let messages = [said(
            json!({ "type": "tool_use", "id": "t1", "name": "Read", "input": {} }),
        )];

        assert_eq!(
            steps(&messages),
            [Step::Tool {
                name: "Read".to_string(),
                input: json!({}),
                output: None,
                failed: false,
            }]
        );
        assert_eq!(end(&messages), None);
    }

    #[test]
    fn reads_how_an_attempt_ended() {
        let answered = [json!({
            "type": "result", "is_error": false, "structured_output": { "pick": 2 },
            "total_cost_usd": 0.04, "duration_ms": 31_000, "num_turns": 5
        })];
        let failed = [json!({ "type": "result", "is_error": true, "result": "Not logged in" })];

        assert_eq!(
            end(&answered),
            Some(End {
                answer: Some(json!({ "pick": 2 })),
                error: None,
                cost_usd: Some(0.04),
                duration_ms: Some(31_000),
                turns: Some(5),
            })
        );
        assert_eq!(
            end(&failed).and_then(|end| end.error).as_deref(),
            Some("Not logged in")
        );
    }

    #[test]
    fn reads_a_stored_transcript_and_refuses_another_shape() {
        let stored = json!({
            "system": "You decide …", "prompt": "# The lead", "schema": { "type": "object" },
            "tools": ["Read"], "folders": ["/Users/jane/Notes"],
            "attempts": [{ "outcome": "refused", "reason": "choice 2 breaks noPitch",
                           "messages": [said(json!({ "type": "text", "text": "Hi" }))] }]
        });

        let transcript = read(stored.clone()).unwrap();

        // Kept before images were attached, so it lists none; a newer one lists them.
        assert!(transcript.images.is_empty());
        let mut with_images = stored;
        with_images["images"] = json!(["https://media.licdn.com/dms/image/v2/a/0"]);
        assert_eq!(read(with_images).unwrap().images.len(), 1);
        let attempt = transcript.attempts.first().unwrap();
        assert_eq!(attempt.outcome, Outcome::Refused);
        assert_eq!(attempt.steps.len(), 1);
        assert_eq!(attempt.messages.len(), 1);
        assert_eq!(read(json!({ "attempts": "no" })), None);
    }

    // Reads every transcript in a copy of a real database and prints what each attempt holds:
    // for checking this against what Claude Code really streams. Left out of `cargo test`:
    // `XSOCIAL_DB=/path/to/copy.db cargo test transcript -- --ignored --nocapture`
    #[test]
    #[ignore = "reads a real database"]
    fn reads_the_transcripts_of_a_real_database() {
        let path = std::env::var("XSOCIAL_DB").expect("XSOCIAL_DB names a copy of a database");
        let db = crate::db::Database::open(path).unwrap();
        let stored: Vec<(String, String)> = {
            let connection = db.connection();
            let mut statement = connection
                .prepare("SELECT proposal_id, body FROM transcripts")
                .unwrap();
            let rows = statement
                .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
                .unwrap();
            rows.collect::<rusqlite::Result<_>>().unwrap()
        };
        assert!(!stored.is_empty(), "the database has no transcripts");
        for (id, body) in stored {
            let stored: serde_json::Value = serde_json::from_str(&body).unwrap();
            let transcript = read(stored).expect("a transcript in the stored shape");
            for attempt in &transcript.attempts {
                let tools = attempt
                    .steps
                    .iter()
                    .filter(|step| matches!(step, Step::Tool { .. }))
                    .count();
                println!(
                    "{id}: {:?}, {} steps ({tools} tools), {} messages, answer: {}",
                    attempt.outcome,
                    attempt.steps.len(),
                    attempt.messages.len(),
                    attempt.end.as_ref().is_some_and(|end| end.answer.is_some()),
                );
            }
        }
    }
}
