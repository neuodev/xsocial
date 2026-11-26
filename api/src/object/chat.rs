//! Chat on the org's object (docs/chat.md, §4): what happened in a conversation, sent to the
//! sockets of those who may read it, and a member's typing, relayed to the conversation's others.
//! The object never reads or keeps messages: the API is their one store, and the object relays.
//!
//! ```text
//!   Worker ──POST {OBJECT}/chat {recipients, events}──> Org ──chat:{…}──> each recipient's sockets
//!   desktop ──chat:{"type":"member-typing",…}──> Org ──chat:{…member…}──> the conversation's others
//! ```
//!
//! Each socket is tagged with its member's id as it opens (object.rs, `open`), so the sockets of
//! a few members are found without reading every socket's attachment.

use std::collections::HashSet;

use serde::{Deserialize, Serialize};
use worker::{Method, Request, RequestInit, WebSocket, console_error};
use xsocial_core::conversations::access::ChannelAccess;
use xsocial_core::conversations::conversation::Conversation;
use xsocial_core::conversations::kind::ConversationKind;
use xsocial_core::conversations::live::{ChatEvent, DesktopEvent, should_relay_typing};
use xsocial_core::ids::{OrgId, UserId};

use super::{OBJECT_ADDRESS, ORG_STORAGE_KEY, Org, live, now};
use crate::Call;
use crate::ids::parse_org_id;
use crate::models::conversations::conversation::OrgConversation;

/// Whom chat's events go to: every member of the org, for a public channel, which every member
/// reads; else the members named, a private channel's or a DM's.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case", deny_unknown_fields)]
pub enum Recipients {
    Everyone,
    Members { members: Vec<UserId> },
}

impl Recipients {
    /// Finds who may read `conversation`: everyone for a public channel, else its members.
    pub fn find_readers(conversation: &Conversation) -> Recipients {
        let is_public = conversation.kind == ConversationKind::Channel
            && conversation.access == Some(ChannelAccess::Public);
        if is_public {
            return Recipients::Everyone;
        }
        Recipients::Members {
            members: conversation.members.clone(),
        }
    }

    /// Finds who is told of a change to a conversation, `before` it and `after`: its readers
    /// then and now, so one taken out of a private channel is told too, and drops it.
    pub fn find_readers_around(before: &Conversation, after: &Conversation) -> Recipients {
        match (Self::find_readers(before), Self::find_readers(after)) {
            (
                Recipients::Members { members },
                Recipients::Members {
                    members: now_members,
                },
            ) => {
                let mut readers = members;
                readers.extend(now_members);
                readers.sort();
                readers.dedup();
                Recipients::Members { members: readers }
            }
            _ => Recipients::Everyone,
        }
    }
}

/// What the Worker hands the object after a change to chat: the events, in order, and whom to.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChatDelivery {
    pub recipients: Recipients,
    pub events: Vec<ChatEvent>,
}

/// The last time the object relayed a member's typing in a conversation, by who and where:
/// `"<member> <conversation>"`. Kept in memory only: an object waking from hibernation forgets
/// it, which at worst relays one typing more.
pub(super) type TypingRelayedAtByKey = std::collections::HashMap<String, i64>;

impl Org {
    /// Sends each event of `delivery` to every socket of its recipients, in order. A socket that
    /// fails (closing as it is sent) is left to its close.
    pub(super) fn deliver_chat(&self, delivery: &ChatDelivery) {
        let sockets = self.find_sockets(&delivery.recipients);
        let socket_messages: Vec<String> = delivery
            .events
            .iter()
            .map(ChatEvent::write_socket_message)
            .collect();
        for socket in &sockets {
            for socket_message in &socket_messages {
                let _ = socket.send_with_str(socket_message);
            }
        }
    }

    /// Relays what a desktop reported on `socket`: its member typing in a conversation they are
    /// in, to its other members, at most once each 3 s. Anything else, or from someone not in
    /// the conversation, is ignored: a desktop can't fail the object by what it sends.
    pub(super) async fn relay_desktop_event(
        &self,
        socket: &WebSocket,
        event: DesktopEvent,
    ) -> worker::Result<()> {
        let DesktopEvent::MemberTyping {
            conversation,
            thread,
        } = event;
        let Some(attached) = live::attached(socket) else {
            return Ok(());
        };
        let Some(typer) = UserId::parse(&attached.member) else {
            return Ok(());
        };
        if !self.should_relay_typing_now(&typer, conversation.as_str()) {
            return Ok(());
        }
        let Some(org) = self.read_org().await? else {
            return Ok(());
        };
        let read = self
            .build_environment()?
            .db
            .conversations()
            .read_conversation(&OrgConversation {
                org: &org,
                id: &conversation,
            })
            .await?;
        let Some(typed_in) = read.filter(|typed_in| typed_in.members.contains(&typer)) else {
            return Ok(());
        };
        let others: Vec<UserId> = typed_in
            .members
            .into_iter()
            .filter(|member| *member != typer)
            .collect();
        self.deliver_chat(&ChatDelivery {
            recipients: Recipients::Members { members: others },
            events: vec![ChatEvent::MemberTyping {
                conversation,
                thread,
                member: typer,
            }],
        });
        Ok(())
    }

