//! The org's live editing and presence (core's `live`, docs/live.md), as its object runs them:
//! what each desktop says on its socket ([`Said`]), and what the object tells it ([`Told`]).
//!
//! - Each socket carries an [`Attached`], its attachment: whose it is and what item they have
//!   open. The runtime keeps it while the object hibernates and drops it with the socket, so a
//!   member's avatar is exactly as long-lived as their connection, with no heartbeat.
//! - Each item open is a room: the sockets with it open. Its Yjs updates are logged in the
//!   object's SQLite (`log`), for a newcomer to catch up from, and forgotten when the last one
//!   leaves: the item's text is saved through the routes meanwhile, so nothing is lost with it.
//! - The room's keeper is whoever has had it open longest (core's `keeper`): told so as they open
//!   it (`keeper: true`), or later (`Told::Keeper`) when the keeper before them leaves.
//!
//! ```text
//!   Jane opens i1  → opened {keeper: true, updates: []}   (she fills it from the saved text)
//!   Omar opens i1  → opened {keeper: false, updates: [Jane's]}
//!   Jane types     → logged; Omar is told the update
//!   Jane leaves    → Omar is told he keeps i1; when he leaves too, i1's log goes
//! ```

use serde::Deserialize;
use worker::{SqlStorageValue, WebSocket, WebSocketIncomingMessage, console_error};

use xsocial_core::live::{Attached, Item, Said, Told, keeper, standing};

use super::Org;
use crate::now;

/// The rooms' log: each Yjs update of an item open, in the order it came (`seq`). Made as the
/// object wakes, when it isn't there yet (SQLite's `IF NOT EXISTS`).
pub(super) const LOG: &str = "CREATE TABLE IF NOT EXISTS log (
    seq INTEGER PRIMARY KEY AUTOINCREMENT,
    kind TEXT NOT NULL,
    id TEXT NOT NULL,
    data TEXT NOT NULL
) STRICT;
CREATE INDEX IF NOT EXISTS log_item ON log (kind, id, seq);";

/// A row of the log, as a newcomer reads it: its place, and the update.
#[derive(Deserialize)]
struct Logged {
    seq: i64,
    data: String,
}

/// The place a row was logged at, as `INSERT … RETURNING seq` answers it.
#[derive(Deserialize)]
struct Placed {
    seq: i64,
}

impl Org {
    /// Acts on what a desktop said on `socket`. What isn't a live message ("ping" is answered by
    /// the runtime before this), doesn't fit, or comes from a socket that carries no
    /// attachment (one opened before this was deployed) is ignored: a desktop can't fail the
    /// object by what it sends.
    pub(super) fn heard(
        &self,
        socket: &WebSocket,
        message: WebSocketIncomingMessage,
    ) -> worker::Result<()> {
        let WebSocketIncomingMessage::String(text) = message else {
            return Ok(());
        };
        let Some(said) = Said::read(&text).filter(Said::fits) else {
            return Ok(());
        };
        let Some(attached) = attached(socket) else {
            return Ok(());
        };
        match said {
            Said::Open { item } => self.enter(socket, attached, item),
            Said::Close {} => self.leave(socket, attached, false).map(|_| ()),
            Said::Update { data } => self.update(socket, &attached, data),
            Said::Awareness { data } => {
                if let Some(item) = attached.item {
                    self.relay(
                        socket,
                        &item,
                        &Told::Awareness {
                            item: item.clone(),
                            data,
                        },
                    );
                }
                Ok(())
            }
            Said::Compact { data, up_to } => self.compact(socket, &attached, data, up_to),
        }
    }

    /// `socket` closed: its member leaves what they had open, as if they had said so.
    pub(super) fn closed(&self, socket: &WebSocket) -> worker::Result<()> {
        let Some(attached) = attached(socket) else {
            return Ok(());
        };
        self.leave(socket, attached, true).map(|_| ())
    }

    /// The whole of who has what open, said to `socket` as it opens, when anyone has anything:
    /// a newcomer's avatars show at once. Nothing is said when no one does, as the desktop starts
    /// each socket from no one (changes.rs).
    pub(super) fn welcome(&self, socket: &WebSocket) {
        let members = standing(self.held(None).iter().map(|(_, each)| each));
        if !members.is_empty() {
            send(socket, &Told::Presence { members });
        }
    }

