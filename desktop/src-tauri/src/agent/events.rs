//! What Claude Code streams (`--output-format stream-json`, one JSON message a line), read into
//! what happened while the agent answered: a tool called and returned, the answer, a compaction.

use serde_json::Value;

use super::chat::SERVER;
use super::error::Error;
use crate::models::messages::Compacted;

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

/// One line of Claude Code's `stream-json` output, read into what happened. A line can hold
/// several tool calls, or none of interest (its thinking, a piece of the answer as it is
/// written, a rate-limit note), which reads as no event; a line that is not JSON too, rather
/// than failing an answer over a stray line.
///
/// | line                                                                      | events                      |
/// | ------------------------------------------------------------------------- | --------------------------- |
/// | `{"type":"assistant","message":{"content":[{"type":"tool_use","id":"t1","name":"mcp__xsocial__list_leads","input":{}}]}}` | `ToolStarted { t1, list_leads, {} }` |
/// | `{"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"t1","content":"{…}"}]}}` | `ToolFinished { t1, failed: false }` |
/// | `{"type":"result","is_error":false,"result":"3 leads."}`                  | `Answered("3 leads.")`      |
/// | `{"type":"result","is_error":true,"result":"Not logged in"}`              | `Err(Failed("Not logged in"))` |
/// | `{"type":"assistant","message":{"content":[{"type":"thinking"}]}}`, `oops` | none                       |
/// | `{"type":"stream_event","event":{"type":"content_block_delta"}}`          | none                        |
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
            Ok(compaction_tokens(&event["compact_metadata"])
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
        Some("result") => read_result(&event),
        Some("assistant" | "user") => {
            Ok(content_blocks(&event).filter_map(event_of_block).collect())
        }
        _ => Ok(Vec::new()),
    }
}

/// The last line of a run, `{"type":"result", …}`: its answer, Claude Code's own error, or
/// nothing for a `/compact` that compacted (its events told what it did).
///
/// | result                                                          | read                         |
/// | --------------------------------------------------------------- | ---------------------------- |
/// | `{"is_error":false,"result":" **3 leads** "}`                   | `Answered("**3 leads**")`    |
/// | `{"is_error":true,"errors":["No conversation found …"]}`        | `Err(Failed("No conversation found …"))` |
/// | `{"is_error":false,"result":"","local_command":"compact"}`      | none                         |
/// | `{"is_error":false,"result":"  "}`                              | `Err(Unreadable)`            |
fn read_result(event: &Value) -> Result<Vec<Event>, Error> {
    let text = event["result"]
        .as_str()
        .unwrap_or_default()
        .trim()
        .to_string();
    if event["is_error"].as_bool() == Some(true) {
        // A run that failed before answering leaves `result` out and lists why in `errors`:
        // "No conversation found with session ID: …".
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

/// A compaction's tokens, from its `compact_metadata`; none where they are missing or past what
/// a u32 holds (no context window comes near 4,294,967,295).
///
///   {"pre_tokens": 26666, "post_tokens": 6760} → { before: 26666, after: 6760 }
fn compaction_tokens(metadata: &Value) -> Option<Compacted> {
    let tokens = |key: &str| u32::try_from(metadata[key].as_u64()?).ok();
    Some(Compacted {
        before: tokens("pre_tokens")?,
        after: tokens("post_tokens")?,
    })
}

/// The content blocks of a streamed message.
fn content_blocks(event: &Value) -> impl Iterator<Item = &Value> {
    event["message"]["content"].as_array().into_iter().flatten()
}

/// A tool call starting (a `tool_use` block) or returning (a `tool_result` block); nothing for
/// text or thinking.
fn event_of_block(block: &Value) -> Option<Event> {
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
            let text = tool_result_text(&block["content"]);
            Some(Event::ToolFinished {
                call: block["tool_use_id"].as_str()?.to_string(),
                failed: block["is_error"].as_bool() == Some(true),
                output: explain_refused_read(&text).unwrap_or(text),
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
fn explain_refused_read(text: &str) -> Option<String> {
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

/// A tool result's content as text: a string, or a list of text blocks joined.
fn tool_result_text(content: &Value) -> String {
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

#[cfg(test)]
mod tests {
    use super::*;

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
            explain_refused_read(
                "Claude requested permissions to search /Talks, but you haven't granted it yet."
            )
            .is_some_and(|said| said.starts_with("Xsocial can't read /Talks: "))
        );
        assert_eq!(explain_refused_read("no proposal"), None);
        assert_eq!(explain_refused_read(r#"{"leads":3}"#), None);
    }

    #[test]
    fn skips_what_is_not_a_tool_call_or_an_answer() {
        let thinking =
            r#"{"type":"assistant","message":{"content":[{"type":"thinking","thinking":"…"}]}}"#;
        let init = r#"{"type":"system","subtype":"init"}"#;
        let piece = r#"{"type":"stream_event","event":{"type":"content_block_delta","delta":{"type":"text_delta","text":"Hi"}}}"#;

        assert!(read_events(thinking).unwrap().is_empty());
        assert!(read_events(init).unwrap().is_empty());
        assert!(
            read_events(piece).unwrap().is_empty(),
            "a piece of the answer"
        );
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
}
