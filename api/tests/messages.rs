//! Chat's messages (src/conversations/messages.rs, docs/chat.md §3–§5), over HTTP and the org's
//! sockets on the real build (packages/testing): written, paged, edited and deleted by their
//! authors; a thread's replies and its root's line; each change told only to the sockets of who
//! may read it; typing relayed to the conversation's others, at its pace; a read mark told to the
//! reader's other desktops.
//!
//! Each test makes its own people and orgs (packages/testing/src/people.rs), so the tests run at
//! once without meeting.

use xsocial_testing::{self as support, tests};

use std::io::ErrorKind;
use std::net::TcpStream;
use std::time::Duration;

use reqwest::StatusCode;
use serde_json::{Value, json};
use tungstenite::client::IntoClientRequest;
use tungstenite::{Message, WebSocket};
use xsocial_core::conversations::live::{ChatEvent, DesktopEvent};
use xsocial_core::ids::{ConversationId, UserId};

use support::Answer;
use support::people::{As, Person, Test, text};

/// How long a socket waits for what it must be told: the object answers within the moment.
const TOLD_WITHIN: Duration = Duration::from_secs(5);

/// How long a socket listens for what must not come.
const QUIET_FOR: Duration = Duration::from_secs(1);

/// How long a socket is given to reach the object before a message that must find it there.
const SETTLE: Duration = Duration::from_millis(300);

/// A desktop's socket to its org, reading `chat:`.
struct ChatSocket(WebSocket<TcpStream>);

/// Opens `person`'s socket to `org`, settled.
fn open_chat_socket(test: &Test, org: &str, person: &Person) -> ChatSocket {
    let host = test.api.base().trim_start_matches("http://");
    let mut request = format!("ws://{host}/v1/orgs/{org}/changes")
        .into_client_request()
        .unwrap();
    let bearer = format!("Bearer {}", person.token).parse().unwrap();
    request.headers_mut().insert("Authorization", bearer);
    let stream = TcpStream::connect(host).expect("the API takes a connection");
    let (socket, _) = tungstenite::client(request, stream).unwrap();
    std::thread::sleep(SETTLE);
    ChatSocket(socket)
}

impl ChatSocket {
    /// Reports `event` on the socket, as a desktop does.
    fn report(&mut self, event: &DesktopEvent) {
        self.0
            .send(Message::text(event.write_socket_message()))
            .unwrap();
    }

    /// Reads the next chat event told within `within` (live's and "changed:…" skipped); `None`
    /// when none comes.
    fn read_next_event(&mut self, within: Duration) -> Option<ChatEvent> {
        self.0.get_ref().set_read_timeout(Some(within)).unwrap();
        loop {
            match self.0.read() {
                Ok(Message::Text(socket_message)) => {
                    if let Some(event) = ChatEvent::parse_socket_message(socket_message.as_str()) {
                        return Some(event);
                    }
                }
                Ok(_) => continue,
                Err(tungstenite::Error::Io(error))
                    if matches!(error.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) =>
                {
                    return None;
                }
                Err(error) => panic!("{error:?}"),
            }
        }
    }

    /// Reads the chat event it must be told within the moment.
    fn read_told_event(&mut self) -> ChatEvent {
        self.read_next_event(TOLD_WITHIN)
            .expect("told within the moment")
    }

    /// Checks that no chat event comes for a while.
    fn expect_quiet(&mut self) {
        let event = self.read_next_event(QUIET_FOR);
        assert_eq!(event, None, "nothing for this socket");
    }
}

/// What these tests ask the API, as one person (an extension of `As`).
trait Messaging {
    fn make_channel(&self, org: &str, name: &str, access: &str) -> String;
    fn write_message(&self, org: &str, conversation: &str, message: Value) -> Answer;
    fn list_messages(&self, org: &str, conversation: &str, query: &str) -> Value;
}

