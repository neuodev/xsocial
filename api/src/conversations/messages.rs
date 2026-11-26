//! The messages in the org's conversations (routes.rs, docs/chat.md §3–§5): written, edited and
//! deleted by their authors, paged newest first, a thread's replies oldest first, and how far a
//! member read. Each change is saved, then told through the org's object to those who may read
//! it (object/chat.rs): the message, and with a reply its root, whose line it changed.
//!
//! ```text
//! GET    …/conversations/<id>/messages?from=&limit=   MessagePage, the newest first
//! POST   …/conversations/<id>/messages                { "text": "Hi", "thread"?: "m1",
//!                                                       "alsoInConversation"?: true } → 201 Message
//! PUT    …/conversations/<id>/messages/<message>      { "text": "Hi!" } → Message   (its author)
//! DELETE …/conversations/<id>/messages/<message>      → 204                         (its author)
//! GET    …/conversations/<id>/threads/<root>?from=&limit=  ThreadPage, the oldest first
//! POST   …/conversations/<id>/read                    { "upTo": "m9" } → 204
//! ```

use serde::Deserialize;
use worker::{Request, Response};
use xsocial_core::conversations::live::ChatEvent;
use xsocial_core::conversations::mentions::find_mentions;
use xsocial_core::conversations::message::{Message, ThreadPage};
use xsocial_core::ids::{MessageFileId, MessageId, UserId};

use super::conversation::{ConversationPath, EnteredConversation, enter_conversation};
use super::rules::{MAX_FILES_PER_MESSAGE, check_writing, clean_message_text, resolve_mentions};
use crate::Call;
use crate::http::{self, Refusal};
use crate::ids::parse_message_id;
use crate::models::conversations::files::FilesToAttach;
use crate::models::conversations::messages::{MessagePageAsked, NewMessage, OrgMessage};
use crate::object::chat::{ChatDelivery, Recipients, deliver_chat};
use crate::random;

/// The org, conversation and message a route's path names: `acme`, `c1` and `m1` in
/// `/v1/orgs/acme/conversations/c1/messages/m1`.
pub struct MessagePath<'a> {
    pub org: &'a str,
    pub conversation: &'a str,
    pub message: &'a str,
}

impl MessagePath<'_> {
    /// The conversation part of the path, to enter it.
    fn build_conversation_path(&self) -> ConversationPath<'_> {
        ConversationPath {
            org: self.org,
            conversation: self.conversation,
        }
    }
}

/// `POST …/messages`: the message to write.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct MessageToWrite {
    /// Empty for a message of files only.
    #[serde(default)]
    text: String,
    /// The root it replies to, in its thread; none for a message in the conversation.
    #[serde(default)]
    thread: Option<MessageId>,
    /// On a reply, whether it shows in the conversation too.
    #[serde(default)]
    also_in_conversation: bool,
    /// The files it carries, uploaded before (`POST …/files`), at most 10.
    #[serde(default)]
    files: Vec<MessageFileId>,
}

/// `PUT …/messages/<message>`: the text it now says.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct MessageEdit {
    text: String,
}

/// `POST …/read`: the last message read.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ReadMark {
    up_to: MessageId,
}

/// `GET /v1/orgs/<org>/conversations/<id>/messages`: a page of the conversation's messages, the
/// newest first, from `?from=` back, for anyone who sees it (a public channel's every member).
pub async fn list_messages(
    path: &ConversationPath<'_>,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = enter_conversation(path, request, call).await?;
    let asked = http::page(request)?;
    let from = asked.from.as_deref().map(parse_message_id).transpose()?;
    let page = call
        .db
        .conversation_messages()
        .list_conversation_messages(
            &entered.build_org_conversation(),
            &MessagePageAsked {
                from: from.as_ref(),
                limit: asked.limit,
            },
        )
        .await?;
    Ok(http::json(200, &page)?)
}