    /// `socket`'s member opens `item`, leaving what they had open first. The first one in a room
    /// keeps it, which starts empty: what its log still held (the object reset before its last
    /// leaver's close came) goes, for the keeper to fill it from the saved text. Anyone after
    /// catches up from the log.
    fn enter(&self, socket: &WebSocket, attached: Attached, item: Item) -> worker::Result<()> {
        let attached = self.leave(socket, attached, false)?;
        let first = self.room(&item, None).is_empty();
        if first {
            self.forget(&item)?;
        }
        let opened = Attached {
            item: Some(item.clone()),
            since: now(),
            ..attached
        };
        store(socket, &opened)?;
        let (updates, seq) = if first {
            (Vec::new(), 0)
        } else {
            self.logged(&item)?
        };
        send(
            socket,
            &Told::Opened {
                item,
                keeper: first,
                updates,
                seq,
            },
        );
        self.tell_presence(None);
        Ok(())
    }

    /// `socket`'s member leaves what they had open (nothing, when they had nothing open): its
    /// next keeper is told so when they kept it, its log forgotten when they were its last, and
    /// everyone told who has what open now. `closing` for a socket on its way out, which the
    /// tellings leave out (the runtime may still hold it). What the socket carries now.
    fn leave(
        &self,
        socket: &WebSocket,
        attached: Attached,
        closing: bool,
    ) -> worker::Result<Attached> {
        let Some(item) = attached.item.clone() else {
            return Ok(attached);
        };
        let kept_it = self
            .keeper_of(&item, None)
            .is_some_and(|keeper| &keeper == socket);
        let left = Attached {
            item: None,
            ..attached
        };
        // A closing socket may refuse its attachment: it is left out below either way.
        match store(socket, &left) {
            Err(error) if !closing => return Err(error),
            _ => {}
        }
        let except = closing.then_some(socket);
        match self.keeper_of(&item, except) {
            None => self.forget(&item)?,
            Some(next) if kept_it => send(&next, &Told::Keeper { item }),
            Some(_) => {}
        }
        self.tell_presence(except);
        Ok(left)
    }

    /// A Yjs update to what `socket`'s member has open: relayed to the room's others, then
    /// logged, at its place `seq`, which the relay carries (for the keeper's compaction). A log
    /// that fails is relayed anyway, at place 0, which a compaction always covers: it costs only
    /// a later newcomer's catching up, never the room's others the edit. One from a member with
    /// nothing open (closed as it was on its way) is dropped.
    fn update(&self, socket: &WebSocket, attached: &Attached, data: String) -> worker::Result<()> {
        let Some(item) = &attached.item else {
            return Ok(());
        };
        let seq = match self.log(item, &data) {
            Ok(seq) => seq,
            Err(error) => {
                console_error!(
                    "an update to {}:{} wasn't logged: {error}",
                    item.kind.as_str(),
                    item.id
                );
                0
            }
        };
        let told = Told::Update {
            item: item.clone(),
            data,
            seq,
        };
        self.relay(socket, item, &told);
        Ok(())
    }

    /// The keeper's whole copy, replacing the room's log up to its place `up_to`, the last the
    /// keeper was told: a newcomer then reads one update, not every keystroke since the room
    /// opened. A later row stays, which the keeper may not have had (in flight to it as it
    /// compacted): log 1, 2, 3, 4 compacted up to 3 → the copy, 4. From anyone but the keeper,
    /// it is ignored.
    fn compact(
        &self,
        socket: &WebSocket,
        attached: &Attached,
        data: String,
        up_to: i64,
    ) -> worker::Result<()> {
        let Some(item) = &attached.item else {
            return Ok(());
        };
        if self
            .keeper_of(item, None)
            .is_none_or(|keeper| &keeper != socket)
        {
            return Ok(());
        }
        self.state.storage().sql().exec(
            "DELETE FROM log WHERE kind = ? AND id = ? AND seq <= ?",
            vec![
                item.kind.as_str().into(),
                item.id.as_str().into(),
                up_to.into(),
            ],
        )?;
        self.log(item, &data).map(|_| ())
    }

