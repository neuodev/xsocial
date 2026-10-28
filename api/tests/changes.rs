//! The org's Durable Object (src/object.rs), reached over HTTP on the real build
//! (packages/testing): the WebSocket each member's desktop keeps to its org, told what changed
//! ("changed:leads") after every change to the org's data, and only then, a write that changed
//! nothing included; who may open one; and its keep-alive.
//!
//! Each test makes its own people and orgs (packages/testing/src/people.rs), so the tests run at once
//! without meeting.

use xsocial_testing::{self as support, tests};

use std::io::ErrorKind;
use std::net::TcpStream;
use std::time::Duration;

use reqwest::StatusCode;
use serde_json::json;
use tungstenite::client::IntoClientRequest;
use tungstenite::{HandshakeError, Message, WebSocket};

use support::people::{Test, text};

/// How long a socket waits for "changed" before the test fails: the object is told once the
/// answer is on its way, so it comes well within this.
const TOLD_WITHIN: Duration = Duration::from_secs(5);

/// How long a socket listens for a message that must not come.
const QUIET_FOR: Duration = Duration::from_secs(1);

/// A desktop's socket to its org.
struct Socket(WebSocket<TcpStream>);

/// Opens a socket to `org`'s changes, signed in with `token` if given, or the status the
/// upgrade was refused with.
fn open(test: &Test, org: &str, token: Option<&str>) -> Result<Socket, StatusCode> {
    let host = test.api.base().trim_start_matches("http://");
    let mut request = format!("ws://{host}/v1/orgs/{org}/changes")
        .into_client_request()
        .unwrap();
    if let Some(token) = token {
        let bearer = format!("Bearer {token}").parse().unwrap();
        request.headers_mut().insert("Authorization", bearer);
    }
    let stream = TcpStream::connect(host).expect("the API takes a connection");
    match tungstenite::client(request, stream) {
        Ok((socket, _)) => Ok(Socket(socket)),
        Err(HandshakeError::Failure(tungstenite::Error::Http(response))) => {
            Err(StatusCode::from_u16(response.status().as_u16()).unwrap())
        }
        Err(other) => panic!("{other:?}"),
    }
}

impl Socket {
    /// The next text it is sent within `within`; `None` when none comes.
    fn next(&mut self, within: Duration) -> Option<String> {
        self.0.get_ref().set_read_timeout(Some(within)).unwrap();
        loop {
            match self.0.read() {
                Ok(Message::Text(text)) => return Some(text.to_string()),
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

    fn told(&mut self) -> Option<String> {
        self.next(TOLD_WITHIN)
    }

    fn quiet(&mut self) -> bool {
        self.next(QUIET_FOR).is_none()
    }
}

/// A change to the org's data reaches every member's socket, and none of another org's; a read,
/// or a write refused, changes nothing and tells no one.
fn tells_every_member_when_something_changes(test: &Test) {
    let jane = test.person("jane");
    let org = test.by(&jane).org("Acme");
    let omar = test.person("omar");
    let code = test.by(&jane).invite(&org, &test.email("omar"), "member");
    assert_eq!(test.by(&omar).join(&code).status, StatusCode::OK);
    let lina = test.person("lina");
    let theirs = test.by(&lina).org("Globex");
    let mut janes = open(test, &org, Some(&jane.token)).unwrap();
    let mut omars = open(test, &org, Some(&omar.token)).unwrap();
    let mut linas = open(test, &theirs, Some(&lina.token)).unwrap();

    assert_eq!(
        test.by(&jane).get(&format!("/v1/orgs/{org}/leads")).status,
        StatusCode::OK
    );
    let refused = test
        .by(&jane)
        .post(&format!("/v1/orgs/{org}/tags"), json!({ "name": " " }));
    assert_eq!(refused.status, StatusCode::BAD_REQUEST);
    assert!(janes.quiet(), "a read, or a refusal, changes nothing");

    let added = test.by(&jane).post(
        &format!("/v1/orgs/{org}/leads"),
        json!({ "text": "https://www.linkedin.com/in/jane-doe" }),
    );
    assert_eq!(added.status, StatusCode::OK, "{added:?}");

    assert_eq!(janes.told().as_deref(), Some("changed:leads"), "named");
    assert_eq!(omars.told().as_deref(), Some("changed:leads"));
    assert!(linas.quiet(), "another org's");
}

/// A write that says it changed nothing tells no one: the extension records each page it sees
/// again and again (who viewed a profile, what the user did on a post), and each told had every
/// desktop read its screens again. The same write changing something still tells everyone.
fn tells_no_one_of_a_write_that_changed_nothing(test: &Test) {
    let jane = test.person("jane");
    let org = test.by(&jane).org("Acme");
    let added = test.by(&jane).post(
        &format!("/v1/orgs/{org}/leads"),
        json!({ "text": "https://www.linkedin.com/in/jane-doe" }),
    );
    assert_eq!(added.status, StatusCode::OK, "{added:?}");
    let mut janes = open(test, &org, Some(&jane.token)).unwrap();
    // Jane Doe, a lead, viewed the profile a day before the page was read, to the hour.
    let page = json!({ "viewers": [{
        "profile": "https://www.linkedin.com/in/jane-doe/",
        "viewedAt": 1_792_000_000_000_i64 - 86_400_000,
        "precision": 3_600_000,
    }] });
    let view = || {
        let answer = test
            .by(&jane)
            .post(&format!("/v1/orgs/{org}/profile-views"), page.clone());
        assert_eq!(answer.status, StatusCode::OK, "{answer:?}");
    };

    view();
    assert_eq!(janes.told().as_deref(), Some("changed:activities"), "new");

    view();
    let engaged = test.by(&jane).post(
        &format!("/v1/orgs/{org}/engaged"),
        json!({
            "kind": "post",
            "linkedinId": "no-leads-post",
            "made": { "part": "reaction", "reaction": "like" },
        }),
    );
    assert_eq!(engaged.status, StatusCode::OK, "{engaged:?}");
    assert!(
        janes.quiet(),
        "the same page again, and a post no lead made"
    );
}

/// A desktop keeps its socket alive with "ping", answered "pong" without waking the object.
fn answers_a_ping_with_a_pong(test: &Test) {
    let jane = test.person("jane");
    let org = test.by(&jane).org("Acme");
    let mut socket = open(test, &org, Some(&jane.token)).unwrap();

    socket.0.send(Message::text("ping")).unwrap();

    assert_eq!(socket.told().as_deref(), Some("pong"));
}

/// Only the org's members open a socket to it, signed in, and only as a WebSocket.
fn opens_only_for_the_orgs_members(test: &Test) {
    let jane = test.person("jane");
    let org = test.by(&jane).org("Acme");
    let lina = test.person("lina");

    assert_eq!(
        open(test, &org, Some(&lina.token)).err(),
        Some(StatusCode::NOT_FOUND)
    );
    assert_eq!(open(test, &org, None).err(), Some(StatusCode::UNAUTHORIZED));
    let plain = test.by(&jane).get(&format!("/v1/orgs/{org}/changes"));
    assert_eq!(plain.status, StatusCode::UPGRADE_REQUIRED);
    assert_eq!(text(&plain.body["error"]), "This route opens a WebSocket.");
}

fn main() {
    support::people::run(
        12,
        &tests![
            tells_every_member_when_something_changes,
            tells_no_one_of_a_write_that_changed_nothing,
            answers_a_ping_with_a_pong,
            opens_only_for_the_orgs_members,
        ],
    );
}
