//! Live editing and presence on the org's Durable Object (src/object/live.rs, core's `live`),
//! over the real build's sockets (packages/testing): opening an item answers its room's log and
//! whether this desktop keeps it; an update reaches the room's others, and only them; a newcomer
//! catches up from the log, compacted by the keeper alone; the keeper passes on as they leave,
//! and an emptied room forgets its log; everyone is told who has what open, and a closed socket
//! takes its member's avatar with it; what doesn't fit is ignored, never a failure.
//!
//! Each test makes its own people and orgs (packages/testing/src/people.rs), so the tests run at
//! once without meeting.

use xsocial_testing::{self as support, tests};

use std::io::ErrorKind;
use std::net::TcpStream;
use std::time::{Duration, Instant};

use reqwest::StatusCode;
use tungstenite::client::IntoClientRequest;
use tungstenite::{Message, WebSocket};
use xsocial_core::live::{Item, Kind, Presence, Said, Told};

use support::people::{Person, Test};

/// How long a socket waits for what it must be told: the object answers within the moment.
const TOLD_WITHIN: Duration = Duration::from_secs(5);

/// How long a socket listens for what must not come.
const QUIET_FOR: Duration = Duration::from_secs(1);

/// How long what one socket said is given to reach the object before another socket's message
/// that must come after it: two sockets are two connections, with no order between them.
const SETTLE: Duration = Duration::from_millis(300);

/// How often a socket opens an item again while it waits for the item's log to read as another
/// socket left it ([`Socket::reopen_until_log_reads`]).
const REOPEN_EVERY: Duration = Duration::from_millis(50);

/// A desktop's socket to its org, speaking `live:`.
struct Socket(WebSocket<TcpStream>);

/// Opens `person`'s socket to `org`.
fn open(test: &Test, org: &str, person: &Person) -> Socket {
    let host = test.api.base().trim_start_matches("http://");
    let mut request = format!("ws://{host}/v1/orgs/{org}/changes")
        .into_client_request()
        .unwrap();
    let bearer = format!("Bearer {}", person.token).parse().unwrap();
    request.headers_mut().insert("Authorization", bearer);
    let stream = TcpStream::connect(host).expect("the API takes a connection");
    let (socket, _) = tungstenite::client(request, stream).unwrap();
    Socket(socket)
}

impl Socket {
    fn say(&mut self, said: &Said) {
        self.0.send(Message::text(said.message())).unwrap();
    }

    /// Sends a text that isn't a `Said` the object takes.
    fn say_text(&mut self, text: &str) {
        self.0.send(Message::text(text)).unwrap();
    }

