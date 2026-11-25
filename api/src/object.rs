//! The org's Durable Object, `Org` (docs/cloud.md, §4): one per org, named by its id, which holds
//! its members' desktops' WebSockets and tells them, whenever something of the org's changed,
//! what it was, named by its topic ("changed:leads", core's `changes`), for each desktop to
//! fetch again only the screens showing it. What changed within the topic is never said: a
//! desktop reads it through the routes, which check who may read what.
//!
//! ```text
//!   desktop ──GET /v1/orgs/<org>/changes (WebSocket)──> Worker ──/connect──> Org
//!   desktop ──POST /v1/orgs/<org>/leads──> Worker ──/changed?topics=leads──> Org ──"changed:leads"──> desktops
//! ```
//!
//! Chat rides the same sockets (object/chat.rs, docs/chat.md §4): what happened in a
//! conversation goes, as "chat:…", only to the sockets of those who may read it.
//!
//! The sockets hibernate: while nothing changes, the object is evicted from memory and costs
//! nothing, and Cloudflare keeps the connections open. A desktop keeps its socket alive by
//! sending "ping", which the runtime answers "pong" itself, without waking the object.
//!
//! It also runs the org's publisher (src/publisher.rs): its alarm is set for when the publisher
//! should next run (`Publisher::next_wake`: the next part due, or when pacing next lets a member
//! send one), and set again after every change, which may have scheduled, cancelled or let one go.
//! When it rings, the publisher sends what is due, the desktops are told, and it is set again.
//! Should one be lost (the runtime gives up on an alarm that keeps failing), the Worker's cron
//! sets it again within 10 minutes for every org with parts waiting (src/lib.rs, `scheduled`).
//!
//! ```text
//!   change ──/changed──> Org ──alarm at next wake──> publish_due ──"changed:schedules,…"──> desktops
//!                         ^────────────── set again ───────────────┘
//! ```
//!
//! The same alarm watches the org's run under way: it rings at the run's lease end, should that
//! come first, and ends the run if its desktop went silent (a read of the runs would too, but
//! none may come), telling the desktops "changed:runs", so every open Runs screen offers "Run
//! now" again within a second of the lease running out. A desktop that held the run meanwhile
//! just moves the next ring on.
//!
//! An object is named by its org's id, but cannot read that name back, so the Worker gives it
//! with every request (`?org=`), and it keeps it in its storage for its alarm and chat.

pub mod chat;
mod live;

use std::cell::RefCell;

use chrono::{DateTime, Utc};
use worker::{
    Context, DurableObject, Env, Headers, Method, ObjectNamespace, Request, RequestInit, Response,
    State, Stub, WebSocket, WebSocketIncomingMessage, WebSocketPair, console_error, durable_object,
    worker_sys::WebSocketRequestResponsePair,
};

use xsocial_core::changes::{Topic, message_of};
use xsocial_core::conversations::live::DesktopEvent;
use xsocial_core::live::Attached;

use crate::http::Refusal;
use crate::models::Db;
use crate::publisher::Publisher;
use crate::{Call, now, orgs, publora_url};

/// Where the object keeps its org's id, in its storage.
const ORG_STORAGE_KEY: &str = "org";

/// The soonest an alarm is set for after now, in milliseconds: a run that left a part due sets
/// the next a second on at least, never in a loop at once.
const MIN_ALARM_DELAY_MS: i64 = 1000;

/// A desktop's keep-alive, and the answer the runtime gives it without waking the object.
const PING: &str = "ping";
const PONG: &str = "pong";

/// The address the Worker reaches its org's object at: any host will do, as a stub only routes
/// by path. `/connect?org=<id>&member=<id>&email=<email>` opens a socket; `/changed?org=<id>`
/// tells every socket, and sets the publisher's alarm again; `/arm?org=<id>` only sets the alarm
/// again (the cron's backstop, [`arm_org_alarm`]); `/chat?org=<id>` sends chat's events to those
/// who may read them (object/chat.rs).
const OBJECT_ADDRESS: &str = "https://org";

/// The org's object. Its live editing and presence (object/live.rs) keep what each member has
/// open on their socket, and each room's log in the object's SQLite.
#[durable_object]
pub struct Org {
    state: State,
    env: Env,
    /// When it last relayed each member's typing in each conversation (object/chat.rs). A
    /// `RefCell`, as the runtime hands every handler `&self`: it is changed inside, one handler
    /// at a time, as the object runs one at a time.
    typing_relayed_at: RefCell<chat::TypingRelayedAtByKey>,
}

