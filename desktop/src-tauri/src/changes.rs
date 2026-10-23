//! Told when the org changes (docs/cloud.md, §4): while someone is signed in and works in an
//! org, the app keeps a WebSocket to it on the API (`/v1/orgs/<org>/changes`, cloud.rs), which
//! the org's Durable Object (api/src/object.rs) sends a bare "changed" whenever anything of the
//! org changed: a lead another member added, a run another desktop collected, a part the
//! publisher sent. Each "changed" calls `told` (lib.rs: the state's `changed_on_the_api`), which
//! has the window fetch again and the writer look for proposals to write. What changed is never
//! said: each reads it through the routes.
//!
//! ```text
//!   connect ──"changed"──> told        a change, anywhere in the org
//!           ──every 30 s──> "ping"      which the API answers "pong", keeping it open
//!           ──75 s silent─> reconnect   the connection died quietly
//!           ──session or org changed──> reconnect, as the user they are now, to the org now
//! ```
//!
//! On every (re)connect `told` is called once too, for what changed while it was away. A
//! connection that fails is tried again after 1 s, then 2, 4, … up to a minute ([`after`]); one
//! that worked starts that over.

use std::sync::Arc;
use std::time::{Duration, Instant};

use futures_util::{SinkExt, StreamExt};
use tokio_tungstenite::WebSocketStream;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::protocol::Role;

use crate::account::Account;
use crate::cloud::Refused;
use crate::remote::Remote;

/// What the API sends when something of the org changed (api/src/object.rs, `CHANGED`).
const CHANGED: &str = "changed";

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
/// every change (the module's documentation).
pub fn start(account: Arc<Account>, told: impl Fn() + Send + Sync + 'static) {
    tauri::async_runtime::spawn(listen(account, Arc::new(told)));
}

async fn listen(account: Arc<Account>, told: Arc<dyn Fn() + Send + Sync>) {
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
                told();
                follow(socket, &account, &remote, told.as_ref()).await;
            }
            // Signed out (forgotten by `checked`) or no longer in the org: the loop waits for
            // whoever signs in, or the org they choose next.
            Err(Refused::SignedOut(_) | Refused::NotFound(_)) => {}
            Err(_) => {}
        }
        tokio::time::sleep(retry).await;
        retry = after(retry);
    }
}

/// Follows `socket` until it ends: tells `told` at each "changed", pings every [`PING_EVERY`],
/// and gives up when it hears nothing for [`SILENT_FOR`], or the session or the org it was
/// opened for is no longer the one `account` works in.
async fn follow<S>(
    mut socket: WebSocketStream<S>,
    account: &Arc<Account>,
    remote: &Remote,
    told: &(dyn Fn() + Send + Sync),
) where
    S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin,
{
    let mut ping = tokio::time::interval(PING_EVERY);
    let mut look = tokio::time::interval(LOOK_EVERY);
    let mut heard = Instant::now();
    loop {
        tokio::select! {
            message = socket.next() => match message {
                Some(Ok(Message::Text(text))) => {
                    heard = Instant::now();
                    if text.as_str() == CHANGED {
                        told();
                    }
                }
                Some(Ok(Message::Close(_)) | Err(_)) | None => return,
                Some(Ok(_)) => heard = Instant::now(),
            },
            _ = ping.tick() => {
                if heard.elapsed() > SILENT_FOR
                    || socket.send(Message::text(PING)).await.is_err()
                {
                    return;
                }
            }
            _ = look.tick() => {
                if !still(account, remote) {
                    let _ = socket.close(None).await;
                    return;
                }
            }
        }
    }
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

    // Omar's desktop is told as soon as it connects, and again when Jane, on hers, adds a lead.
    #[tokio::test]
    async fn is_told_when_another_member_changes_the_org() {
        let test = crate::remote::tests::Test::new();
        let jane = test.admin("jane").await;
        let omar = test.member(&jane, "omar", MemberRole::Member).await;
        let told = Arc::new(AtomicUsize::new(0));
        let counted = told.clone();
        tokio::spawn(listen(
            omar,
            Arc::new(move || {
                counted.fetch_add(1, Ordering::SeqCst);
            }),
        ));
        let reach = |count: usize| {
            let told = told.clone();
            async move {
                for _ in 0..100 {
                    if told.load(Ordering::SeqCst) >= count {
                        return true;
                    }
                    tokio::time::sleep(Duration::from_millis(100)).await;
                }
                false
            }
        };
        assert!(reach(1).await, "told once connected");

        jane.remote()
            .unwrap()
            .add_leads("linkedin.com/in/lina", &[])
            .await
            .unwrap();

        assert!(reach(2).await, "told of Jane's lead");
    }
}
