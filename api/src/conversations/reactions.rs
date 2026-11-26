//! Reactions on the org's chat messages (routes.rs, docs/chat.md §3, §6): a member of the
//! conversation gives an emoji to a message, or takes back their own, told to its readers.
//!
//! ```text
//! POST   …/conversations/<id>/messages/<message>/reactions           { "emoji": "👍" } → 204
//! DELETE …/conversations/<id>/messages/<message>/reactions?emoji=👍   → 204
//! ```

use serde::Deserialize;
use worker::{Request, Response};
use xsocial_core::conversations::live::ChatEvent;

use super::conversation::{ConversationPath, enter_conversation};
use super::messages::MessagePath;
use super::rules::{check_writing, clean_emoji};
use crate::Call;
use crate::http::{self, Refusal};
use crate::ids::parse_message_id;
use crate::models::conversations::messages::OrgMessage;
use crate::models::conversations::reactions::GivenReaction;
use crate::object::chat::{ChatDelivery, Recipients, deliver_chat};

/// `POST …/reactions`: the emoji to give.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ReactionToGive {
    emoji: String,
}

/// Whether a reaction is given or taken back.
#[derive(Clone, Copy, PartialEq, Eq)]
enum ReactionChange {
    Give,
    TakeBack,
}

/// What a member asks of a reaction: on which message, which emoji as they typed it, and
/// whether to give it or take it back.
struct ReactionAsked<'a> {
    path: &'a MessagePath<'a>,
    typed_emoji: &'a str,
    change: ReactionChange,
}

/// `POST /v1/orgs/<org>/conversations/<id>/messages/<message>/reactions`: gives an emoji to a
/// message, by a member of its conversation; giving it again changes nothing.
pub async fn add_reaction(
    path: &MessagePath<'_>,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let body: ReactionToGive = http::body(request).await?;
    let asked = ReactionAsked {
        path,
        typed_emoji: &body.emoji,
        change: ReactionChange::Give,
    };
    change_reaction(&asked, request, call).await
}

/// `DELETE /v1/orgs/<org>/conversations/<id>/messages/<message>/reactions?emoji=`: takes back
/// the member's emoji on a message; taking back one never given changes nothing.
pub async fn remove_reaction(
    path: &MessagePath<'_>,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let emoji = http::query(request, "emoji")?.unwrap_or_default();
    let asked = ReactionAsked {
        path,
        typed_emoji: &emoji,
        change: ReactionChange::TakeBack,
    };
    change_reaction(&asked, request, call).await
}

/// Gives or takes back the emoji `asked` names on its message, and tells the conversation's
/// readers when it changed: a 404 for no such message in it, a 400 for no emoji, a 403 for
/// someone not in the conversation.
async fn change_reaction(
    asked: &ReactionAsked<'_>,
    request: &Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let path = asked.path;
    let typed_emoji = asked.typed_emoji;
    let change = asked.change;
    let conversation_path = ConversationPath {
        org: path.org,
        conversation: path.conversation,
    };
    let entered = enter_conversation(&conversation_path, request, call).await?;
    let member = &entered.chat_member.member;
    check_writing(&entered.conversation, member)?;
    let emoji = clean_emoji(typed_emoji)?;
    let message_id = parse_message_id(path.message)?;
    let org = &entered.chat_member.org;
    let message = OrgMessage {
        org,
        id: &message_id,
    };
    let is_in_conversation = call
        .db
        .conversation_messages()
        .read_message(&message)
        .await?
        .is_some_and(|read| read.conversation == entered.conversation.id);
    if !is_in_conversation {
        return Err(Refusal::not_found());
    }

    let reaction = GivenReaction {
        message: &message,
        member,
        emoji: &emoji,
    };
    let reactions = call.db.conversation_reactions();
    let is_changed = match change {
        ReactionChange::Give => reactions.add_reaction(&reaction, call.now).await?,
        ReactionChange::TakeBack => reactions.remove_reaction(&reaction).await?,
    };
    if is_changed {
        let conversation = entered.conversation.id.clone();
        let event = match change {
            ReactionChange::Give => ChatEvent::ReactionAdded {
                conversation,
                message: message_id.clone(),
                member: member.clone(),
                emoji,
            },
            ReactionChange::TakeBack => ChatEvent::ReactionRemoved {
                conversation,
                message: message_id.clone(),
                member: member.clone(),
                emoji,
            },
        };
        let delivery = ChatDelivery {
            recipients: Recipients::find_readers(&entered.conversation),
            events: vec![event],
        };
        deliver_chat(call, org, &delivery).await;
    }
    Ok(http::done()?)
}