impl DurableObject for Org {
    fn new(state: State, env: Env) -> Self {
        // A pair the runtime can't make leaves pings unanswered, which only costs a desktop its
        // keep-alive: it reconnects when its socket drops.
        if let Ok(pair) = WebSocketRequestResponsePair::new(PING, PONG) {
            state.set_websocket_auto_response(&pair);
        }
        // The rooms' log, made on the first wake. Should it fail, every update fails to log in
        // turn, which a desktop never hears of: its edits still reach the room's others.
        if let Err(error) = state.storage().sql().exec(live::LOG, None) {
            console_error!("the rooms' log can't be made: {error}");
        }
        Self {
            state,
            env,
            typing_relayed_at: RefCell::default(),
        }
    }

    async fn fetch(&self, mut request: Request) -> worker::Result<Response> {
        match request.path().as_str() {
            "/connect" => self.open_socket(&request).await,
            // What happened in chat, for those who may read it (object/chat.rs).
            "/chat" => {
                if let Some(org) = read_query(&request, "org")? {
                    self.remember_org(&org).await?;
                }
                let body = request.text().await?;
                let delivery: chat::ChatDelivery = serde_json::from_str(&body)
                    .map_err(|error| worker::Error::RustError(format!("a delivery: {error}")))?;
                self.deliver_chat(&delivery);
                Ok(Response::empty()?.with_status(204))
            }
            // What changed, named (`?topics=leads`): told to every desktop as it is.
            "/changed" => {
                let topics = read_query(&request, "topics")?.unwrap_or_default();
                self.tell_every_socket(&format!("changed:{topics}"));
                if let Some(org) = read_query(&request, "org")? {
                    self.remember_org(&org).await?;
                    self.arm_alarm(&org).await?;
                }
                Ok(Response::empty()?.with_status(204))
            }
            // The cron's backstop: the alarm set again, the desktops told nothing.
            "/arm" => {
                if let Some(org) = read_query(&request, "org")? {
                    self.remember_org(&org).await?;
                    self.arm_alarm(&org).await?;
                }
                Ok(Response::empty()?.with_status(204))
            }
            _ => Response::error("Not found", 404),
        }
    }

    /// The object's turn: ends the org's run whose lease ran out (its desktop went silent),
    /// telling the desktops, whose Runs bar then offers "Run now" again; the publisher sends what
    /// is due, telling them if anything changed; and the alarm is set for the next turn. A
    /// failure is thrown, for the runtime to ring again (it retries a failed alarm, a few times,
    /// waiting longer each time).
    async fn alarm(&self) -> worker::Result<Response> {
        let Some(org) = self.state.storage().get::<String>(ORG_STORAGE_KEY).await? else {
            return Response::ok("no org");
        };
        let environment = self.build_environment()?;
        // Rung at a lease's end: none ended when its desktop held the run meanwhile.
        if environment.db.runs().end_expired_now(&org, now()).await? > 0 {
            self.tell_every_socket(&message_of(&[Topic::Runs]));
        }
        // What it sent changed the schedules' parts, the engagements made and the posts.
        if environment
            .build_publisher()
            .publish_due(&org, now())
            .await?
        {
            self.tell_every_socket(&message_of(&[
                Topic::Schedules,
                Topic::Engagements,
                Topic::Publications,
            ]));
        }
        self.arm_alarm(&org).await?;
        Response::ok("published")
    }

    /// A desktop's messages on its socket: chat's typing (object/chat.rs), else live editing's
    /// (object/live.rs): opening and closing an item, its edits and its cursor. "ping" never
    /// comes here: the runtime answers it itself.
    async fn websocket_message(
        &self,
        socket: WebSocket,
        message: WebSocketIncomingMessage,
    ) -> worker::Result<()> {
        if let WebSocketIncomingMessage::String(text) = &message
            && let Some(event) =
                DesktopEvent::parse_socket_message(text).filter(DesktopEvent::is_within_bounds)
        {
            return self.relay_desktop_event(&socket, event).await;
        }
        self.heard(&socket, message)
    }

    /// The desktop went away: its socket is closed in answer, and the runtime forgets it. Its
    /// member leaves what they had open (object/live.rs), so their avatar goes with them.
    async fn websocket_close(
        &self,
        socket: WebSocket,
        _code: usize,
        _reason: String,
        _was_clean: bool,
    ) -> worker::Result<()> {
        // Closed already, when the runtime answered the close itself: nothing more to do.
        let _ = socket.close(Some(1000), Some("closed"));
        self.closed(&socket)
    }

    async fn websocket_error(
        &self,
        _socket: WebSocket,
        error: worker::Error,
    ) -> worker::Result<()> {
        console_error!("a desktop's socket failed: {error}");
        Ok(())
    }
}