    /// Whether `typer`'s typing in `conversation` is relayed now, noting it when it is: the
    /// first, and then once each [`MIN_TYPING_INTERVAL_MS`](xsocial_core::conversations::live).
    fn should_relay_typing_now(&self, typer: &UserId, conversation: &str) -> bool {
        let key = format!("{typer} {conversation}");
        let now = now();
        let mut typing_relayed_at = self.typing_relayed_at.borrow_mut();
        let is_due = should_relay_typing(typing_relayed_at.get(&key).copied(), now);
        if is_due {
            typing_relayed_at.insert(key, now);
        }
        is_due
    }

    /// Finds the sockets of `recipients`: every socket held, or those tagged with each member's
    /// id, each once.
    fn find_sockets(&self, recipients: &Recipients) -> Vec<WebSocket> {
        match recipients {
            Recipients::Everyone => self.state.get_websockets(),
            Recipients::Members { members } => {
                let unique_members: HashSet<&UserId> = members.iter().collect();
                unique_members
                    .into_iter()
                    .flat_map(|member| self.state.get_websockets_with_tag(member.as_str()))
                    .collect()
            }
        }
    }

    /// Reads the org this object is, kept as its first socket opened or first change told.
    async fn read_org(&self) -> worker::Result<Option<OrgId>> {
        let org: Option<String> = self.state.storage().get(ORG_STORAGE_KEY).await?;
        org.map(|org| parse_org_id(&org)).transpose()
    }
}

/// Hands `delivery` to `org`'s object, for it to send to the sockets of its recipients. Awaited,
/// as a route has no context to leave it to; a failure is only logged, as the change is saved:
/// a desktop that missed it reads it as its socket comes back (docs/chat.md, §4).
pub async fn deliver_chat(call: &Call<'_>, org: &OrgId, delivery: &ChatDelivery) {
    if let Err(error) = send_delivery(call, org, delivery).await {
        console_error!("org {org}'s desktops weren't told of a chat event: {error}");
    }
}

/// Sends `delivery` to `org`'s object: `POST {OBJECT}/chat?org=<org>` with its JSON.
async fn send_delivery(
    call: &Call<'_>,
    org: &OrgId,
    delivery: &ChatDelivery,
) -> worker::Result<()> {
    let stub = call.objects.id_from_name(org.as_str())?.get_stub()?;
    let mut url = worker::Url::parse(&format!("{OBJECT_ADDRESS}/chat"))
        .map_err(|error| worker::Error::RustError(format!("the object's address: {error}")))?;
    url.query_pairs_mut().append_pair("org", org.as_str());
    let body = serde_json::to_string(delivery)
        .map_err(|error| worker::Error::RustError(format!("a chat delivery: {error}")))?;
    let mut init = RequestInit::new();
    init.with_method(Method::Post).with_body(Some(body.into()));
    let request = Request::new_with_init(url.as_str(), &init)?;
    stub.fetch_with_request(request).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use xsocial_core::ids::ConversationId;

    /// A conversation of `kind` and `access`, whose members are `members`.
    fn make_conversation(
        kind: ConversationKind,
        access: Option<ChannelAccess>,
        members: &[&str],
    ) -> Conversation {
        Conversation {
            id: ConversationId::parse("c1").unwrap(),
            kind,
            name: None,
            topic: None,
            access,
            members: members
                .iter()
                .map(|member| UserId::parse(member).unwrap())
                .collect(),
            created_by: UserId::parse("u1").unwrap(),
            created_at: 1,
            archived_at: None,
        }
    }

    /// The members `recipients` names, as text; `None` for everyone.
    fn read_member_texts(recipients: &Recipients) -> Option<Vec<&str>> {
        match recipients {
            Recipients::Everyone => None,
            Recipients::Members { members } => Some(members.iter().map(UserId::as_str).collect()),
        }
    }

    #[test]
    fn sends_a_public_channel_to_everyone_and_the_rest_to_their_members() {
        let public = make_conversation(
            ConversationKind::Channel,
            Some(ChannelAccess::Public),
            &["u1"],
        );
        let private = make_conversation(
            ConversationKind::Channel,
            Some(ChannelAccess::Private),
            &["u1", "u2"],
        );
        let direct = make_conversation(ConversationKind::Direct, None, &["u2", "u3"]);

        assert_eq!(Recipients::find_readers(&public), Recipients::Everyone);
        assert_eq!(
            read_member_texts(&Recipients::find_readers(&private)),
            Some(vec!["u1", "u2"])
        );
        assert_eq!(
            read_member_texts(&Recipients::find_readers(&direct)),
            Some(vec!["u2", "u3"])
        );
    }

    #[test]
    fn tells_a_change_to_its_readers_before_and_after() {
        let before = make_conversation(
            ConversationKind::Channel,
            Some(ChannelAccess::Private),
            &["u1", "u2"],
        );
        let after = make_conversation(
            ConversationKind::Channel,
            Some(ChannelAccess::Private),
            &["u1", "u3"],
        );
        let readers = Recipients::find_readers_around(&before, &after);
        assert_eq!(read_member_texts(&readers), Some(vec!["u1", "u2", "u3"]));
    }
}