impl Messaging for As<'_> {
    /// Makes the channel `name` of `access`, and its id.
    fn make_channel(&self, org: &str, name: &str, access: &str) -> String {
        let made = self.post(
            &format!("/v1/orgs/{org}/conversations/channels"),
            json!({ "name": name, "access": access }),
        );
        assert_eq!(made.status, StatusCode::CREATED, "{made:?}");
        text(&made.body["id"])
    }

    /// Asks to write `message` in `conversation`.
    fn write_message(&self, org: &str, conversation: &str, message: Value) -> Answer {
        self.post(
            &format!("/v1/orgs/{org}/conversations/{conversation}/messages"),
            message,
        )
    }

    /// Lists a page of `conversation`'s messages, `query` its `?…`.
    fn list_messages(&self, org: &str, conversation: &str, query: &str) -> Value {
        let answer = self.get(&format!(
            "/v1/orgs/{org}/conversations/{conversation}/messages{query}"
        ));
        assert_eq!(answer.status, StatusCode::OK, "{answer:?}");
        answer.body
    }
}

/// Brings `joiner` into `org` as a member, invited by its admin `admin`.
fn join_org(test: &Test, org: &str, admin: &Person, joiner: (&str, &Person)) {
    let (joiner_name, joiner_person) = joiner;
    let code = test
        .by(admin)
        .invite(org, &test.email(joiner_name), "member");
    let joined = test.by(joiner_person).join(&code);
    assert_eq!(joined.status, StatusCode::OK, "{joined:?}");
}

/// Writes `text` in `conversation` as `writer`, and its id.
fn write_text(test: &Test, writer: &Person, at: (&str, &str), text_written: &str) -> String {
    let (org, conversation) = at;
    let written = test
        .by(writer)
        .write_message(org, conversation, json!({ "text": text_written }));
    assert_eq!(written.status, StatusCode::CREATED, "{written:?}");
    text(&written.body["id"])
}

/// Reads the texts of a page's messages, in its order.
fn read_texts(page: &Value) -> Vec<String> {
    page["messages"]
        .as_array()
        .expect("a page of messages")
        .iter()
        .map(|message| text(&message["text"]))
        .collect()
}

/// A conversation's messages are paged newest first; only its author edits or deletes one.
fn pages_edits_and_deletes_messages(test: &Test) {
    let jane = test.person("jane");
    let omar = test.person("omar");
    let org = test.by(&jane).org("Acme");
    join_org(test, &org, &jane, ("omar", &omar));
    let channel = test.by(&jane).make_channel(&org, "sales", "public");
    test.by(&omar).post(
        &format!("/v1/orgs/{org}/conversations/{channel}/join"),
        json!({}),
    );

    for text_written in ["one", "two", "three"] {
        write_text(test, &jane, (&org, &channel), text_written);
    }
    let first_page = test.by(&omar).list_messages(&org, &channel, "?limit=2");
    assert_eq!(read_texts(&first_page), ["three", "two"]);
    let next = text(&first_page["next"]);
    let second_page =
        test.by(&omar)
            .list_messages(&org, &channel, &format!("?limit=2&from={next}"));
    assert_eq!(read_texts(&second_page), ["one"]);
    assert_eq!(second_page["next"], Value::Null);

    let message = text(&first_page["messages"][0]["id"]);
    let path = format!("/v1/orgs/{org}/conversations/{channel}/messages/{message}");
    let edited_by_other = test.by(&omar).put(&path, json!({ "text": "mine now" }));
    assert_eq!(edited_by_other.status, StatusCode::FORBIDDEN);
    let edited = test.by(&jane).put(&path, json!({ "text": " three! " }));
    assert_eq!(edited.status, StatusCode::OK, "{edited:?}");
    assert_eq!(edited.body["text"], "three!");
    assert!(edited.body["editedAt"].is_number());

    assert_eq!(test.by(&omar).delete(&path).status, StatusCode::FORBIDDEN);
    assert_eq!(test.by(&jane).delete(&path).status, StatusCode::NO_CONTENT);
    let after_deleting = test.by(&jane).list_messages(&org, &channel, "");
    assert_eq!(read_texts(&after_deleting), ["two", "one"]);
}