impl Org {
    /// Opens a socket for the member `?member=` and `?email=` name, tagged with their id (for
    /// telling one member alone, or closing a member's sockets as they leave), held by the
    /// runtime so the object may hibernate. It carries them (object/live.rs, its attachment),
    /// with nothing open yet, and is told who has what open. The org `?org=` names is kept, for
    /// chat's typing to read its conversations. (Not `connect`: `#[durable_object]` gives the
    /// object one of its own, for TCP.)
    async fn open_socket(&self, request: &Request) -> worker::Result<Response> {
        if let Some(org) = read_query(request, "org")? {
            self.remember_org(&org).await?;
        }
        let member = read_query(request, "member")?.unwrap_or_default();
        let email = read_query(request, "email")?.unwrap_or_default();
        let pair = WebSocketPair::new()?;
        self.state
            .accept_websocket_with_tags(&pair.server, &[member.as_str()]);
        let attached = Attached {
            member,
            email,
            item: None,
            since: now(),
        };
        live::store(&pair.server, &attached)?;
        self.welcome(&pair.server);
        Response::from_websocket(pair.client)
    }

    /// Sends `message` to every socket held. One that fails (closing as it is sent) is left to
    /// its close.
    fn tell_every_socket(&self, message: &str) {
        for socket in self.state.get_websockets() {
            let _ = socket.send_with_str(message);
        }
    }

    /// Keeps `org` as the object's org, once, for its alarm and chat.
    async fn remember_org(&self, org: &str) -> worker::Result<()> {
        let storage = self.state.storage();
        if storage.get::<String>(ORG_STORAGE_KEY).await?.is_none() {
            storage.put(ORG_STORAGE_KEY, org).await?;
        }
        Ok(())
    }

    /// Sets the alarm for the sooner of when the publisher should next run for `org` and when its
    /// run under way's lease runs out, at least a second from now; clears it when neither waits.
    async fn arm_alarm(&self, org: &str) -> worker::Result<()> {
        let environment = self.build_environment()?;
        let now = now();
        let storage = self.state.storage();
        // Both read at once.
        let (publish, lease) = futures_util::future::try_join(
            environment.build_publisher().next_wake(org, now),
            environment.db.runs().lease_until(org),
        )
        .await?;
        let Some(wake) = find_soonest_wake(publish, lease) else {
            return storage.delete_alarm().await;
        };
        let at = DateTime::<Utc>::from_timestamp_millis(wake.max(now + MIN_ALARM_DELAY_MS))
            .ok_or_else(|| worker::Error::RustError(format!("no such moment: {wake}")))?;
        storage.set_alarm(at).await
    }

    /// Builds what the publisher and chat read with, from the Worker's environment.
    fn build_environment(&self) -> worker::Result<Environment> {
        Ok(Environment {
            db: Db::new(self.env.d1("DB")?),
            files: self.env.bucket("DATA")?,
            secrets_key: self
                .env
                .secret("SECRETS_KEY")
                .ok()
                .map(|key| key.to_string()),
            publora_url: publora_url(&self.env),
        })
    }
}

/// What the publisher sends with, owned by the object while it runs: the database, the bucket
/// the Apify items are in, the key secrets are sealed under, and where Publora is.
struct Environment {
    db: Db,
    files: worker::Bucket,
    secrets_key: Option<String>,
    publora_url: String,
}

impl Environment {
    /// Builds the publisher over this environment.
    fn build_publisher(&self) -> Publisher<'_> {
        Publisher {
            db: &self.db,
            files: &self.files,
            secrets_key: self.secrets_key.as_deref(),
            publora_url: &self.publora_url,
        }
    }
}

/// What of an org changed: the org, and the topics its desktops are told (core's `changes`).
pub struct OrgChange<'a> {
    pub org: &'a str,
    pub topics: &'a [Topic],
}

/// Finds the sooner of two moments the object should wake at, each `None` when nothing waits
/// for it: the publisher's next turn and the end of a run's lease.
///
/// | publish | lease | wake  |
/// | ------- | ----- | ----- |
/// | 13:00   | 12:05 | 12:05 |
/// | 13:00   | none  | 13:00 |
/// | none    | none  | none  |
fn find_soonest_wake(publish: Option<i64>, lease: Option<i64>) -> Option<i64> {
    [publish, lease].into_iter().flatten().min()
}

/// Reads the query parameter `name` of `request`'s URL; `None` when it isn't there.
fn read_query(request: &Request, name: &str) -> worker::Result<Option<String>> {
    Ok(request
        .url()?
        .query_pairs()
        .find(|(key, _)| key == name)
        .map(|(_, value)| value.into_owned()))
}

