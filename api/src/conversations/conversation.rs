//! Reading the org's conversations (routes.rs, docs/chat.md §2), and what every conversation's
//! route does first: entering the org, then the conversation, which is a 404 to a member who
//! doesn't see it (rules.rs, `is_visible`), as if there were none.
//!
//! ```text
//! GET /v1/orgs/<org>/conversations              { "conversations": [Conversation] }   one's own
//! GET /v1/orgs/<org>/conversations/channels     { "channels": [Conversation] }        to browse
//! GET /v1/orgs/<org>/conversations/<id>         Conversation
//! ```

use serde::Serialize;
use worker::{Request, Response};
use xsocial_core::conversations::conversation::Conversation;
use xsocial_core::ids::{OrgId, UserId};

use super::rules::{Asker, is_visible};
use crate::Call;
use crate::http::{self, Refusal};
use crate::ids::{parse_conversation_id, parse_org_id, parse_user_id};
use crate::models::conversations::conversation::OrgConversation;
use crate::models::members::Role;
use crate::orgs;

/// The org and the conversation a route's path names: `acme` and `c1` in
/// `/v1/orgs/acme/conversations/c1/join`.
pub struct ConversationPath<'a> {
    pub org: &'a str,
    pub conversation: &'a str,
}

/// A member in the org's chat: the org, who they are, and whether they are one of its admins.
pub struct ChatMember {
    pub org: OrgId,
    pub member: UserId,
    pub is_admin: bool,
}

impl ChatMember {
    /// Who asks for a change, for rules.rs's `check_change`.
    pub fn build_asker(&self) -> Asker<'_> {
        Asker {
            member: &self.member,
            is_admin: self.is_admin,
        }
    }
}

/// A conversation as the member who entered it sees it.
pub struct EnteredConversation {
    pub chat_member: ChatMember,
    pub conversation: Conversation,
}

impl EnteredConversation {
    /// The conversation in its org, for a query about it.
    pub fn build_org_conversation(&self) -> OrgConversation<'_> {
        OrgConversation {
            org: &self.chat_member.org,
            id: &self.conversation.id,
        }
    }
}

#[derive(Serialize)]
struct ConversationList {
    conversations: Vec<Conversation>,
}

#[derive(Serialize)]
struct ChannelList {
    channels: Vec<Conversation>,
}

/// `GET /v1/orgs/<org>/conversations`: the conversations the member is in, for their sidebar:
/// channels by name, then DMs.
pub async fn list_joined_conversations(
    org: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let chat_member = enter_chat(org, request, call).await?;
    let conversations = call
        .db
        .conversations()
        .list_joined_conversations(&chat_member.org, &chat_member.member)
        .await?;
    Ok(http::json(200, &ConversationList { conversations })?)
}

/// `GET /v1/orgs/<org>/conversations/channels`: the channels the member may browse, by name:
/// every public one, joined or not, and the private ones they are in.
pub async fn list_browsable_channels(
    org: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let chat_member = enter_chat(org, request, call).await?;
    let channels = call
        .db
        .conversations()
        .list_browsable_channels(&chat_member.org, &chat_member.member)
        .await?;
    Ok(http::json(200, &ChannelList { channels })?)
}

/// `GET /v1/orgs/<org>/conversations/<id>`: one conversation the member sees.
pub async fn read_conversation(
    path: &ConversationPath<'_>,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = enter_conversation(path, request, call).await?;
    Ok(http::json(200, &entered.conversation)?)
}

/// `GET /v1/orgs/<org>/conversations/unread`: what the member hasn't read yet: each conversation
/// with unread messages or mentions, and each followed thread with unread replies.
pub async fn list_unread(
    org: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let chat_member = enter_chat(org, request, call).await?;
    let unread = call
        .db
        .conversation_unread()
        .count_unread(&chat_member.org, &chat_member.member)
        .await?;
    Ok(http::json(200, &unread)?)
}

/// Enters the org's chat as the signed-in member: a 401 when signed out, a 404 outside the org
/// (orgs.rs, `enter`).
pub async fn enter_chat(
    org: &str,
    request: &Request,
    call: &Call<'_>,
) -> Result<ChatMember, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    Ok(ChatMember {
        org: parse_org_id(org)?,
        member: parse_user_id(&entered.user)?,
        is_admin: entered.role == Role::Admin,
    })
}

/// Enters the conversation `path` names as the signed-in member: a 404 for one their org has
/// none of, or one they don't see.
pub async fn enter_conversation(
    path: &ConversationPath<'_>,
    request: &Request,
    call: &Call<'_>,
) -> Result<EnteredConversation, Refusal> {
    let chat_member = enter_chat(path.org, request, call).await?;
    let conversation_id = parse_conversation_id(path.conversation)?;
    let conversation = call
        .db
        .conversations()
        .read_conversation(&OrgConversation {
            org: &chat_member.org,
            id: &conversation_id,
        })
        .await?
        .filter(|conversation| is_visible(conversation, &chat_member.member))
        .ok_or_else(Refusal::not_found)?;
    Ok(EnteredConversation {
        chat_member,
        conversation,
    })
}

/// Reads the conversation `entered` again, after a change to it: a 404 should it be gone since.
pub async fn reread_conversation(
    entered: &EnteredConversation,
    call: &Call<'_>,
) -> Result<Conversation, Refusal> {
    call.db
        .conversations()
        .read_conversation(&entered.build_org_conversation())
        .await?
        .ok_or_else(Refusal::not_found)
}
