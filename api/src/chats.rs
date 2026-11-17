//! Each member's chats with the Xsocial agent (routes.rs): the agent runs on the member's
//! desktop, in Claude Code, which keeps each chat's session there; the chats, their messages and
//! the images sent with them are kept here, for every one of the member's desktops to show.
//! Every route enters the org first (orgs.rs, `enter`); a chat, a message or an image of another
//! member's is a 404, as if there were none.
//!
//! ```text
//! GET    /v1/orgs/<org>/chats                   { "chats": [{ "id", "title", … }] }
//! POST   /v1/orgs/<org>/chats                   an empty chat
//! GET    /v1/orgs/<org>/chats/<id>              { "chat", "messages", "session" }
//! GET    /v1/orgs/<org>/chats/<id>/messages?after=<id>&refresh=<id>,<id>
//!                                               { "chat", "messages": [what changed since] }
//! DELETE /v1/orgs/<org>/chats/<id>
//! PUT    /v1/orgs/<org>/chats/<id>/session      { "id": "…", "device": "Jane's Mac" }
//! POST   /v1/orgs/<org>/chats/<id>/messages     { "role": "user", "text": "Hi", "images": […],
//!                                                 "attachments": [{ "kind": "idea", … }] }
//!                                               or { "role": "compaction", "text": "<summary>",
//!                                                 "compacted": { "before": 26666, "after": 6760 } }
//! POST   /v1/orgs/<org>/chats/<id>/tools       { "name": "list_leads", "input": {…} }
//! PUT    /v1/orgs/<org>/messages/<id>/tool      { "status": "done", "output": "…",
//!                                                 "attachments": [{ "kind": "publication", … }] }
//! GET    /v1/orgs/<org>/images/<id>             { "mediaType": "image/png", "data": "iVBO…" }
//! ```

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use futures_util::future::join3;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use worker::{Request, Response};
use xsocial_core::messages::{
    Attachment, Compacted, IMAGE_TYPES, MAX_ATTACHMENTS, Role, ToolStatus,
};

use crate::Call;
use crate::http::{self, Refusal};
use crate::models::chats::{
    Chat, Finished, Message, NewMessage, PageRef, SentFile, Session, Since,
};
use crate::orgs::{self, Entered};
use crate::random;

/// The most images a message carries, and the most bytes each holds (desktop/src-tauri/src/
/// images.rs, `MAX_SENT` and `MAX_SENT_BYTES`).
const MAX_IMAGES: usize = 10;
const MAX_IMAGE_BYTES: usize = 700 * 1024;

/// The most files a message carries, and the most bytes each holds: 10 MB, a long PDF or a
/// deck, which a request carries as about 13.3 MB of base64 (4 characters each 3 bytes).
const MAX_FILES: usize = 10;
const MAX_FILE_BYTES: usize = 10 * 1024 * 1024;

/// The longest file name kept, in characters (0029_message_files.sql).
const MAX_FILE_NAME: usize = 200;

/// The longest message, and the longest a tool's output is kept, in characters.
const MAX_TEXT: usize = 100_000;

#[derive(Serialize)]
struct Chats {
    chats: Vec<Chat>,
}

/// A chat with its messages, and its session, if it has one.
#[derive(Serialize)]
struct Shown {
    chat: Chat,
    messages: Vec<Message>,
    session: Option<Session>,
}

/// `POST /v1/orgs/<org>/chats/<id>/messages`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Written {
    /// `user`, `claude`, `error` or `compaction`; a tool's calls go through `/tools`.
    role: Role,
    text: String,
    #[serde(default)]
    proposal_id: Option<String>,
    #[serde(default)]
    page: Option<PageRef>,
    #[serde(default)]
    images: Vec<Image>,
    /// The files sent with it, in order, which its text names inline by their place
    /// (`@[Q3 deck.pdf](file:0)`); at most 10, each at most 10 MB.
    #[serde(default)]
    files: Vec<File>,
    /// What it references, as each stood when sent (core's `Attachment`): snapshots, at most 10,
    /// which its text names inline (`@[Why we hire slowly](idea:530e…)`).
    #[serde(default)]
    attachments: Vec<Attachment>,
    /// For a compaction (its text the summary), the tokens the chat held before and after:
    /// `{ "before": 26666, "after": 6760 }`; for it alone.
    #[serde(default)]
    compacted: Option<Compacted>,
}