/// `GET /v1/orgs/<org>/changes`, a WebSocket upgrade: the user's desktop's socket to the org's
/// object, told "changed" after every change to the org's data, and carrying its live editing
/// (object/live.rs) and chat (object/chat.rs). The session is checked as it opens, as for every
/// route; a 426 for a request that does not ask for a WebSocket. The member's email goes with
/// them, once, for the others' labels on their avatar and cursor.
pub async fn connect_socket(
    org: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    let upgrade = request.headers().get("Upgrade")?;
    if !upgrade.is_some_and(|upgrade| upgrade.eq_ignore_ascii_case("websocket")) {
        return Err(Refusal::new(426, "This route opens a WebSocket."));
    }
    let user = call
        .db
        .users()
        .by_id(&entered.user)
        .await?
        .ok_or_else(|| Refusal::internal("a member with no account"))?;
    let headers = Headers::new();
    headers.set("Upgrade", "websocket")?;
    let mut init = RequestInit::new();
    init.with_method(Method::Get).with_headers(headers);
    let mut url = worker::Url::parse(&format!("{OBJECT_ADDRESS}/connect"))
        .map_err(|error| Refusal::internal(format!("the object's address: {error}")))?;
    url.query_pairs_mut()
        .append_pair("org", org)
        .append_pair("member", &entered.user)
        .append_pair("email", &user.email);
    let to_object = Request::new_with_init(url.as_str(), &init)?;
    let stub = call.objects.id_from_name(org)?.get_stub()?;
    Ok(stub.fetch_with_request(to_object).await?)
}

/// Has `org`'s object set its publisher's alarm again, by what waits now (`Publisher::next_wake`),
/// telling its desktops nothing: the cron's backstop (src/lib.rs, `scheduled`), awaited, so a
/// failure is the caller's to log.
pub async fn arm_org_alarm(objects: &ObjectNamespace, org: &str) -> worker::Result<()> {
    let stub = objects.id_from_name(org)?.get_stub()?;
    let mut url = worker::Url::parse(&format!("{OBJECT_ADDRESS}/arm"))
        .map_err(|error| worker::Error::RustError(format!("the object's address: {error}")))?;
    url.query_pairs_mut().append_pair("org", org);
    let mut init = RequestInit::new();
    init.with_method(Method::Post);
    let request = Request::new_with_init(url.as_str(), &init)?;
    stub.fetch_with_request(request).await?;
    Ok(())
}

/// Tells the org's object what of the org's changed (`change`), for it to tell every desktop,
/// once the answer is on its way (`Context::wait_until`): the caller never waits on it. A failure
/// is only logged: the desktops miss one change, and catch up at the next of its topics.
pub fn tell_change(objects: &ObjectNamespace, change: &OrgChange<'_>, context: &Context) {
    let (stub, request) = match build_change_request(objects, change) {
        Ok(stub_and_request) => stub_and_request,
        Err(error) => {
            console_error!(
                "org {}'s object can't be told of a change: {error}",
                change.org
            );
            return;
        }
    };
    let org = change.org.to_string();
    context.wait_until(async move {
        if let Err(error) = stub.fetch_with_request(request).await {
            console_error!("org {org}'s desktops weren't told of a change: {error}");
        }
    });
}

/// Like [`tell_change`], for a change that is no one org's, so `routes::changes` can't name it
/// (a user renaming themselves changes each of their orgs' members): awaited by the action
/// itself, its failure the caller's to log.
pub async fn tell_changed(
    objects: &ObjectNamespace,
    org: &str,
    topics: &[Topic],
) -> worker::Result<()> {
    let (stub, request) = build_change_request(objects, &OrgChange { org, topics })?;
    stub.fetch_with_request(request).await?;
    Ok(())
}

/// Builds the org's object, and the request telling it the topics changed:
/// `POST {OBJECT_ADDRESS}/changed?org=acme&topics=schedules,publications`.
fn build_change_request(
    objects: &ObjectNamespace,
    change: &OrgChange<'_>,
) -> worker::Result<(Stub, Request)> {
    let stub = objects.id_from_name(change.org)?.get_stub()?;
    let mut url = worker::Url::parse(&format!("{OBJECT_ADDRESS}/changed"))
        .map_err(|error| worker::Error::RustError(format!("the object's address: {error}")))?;

    // "leads", or "schedules,publications": the topics as the message names them.
    let message = message_of(change.topics);
    let topic_names = message.trim_start_matches("changed:");
    url.query_pairs_mut()
        .append_pair("org", change.org)
        .append_pair("topics", topic_names);

    let mut init = RequestInit::new();
    init.with_method(Method::Post);
    let request = Request::new_with_init(url.as_str(), &init)?;
    Ok((stub, request))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wakes_for_whichever_comes_first() {
        assert_eq!(
            find_soonest_wake(Some(13_000), Some(12_050)),
            Some(12_050),
            "a lease's end"
        );
        assert_eq!(
            find_soonest_wake(Some(13_000), None),
            Some(13_000),
            "no run under way"
        );
        assert_eq!(
            find_soonest_wake(None, Some(12_050)),
            Some(12_050),
            "nothing to publish"
        );
        assert_eq!(find_soonest_wake(None, None), None);
    }
}
