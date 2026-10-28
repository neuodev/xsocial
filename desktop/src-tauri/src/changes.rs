//! Told when the org changes (docs/cloud.md, §4): while someone is signed in and works in an
//! org, the app keeps a WebSocket to it on the API (`/v1/orgs/<org>/changes`, cloud.rs), which
//! the org's Durable Object (api/src/object.rs) sends "changed:" and the topics that changed
//! (packages/core/src/changes.rs) whenever anything of the org changed: "changed:leads" for a
//! lead another member added, "changed:runs,activities" for a run another desktop collected.
//! Each calls `told` with its topics (lib.rs: the state's `changed_on_the_api`), so only the
//! window's screens showing them fetch again, and the writer looks for proposals to write only
//! when activities or proposals changed. What changed is read through the routes.
//!
//! ```text
//!   connect ──"changed:leads"──> told([leads])   a change, anywhere in the org
//!           ──every 30 s──> "ping"                which the API answers "pong", keeping it open
//!           ──75 s silent─> reconnect             the connection died quietly
//!           ──session or org changed──> reconnect, as the user they are now, to the org now
//! ```
//!
//! On every (re)connect `told` is called once too, with everything, for what changed while it
//! was away. A connection that fails is tried again after 1 s, then 2, 4, … up to a minute
//! ([`after`]); one that worked starts that over. Each connection, its end and each change are
//! in the app's log (logs.rs), to see afterwards what the window was told and when.
//!
//! The same socket carries live editing (live.rs): what the window says goes out as it comes,
//! and the object's "live:…" messages go to `live`, which tells the window.
//!
//! ```text
//!   window ──say──> live's queue ──"live:{"type":"open",…}"──> the org's object
//!   the org's object ──"live:{"type":"update",…}"──> live.heard ──> monitor-live
//! ```

use std::sync::Arc;
use std::time::{Duration, Instant};

use futures_util::{SinkExt, StreamExt};
use serde_json::json;
use tokio_tungstenite::WebSocketStream;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::protocol::Role;
use xsocial_core::changes::{Topic, read_message};

use crate::account::Account;
use crate::cloud::Refused;
use crate::live::Live;
use crate::logs::{self, Level};
use crate::remote::Remote;

/// Told the topics that changed: `&[Topic::Leads]`.
type Told = dyn Fn(&[Topic]) + Send + Sync;

/// The keep-alive the API answers without waking the org's object.
const PING: &str = "ping";

/// How often a ping is sent.
const PING_EVERY: Duration = Duration::from_secs(30);

/// How long the socket may hear nothing, not even a pong, before it is given up as dead.
const SILENT_FOR: Duration = Duration::from_secs(75);

/// How often it looks whether someone is signed in in an org, while none is, and whether the
/// session or the org changed, while connected.
const LOOK_EVERY: Duration = Duration::from_secs(5);

/// The wait before trying again after the first failed connection, and the longest.
const FIRST_RETRY: Duration = Duration::from_secs(1);
const LAST_RETRY: Duration = Duration::from_secs(60);

/// Keeps the socket to the org of `account` open for as long as the app runs, calling `told` at
/// every change and carrying `live`'s messages both ways (the module's documentation).
pub fn start(
    account: Arc<Account>,
    told: impl Fn(&[Topic]) + Send + Sync + 'static,
    live: Arc<Live>,
) {
    tauri::async_runtime::spawn(listen(account, Arc::new(told), live));
}

async fn listen(account: Arc<Account>, told: Arc<Told>, live: Arc<Live>) {
    let mut retry = FIRST_RETRY;
    loop {
        let remote = match account.remote() {
            Ok(remote) if account.presence().signed_in() => remote,
            _ => {
                tokio::time::sleep(LOOK_EVERY).await;
                continue;
            }
        };
        let opened = account.cloud().changes(&remote.token, &remote.org).await;
        match remote.checked(opened) {
            Ok(upgraded) => {
                retry = FIRST_RETRY;
                let socket = WebSocketStream::from_raw_socket(upgraded, Role::Client, None).await;
                logs::record(
                    Level::Info,
                    "changes-connected",
                    "Listening to the org's changes",
                    json!({}),
                );
                // Whatever changed while it was away is unknown: everything may have.
                told(&[Topic::Everything]);
                let ended = follow(socket, &account, &remote, told.as_ref(), &live).await;
                logs::record(Level::Info, "changes-ended", ended, json!({}));
            }
            // Signed out (forgotten by `checked`) or no longer in the org: the loop waits for
            // whoever signs in, or the org they choose next.
            Err(Refused::SignedOut(_) | Refused::NotFound(_)) => {}
            Err(refused) => {
                let context = json!({ "retry_in_s": retry.as_secs() });
                logs::record(Level::Warn, "changes-failed", refused.message(), context);
            }
        }
        tokio::time::sleep(retry).await;
        retry = after(retry);
    }
}

