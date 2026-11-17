//! One run of `claude`, for a question and a chat message alike: its system prompt in a file,
//! its message written to stdin, its lines read as they stream, under `watch`'s heartbeat.

use std::io;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Instant;

use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::Child;

use super::error::Error;
use super::install::{claude_command, find_claude};
use super::watch::{Limits, Watch};
use crate::images::Picture;

/// One run of `claude`: what it is started with, what it is asked, where, and how long it may
/// go quiet or work (`watch`).
pub(super) struct Conversation<'a> {
    /// Its command-line arguments (`question::question_arguments`, `chat::turn_arguments`).
    pub arguments: &'a [String],
    /// What is written to its stdin: the message, as one JSON line ([`stdin_message`]).
    pub stdin: &'a str,
    /// The folder it runs in: the app's knowledge folder.
    pub workspace: &'a Path,
    /// How long it may go quiet, and work in all.
    pub limits: Limits,
}

/// Runs `claude` for one conversation: starts it, writes its message to it, hands `on_line`
/// each line it prints as it prints it (a question keeps them; a chat turns them into events),
/// and waits for it to end. Returns what it wrote to stderr, which only says more when it failed
/// before printing its JSON (`error::explained_by_stderr`).
///
/// Each line is a heartbeat, putting off the moment it is given up on ([`Watch::deadline`]): it
/// is stopped only once it went quiet too long, or worked too long in all, never while it works.
/// Giving up drops the process, which stops it (`kill_on_drop`).
pub(super) async fn run_conversation(
    conversation: &Conversation<'_>,
    mut on_line: impl FnMut(&str),
) -> Result<Vec<u8>, Error> {
    let mut child = start_claude(conversation).await?;
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| Error::Launch(io::Error::other("no stdout to read the answer from")))?;
    let mut lines = BufReader::new(stdout).lines();
    let started = Instant::now();
    let mut watch = Watch::new(conversation.limits);
    loop {
        // Waits for the next line until the deadline; `next_line` loses nothing when the wait
        // is given up (it is cancel-safe).
        let (deadline, expiry) = watch.deadline();
        let left = deadline.saturating_sub(started.elapsed());
        let Ok(next) = tokio::time::timeout(left, lines.next_line()).await else {
            return Err(Error::Stopped(expiry));
        };
        let Some(line) = next.map_err(Error::Launch)? else {
            break;
        };
        watch.hear(&line, started.elapsed());
        on_line(&line);
    }
    let output = child.wait_with_output().await.map_err(Error::Launch)?;
    Ok(output.stderr)
}

/// Starts `claude` with the conversation's arguments and writes its message to its stdin, for
/// [`run_conversation`] to read its output as it streams. From the app's knowledge folder
/// (`workspace`), so no project's files or CLAUDE.md come in and the only files at hand are the
/// material; a chat's sessions are kept under that folder, which stays put between runs.
async fn start_claude(conversation: &Conversation<'_>) -> Result<Child, Error> {
    let program = find_claude().ok_or(Error::NotInstalled)?;
    let mut child = claude_command(&program)
        .args(conversation.arguments)
        .current_dir(conversation.workspace)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        // Abandoning the answer (a timeout) also stops the process.
        .kill_on_drop(true)
        .spawn()
        .map_err(Error::Launch)?;

    // Claude Code reads the whole message before it answers, so writing it all first cannot
    // deadlock on a full output pipe. Dropping stdin closes it: the end of the message.
    let mut stdin = child
        .stdin
        .take()
        .ok_or_else(|| Error::Launch(io::Error::other("no stdin to write the prompt to")))?;
    stdin
        .write_all(conversation.stdin.as_bytes())
        .await
        .map_err(Error::Launch)?;
    drop(stdin);
    Ok(child)
}

/// A message as Claude Code reads it on stdin with `--input-format stream-json`: one user
/// message, its text then each image, as the Anthropic API takes them, ending the line.
///
/// ```json
/// {"type":"user","message":{"role":"user","content":[
///   {"type":"text","text":"# The lead …"},
///   {"type":"image","source":{"type":"base64","media_type":"image/jpeg","data":"/9j/4AAQ…"}}]}}
/// ```
pub(super) fn stdin_message(prompt: &str, images: &[Picture]) -> String {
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

/// A system prompt in a file of its own, which Claude Code reads with `--system-prompt-file`
/// instead of taking it as an argument. Windows caps a whole command line at 32,767 characters,
/// and a strategy, its skills and the list of the user's material can pass that alone, failing
/// every run with "The filename or extension is too long. (os error 206)".
///
/// Each run gets its own file, e.g. `/var/folders/…/T/xsocial-prompt-6f1c…e2.md`, in the
/// system's temporary folder. On macOS and Linux only this user can read it (Windows' temporary
/// folder is the user's own already). The file is removed when this is dropped, after the run.
pub(super) struct SystemPromptFile {
    /// Where the file is.
    path: PathBuf,
}

impl SystemPromptFile {
    /// Writes `text` to a new file of its own.
    pub(super) async fn write(text: &str) -> io::Result<Self> {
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
    pub(super) fn path_argument(&self) -> String {
        self.path.display().to_string()
    }
}

impl Drop for SystemPromptFile {
    /// Best effort: a file left behind sits in the temporary folder, which the system clears.
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // A prompt past Windows' 32,767-character command line, as a strategy in Arabic and a long
    // list of material make it: written whole, readable by this user only, removed once dropped.
    #[tokio::test]
    async fn keeps_the_system_prompt_in_a_file_only_while_it_runs() {
        let text = "اكتب بإيجاز. ".repeat(4_000);
        assert!(text.chars().count() > 32_767);

        let prompt = SystemPromptFile::write(&text).await.unwrap();
        let path = PathBuf::from(prompt.path_argument());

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
    fn sends_the_message_as_one_line_its_text_then_its_images() {
        let photo = Picture {
            media_type: "image/jpeg",
            data: "/9j/4AAQ".to_string(),
        };

        let line = stdin_message("# The lead", &[photo]);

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
}