/// A thread's root keeps its line; a reply shows in the conversation only when also sent there;
/// a root deleted with replies stays "deleted", and goes with its last reply.
fn keeps_a_threads_line_and_a_deleted_root(test: &Test) {
    let jane = test.person("jane");
    let omar = test.person("omar");
    let org = test.by(&jane).org("Acme");
    join_org(test, &org, &jane, ("omar", &omar));
    let channel = test.by(&jane).make_channel(&org, "sales", "public");
    test.by(&omar).post(
        &format!("/v1/orgs/{org}/conversations/{channel}/join"),
        json!({}),
    );

    let root = write_text(test, &jane, (&org, &channel), "Shipping Friday?");
    let omar_reply =
        test.by(&omar)
            .write_message(&org, &channel, json!({ "text": "Yes", "thread": root }));
    assert_eq!(omar_reply.status, StatusCode::CREATED, "{omar_reply:?}");
    let jane_reply = test.by(&jane).write_message(
        &org,
        &channel,
        json!({ "text": "Monday then", "thread": root, "alsoInConversation": true }),
    );
    assert_eq!(jane_reply.status, StatusCode::CREATED, "{jane_reply:?}");
    let nested = test.by(&jane).write_message(
        &org,
        &channel,
        json!({ "text": "Nested", "thread": text(&omar_reply.body["id"]) }),
    );
    assert_eq!(nested.status, StatusCode::BAD_REQUEST, "threads don't nest");

    let thread = test.by(&omar).get(&format!(
        "/v1/orgs/{org}/conversations/{channel}/threads/{root}"
    ));
    assert_eq!(thread.status, StatusCode::OK, "{thread:?}");
    assert_eq!(thread.body["root"]["replies"]["count"], 2);
    assert_eq!(
        thread.body["root"]["replies"]["repliers"],
        json!([omar.id, jane.id])
    );
    let reply_texts: Vec<String> = thread.body["replies"]
        .as_array()
        .unwrap()
        .iter()
        .map(|reply| text(&reply["text"]))
        .collect();
    assert_eq!(reply_texts, ["Yes", "Monday then"]);
    assert_eq!(
        read_texts(&test.by(&omar).list_messages(&org, &channel, "")),
        ["Monday then", "Shipping Friday?"],
        "only the reply also sent shows in the conversation"
    );

    let root_path = format!("/v1/orgs/{org}/conversations/{channel}/messages/{root}");
    assert_eq!(
        test.by(&jane).delete(&root_path).status,
        StatusCode::NO_CONTENT
    );
    let kept = test.by(&omar).list_messages(&org, &channel, "");
    assert_eq!(kept["messages"][1]["text"], "");
    assert!(
        kept["messages"][1]["deletedAt"].is_number(),
        "deleted, kept"
    );

    for (author, reply) in [(&omar, &omar_reply), (&jane, &jane_reply)] {
        let reply_id = text(&reply.body["id"]);
        let reply_path = format!("/v1/orgs/{org}/conversations/{channel}/messages/{reply_id}");
        assert_eq!(
            test.by(author).delete(&reply_path).status,
            StatusCode::NO_CONTENT
        );
    }
    let emptied = test.by(&omar).list_messages(&org, &channel, "");
    assert_eq!(read_texts(&emptied), Vec::<String>::new(), "the root went");
}

