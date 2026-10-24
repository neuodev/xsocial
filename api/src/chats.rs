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
//! DELETE /v1/orgs/<org>/chats/<id>
//! PUT    /v1/orgs/<org>/chats/<id>/session      { "id": "…", "device": "Jane's Mac" }
//! POST   /v1/orgs/<org>/chats/<id>/messages     { "role": "user", "text": "Hi", "images": […],
//!                                                 "attachments": [{ "kind": "idea", … }] }
//! POST   /v1/orgs/<org>/chats/<id>/tools        { "name": "list_leads", "input": {…} }
//! PUT    /v1/orgs/<org>/messages/<id>/tool      { "status": "done", "output": "…",
//!                                                 "attachments": [{ "kind": "publication", … }] }
//! GET    /v1/orgs/<org>/images/<id>             { "mediaType": "image/png", "data": "iVBO…" }
//! ```

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use worker::{Request, Response};
use xsocial_core::messages::{Attachment, IMAGE_TYPES, MAX_ATTACHMENTS, Role, ToolStatus};

use crate::Call;
use crate::http::{self, Refusal};
use crate::models::chats::{Chat, Finished, Message, NewMessage, PageRef, Session};
use crate::orgs::{self, Entered};
use crate::random;

/// The most images a message carries, and the most bytes each holds (desktop/src-tauri/src/
/// images.rs, `MAX_SENT` and `MAX_SENT_BYTES`).
const MAX_IMAGES: usize = 10;
const MAX_IMAGE_BYTES: usize = 700 * 1024;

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
    /// `user`, `claude` or `error`; a tool's calls go through `/tools`.
    role: Role,
    text: String,
    #[serde(default)]
    proposal_id: Option<String>,
    #[serde(default)]
    page: Option<PageRef>,
    #[serde(default)]
    images: Vec<Image>,
    /// What it references, as each stood when sent (core's `Attachment`): snapshots, at most 10,
    /// which its text names inline (`@[Why we hire slowly](idea:530e…)`).
    #[serde(default)]
    attachments: Vec<Attachment>,
}

/// An image sent with a message: its type and its bytes in base64.
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Image {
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
    let chat = own(call, &entered, org, id).await?;
    let chats = call.db.chats();
    let shown = Shown {
        messages: chats.messages(org, id).await?,
        session: chats.session(org, id).await?,
        chat,
    };
    Ok(http::json(200, &shown)?)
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
    let images = decoded(&body.images)?;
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
    };
    let titled = (body.role == Role::User).then_some(text);
    let mut statements = vec![
        chats.add_message(org, &new, call.now)?,
        chats.touch(org, id, titled, call.now)?,
    ];
    for (position, (image, media_type)) in keyed.iter().enumerate() {
        statements.push(chats.add_image(org, &message_id, image, position, media_type)?);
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

// --- What the actions share -----------------------------------------------------------------

/// Where an image's bytes are in R2: `orgs/<org>/members/<member>/images/<id>`.
pub fn image_key(org: &str, member: &str, id: &str) -> String {
    format!("orgs/{org}/members/{member}/images/{id}")
}

/// The member's chat `id`; a 404 for another's, or none.
async fn own(call: &Call<'_>, entered: &Entered, org: &str, id: &str) -> Result<Chat, Refusal> {
    call.db
        .chats()
        .get(org, &entered.user, id)
        .await?
        .ok_or_else(Refusal::not_found)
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