/// Follows `socket` until it ends, and says why: tells `told` the topics of each "changed:…"
/// and `live` each "live:…", sends what `live` queued, pings every [`PING_EVERY`], and gives up
/// when it hears nothing for [`SILENT_FOR`], or the session or the org it was opened for is no
/// longer the one `account` works in.
async fn follow<S>(
    mut socket: WebSocketStream<S>,
    account: &Arc<Account>,
    remote: &Remote,
    told: &Told,
    live: &Live,
) -> &'static str
where
    S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin,
{
    let mut ping = tokio::time::interval(PING_EVERY);
    let mut look = tokio::time::interval(LOOK_EVERY);
    let mut heard = Instant::now();
    // What waited while it was away is dropped: the object forgot this desktop's room, and the
    // window, told it reconnected, opens its item again and sends its whole copy.
    let mut outbox = live.outbox().lock().await;
    while outbox.try_recv().is_ok() {}
    live.connected();
    loop {
        tokio::select! {
            message = socket.next() => match message {
                Some(Ok(Message::Text(text))) => {
                    heard = Instant::now();
                    if let Some(topics) = read_message(text.as_str()) {
                        heard_of(&topics);
                        told(&topics);
                    } else if let Some(relayed) = xsocial_core::live::Told::read(text.as_str()) {
                        live.heard(&relayed);
                    }
                }
                Some(Ok(Message::Close(_))) => return "The API closed the connection",
                Some(Err(_)) | None => return "The connection broke",
                Some(Ok(_)) => heard = Instant::now(),
            },
            // What the window said, sent as it was queued. The queue never closes while `live`
            // stands, which outlives this loop: a `None` would only mean the app is going.
            queued = outbox.recv() => {
                let Some(text) = queued else {
                    return "The app stopped";
                };
                if socket.send(Message::text(text)).await.is_err() {
                    return "The connection broke";
                }
            }
            _ = ping.tick() => {
                if heard.elapsed() > SILENT_FOR {
                    return "The connection went silent";
                }
                if socket.send(Message::text(PING)).await.is_err() {
                    return "The connection broke";
                }
            }
            _ = look.tick() => {
                if !still(account, remote) {
                    let _ = socket.close(None).await;
                    return "Signed out, or switched org";
                }
            }
        }
    }
}

/// Records in the log that the API said `topics` changed:
/// `{"event":"changed","message":"leads, tags","context":{"topics":["leads","tags"]}}`.
fn heard_of(topics: &[Topic]) {
    let named: Vec<&str> = topics.iter().map(|topic| topic.as_str()).collect();
    let context = json!({ "topics": named });
    logs::record(Level::Info, "changed", &named.join(", "), context);
}

/// Whether `account` still works in the org `remote` is for, with the same session.
fn still(account: &Arc<Account>, remote: &Remote) -> bool {
    account.presence().signed_in()
        && account
            .remote()
            .is_ok_and(|now| now.token == remote.token && now.org == remote.org)
}

/// The wait before the next try after waiting `retry`: twice as long, at most a minute.
///
/// ```text
/// 1 s → 2 s → 4 s → … → 32 s → 60 s → 60 s
/// ```
fn after(retry: Duration) -> Duration {
    (retry * 2).min(LAST_RETRY)
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;
    use crate::cloud::Role as MemberRole;

    #[test]
    fn waits_twice_as_long_after_each_failure_up_to_a_minute() {
        let waits: Vec<u64> = std::iter::successors(Some(FIRST_RETRY), |retry| Some(after(*retry)))
            .take(8)
            .map(|wait| wait.as_secs())
            .collect();

        assert_eq!(waits, [1, 2, 4, 8, 16, 32, 60, 60]);
    }

    /// A `Live` that tells no window.
    fn unheard() -> Arc<Live> {
        Arc::new(Live::new(Arc::new(|_: crate::live::Heard<'_>| {})))
    }

    /// Whether `reached` holds within 10 s, looked at every 100 ms.
    async fn within(reached: impl Fn() -> bool) -> bool {
        for _ in 0..100 {
            if reached() {
                return true;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        false
    }

    // Omar's desktop is told everything as soon as it connects, the leads when Jane, on hers,
    // adds one, and that she has an idea open when her window opens it.
    #[tokio::test]
    async fn is_told_what_another_member_changes_in_the_org() {
        let test = crate::remote::tests::Test::new();
        let jane = test.admin("jane").await;
        let omar = test.member(&jane, "omar", MemberRole::Member).await;
        let told = Arc::new(AtomicUsize::new(0));
        let heard = Arc::new(std::sync::Mutex::new(Vec::new()));
        let (counted, kept) = (told.clone(), heard.clone());
        let omars_live = unheard();
        tokio::spawn(listen(
            omar,
            Arc::new(move |topics: &[Topic]| {
                kept.lock().unwrap().push(topics.to_vec());
                counted.fetch_add(1, Ordering::SeqCst);
            }),
            omars_live.clone(),
        ));
        let reach = |count: usize| {
            let told = told.clone();
            within(move || told.load(Ordering::SeqCst) >= count)
        };
        assert!(reach(1).await, "told once connected");

        jane.remote()
            .unwrap()
            .add_leads("linkedin.com/in/lina", &[])
            .await
            .unwrap();

        assert!(reach(2).await, "told of Jane's lead");
        assert_eq!(
            heard.lock().unwrap().as_slice(),
            [vec![Topic::Everything], vec![Topic::Leads]]
        );

        // Jane's desktop connects, and her window opens idea i1: Omar's is told she has it open.
        let janes_live = unheard();
        tokio::spawn(listen(jane, Arc::new(|_: &[Topic]| {}), janes_live.clone()));
        let item = xsocial_core::live::Item {
            kind: xsocial_core::live::Kind::Idea,
            id: "i1".into(),
        };
        let open = xsocial_core::live::Said::Open { item: item.clone() };
        // Said again every 100 ms: what is said before her socket is up is dropped as it
        // connects, as her window would open it again then.
        let opened = within(|| {
            let _ = janes_live.say(&open);
            omars_live.presences().iter().any(|each| each.item == item)
        })
        .await;
        assert!(opened, "told Jane has i1 open");
    }
}