/// A message is told at once to the sockets of those who read its conversation, and to no one
/// else: a private channel's other members, not the org's others.
fn tells_each_message_only_to_its_readers(test: &Test) {
    let jane = test.person("jane");
    let omar = test.person("omar");
    let lina = test.person("lina");
    let org = test.by(&jane).org("Acme");
    join_org(test, &org, &jane, ("omar", &omar));
    join_org(test, &org, &jane, ("lina", &lina));
    let channel = test.by(&jane).make_channel(&org, "deals", "private");
    let added = test.by(&jane).post(
        &format!("/v1/orgs/{org}/conversations/{channel}/members"),
        json!({ "members": [omar.id] }),
    );
    assert_eq!(added.status, StatusCode::OK, "{added:?}");

    let mut omar_socket = open_chat_socket(test, &org, &omar);
    let mut lina_socket = open_chat_socket(test, &org, &lina);
    let message = write_text(test, &jane, (&org, &channel), "Signed!");

    let ChatEvent::MessageSaved { message: told } = omar_socket.read_told_event() else {
        panic!("a message saved");
    };
    assert_eq!(told.id.as_str(), message);
    assert_eq!(told.text, "Signed!");
    lina_socket.expect_quiet();
}

/// A member typing is relayed to the conversation's others, once each 3 s, never back to them.
fn relays_typing_to_the_conversations_others(test: &Test) {
    let jane = test.person("jane");
    let omar = test.person("omar");
    let org = test.by(&jane).org("Acme");
    join_org(test, &org, &jane, ("omar", &omar));
    let direct = test.by(&jane).post(
        &format!("/v1/orgs/{org}/conversations/direct"),
        json!({ "members": [omar.id] }),
    );
    let direct_id = ConversationId::parse(&text(&direct.body["id"])).unwrap();

    let mut jane_socket = open_chat_socket(test, &org, &jane);
    let mut omar_socket = open_chat_socket(test, &org, &omar);
    let typing = DesktopEvent::MemberTyping {
        conversation: direct_id.clone(),
        thread: None,
    };
    omar_socket.report(&typing);
    omar_socket.report(&typing);

    assert_eq!(
        jane_socket.read_told_event(),
        ChatEvent::MemberTyping {
            conversation: direct_id,
            thread: None,
            member: UserId::parse(&omar.id).unwrap(),
        }
    );
    jane_socket.expect_quiet();
    omar_socket.expect_quiet();
}

/// Marking a conversation read is told to the reader's own desktops alone.
fn tells_a_read_mark_to_the_readers_desktops(test: &Test) {
    let jane = test.person("jane");
    let omar = test.person("omar");
    let org = test.by(&jane).org("Acme");
    join_org(test, &org, &jane, ("omar", &omar));
    let channel = test.by(&jane).make_channel(&org, "sales", "public");
    let message = write_text(test, &jane, (&org, &channel), "Hi");

    let mut jane_laptop = open_chat_socket(test, &org, &jane);
    let mut omar_socket = open_chat_socket(test, &org, &omar);
    let marked = test.by(&jane).post(
        &format!("/v1/orgs/{org}/conversations/{channel}/read"),
        json!({ "upTo": message }),
    );
    assert_eq!(marked.status, StatusCode::NO_CONTENT, "{marked:?}");

    let ChatEvent::MarkedRead { up_to, .. } = jane_laptop.read_told_event() else {
        panic!("a read mark");
    };
    assert_eq!(up_to.as_str(), message);
    omar_socket.expect_quiet();
}

/// Only a conversation's members write in it, and no one in an archived channel.
fn refuses_writing_outside_a_conversation(test: &Test) {
    let jane = test.person("jane");
    let omar = test.person("omar");
    let org = test.by(&jane).org("Acme");
    join_org(test, &org, &jane, ("omar", &omar));
    let channel = test.by(&jane).make_channel(&org, "sales", "public");

    let by_outsider = test
        .by(&omar)
        .write_message(&org, &channel, json!({ "text": "Hi" }));
    assert_eq!(by_outsider.status, StatusCode::FORBIDDEN, "{by_outsider:?}");
    let empty = test
        .by(&jane)
        .write_message(&org, &channel, json!({ "text": "  " }));
    assert_eq!(empty.status, StatusCode::BAD_REQUEST);

    test.by(&jane).post(
        &format!("/v1/orgs/{org}/conversations/{channel}/archive"),
        json!({}),
    );
    let archived = test
        .by(&jane)
        .write_message(&org, &channel, json!({ "text": "Late" }));
    assert_eq!(archived.status, StatusCode::CONFLICT, "{archived:?}");
}