/// `POST /v1/orgs/<org>/conversations/<id>/messages`: writes a message, or a reply in the thread
/// of `thread`, by one of the conversation's members, with the files they uploaded for it and
/// whom it mentions; a reply's root author, its replier and whoever it mentions follow the
/// thread. A 400 for no text and no file, a file not theirs to attach, or a reply's root that is
/// itself a reply; a 404 for a root not in the conversation. The author has read it.
pub async fn write_message(
    path: &ConversationPath<'_>,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = enter_conversation(path, request, call).await?;
    let body: MessageToWrite = http::body(request).await?;
    let author = &entered.chat_member.member;
    check_writing(&entered.conversation, author)?;
    let text = clean_message_text(&body.text, body.files.len())?;
    if body.thread.is_none() && body.also_in_conversation {
        return Err(Refusal::bad_request(
            "Only a reply is sent to the conversation too.",
        ));
    }
    let root = match &body.thread {
        Some(root_id) => Some(read_thread_root(&entered, root_id, call).await?),
        None => None,
    };

    let message_id = parse_message_id(&random::id()?)?;
    let conversation = entered.build_org_conversation();
    let attachment = FilesToAttach {
        conversation: &conversation,
        message: &message_id,
        uploader: author,
        files: &body.files,
    };
    check_attachable_files(&attachment, call).await?;
    let mentioned = find_mentioned_members(&entered, &text, call).await?;
    let new_message = NewMessage {
        conversation: &conversation,
        id: &message_id,
        author,
        thread: body.thread.as_ref(),
        text: &text,
        also_in_conversation: body.also_in_conversation,
    };
    let org = &entered.chat_member.org;
    let messages = call.db.conversation_messages();
    let written_message = OrgMessage {
        org,
        id: &message_id,
    };
    let mut statements = vec![
        messages.add_message(&new_message, call.now)?,
        call.db.conversation_files().attach_files(&attachment)?,
    ];
    statements.extend(
        call.db
            .conversation_mentions()
            .replace_mentions(&written_message, &mentioned)?,
    );
    if let Some(root) = &root {
        let root_in_org = OrgMessage { org, id: &root.id };
        statements.push(messages.recount_thread(&root_in_org)?);
        let mut followers = vec![root.author.clone(), author.clone()];
        followers.extend(mentioned.iter().cloned());
        statements.push(
            call.db
                .thread_followers()
                .follow_thread(&root_in_org, &followers)?,
        );
    }
    call.db.batch(statements).await?;
    call.db
        .conversation_members()
        .mark_read(&conversation, author, &message_id)
        .await?;

    let written = read_existing_message(&entered, &message_id, call).await?;
    let events = list_saved_events(&entered, &written, call).await?;
    tell_readers(&entered, events, call).await;
    Ok(http::json(201, &written)?)
}

/// `PUT /v1/orgs/<org>/conversations/<id>/messages/<message>`: replaces a message's text, by its
/// author; a 403 for anyone else, a 404 for one deleted.
pub async fn edit_message(
    path: &MessagePath<'_>,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = enter_conversation(&path.build_conversation_path(), request, call).await?;
    let body: MessageEdit = http::body(request).await?;
    let message_id = parse_message_id(path.message)?;
    let message = read_own_message(&entered, &message_id, call).await?;
    if message.deleted_at.is_some() {
        return Err(Refusal::not_found());
    }
    let text = clean_message_text(&body.text, message.files.len())?;
    let edited_message = OrgMessage {
        org: &entered.chat_member.org,
        id: &message_id,
    };
    call.db
        .conversation_messages()
        .edit_message(&edited_message, &text, call.now)
        .await?;
    // Whom it mentions now, the old mentions replaced.
    let mentioned = find_mentioned_members(&entered, &text, call).await?;
    let mention_statements = call
        .db
        .conversation_mentions()
        .replace_mentions(&edited_message, &mentioned)?;
    call.db.batch(Vec::from(mention_statements)).await?;

    let edited = read_existing_message(&entered, &message_id, call).await?;
    tell_readers(
        &entered,
        vec![ChatEvent::MessageSaved {
            message: edited.clone(),
        }],
        call,
    )
    .await;
    Ok(http::json(200, &edited)?)
}

/// `DELETE /v1/orgs/<org>/conversations/<id>/messages/<message>`: deletes a message, by its
/// author: a root with replies stays, "This message was deleted"; any other goes, and a reply's
/// root is recounted, going too once it is deleted with no reply left.
pub async fn delete_message(
    path: &MessagePath<'_>,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = enter_conversation(&path.build_conversation_path(), request, call).await?;
    let message_id = parse_message_id(path.message)?;
    let message = read_own_message(&entered, &message_id, call).await?;

    let org = &entered.chat_member.org;
    let messages = call.db.conversation_messages();
    let mut statements = Vec::from(messages.delete_message(
        &OrgMessage {
            org,
            id: &message_id,
        },
        call.now,
    )?);
    if let Some(root_id) = &message.thread {
        let root = OrgMessage { org, id: root_id };
        statements.push(messages.recount_thread(&root)?);
        statements.push(messages.delete_emptied_root(&root)?);
    }
    call.db.batch(statements).await?;

    let mut events = vec![read_deleted_message_event(&entered, &message, call).await?];
    if let Some(root_id) = &message.thread {
        let root = messages
            .read_message(&OrgMessage { org, id: root_id })
            .await?;
        events.push(build_root_event(&message, root_id, root));
    }
    tell_readers(&entered, events, call).await;
    Ok(http::done()?)
}