/// An image sent with a message: its type and its bytes in base64.
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Image {
    media_type: String,
    data: String,
}

/// A file sent with a message, or read back: its name, its type and its bytes in base64.
/// `{ "name": "Q3 deck.pdf", "mediaType": "application/pdf", "data": "JVBERi0…" }`
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct File {
    name: String,
    media_type: String,
    data: String,
}

/// `POST /v1/orgs/<org>/chats/<id>/tools`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Called {
    name: String,
    input: Value,
}

/// `PUT /v1/orgs/<org>/messages/<id>/tool`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Ended {
    status: ToolStatus,
    output: String,
    #[serde(default)]
    proposal_id: Option<String>,
    /// What the tool made or read, as each stood then (a post the agent drafted), shown as its
    /// card; none for most.
    #[serde(default)]
    attachments: Vec<Attachment>,
}

/// `GET /v1/orgs/<org>/chats`: the member's chats, the latest written in first.
pub async fn list(org: &str, request: &mut Request, call: &Call<'_>) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    let chats = call.db.chats().of_member(org, &entered.user).await?;
    Ok(http::json(200, &Chats { chats })?)
}

/// `POST /v1/orgs/<org>/chats`: starts an empty chat.
pub async fn start(org: &str, request: &mut Request, call: &Call<'_>) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    let chat = call
        .db
        .chats()
        .start(org, &entered.user, &random::id()?, call.now)
        .await?;
    Ok(http::json(201, &chat)?)
}

/// `GET /v1/orgs/<org>/chats/<id>`: a chat with its messages, in order, and its session.
pub async fn show(
    org: &str,
    id: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    let chats = call.db.chats();
    // The chat, its messages and its session read at once; nothing of them answered unless the
    // chat is the user's own.
    let (chat, messages, session) = join3(
        own(call, &entered, org, id),
        chats.messages(org, id),
        chats.session(org, id),
    )
    .await;
    let chat = chat?;
    let shown = Shown {
        messages: messages?,
        session: session?,
        chat,
    };
    Ok(http::json(200, &shown)?)
}

/// The most messages a reader names to read again at once (`refresh`): its tool calls still
/// running, a few at a time.
const MAX_REFRESHED: usize = 100;

/// What changed in a chat since a reader last read it: the chat as it stands (its title, set by
/// its first message), and the messages after it.
#[derive(Serialize)]
struct Changed {
    chat: Chat,
    messages: Vec<Message>,
}

/// `GET /v1/orgs/<org>/chats/<id>/messages?after=<id>&refresh=<id>,<id>`: what changed in a chat
/// since a reader last read it: the messages after the last it has (`after`; all of them without
/// one), and those it names to read again as they stand (`refresh`: its tool calls still
/// running). A chat of 300 messages read again as a tool ends is one or two, not 300.
pub async fn messages(
    org: &str,
    id: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    let chat = own(call, &entered, org, id).await?;
    let after = http::query(request, "after")?;
    let refresh = refreshed_ids(http::query(request, "refresh")?.as_deref())?;
    let since = Since {
        after: after.as_deref(),
        refresh: &refresh,
    };
    let messages = call.db.chats().messages_since(org, id, &since).await?;
    Ok(http::json(200, &Changed { chat, messages })?)
}

/// The ids a reader names to read again, comma-separated; none for none, a 400 past
/// [`MAX_REFRESHED`].
///
/// | refresh        | ids          |
/// | -------------- | ------------ |
/// | none, ""       | []           |
/// | "t1, t2,"      | ["t1", "t2"] |
/// | 101 ids        | 400          |
fn refreshed_ids(refresh: Option<&str>) -> Result<Vec<String>, Refusal> {
    let ids: Vec<String> = refresh
        .unwrap_or_default()
        .split(',')
        .map(str::trim)
        .filter(|id| !id.is_empty())
        .map(str::to_string)
        .collect();
    if ids.len() > MAX_REFRESHED {
        return Err(Refusal::bad_request(format!(
            "Name at most {MAX_REFRESHED} messages to read again."
        )));
    }
    Ok(ids)
}