/// A member of the conversation gives an emoji, told to its readers, and takes it back; giving
/// it twice counts once.
fn gives_and_takes_back_reactions(test: &Test) {
    let jane = test.person("jane");
    let omar = test.person("omar");
    let org = test.by(&jane).org("Acme");
    join_org(test, &org, &jane, ("omar", &omar));
    let channel = test.by(&jane).make_channel(&org, "sales", "public");
    test.by(&omar).post(
        &format!("/v1/orgs/{org}/conversations/{channel}/join"),
        json!({}),
    );
    let message = write_text(test, &jane, (&org, &channel), "Signed!");
    let reactions_path =
        format!("/v1/orgs/{org}/conversations/{channel}/messages/{message}/reactions");

    let mut jane_socket = open_chat_socket(test, &org, &jane);
    for _ in 0..2 {
        let given = test
            .by(&omar)
            .post(&reactions_path, json!({ "emoji": "🎉" }));
        assert_eq!(given.status, StatusCode::NO_CONTENT, "{given:?}");
    }
    let ChatEvent::ReactionAdded { member, emoji, .. } = jane_socket.read_told_event() else {
        panic!("a reaction added");
    };
    assert_eq!((member.as_str(), emoji.as_str()), (omar.id.as_str(), "🎉"));
    jane_socket.expect_quiet();
    let page = test.by(&jane).list_messages(&org, &channel, "");
    assert_eq!(
        page["messages"][0]["reactions"],
        json!([{ "emoji": "🎉", "members": [omar.id] }])
    );

    let taken_back = test
        .by(&omar)
        .delete(&format!("{reactions_path}?emoji=%F0%9F%8E%89"));
    assert_eq!(taken_back.status, StatusCode::NO_CONTENT, "{taken_back:?}");
    assert!(matches!(
        jane_socket.read_told_event(),
        ChatEvent::ReactionRemoved { .. }
    ));
    let page = test.by(&jane).list_messages(&org, &channel, "");
    assert_eq!(page["messages"][0]["reactions"], json!([]));
}

/// A file is uploaded, then sent with a message, and read back by the conversation's readers;
/// no one attaches another's upload, and an upload not sent is its uploader's alone.
fn sends_a_file_with_a_message(test: &Test) {
    let jane = test.person("jane");
    let omar = test.person("omar");
    let org = test.by(&jane).org("Acme");
    join_org(test, &org, &jane, ("omar", &omar));
    let channel = test.by(&jane).make_channel(&org, "sales", "public");
    test.by(&omar).post(
        &format!("/v1/orgs/{org}/conversations/{channel}/join"),
        json!({}),
    );
    let files_path = format!("/v1/orgs/{org}/conversations/{channel}/files");

    let uploaded = test.by(&jane).upload(
        &format!("{files_path}?name=Q3%20plan.pdf"),
        "application/pdf",
        b"%PDF-1.7 plan".to_vec(),
    );
    assert_eq!(uploaded.status, StatusCode::CREATED, "{uploaded:?}");
    assert_eq!(uploaded.body["name"], "Q3 plan.pdf");
    assert_eq!(uploaded.body["size"], 13);
    let file_id = text(&uploaded.body["id"]);
    let file_path = format!("{files_path}/{file_id}");
    assert_eq!(
        test.by(&omar).download(&file_path, None).status,
        StatusCode::NOT_FOUND,
        "not sent yet: jane's alone"
    );

    let by_other = test.by(&omar).write_message(
        &org,
        &channel,
        json!({ "text": "Mine", "files": [file_id] }),
    );
    assert_eq!(by_other.status, StatusCode::BAD_REQUEST, "{by_other:?}");
    let sent = test
        .by(&jane)
        .write_message(&org, &channel, json!({ "files": [file_id] }));
    assert_eq!(sent.status, StatusCode::CREATED, "{sent:?}");
    assert_eq!(sent.body["text"], "");
    assert_eq!(sent.body["files"][0]["id"], file_id);

    let downloaded = test.by(&omar).download(&file_path, None);
    assert_eq!(downloaded.status, StatusCode::OK);
    assert_eq!(downloaded.body, b"%PDF-1.7 plan");
    assert_eq!(downloaded.header("Content-Type"), Some("application/pdf"));
    assert_eq!(
        downloaded.header("Content-Disposition"),
        Some("attachment; filename*=UTF-8''Q3%20plan.pdf")
    );
    let sent_again = test
        .by(&jane)
        .write_message(&org, &channel, json!({ "files": [file_id] }));
    assert_eq!(sent_again.status, StatusCode::BAD_REQUEST, "sent once");
}