/// `GET /v1/orgs/<org>/conversations/<id>/threads/<root>`: a thread's root, and a page of its
/// replies, the oldest first, from `?from=` on; a 404 for a root not in the conversation.
pub async fn read_thread(
    path: &MessagePath<'_>,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = enter_conversation(&path.build_conversation_path(), request, call).await?;
    let root_id = parse_message_id(path.message)?;
    let root = read_thread_root(&entered, &root_id, call).await?;
    let asked = http::page(request)?;
    let from = asked.from.as_deref().map(parse_message_id).transpose()?;
    let (replies, next) = call
        .db
        .conversation_messages()
        .list_thread_replies(
            &OrgMessage {
                org: &entered.chat_member.org,
                id: &root_id,
            },
            &MessagePageAsked {
                from: from.as_ref(),
                limit: asked.limit,
            },
        )
        .await?;
    Ok(http::json(
        200,
        &ThreadPage {
            root,
            replies,
            next,
        },
    )?)
}

/// `POST /v1/orgs/<org>/conversations/<id>/read`: marks the conversation read up to a message,
/// by one of its members, and tells their other desktops; a 404 for a message not in it.
pub async fn mark_read(
    path: &ConversationPath<'_>,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = enter_conversation(path, request, call).await?;
    let body: ReadMark = http::body(request).await?;
    let reader = &entered.chat_member.member;
    let is_marked = call
        .db
        .conversation_members()
        .mark_read(&entered.build_org_conversation(), reader, &body.up_to)
        .await?;
    if !is_marked {
        return Err(Refusal::not_found());
    }
    let delivery = ChatDelivery {
        recipients: Recipients::Members {
            members: vec![reader.clone()],
        },
        events: vec![ChatEvent::MarkedRead {
            conversation: entered.conversation.id.clone(),
            thread: None,
            up_to: body.up_to,
        }],
    };
    deliver_chat(call, &entered.chat_member.org, &delivery).await;
    Ok(http::done()?)
}

/// Finds whom `text`, written by the member of `entered`, mentions in its conversation
/// (rules.rs, `resolve_mentions`), those outside the org left out.
async fn find_mentioned_members(
    entered: &EnteredConversation,
    text: &str,
    call: &Call<'_>,
) -> Result<Vec<UserId>, Refusal> {
    let mentioned = resolve_mentions(
        &entered.conversation,
        &entered.chat_member.member,
        &find_mentions(text),
    );
    let outsiders = call
        .db
        .conversation_members()
        .find_outsiders(&entered.chat_member.org, &mentioned)
        .await?;
    Ok(mentioned
        .into_iter()
        .filter(|member| !outsiders.contains(member))
        .collect())
}

/// Checks that every file of `attachment` is its uploader's to attach: at most 10, each uploaded
/// by them in its conversation and sent with no message yet; a 400 otherwise.
async fn check_attachable_files(
    attachment: &FilesToAttach<'_>,
    call: &Call<'_>,
) -> Result<(), Refusal> {
    if attachment.files.len() > MAX_FILES_PER_MESSAGE {
        return Err(Refusal::bad_request(format!(
            "A message carries {MAX_FILES_PER_MESSAGE} files at most."
        )));
    }
    let mut distinct_files = attachment.files.to_vec();
    distinct_files.sort();
    distinct_files.dedup();
    let attachable_count = call
        .db
        .conversation_files()
        .count_attachable(attachment)
        .await?;
    if attachable_count != distinct_files.len() {
        return Err(Refusal::bad_request(
            "Attach only files you uploaded here, not sent yet.",
        ));
    }
    Ok(())
}

/// Checks that `root_id` is a thread's root in the conversation `entered`, and reads it: a 404
/// for none there, a 400 for a reply, as threads don't nest.
pub(super) async fn read_thread_root(
    entered: &EnteredConversation,
    root_id: &MessageId,
    call: &Call<'_>,
) -> Result<Message, Refusal> {
    let root = read_existing_message(entered, root_id, call).await?;
    if root.thread.is_some() {
        return Err(Refusal::bad_request(
            "A reply is answered in its own thread: threads don't nest.",
        ));
    }
    Ok(root)
}

