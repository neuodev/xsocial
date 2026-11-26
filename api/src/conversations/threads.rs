//! Following threads (routes.rs, docs/chat.md §3, §5): a member who sees a thread follows it or
//! stops, and marks how far they read it, told to their other desktops.
//!
//! ```text
//! PUT    …/conversations/<id>/threads/<root>/follow   → 204
//! DELETE …/conversations/<id>/threads/<root>/follow   → 204
//! POST   …/conversations/<id>/threads/<root>/read     { "upTo": "m9" } → 204
//! ```

use serde::Deserialize;
use worker::{Request, Response};
use xsocial_core::conversations::live::ChatEvent;
use xsocial_core::ids::MessageId;

use super::conversation::{ConversationPath, EnteredConversation, enter_conversation};
use super::messages::{MessagePath, read_thread_root};
use crate::Call;
use crate::http::{self, Refusal};
use crate::ids::parse_message_id;
use crate::models::conversations::messages::OrgMessage;
use crate::object::chat::{ChatDelivery, Recipients, deliver_chat};

/// `POST …/threads/<root>/read`: the last reply read.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ThreadReadMark {
    up_to: MessageId,
}

/// `PUT /v1/orgs/<org>/conversations/<id>/threads/<root>/follow`: follows a thread the member
/// sees; following it again changes nothing.
pub async fn follow_thread(
    path: &MessagePath<'_>,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let (entered, root_id) = enter_thread(path, request, call).await?;
    let follower = [entered.chat_member.member.clone()];
    let statement = call.db.thread_followers().follow_thread(
        &OrgMessage {
            org: &entered.chat_member.org,
            id: &root_id,
        },
        &follower,
    )?;
    call.db.batch(vec![statement]).await?;
    Ok(http::done()?)
}

/// `DELETE /v1/orgs/<org>/conversations/<id>/threads/<root>/follow`: stops following a thread;
/// a later reply of theirs, or a mention of them, follows it again.
pub async fn unfollow_thread(
    path: &MessagePath<'_>,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let (entered, root_id) = enter_thread(path, request, call).await?;
    call.db
        .thread_followers()
        .unfollow_thread(
            &OrgMessage {
                org: &entered.chat_member.org,
                id: &root_id,
            },
            &entered.chat_member.member,
        )
        .await?;
    Ok(http::done()?)
}

/// `POST /v1/orgs/<org>/conversations/<id>/threads/<root>/read`: marks a followed thread read up
/// to one of its replies, and tells the member's other desktops; a 404 for a reply not in it, or
/// a thread they don't follow.
pub async fn mark_thread_read(
    path: &MessagePath<'_>,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let (entered, root_id) = enter_thread(path, request, call).await?;
    let body: ThreadReadMark = http::body(request).await?;
    let reader = &entered.chat_member.member;
    let is_marked = call
        .db
        .thread_followers()
        .mark_thread_read(
            &OrgMessage {
                org: &entered.chat_member.org,
                id: &root_id,
            },
            reader,
            &body.up_to,
        )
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
            thread: Some(root_id),
            up_to: body.up_to,
        }],
    };
    deliver_chat(call, &entered.chat_member.org, &delivery).await;
    Ok(http::done()?)
}

/// Enters the thread `path` names: its conversation, as the member sees it, and its root's id;
/// a 404 for a root not in it, a 400 for a reply.
async fn enter_thread(
    path: &MessagePath<'_>,
    request: &Request,
    call: &Call<'_>,
) -> Result<(EnteredConversation, MessageId), Refusal> {
    let conversation_path = ConversationPath {
        org: path.org,
        conversation: path.conversation,
    };
    let entered = enter_conversation(&conversation_path, request, call).await?;
    let root_id = parse_message_id(path.message)?;
    read_thread_root(&entered, &root_id, call).await?;
    Ok((entered, root_id))
}
