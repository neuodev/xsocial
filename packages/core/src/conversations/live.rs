//! What chat sends on the desktop's socket to the org's Durable Object (api/src/object.rs), and
//! back, as "chat:" + JSON, beside "changed:…" and "live:…" (docs/chat.md, §4). Messages arrive
//! within a moment, with no re-fetch, and only to those who may read them:
//!
//! ```text
//!   Jane ──POST …/conversations/c1/messages──> Worker ──saves──> /chat {to, event}──> Org
//!   Org ──chat:{"type":"message-saved","message":{…}}──> the sockets of the members in `to`
//!   Jane ──chat:{"type":"member-typing","conversation":"c1"}──> Org ──chat:{…}──> c1's others
//! ```
//!
//! The object only relays: the API is the messages' one store. A desktop reports only that its
//! member is typing ([`DesktopEvent`]); every other [`ChatEvent`] the Worker hands the object
//! after saving it, to send to those who may read it.

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use super::conversation::Conversation;
use super::message::Message;
use crate::ids::{ConversationId, MessageId, UserId};
use crate::live::MAX_ID;

/// What starts every chat message on the socket, either way.
const SOCKET_PREFIX: &str = "chat:";

/// The least time between two of a member's typings the object relays in one conversation, in
/// milliseconds: a member typing all along is shown to the others once each 3 s.
pub const MIN_TYPING_INTERVAL_MS: i64 = 3_000;

/// How long the typing line shows after the last typing relayed, in milliseconds: twice the time
/// between two, so it stays while they type and goes soon after they stop.
pub const TYPING_SHOWN_FOR_MS: i64 = 2 * MIN_TYPING_INTERVAL_MS;

/// What a desktop reports on its socket (`chat:` + JSON, tagged by `type`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "kebab-case",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum DesktopEvent {
    /// The desktop's member is typing in `conversation`, in `thread` if it is a reply: relayed to
    /// its other members online as [`ChatEvent::MemberTyping`], at most once each
    /// [`MIN_TYPING_INTERVAL_MS`].
    MemberTyping {
        conversation: ConversationId,
        thread: Option<MessageId>,
    },
}

impl DesktopEvent {
    /// Whether the object takes it: every id it names is at most [`MAX_ID`] bytes (none is
    /// empty: an id never is).
    pub fn is_within_bounds(&self) -> bool {
        match self {
            DesktopEvent::MemberTyping {
                conversation,
                thread,
            } => {
                is_id_within_bounds(conversation.as_str())
                    && thread
                        .as_ref()
                        .is_none_or(|root| is_id_within_bounds(root.as_str()))
            }
        }
    }

    /// Writes it as the text sent on the socket:
    /// `chat:{"type":"member-typing","conversation":"c1","thread":null}`.
    pub fn write_socket_message(&self) -> String {
        write_with_prefix(self)
    }

    /// Parses what a desktop sent on the socket; `None` for a message of another kind ("ping",
    /// "live:…") or one that isn't a `DesktopEvent`.
    pub fn parse_socket_message(socket_message: &str) -> Option<Self> {
        parse_after_prefix(socket_message)
    }
}

/// Something that happened in the org's chat, sent by the org's object to the desktops of those
/// who may read it (`chat:` + JSON, tagged by `type`). It refuses no unknown field, so a desktop
/// older than the API still reads what it knows of it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "kebab-case",
    rename_all_fields = "camelCase"
)]
pub enum ChatEvent {
    /// A message written or edited, whole. A reply is sent with its root after it, whose
    /// `replies` it changed; a root with replies deleted is sent so, as "This message was
    /// deleted".
    MessageSaved { message: Message },
    /// The message `message` deleted and gone, from `conversation`, from `thread` if it was a
    /// reply.
    MessageDeleted {
        conversation: ConversationId,
        message: MessageId,
        thread: Option<MessageId>,
    },
    /// `member` gave `emoji` to the message `message`.
    ReactionAdded {
        conversation: ConversationId,
        message: MessageId,
        member: UserId,
        emoji: String,
    },
    /// `member` took back the `emoji` they gave to the message `message`.
    ReactionRemoved {
        conversation: ConversationId,
        message: MessageId,
        member: UserId,
        emoji: String,
    },
    /// The member read `conversation` (`thread`, if one) up to the message `up_to`, on another of
    /// their desktops: sent to their own only, so a message read on one is read on all.
    MarkedRead {
        conversation: ConversationId,
        thread: Option<MessageId>,
        up_to: MessageId,
    },
    /// A conversation made, renamed, given a topic, archived, or a member in or out of it, as it
    /// is now; sent to its members before and after, so one taken out of a private channel is
    /// sent it too, and drops it.
    ConversationChanged { conversation: Conversation },
    /// `member` is typing in `conversation` (`thread`, if one): shown for
    /// [`TYPING_SHOWN_FOR_MS`].
    MemberTyping {
        conversation: ConversationId,
        thread: Option<MessageId>,
        member: UserId,
    },
}

impl ChatEvent {
    /// Writes it as the text sent on the socket:
    /// `chat:{"type":"message-deleted","conversation":"c1",…}`.
    pub fn write_socket_message(&self) -> String {
        write_with_prefix(self)
    }

    /// Parses what the object sent on the socket; `None` for a message of another kind.
    pub fn parse_socket_message(socket_message: &str) -> Option<Self> {
        parse_after_prefix(socket_message)
    }
}

/// Whether the object relays a member's typing in a conversation `now`, the last it relayed there
/// at `last_relayed_at` (`None` for none yet); all in milliseconds.
///
///   last None → true; last 10 000, now 12 999 → false; now 13 000 → true
pub fn should_relay_typing(last_relayed_at: Option<i64>, now: i64) -> bool {
    last_relayed_at.is_none_or(|last_relayed| now - last_relayed >= MIN_TYPING_INTERVAL_MS)
}