/// `DELETE /v1/orgs/<org>/chats/<id>`: deletes a chat with its messages; their images' bytes
/// stay in R2, under ids no one reaches again.
pub async fn delete(
    org: &str,
    id: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    if !call.db.chats().delete(org, &entered.user, id).await? {
        return Err(Refusal::not_found());
    }
    Ok(http::done()?)
}

/// `PUT /v1/orgs/<org>/chats/<id>/session`: the Claude Code session a desktop answers the chat
/// in, which the next message on that desktop continues.
pub async fn set_session(
    org: &str,
    id: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    let body: Session = http::body(request).await?;
    own(call, &entered, org, id).await?;
    if body.id.trim().is_empty() || body.device.trim().is_empty() {
        return Err(Refusal::bad_request("Name the session and its device."));
    }
    call.db.chats().set_session(org, id, &body).await?;
    Ok(http::done()?)
}

/// `POST /v1/orgs/<org>/chats/<id>/messages`: adds a message to a chat, its text trimmed, with
/// the images sent with it (their bytes to R2 first), and moves the chat to the top of the list;
/// a member's first message names it. A 400 for an empty text, too many images, one Claude
/// doesn't read or too big, and a page without its title or address.
pub async fn add(
    org: &str,
    id: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    let body: Written = http::body(request).await?;
    own(call, &entered, org, id).await?;
    let text = body.text.trim();
    if text.is_empty() {
        return Err(Refusal::bad_request("Write something to send."));
    }
    if text.chars().count() > MAX_TEXT || body.role == Role::Tool {
        return Err(Refusal::bad_request(
            "A message is a member's, the agent's or why it could not answer, of 100,000 characters at most.",
        ));
    }
    if let Some(page) = &body.page
        && (page.title.trim().is_empty() || page.url.trim().is_empty())
    {
        return Err(Refusal::bad_request("A page has a title and an address."));
    }
    // A compaction's tokens come with it, and with nothing else (0032's CHECKs, said here first).
    if (body.role == Role::Compaction) != body.compacted.is_some() {
        return Err(Refusal::bad_request(
            "A compaction comes with its tokens before and after, and only a compaction does.",
        ));
    }
    let images = decoded(&body.images)?;
    let files = decoded_files(&body.files)?;
    if body.attachments.len() > MAX_ATTACHMENTS {
        return Err(Refusal::bad_request(format!(
            "A message references at most {MAX_ATTACHMENTS} things."
        )));
    }

    let message_id = random::id()?;
    let mut keyed = Vec::with_capacity(images.len());
    for (bytes, media_type) in images {
        let image = random::id()?;
        call.files
            .put(image_key(org, &entered.user, &image), bytes)
            .execute()
            .await?;
        keyed.push((image, media_type));
    }
    // Each file's bytes to R2 under a new id, then the file as its message lists it.
    let mut kept: Vec<SentFile> = Vec::with_capacity(files.len());
    for (name, media_type, bytes) in files {
        let file = SentFile {
            id: random::id()?,
            name,
            media_type,
            bytes: i64::try_from(bytes.len()).unwrap_or(i64::MAX),
        };
        call.files
            .put(file_key(org, &entered.user, &file.id), bytes)
            .execute()
            .await?;
        kept.push(file);
    }
    let chats = call.db.chats();
    let new = NewMessage {
        id: &message_id,
        chat: id,
        role: body.role,
        text,
        proposal: body.proposal_id.as_deref(),
        page: body.page.as_ref(),
        tool_input: None,
        attachments: &body.attachments,
        compacted: body.compacted,
    };
    let titled = (body.role == Role::User).then_some(text);
    let mut statements = vec![
        chats.add_message(org, &new, call.now)?,
        chats.touch(org, id, titled, call.now)?,
    ];
    for (position, (image, media_type)) in keyed.iter().enumerate() {
        statements.push(chats.add_image(org, &message_id, image, position, media_type)?);
    }
    for (position, file) in kept.iter().enumerate() {
        statements.push(chats.add_file(org, &message_id, position, file)?);
    }
    call.db.batch(statements).await?;
    let message = chats
        .message(org, &message_id)
        .await?
        .ok_or_else(|| Refusal::internal("a message added was not found"))?;
    Ok(http::json(201, &message)?)
}