    /// Sends `told` to everyone in `item`'s room but `from`, who said it.
    fn relay(&self, from: &WebSocket, item: &Item, told: &Told) {
        for socket in self.room(item, Some(from)) {
            send(&socket, told);
        }
    }

    /// Tells every socket held (but `except`, closing) who has what open now, empty included,
    /// so a leaving member's avatar clears everywhere.
    fn tell_presence(&self, except: Option<&WebSocket>) {
        let held = self.held(except);
        let members = standing(held.iter().map(|(_, each)| each));
        let told = Told::Presence { members };
        for (socket, _) in &held {
            send(socket, &told);
        }
    }

    /// Every socket held but `except`, each with its attachment (those without one are left
    /// out: they say nothing live).
    fn held(&self, except: Option<&WebSocket>) -> Vec<(WebSocket, Attached)> {
        self.state
            .get_websockets()
            .into_iter()
            .filter(|socket| except != Some(socket))
            .filter_map(|socket| {
                let attached = attached(&socket)?;
                Some((socket, attached))
            })
            .collect()
    }

    /// The sockets with `item` open, but `except`.
    fn room(&self, item: &Item, except: Option<&WebSocket>) -> Vec<WebSocket> {
        self.held(except)
            .into_iter()
            .filter(|(_, each)| each.item.as_ref() == Some(item))
            .map(|(socket, _)| socket)
            .collect()
    }

    /// The socket keeping `item`'s room (core's `keeper`), `except` left out; `None` for a room
    /// no one is in.
    fn keeper_of(&self, item: &Item, except: Option<&WebSocket>) -> Option<WebSocket> {
        let held = self.held(except);
        let at = keeper(held.iter().map(|(_, each)| each), item)?;
        held.into_iter().nth(at).map(|(socket, _)| socket)
    }

    /// `item`'s logged updates, oldest first, and the last one's place (0 for none).
    fn logged(&self, item: &Item) -> worker::Result<(Vec<String>, i64)> {
        let rows: Vec<Logged> = self
            .state
            .storage()
            .sql()
            .exec(
                "SELECT seq, data FROM log WHERE kind = ? AND id = ? ORDER BY seq",
                vec![item.kind.as_str().into(), item.id.as_str().into()],
            )?
            .to_array()?;
        // The last place, 0 for an empty log: [seq 4 "AQ==", seq 9 "Ag=="] → 9.
        let seq = rows.iter().map(|row| row.seq).max().unwrap_or(0);
        Ok((rows.into_iter().map(|row| row.data).collect(), seq))
    }

    /// Logs one update of `item`'s; its place.
    fn log(&self, item: &Item, data: &str) -> worker::Result<i64> {
        let bindings: Vec<SqlStorageValue> = vec![
            item.kind.as_str().into(),
            item.id.as_str().into(),
            data.into(),
        ];
        let placed: Placed = self
            .state
            .storage()
            .sql()
            .exec(
                "INSERT INTO log (kind, id, data) VALUES (?, ?, ?) RETURNING seq",
                bindings,
            )?
            .one()?;
        Ok(placed.seq)
    }

    /// Forgets `item`'s log: its room emptied, or compacted.
    fn forget(&self, item: &Item) -> worker::Result<()> {
        self.state.storage().sql().exec(
            "DELETE FROM log WHERE kind = ? AND id = ?",
            vec![item.kind.as_str().into(), item.id.as_str().into()],
        )?;
        Ok(())
    }
}

/// What `socket` carries; `None` for one with no attachment, or one that no longer reads.
pub(super) fn attached(socket: &WebSocket) -> Option<Attached> {
    let text = socket.deserialize_attachment::<String>().ok().flatten()?;
    serde_json::from_str(&text).ok()
}

/// Puts `attached` on `socket`. Kept as JSON text: the runtime's own conversion of a struct
/// (serde_wasm_bindgen) is a JS object whose round trip this needn't depend on.
pub(super) fn store(socket: &WebSocket, attached: &Attached) -> worker::Result<()> {
    let text = serde_json::to_string(attached)
        .map_err(|error| worker::Error::RustError(error.to_string()))?;
    socket.serialize_attachment(text)
}

/// Sends `told` on `socket`. One that fails (closing as it is sent) is left to its close.
fn send(socket: &WebSocket, told: &Told) {
    let _ = socket.send_with_str(told.message());
}
