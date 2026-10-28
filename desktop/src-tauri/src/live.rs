//! Live editing on this desktop (core's `live`, docs/live.md): the pipe between the window,
//! whose editors run Yjs, and the org's socket (changes.rs), whose object relays it to the
//! org's other desktops. The app reads none of what is written: it carries the window's
//! messages out as they are, and tells the window what the object told it.
//!
//! ```text
//!   window ──say(open i1)──> Live ──queue──> changes.rs ──"live:{…}"──> the org's object
//!   window <──monitor-live (opened, update, awareness, keeper)── Live <── changes.rs
//!   window <──monitor-presence (who has what open)───────────────┘
//!   window <──monitor-live-reset── on every (re)connect: open again what is open
//! ```
//!
//! Who has what open is kept too, the latest telling, for a screen opening to read at once
//! (`presences`) rather than wait for the next. Each connection starts it from no one: a
//! socket that came back has missed what changed meanwhile, and the object says it again as
//! the first message on the new one, when anyone has anything open.

use std::sync::{Arc, Mutex};

use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use xsocial_core::live::{Presence, Said, Told};

/// What the window is told (lib.rs turns each into its event).
pub enum Heard<'a> {
    /// Who has what open now, the whole org: `monitor-presence`.
    Presence(&'a [Presence]),
    /// A message of the room the window has open: `monitor-live`.
    Room(&'a Told),
    /// The socket (re)connected, its rooms forgotten: `monitor-live-reset`, for the window to
    /// open again what it has open.
    Reset,
}

/// Tells the window what was heard.
pub type Tell = Arc<dyn Fn(Heard<'_>) + Send + Sync>;

pub struct Live {
    /// What the window said, on its way to the socket, in order.
    queue: UnboundedSender<String>,
    /// The other end, taken by the socket's loop while it is connected (one at a time).
    outbox: tokio::sync::Mutex<UnboundedReceiver<String>>,
    /// Who has what open, as last told.
    present: Mutex<Vec<Presence>>,
    tell: Tell,
}

impl Live {
    pub fn new(tell: Tell) -> Self {
        let (queue, outbox) = unbounded_channel();
        Self {
            queue,
            outbox: tokio::sync::Mutex::new(outbox),
            present: Mutex::new(Vec::new()),
            tell,
        }
    }

    /// Sends `said` to the org's object, once the socket takes it: at once while connected.
    /// What is said while it is away is dropped as it comes back (`connected`), since the
    /// window opens its item again then and sends its whole copy.
    pub fn say(&self, said: &Said) -> Result<(), String> {
        self.queue
            .send(said.message())
            .map_err(|_| "The app's connection to the org has stopped.".to_string())
    }

    /// Who has what open, as last told; no one while the socket is away.
    pub fn presences(&self) -> Vec<Presence> {
        self.present
            .lock()
            .map(|present| present.clone())
            .unwrap_or_default()
    }

    /// The socket (re)connected: no one is known to have anything open until the object says,
    /// and the window opens again what it has open. Called by the socket's loop before it reads.
    pub(crate) fn connected(&self) {
        self.keep(&[]);
        (self.tell)(Heard::Reset);
    }

    /// The object told `told`: who has what open is kept and told; a room's message is told.
    pub(crate) fn heard(&self, told: &Told) {
        match told {
            Told::Presence { members } => self.keep(members),
            room => (self.tell)(Heard::Room(room)),
        }
    }

    /// The socket's loop takes what waits to go out, for as long as it is connected.
    pub(crate) fn outbox(&self) -> &tokio::sync::Mutex<UnboundedReceiver<String>> {
        &self.outbox
    }

    /// Keeps `members` as who has what open, and tells the window.
    fn keep(&self, members: &[Presence]) {
        if let Ok(mut present) = self.present.lock() {
            *present = members.to_vec();
        }
        (self.tell)(Heard::Presence(members));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use xsocial_core::live::{Item, Kind};

    /// A `Live` whose tellings are written down, as text: "presence 1", "room", "reset".
    fn written() -> (Live, Arc<Mutex<Vec<String>>>) {
        let told = Arc::new(Mutex::new(Vec::new()));
        let kept = told.clone();
        let live = Live::new(Arc::new(move |heard: Heard<'_>| {
            let line = match heard {
                Heard::Presence(members) => format!("presence {}", members.len()),
                Heard::Room(_) => "room".to_string(),
                Heard::Reset => "reset".to_string(),
            };
            kept.lock().unwrap().push(line);
        }));
        (live, told)
    }

    fn jane_at(id: &str) -> Presence {
        Presence {
            member: "u1".into(),
            email: "jane@acme.dev".into(),
            item: Item {
                kind: Kind::Idea,
                id: id.into(),
            },
        }
    }

    #[test]
    fn keeps_who_has_what_open_until_the_socket_comes_back() {
        let (live, told) = written();
        live.heard(&Told::Presence {
            members: vec![jane_at("i1")],
        });
        assert_eq!(live.presences(), [jane_at("i1")]);

        live.connected();
        assert_eq!(live.presences(), []);
        assert_eq!(*told.lock().unwrap(), ["presence 1", "presence 0", "reset"]);
    }

    #[test]
    fn tells_a_rooms_message_as_it_is() {
        let (live, told) = written();
        live.heard(&Told::Keeper {
            item: jane_at("i1").item,
        });
        assert_eq!(*told.lock().unwrap(), ["room"]);
        assert_eq!(live.presences(), [], "a room's message is no presence");
    }

    #[tokio::test]
    async fn queues_what_the_window_says_for_the_socket() {
        let (live, _) = written();
        live.say(&Said::Close {}).unwrap();
        let sent = live.outbox().lock().await.recv().await;
        assert_eq!(sent.as_deref(), Some(r#"live:{"type":"close"}"#));
    }
}
