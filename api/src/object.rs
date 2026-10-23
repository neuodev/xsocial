//! The org's Durable Object, `Org` (docs/cloud.md, §4): one per org, named by its id, which holds
//! its members' desktops' WebSockets and tells them, with a bare "changed", whenever something
//! of the org's changed, for each desktop to fetch again what it shows (as `monitor-changed`
//! does on the desktop today). What changed is never said: a desktop reads it through the routes,
//! which check who may read what.
//!
//! ```text
//!   desktop ──GET /v1/orgs/<org>/changes (WebSocket)──> Worker ──/connect──> Org
//!   desktop ──POST /v1/orgs/<org>/leads─────────────────> Worker ──/changed──> Org ──"changed"──> desktops
//! ```
//!
//! The sockets hibernate: while nothing changes, the object is evicted from memory and costs
//! nothing, and Cloudflare keeps the connections open. A desktop keeps its socket alive by
//! sending "ping", which the runtime answers "pong" itself, without waking the object.
//!
//! The publisher, which sends each member's schedules as they fall due, comes to it next.

use worker::{
    Context, DurableObject, Env, Headers, Method, ObjectNamespace, Request, RequestInit, Response,
    State, WebSocket, WebSocketIncomingMessage, WebSocketPair, console_error, durable_object,
    worker_sys::WebSocketRequestResponsePair,
};

use crate::Call;
use crate::http::Refusal;
use crate::orgs;

/// What every socket is sent when something of its org changed.
pub const CHANGED: &str = "changed";

/// A desktop's keep-alive, and the answer the runtime gives it without waking the object.
const PING: &str = "ping";
const PONG: &str = "pong";

/// The address the Worker reaches its org's object at: any host will do, as a stub only routes
/// by path. `/connect?member=<id>` opens a socket; `/changed` tells every socket.
const OBJECT: &str = "https://org";

#[durable_object]
pub struct Org {
    state: State,
}

impl DurableObject for Org {
    fn new(state: State, _env: Env) -> Self {
        // A pair the runtime can't make leaves pings unanswered, which only costs a desktop its
        // keep-alive: it reconnects when its socket drops.
        if let Ok(pair) = WebSocketRequestResponsePair::new(PING, PONG) {
            state.set_websocket_auto_response(&pair);
        }
        Self { state }
    }

    async fn fetch(&self, request: Request) -> worker::Result<Response> {
        match request.path().as_str() {
            "/connect" => self.open(&request),
            "/changed" => {
                self.tell(CHANGED);
                Ok(Response::empty()?.with_status(204))
            }
            _ => Response::error("Not found", 404),
        }
    }

    /// A desktop says nothing but "ping", which the runtime answers itself; anything else is
    /// ignored.
    async fn websocket_message(
        &self,
        _socket: WebSocket,
        _message: WebSocketIncomingMessage,
    ) -> worker::Result<()> {
        Ok(())
    }

    /// The desktop went away: its socket is closed in answer, and the runtime forgets it.
    async fn websocket_close(
        &self,
        socket: WebSocket,
        _code: usize,
        _reason: String,
        _was_clean: bool,
    ) -> worker::Result<()> {
        // Closed already, when the runtime answered the close itself: nothing more to do.
        let _ = socket.close(Some(1000), Some("closed"));
        Ok(())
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
    /// Opens a socket for the member `?member=` names, tagged with their id (for telling one
    /// member alone, or closing a member's sockets as they leave), held by the runtime so the
    /// object may hibernate. (Not `connect`: `#[durable_object]` gives the object one of its
    /// own, for TCP.)
    fn open(&self, request: &Request) -> worker::Result<Response> {
        let member = request
            .url()?
            .query_pairs()
            .find(|(key, _)| key == "member")
            .map(|(_, value)| value.into_owned())
            .unwrap_or_default();
        let pair = WebSocketPair::new()?;
        self.state
            .accept_websocket_with_tags(&pair.server, &[member.as_str()]);
        Response::from_websocket(pair.client)
    }

    /// Sends `message` to every socket held. One that fails (closing as it is sent) is left to
    /// its close.
    fn tell(&self, message: &str) {
        for socket in self.state.get_websockets() {
            let _ = socket.send_with_str(message);
        }
    }
}

/// `GET /v1/orgs/<org>/changes`, a WebSocket upgrade: the user's desktop's socket to the org's
/// object, told "changed" after every change to the org's data. The session is checked as it
/// opens, as for every route; a 426 for a request that does not ask for a WebSocket.
pub async fn connect(
    org: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    let upgrade = request.headers().get("Upgrade")?;
    if !upgrade.is_some_and(|upgrade| upgrade.eq_ignore_ascii_case("websocket")) {
        return Err(Refusal::new(426, "This route opens a WebSocket."));
    }
    let headers = Headers::new();
    headers.set("Upgrade", "websocket")?;
    let mut init = RequestInit::new();
    init.with_method(Method::Get).with_headers(headers);
    let mut url = worker::Url::parse(&format!("{OBJECT}/connect"))
        .map_err(|error| Refusal::internal(format!("the object's address: {error}")))?;
    url.query_pairs_mut().append_pair("member", &entered.user);
    let to_object = Request::new_with_init(url.as_str(), &init)?;
    let stub = call.objects.id_from_name(org)?.get_stub()?;
    Ok(stub.fetch_with_request(to_object).await?)
}

/// Tells `org`'s object that something of the org's changed, for it to tell every desktop, once
/// the answer is on its way (`Context::wait_until`): the caller never waits on it. A failure is
/// only logged: the desktops miss one "changed", and catch up at the next.
pub fn changed(objects: &ObjectNamespace, org: &str, context: &Context) {
    let stub = objects.id_from_name(org).and_then(|id| id.get_stub());
    let stub = match stub {
        Ok(stub) => stub,
        Err(error) => {
            console_error!("org {org}'s object can't be reached: {error}");
            return;
        }
    };
    let org = org.to_string();
    context.wait_until(async move {
        let mut init = RequestInit::new();
        init.with_method(Method::Post);
        let told = match Request::new_with_init(&format!("{OBJECT}/changed"), &init) {
            Ok(request) => stub.fetch_with_request(request).await.map(|_| ()),
            Err(error) => Err(error),
        };
        if let Err(error) = told {
            console_error!("org {org}'s desktops weren't told of a change: {error}");
        }
    });
}