/// Reads the message `message_id` in the conversation `entered`, written by its member: a 404
/// for none there, a 403 for another's, a 409 in an archived channel.
async fn read_own_message(
    entered: &EnteredConversation,
    message_id: &MessageId,
    call: &Call<'_>,
) -> Result<Message, Refusal> {
    let message = read_existing_message(entered, message_id, call).await?;
    check_writing(&entered.conversation, &entered.chat_member.member)?;
    if message.author != entered.chat_member.member {
        return Err(Refusal::new(
            403,
            "Only who wrote a message edits or deletes it.",
        ));
    }
    Ok(message)
}

/// Reads the message `message_id` in the conversation `entered`: a 404 for none of its org's,
/// or one of another conversation.
async fn read_existing_message(
    entered: &EnteredConversation,
    message_id: &MessageId,
    call: &Call<'_>,
) -> Result<Message, Refusal> {
    call.db
        .conversation_messages()
        .read_message(&OrgMessage {
            org: &entered.chat_member.org,
            id: message_id,
        })
        .await?
        .filter(|message| message.conversation == entered.conversation.id)
        .ok_or_else(Refusal::not_found)
}

/// Lists what to tell of `written`, a message just written: it, and with a reply its root after
/// it, as recounted.
async fn list_saved_events(
    entered: &EnteredConversation,
    written: &Message,
    call: &Call<'_>,
) -> Result<Vec<ChatEvent>, Refusal> {
    let mut events = vec![ChatEvent::MessageSaved {
        message: written.clone(),
    }];
    if let Some(root_id) = &written.thread {
        let root = read_existing_message(entered, root_id, call).await?;
        events.push(ChatEvent::MessageSaved { message: root });
    }
    Ok(events)
}

/// Reads what is left of `deleted`, a message just deleted, as the event telling it: a root kept
/// with its replies is saved as deleted; any other is gone.
async fn read_deleted_message_event(
    entered: &EnteredConversation,
    deleted: &Message,
    call: &Call<'_>,
) -> Result<ChatEvent, Refusal> {
    let kept = call
        .db
        .conversation_messages()
        .read_message(&OrgMessage {
            org: &entered.chat_member.org,
            id: &deleted.id,
        })
        .await?;
    Ok(match kept {
        Some(message) => ChatEvent::MessageSaved { message },
        None => ChatEvent::MessageDeleted {
            conversation: deleted.conversation.clone(),
            message: deleted.id.clone(),
            thread: deleted.thread.clone(),
        },
    })
}

/// Builds the event telling what became of the root `root_id` of `reply`, a reply just deleted:
/// recounted, or gone with its last reply once deleted itself.
fn build_root_event(reply: &Message, root_id: &MessageId, root: Option<Message>) -> ChatEvent {
    match root {
        Some(message) => ChatEvent::MessageSaved { message },
        None => ChatEvent::MessageDeleted {
            conversation: reply.conversation.clone(),
            message: root_id.clone(),
            thread: None,
        },
    }
}

/// Tells `events` to those who may read the conversation `entered`, through its org's object.
async fn tell_readers(entered: &EnteredConversation, events: Vec<ChatEvent>, call: &Call<'_>) {
    let delivery = ChatDelivery {
        recipients: Recipients::find_readers(&entered.conversation),
        events,
    };
    deliver_chat(call, &entered.chat_member.org, &delivery).await;
}

#[cfg(test)]
mod tests {
    use super::*;
    use xsocial_core::ids::{ConversationId, UserId};

    /// A reply `id` in the thread of `root`, in the conversation c1.
    fn make_reply(id: &str, root: &str) -> Message {
        Message {
            id: MessageId::parse(id).unwrap(),
            conversation: ConversationId::parse("c1").unwrap(),
            author: UserId::parse("u1").unwrap(),
            thread: MessageId::parse(root),
            text: "Yes".to_string(),
            also_in_conversation: false,
            created_at: 1,
            edited_at: None,
            deleted_at: None,
            replies: None,
            reactions: Vec::new(),
            files: Vec::new(),
        }
    }

    #[test]
    fn tells_a_root_gone_with_its_last_reply_as_deleted() {
        let reply = make_reply("m2", "m1");
        let root_id = MessageId::parse("m1").unwrap();
        let event = build_root_event(&reply, &root_id, None);
        assert_eq!(
            event,
            ChatEvent::MessageDeleted {
                conversation: ConversationId::parse("c1").unwrap(),
                message: root_id,
                thread: None,
            }
        );
    }
}