/// `POST /v1/orgs/<org>/chats/<id>/tools`: a tool call the agent made while answering, running
/// until it ends (`PUT /messages/<id>/tool`).
pub async fn call_tool(
    org: &str,
    id: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    let body: Called = http::body(request).await?;
    own(call, &entered, org, id).await?;
    let name = body.name.trim();
    if name.is_empty() {
        return Err(Refusal::bad_request("Name the tool."));
    }
    let message_id = random::id()?;
    let new = NewMessage {
        id: &message_id,
        chat: id,
        role: Role::Tool,
        text: name,
        proposal: body.input["proposalId"].as_str(),
        page: None,
        tool_input: Some(&body.input),
        attachments: &[],
        compacted: None,
    };
    let chats = call.db.chats();
    chats.add_message(org, &new, call.now)?.run().await?;
    let message = chats
        .message(org, &message_id)
        .await?
        .ok_or_else(|| Refusal::internal("a tool call added was not found"))?;
    Ok(http::json(201, &message)?)
}

/// `PUT /v1/orgs/<org>/messages/<id>/tool`: a tool call ended, done or failed, with what it
/// returned (cut to 100,000 characters) and the proposal it was about. A 404 for none still
/// running in a chat of the member's.
pub async fn end_tool(
    org: &str,
    id: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    let body: Ended = http::body(request).await?;
    if body.status == ToolStatus::Running {
        return Err(Refusal::bad_request("A tool call ends done or failed."));
    }
    let output: String = body.output.chars().take(MAX_TEXT).collect();
    if body.attachments.len() > MAX_ATTACHMENTS {
        return Err(Refusal::bad_request(format!(
            "A tool call keeps at most {MAX_ATTACHMENTS} things it made or read."
        )));
    }
    let finished = Finished {
        status: body.status,
        output: &output,
        proposal: body.proposal_id.as_deref(),
        attachments: &body.attachments,
    };
    if !call
        .db
        .chats()
        .finish_tool(org, &entered.user, id, &finished)
        .await?
    {
        return Err(Refusal::not_found());
    }
    Ok(http::done()?)
}

/// `GET /v1/orgs/<org>/images/<id>`: an image sent with one of the member's messages, its bytes
/// in base64.
pub async fn image(
    org: &str,
    id: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    let media_type = call
        .db
        .chats()
        .image(org, &entered.user, id)
        .await?
        .ok_or_else(Refusal::not_found)?;
    let object = call
        .files
        .get(image_key(org, &entered.user, id))
        .execute()
        .await?
        .ok_or_else(Refusal::not_found)?;
    let bytes = match object.body() {
        Some(body) => body.bytes().await?,
        None => Vec::new(),
    };
    let image = Image {
        media_type,
        data: STANDARD.encode(bytes),
    };
    Ok(http::json(200, &image)?)
}

/// `GET /v1/orgs/<org>/message-files/<id>`: a file sent with one of the member's messages: its
/// name, type and bytes in base64, for the desktop that answers to write where Claude reads it.
pub async fn file(
    org: &str,
    id: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    let listed = call
        .db
        .chats()
        .file(org, &entered.user, id)
        .await?
        .ok_or_else(Refusal::not_found)?;
    let object = call
        .files
        .get(file_key(org, &entered.user, id))
        .execute()
        .await?
        .ok_or_else(Refusal::not_found)?;
    let bytes = match object.body() {
        Some(body) => body.bytes().await?,
        None => Vec::new(),
    };
    let file = File {
        name: listed.name,
        media_type: listed.media_type,
        data: STANDARD.encode(bytes),
    };
    Ok(http::json(200, &file)?)
}

