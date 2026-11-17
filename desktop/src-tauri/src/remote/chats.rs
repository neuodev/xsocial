//! The member's chats with the Xsocial agent, on the API (api/src/chats.rs): this desktop runs
//! the agent in Claude Code (assistant.rs) and records each message, each tool call and the
//! session it answers in, for every one of the member's desktops to show.

use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::cloud::segment;
use crate::images::Sent;
use crate::models::chats::Chat;
use crate::models::messages::{Attachment, Compacted, Message, PageRef, Role, ToolStatus};
use crate::remote::{Remote, query};
use crate::state::Error;
use crate::uploads::FileToSend;

/// A chat with its messages, in order, and the session it is answered in.
#[derive(Debug, Deserialize)]
pub struct Shown {
    pub chat: Chat,
    pub messages: Vec<Message>,
    pub session: Option<Session>,
}

/// A chat's Claude Code session, and the desktop it is on, as the desktop names itself.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Session {
    pub id: String,
    pub device: String,
}

#[derive(Deserialize)]
struct Chats {
    chats: Vec<Chat>,
}

/// What a reader of a chat already has, to read only what changed since: the window's and the
/// extension's chat as each answer and tool call comes.
#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ChatSince {
    /// The id of the last message it has; none for none, which reads them all.
    pub after: Option<String>,
    /// The ids of the messages it has that may have changed since: its tool calls still
    /// running. At most 100.
    #[serde(default)]
    pub refresh: Vec<String>,
}

/// What changed in a chat, as the API answers it: the chat as it stands (its title), and the
/// messages after the last read and those asked for again.
#[derive(Debug, Deserialize)]
pub struct Changed {
    pub chat: Chat,
    pub messages: Vec<Message>,
}

/// A message about to be added to a chat.
pub struct Said<'a> {
    pub role: Role,
    pub text: &'a str,
    pub proposal: Option<&'a str>,
    pub page: Option<&'a PageRef>,
    /// The images sent with it, each its type and bytes in base64.
    pub images: &'a [Sent],
    /// The files sent with it, in order, each its name, type and bytes in base64.
    pub files: &'a [FileToSend],
    /// What it references, each as it stands now, kept with it.
    pub attachments: &'a [Attachment],
    /// For a compaction (its text the summary): the tokens before and after; none for any other.
    pub compacted: Option<Compacted>,
}

/// How a tool call ended.
pub struct Ended<'a> {
    pub status: ToolStatus,
    /// What it returned, as text: its JSON, or why it failed.
    pub output: &'a str,
    /// The proposal it was about, shown as its card.
    pub proposal: Option<&'a str>,
    /// What it made or read (the post `create_publication` drafted), each as it stands now.
    pub attachments: &'a [Attachment],
}

/// An image sent with a message, its bytes in base64.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Image {
    pub media_type: String,
    pub data: String,
}

impl Remote {
    /// The member's chats, the latest written in first.
    pub async fn chats(&self) -> Result<Vec<Chat>, Error> {
        let list: Chats = self.get("/chats").await?;
        Ok(list.chats)
    }

    /// Starts an empty chat.
    pub async fn start_chat(&self) -> Result<Chat, Error> {
        self.post("/chats", json!({})).await
    }

    /// The chat `id` with its messages; `None` for none of the member's.
    pub async fn chat(&self, id: &str) -> Result<Option<Shown>, Error> {
        self.maybe(&format!("/chats/{}", segment(id))).await
    }

    /// What changed in the chat `id` since a reader last read it (`since`): the messages after
    /// the last it has, and those it names to read again as they stand now. `None` for none of
    /// the member's (deleted meanwhile).
    pub async fn chat_changes(
        &self,
        id: &str,
        since: &ChatSince,
    ) -> Result<Option<Changed>, Error> {
        let path = query(
            &format!("/chats/{}/messages", segment(id)),
            &[
                ("after", since.after.clone()),
                (
                    "refresh",
                    (!since.refresh.is_empty()).then(|| since.refresh.join(",")),
                ),
            ],
        );
        self.maybe(&path).await
    }

    /// Deletes the chat `id`; false for none.
    pub async fn delete_chat(&self, id: &str) -> Result<bool, Error> {
        self.removed(&format!("/chats/{}", segment(id))).await
    }

    /// Keeps `session`, on `device`, as the one the chat `id` is answered in.
    pub async fn set_session(&self, id: &str, session: &str, device: &str) -> Result<(), Error> {
        let path = format!("/chats/{}/session", segment(id));
        self.done(
            reqwest::Method::PUT,
            &path,
            json!({ "id": session, "device": device }),
        )
        .await
    }

    /// Adds `said` to the chat `id`: the member's message (which titles a chat with none), the
    /// agent's answer, or why it could not answer.
    pub async fn say(&self, id: &str, said: &Said<'_>) -> Result<Message, Error> {
        let body = json!({
            "role": said.role,
            "text": said.text,
            "proposalId": said.proposal,
            "page": said.page,
            "images": said.images,
            "files": said.files,
            "attachments": said.attachments,
            "compacted": said.compacted,
        });
        self.post(&format!("/chats/{}/messages", segment(id)), body)
            .await
    }

    /// Records the agent calling the tool `name` with `input`, running.
    pub async fn call_tool(&self, id: &str, name: &str, input: &Value) -> Result<Message, Error> {
        let body = json!({ "name": name, "input": input });
        self.post(&format!("/chats/{}/tools", segment(id)), body)
            .await
    }

    /// Ends the tool call `id` with how it ended: its status, what it returned, the proposal it
    /// was about and what it made or read, kept as it stood (`Ended`).
    pub async fn end_tool(&self, id: &str, ended: &Ended<'_>) -> Result<(), Error> {
        let body = json!({
            "status": ended.status,
            "output": ended.output,
            "proposalId": ended.proposal,
            "attachments": ended.attachments,
        });
        self.done(
            reqwest::Method::PUT,
            &format!("/messages/{}/tool", segment(id)),
            body,
        )
        .await
    }

    /// An image sent with one of the member's messages; `None` for none.
    pub async fn image(&self, id: &str) -> Result<Option<Image>, Error> {
        self.maybe(&format!("/images/{}", segment(id))).await
    }

    /// A file sent with one of the member's messages: its name, type and bytes in base64, as it
    /// was sent; `None` for none.
    pub async fn message_file(&self, id: &str) -> Result<Option<FileToSend>, Error> {
        self.maybe(&format!("/message-files/{}", segment(id))).await
    }
}