/// Whether the object takes an id of this text: at most [`MAX_ID`] bytes.
fn is_id_within_bounds(id: &str) -> bool {
    id.len() <= MAX_ID
}

/// `value` as the text sent on the socket: "chat:" and its JSON.
fn write_with_prefix(value: &impl Serialize) -> String {
    let json = serde_json::to_string(value).unwrap_or_default();
    format!("{SOCKET_PREFIX}{json}")
}

/// The value the text sent on the socket holds; `None` for a message of another kind, or not of
/// `T`.
fn parse_after_prefix<T: DeserializeOwned>(socket_message: &str) -> Option<T> {
    serde_json::from_str(socket_message.strip_prefix(SOCKET_PREFIX)?).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The conversation of this id, for a test to name.
    fn parse_conversation_id(text: &str) -> ConversationId {
        ConversationId::parse(text).unwrap()
    }

    /// The message of this id, for a test to name.
    fn parse_message_id(text: &str) -> MessageId {
        MessageId::parse(text).unwrap()
    }

    /// What a desktop reports while its member types in `conversation`, outside any thread.
    fn make_typing_event(conversation: &str) -> DesktopEvent {
        DesktopEvent::MemberTyping {
            conversation: parse_conversation_id(conversation),
            thread: None,
        }
    }

    #[test]
    fn writes_each_event_as_its_tagged_json() {
        assert_eq!(
            make_typing_event("c1").write_socket_message(),
            r#"chat:{"type":"member-typing","conversation":"c1","thread":null}"#
        );
        assert_eq!(
            DesktopEvent::parse_socket_message(&make_typing_event("c1").write_socket_message()),
            Some(make_typing_event("c1"))
        );

        // Every field is camelCase: `upTo`.
        let marked_read_up_to_m9 = ChatEvent::MarkedRead {
            conversation: parse_conversation_id("c1"),
            thread: None,
            up_to: parse_message_id("m9"),
        };
        assert_eq!(
            marked_read_up_to_m9.write_socket_message(),
            r#"chat:{"type":"marked-read","conversation":"c1","thread":null,"upTo":"m9"}"#
        );
        assert_eq!(
            ChatEvent::parse_socket_message(&marked_read_up_to_m9.write_socket_message()),
            Some(marked_read_up_to_m9)
        );
    }

    #[test]
    fn reads_a_typing_with_no_thread_as_in_the_conversation() {
        let typing_without_thread = DesktopEvent::parse_socket_message(
            r#"chat:{"type":"member-typing","conversation":"c1"}"#,
        );
        assert_eq!(typing_without_thread, Some(make_typing_event("c1")));
    }

    #[test]
    fn reads_nothing_from_another_message() {
        assert_eq!(DesktopEvent::parse_socket_message("ping"), None);
        assert_eq!(
            DesktopEvent::parse_socket_message(r#"live:{"type":"close"}"#),
            None
        );
        assert_eq!(ChatEvent::parse_socket_message("chat:not json"), None);
        // A desktop reports only typing, and no field it doesn't know.
        assert_eq!(
            DesktopEvent::parse_socket_message(
                r#"chat:{"type":"marked-read","conversation":"c1","upTo":"m1"}"#
            ),
            None
        );
        assert_eq!(
            DesktopEvent::parse_socket_message(
                r#"chat:{"type":"member-typing","conversation":"c1","member":"u1"}"#
            ),
            None
        );
    }

    #[test]
    fn reads_what_it_knows_of_a_chat_event_with_more_fields() {
        let deleted_with_an_unknown_field = ChatEvent::parse_socket_message(
            r#"chat:{"type":"message-deleted","conversation":"c1","message":"m1","thread":null,"by":"u1"}"#,
        );
        assert_eq!(
            deleted_with_an_unknown_field,
            Some(ChatEvent::MessageDeleted {
                conversation: parse_conversation_id("c1"),
                message: parse_message_id("m1"),
                thread: None,
            })
        );
    }

    #[test]
    fn refuses_an_empty_id() {
        let typing_in_no_conversation = DesktopEvent::parse_socket_message(
            r#"chat:{"type":"member-typing","conversation":""}"#,
        );
        assert_eq!(typing_in_no_conversation, None);
        let typing_in_no_thread = DesktopEvent::parse_socket_message(
            r#"chat:{"type":"member-typing","conversation":"c1","thread":""}"#,
        );
        assert_eq!(typing_in_no_thread, None);
    }

    #[test]
    fn takes_ids_within_their_bounds() {
        assert!(make_typing_event("c1").is_within_bounds());
        assert!(make_typing_event(&"x".repeat(MAX_ID)).is_within_bounds());
        assert!(!make_typing_event(&"x".repeat(MAX_ID + 1)).is_within_bounds());

        let make_typing_event_in_thread = |thread: &str| DesktopEvent::MemberTyping {
            conversation: parse_conversation_id("c1"),
            thread: Some(parse_message_id(thread)),
        };
        assert!(make_typing_event_in_thread("m1").is_within_bounds());
        assert!(!make_typing_event_in_thread(&"x".repeat(MAX_ID + 1)).is_within_bounds());
    }

    #[test]
    fn relays_typing_once_each_three_seconds() {
        assert!(should_relay_typing(None, 10_000));
        assert!(!should_relay_typing(
            Some(10_000),
            10_000 + MIN_TYPING_INTERVAL_MS - 1
        ));
        assert!(should_relay_typing(
            Some(10_000),
            10_000 + MIN_TYPING_INTERVAL_MS
        ));
    }
}