// --- What the actions share -----------------------------------------------------------------

/// Where an image's bytes are in R2: `orgs/<org>/members/<member>/images/<id>`.
pub fn image_key(org: &str, member: &str, id: &str) -> String {
    format!("orgs/{org}/members/{member}/images/{id}")
}

/// Where a file sent with a message keeps its bytes in R2:
/// `orgs/<org>/members/<member>/files/<id>`.
pub fn file_key(org: &str, member: &str, id: &str) -> String {
    format!("orgs/{org}/members/{member}/files/{id}")
}

/// The member's chat `id`; a 404 for another's, or none.
async fn own(call: &Call<'_>, entered: &Entered, org: &str, id: &str) -> Result<Chat, Refusal> {
    call.db
        .chats()
        .get(org, &entered.user, id)
        .await?
        .ok_or_else(Refusal::not_found)
}

/// The files sent, decoded: each's name (trimmed), type and bytes; a 400 naming the first that
/// won't do: more than 10, a name that is blank, too long or names a folder, a type left blank,
/// data that isn't base64, or bytes that are none or over 10 MB.
///
/// | sent                                         | answer                                     |
/// | -------------------------------------------- | ------------------------------------------ |
/// | `" Q3 deck.pdf "`, application/pdf, 482 KB   | `("Q3 deck.pdf", "application/pdf", …)`    |
/// | `"notes/q3.md"`, `".."`                      | 400 "File 1's name names a folder."        |
/// | 11 files                                     | 400 "A message carries at most 10 files."  |
fn decoded_files(files: &[File]) -> Result<Vec<(String, String, Vec<u8>)>, Refusal> {
    if files.len() > MAX_FILES {
        return Err(Refusal::bad_request(format!(
            "A message carries at most {MAX_FILES} files."
        )));
    }
    files
        .iter()
        .zip(1..)
        .map(|(file, number)| {
            let name = file.name.trim();
            if name.is_empty() || name.chars().count() > MAX_FILE_NAME {
                return Err(Refusal::bad_request(format!(
                    "File {number}'s name is blank, or over {MAX_FILE_NAME} characters."
                )));
            }
            if name.contains(['/', '\\']) || name == "." || name == ".." {
                return Err(Refusal::bad_request(format!(
                    "File {number}'s name names a folder."
                )));
            }
            let media_type = file.media_type.trim();
            if media_type.is_empty() {
                return Err(Refusal::bad_request(format!("File {number} has no type.")));
            }
            let bytes = STANDARD
                .decode(&file.data)
                .map_err(|_| Refusal::bad_request(format!("File {number} is not valid base64.")))?;
            if bytes.is_empty() || bytes.len() > MAX_FILE_BYTES {
                return Err(Refusal::bad_request(format!(
                    "File {number} is empty, or over 10 MB."
                )));
            }
            Ok((name.to_string(), media_type.to_string(), bytes))
        })
        .collect()
}

/// The images sent, decoded: each's bytes and type; a 400 naming the first that won't do.
fn decoded(images: &[Image]) -> Result<Vec<(Vec<u8>, String)>, Refusal> {
    if images.len() > MAX_IMAGES {
        return Err(Refusal::bad_request(format!(
            "A message carries at most {MAX_IMAGES} images."
        )));
    }
    images
        .iter()
        .zip(1..)
        .map(|(image, number)| {
            if !IMAGE_TYPES.contains(&image.media_type.as_str()) {
                return Err(Refusal::bad_request(format!(
                    "Image {number} is {}: Claude reads JPEG, PNG, GIF and WebP.",
                    image.media_type
                )));
            }
            let bytes = STANDARD.decode(&image.data).map_err(|_| {
                Refusal::bad_request(format!("Image {number} is not valid base64."))
            })?;
            if bytes.is_empty() || bytes.len() > MAX_IMAGE_BYTES {
                return Err(Refusal::bad_request(format!(
                    "Image {number} is empty, or over 700 KB."
                )));
            }
            Ok((bytes, image.media_type.clone()))
        })
        .collect()
}