/// What a member hasn't read is counted by conversation, with its mentions, and by followed
/// thread; their own messages never count, and reading clears it.
fn counts_unread_messages_mentions_and_threads(test: &Test) {
    let jane = test.person("jane");
    let omar = test.person("omar");
    let org = test.by(&jane).org("Acme");
    join_org(test, &org, &jane, ("omar", &omar));
    let channel = test.by(&jane).make_channel(&org, "sales", "public");
    test.by(&omar).post(
        &format!("/v1/orgs/{org}/conversations/{channel}/join"),
        json!({}),
    );

    let root = write_text(test, &omar, (&org, &channel), "Who ships Friday?");
    write_text(
        test,
        &jane,
        (&org, &channel),
        &format!("@[Omar](member:{}) and @channel", omar.id),
    );
    let reply =
        test.by(&jane)
            .write_message(&org, &channel, json!({ "text": "Me", "thread": root }));
    assert_eq!(reply.status, StatusCode::CREATED, "{reply:?}");

    let unread_path = format!("/v1/orgs/{org}/conversations/unread");
    let omar_unread = test.by(&omar).get(&unread_path);
    assert_eq!(omar_unread.status, StatusCode::OK, "{omar_unread:?}");
    assert_eq!(
        omar_unread.body,
        json!({
            "conversations": [{ "conversation": channel, "unread": 1, "mentions": 1 }],
            "threads": [{ "conversation": channel, "root": root, "unread": 1 }],
        }),
        "jane's message, mentioning omar once; jane's reply in omar's thread"
    );
    let jane_unread = test.by(&jane).get(&unread_path);
    assert_eq!(
        jane_unread.body,
        json!({ "conversations": [], "threads": [] }),
        "writing marked jane read past omar's root; her reply in the thread is her own"
    );

    let newest = test.by(&omar).list_messages(&org, &channel, "?limit=1");
    let read_channel = test.by(&omar).post(
        &format!("/v1/orgs/{org}/conversations/{channel}/read"),
        json!({ "upTo": text(&newest["messages"][0]["id"]) }),
    );
    assert_eq!(read_channel.status, StatusCode::NO_CONTENT);
    let read_thread = test.by(&omar).post(
        &format!("/v1/orgs/{org}/conversations/{channel}/threads/{root}/read"),
        json!({ "upTo": text(&reply.body["id"]) }),
    );
    assert_eq!(
        read_thread.status,
        StatusCode::NO_CONTENT,
        "{read_thread:?}"
    );
    assert_eq!(
        test.by(&omar).get(&unread_path).body,
        json!({ "conversations": [], "threads": [] })
    );
}

fn main() {
    support::people::run(
        38,
        &tests![
            pages_edits_and_deletes_messages,
            keeps_a_threads_line_and_a_deleted_root,
            tells_each_message_only_to_its_readers,
            relays_typing_to_the_conversations_others,
            tells_a_read_mark_to_the_readers_desktops,
            refuses_writing_outside_a_conversation,
            gives_and_takes_back_reactions,
            sends_a_file_with_a_message,
            counts_unread_messages_mentions_and_threads,
        ],
    );
}