    /// The next live message it is told within `within` (others, "changed:…", skipped); `None`
    /// when none comes.
    fn next(&mut self, within: Duration) -> Option<Told> {
        self.0.get_ref().set_read_timeout(Some(within)).unwrap();
        loop {
            match self.0.read() {
                Ok(Message::Text(text)) => {
                    if let Some(told) = Told::read(text.as_str()) {
                        return Some(told);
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

    /// The first message told within [`TOLD_WITHIN`] that `wanted` picks, those before it
    /// skipped (a presence telling before an update, say).
    fn until<T>(&mut self, wanted: impl Fn(Told) -> Option<T>) -> T {
        loop {
            let told = self.next(TOLD_WITHIN).expect("told within the moment");
            if let Some(picked) = wanted(told) {
                return picked;
            }
        }
    }

    /// Its answer to opening an item: whether it keeps the room, and its log.
    fn opened(&mut self) -> (bool, Vec<String>) {
        self.until(|told| match told {
            Told::Opened {
                keeper, updates, ..
            } => Some((keeper, updates)),
            _ => None,
        })
    }

    /// Opens the idea `item` again and again until its answer is `wanted`, within
    /// [`TOLD_WITHIN`], and the last answer. What another socket said just before, a compaction,
    /// which the object answers nothing to, may still be on its way: a fixed wait for it
    /// ([`SETTLE`]) fell short when every test file ran at once (`pnpm api test:release`), and a
    /// newcomer opened the log before the compaction landed.
    ///
    /// | log as it reads               | wanted          | answer                    |
    /// | ----------------------------- | --------------- | ------------------------- |
    /// | 1, 2, then compacted: 2, copy | 2, copy         | 2, copy (on the 2nd open) |
    /// | 1, 2 for 5 s                  | 2, copy         | 1, 2: the test fails      |
    fn reopen_until_log_reads(
        &mut self,
        item: &str,
        wanted: &(bool, Vec<String>),
    ) -> (bool, Vec<String>) {
        let deadline = Instant::now() + TOLD_WITHIN;
        loop {
            self.say(&opening(item));
            let answer = self.opened();
            if answer == *wanted || Instant::now() >= deadline {
                return answer;
            }
            std::thread::sleep(REOPEN_EVERY);
        }
    }

    /// The next update relayed to it.
    fn update(&mut self) -> String {
        self.until(|told| match told {
            Told::Update { data, .. } => Some(data),
            _ => None,
        })
    }

    /// The next presence told to it: who has what open, as (email, item id).
    fn presence(&mut self) -> Vec<(String, String)> {
        self.until(|told| match told {
            Told::Presence { members } => Some(named(&members)),
            _ => None,
        })
    }

    /// Whether, for [`QUIET_FOR`], nothing but presence tellings comes.
    fn hears_no_edit(&mut self) -> bool {
        loop {
            match self.next(QUIET_FOR) {
                None => return true,
                Some(Told::Presence { .. }) => continue,
                Some(_) => return false,
            }
        }
    }
}

fn idea(id: &str) -> Item {
    Item {
        kind: Kind::Idea,
        id: id.into(),
    }
}

fn opening(id: &str) -> Said {
    Said::Open { item: idea(id) }
}

fn update(data: &str) -> Said {
    Said::Update { data: data.into() }
}

/// Members as (email, item id), in the telling's order.
fn named(members: &[Presence]) -> Vec<(String, String)> {
    members
        .iter()
        .map(|each| (each.email.clone(), each.item.id.clone()))
        .collect()
}

/// Jane's org, Omar a member of it: its id, and the two of them.
fn team(test: &Test) -> (String, Person, Person) {
    let jane = test.person("jane");
    let org = test.by(&jane).org("Acme");
    let omar = test.person("omar");
    let code = test.by(&jane).invite(&org, &test.email("omar"), "member");
    assert_eq!(test.by(&omar).join(&code).status, StatusCode::OK);
    (org, jane, omar)
}

/// The first to open an item keeps its room, which starts empty; the next is told the keeper's
/// updates, and each update reaches the room's others, not its sender, nor a member with another
/// item open.
fn edits_reach_the_room_and_no_one_else(test: &Test) {
    let (org, jane, omar) = team(test);
    let lina = test.person("lina");
    let code = test.by(&jane).invite(&org, &test.email("lina"), "member");
    assert_eq!(test.by(&lina).join(&code).status, StatusCode::OK);
    let mut janes = open(test, &org, &jane);
    let mut omars = open(test, &org, &omar);
    let mut linas = open(test, &org, &lina);

    janes.say(&opening("i1"));
    assert_eq!(janes.opened(), (true, vec![]), "the first keeps it, empty");
    janes.say(&update("AQ=="));
    std::thread::sleep(SETTLE);

    omars.say(&opening("i1"));
    assert_eq!(omars.opened(), (false, vec!["AQ==".into()]));
    linas.say(&opening("i2"));
    assert_eq!(linas.opened(), (true, vec![]), "another item, another room");

    omars.say(&update("Ag=="));
    assert_eq!(janes.update(), "Ag==");
    assert!(omars.hears_no_edit(), "not told its own update");
    assert!(linas.hears_no_edit(), "not told another room's update");
}

/// A newcomer reads the log as the keeper compacted it: the updates up to the place the
/// keeper names replaced by its copy, a later one (in flight to the keeper as it compacted)
/// kept; a compaction from anyone else is ignored.
fn the_keeper_alone_compacts_the_log(test: &Test) {
    let (org, jane, omar) = team(test);
    let lina = test.person("lina");
    let code = test.by(&jane).invite(&org, &test.email("lina"), "member");
    assert_eq!(test.by(&lina).join(&code).status, StatusCode::OK);
    let mut janes = open(test, &org, &jane);
    let mut omars = open(test, &org, &omar);
    let mut linas = open(test, &org, &lina);

    janes.say(&opening("i1"));
    janes.opened();
    omars.say(&opening("i1"));
    omars.opened();

    // Omar writes twice; Jane, the keeper, compacts up to the first's place only.
    omars.say(&update("AQ=="));
    let first = janes.until(|told| match told {
        Told::Update { seq, .. } => Some(seq),
        _ => None,
    });
    omars.say(&update("Ag=="));
    std::thread::sleep(SETTLE);
    janes.say(&Said::Compact {
        data: "Aw==".into(),
        up_to: first,
    });
    let compacted = (false, vec!["Ag==".into(), "Aw==".into()]);
    assert_eq!(
        linas.reopen_until_log_reads("i1", &compacted),
        compacted,
        "the second update, past what the compaction covers, is kept"
    );

    // Omar compacts everything, and Lina reopens: his compaction was ignored.
    omars.say(&Said::Compact {
        data: "BA==".into(),
        up_to: i64::MAX,
    });
    std::thread::sleep(SETTLE);
    linas.say(&opening("i1"));
    assert_eq!(linas.opened(), (false, vec!["Ag==".into(), "Aw==".into()]));
}

/// The keeper leaving (their socket closing) passes the room on, told; the last one leaving
/// empties it, and its next opener keeps it from nothing.
fn the_keeper_passes_on_and_an_empty_room_forgets(test: &Test) {
    let (org, jane, omar) = team(test);
    let mut janes = open(test, &org, &jane);
    let mut omars = open(test, &org, &omar);

    janes.say(&opening("i1"));
    janes.opened();
    omars.say(&opening("i1"));
    omars.opened();

    drop(janes);
    let kept = omars.until(|told| match told {
        Told::Keeper { item } => Some(item),
        _ => None,
    });
    assert_eq!(kept, idea("i1"));

    omars.say(&update("AQ=="));
    omars.say(&Said::Close {});
    omars.say(&opening("i1"));
    assert_eq!(omars.opened(), (true, vec![]), "an emptied room forgets");
}

/// Every socket is told who has what open, with their emails, after each open and close; a
/// newcomer is welcomed with it; a closed socket takes its member's avatar with it.
fn tells_everyone_who_has_what_open(test: &Test) {
    let (org, jane, omar) = team(test);
    let mut janes = open(test, &org, &jane);
    let mut omars = open(test, &org, &omar);

    janes.say(&opening("i1"));
    let jane_at_i1 = (test.email("jane"), "i1".to_string());
    assert_eq!(omars.presence(), std::slice::from_ref(&jane_at_i1));

    // Omar, a newcomer on a second socket, is welcomed with it at once.
    let mut omars_other = open(test, &org, &omar);
    assert_eq!(omars_other.presence(), std::slice::from_ref(&jane_at_i1));
    drop(omars_other);

    omars.say(&opening("i2"));
    let both = janes.until(|told| match told {
        Told::Presence { members } if members.len() == 2 => Some(named(&members)),
        _ => None,
    });
    assert!(both.contains(&jane_at_i1), "{both:?}");
    assert!(
        both.contains(&(test.email("omar"), "i2".into())),
        "{both:?}"
    );

    drop(janes);
    let left = omars.until(|told| match told {
        Told::Presence { members } if members.len() == 1 => Some(named(&members)),
        _ => None,
    });
    assert_eq!(left, [(test.email("omar"), "i2".into())]);
}

/// A message that isn't live, doesn't read, or doesn't fit is ignored: the socket goes on, and
/// its next open is answered.
fn ignores_what_does_not_fit(test: &Test) {
    let (org, jane, _omar) = team(test);
    let mut janes = open(test, &org, &jane);

    janes.say_text("hello");
    janes.say_text("live:not json");
    janes.say_text(r#"live:{"type":"keeper","item":{"kind":"idea","id":"i1"}}"#);
    janes.say(&opening(&"x".repeat(65)));
    janes.say(&update("AQ=="));
    assert!(janes.hears_no_edit(), "nothing open, nothing answered");

    janes.say(&opening("i1"));
    assert_eq!(
        janes.opened(),
        (true, vec![]),
        "the update with nothing open wasn't logged"
    );
}

fn main() {
    support::people::run(
        20,
        &tests![
            edits_reach_the_room_and_no_one_else,
            the_keeper_alone_compacts_the_log,
            the_keeper_passes_on_and_an_empty_room_forgets,
            tells_everyone_who_has_what_open,
            ignores_what_does_not_fit,
        ],
    );
}
