//! Live editing and presence (docs/live.md): the org's members editing one item at once, each
//! keystroke merged into everyone's copy, their cursors drawn in each other's editors, and their
//! avatars on what they have open. It all rides the desktop's socket to the org's Durable Object
//! (api/src/object.rs), as "live:" + JSON, beside "changed:…" (core's `changes`):
//!
//! ```text
//!   Jane ──live:{"type":"open","item":{"kind":"idea","id":"i1"}}──> Org
//!        <──live:{"type":"opened","item":…,"keeper":true,"updates":[],"seq":0}──
//!   Jane ──live:{"type":"update","data":"AQLx…"}──> Org ──live:{"type":"update",…}──> Omar
//!   Org ──live:{"type":"presence","members":[{Jane at i1}, {Omar at i1}]}──> everyone
//! ```
//!
//! The object only relays and keeps: what is written is Yjs's (a CRDT, run by the editors in
//! the window), base64 bytes the object never reads. Each item open is a room: its updates are
//! logged in the object's storage while anyone has it open, for a newcomer to catch up from,
//! and dropped once the last one leaves (the item's text is saved to the API meanwhile). The
//! room's longest-standing member is its keeper ([`keeper`]): the one who fills an empty room
//! from the saved text, so it is filled once, and who compacts its log.

use std::collections::BTreeMap;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::text_enum;

/// What starts every live message on the socket, either way.
const PREFIX: &str = "live:";

/// The longest item id a message takes, in bytes. The org's ids are UUIDs (36) and Publora's
/// shorter; the bound keeps a socket's [`Attached`] within the 2 KB its attachment holds: 36 for
/// the member, 254 for the longest email, 64 for the item and the JSON around them, ~420 bytes.
pub const MAX_ID: usize = 64;

/// The longest Yjs update a message carries, in base64 characters: 512 KiB, ~384 KiB of bytes,
/// far past a keystroke's few dozen and a long post's whole state (a few KiB), within a socket
/// message's 1 MiB and a storage row's 2 MB.
pub const MAX_DATA: usize = 512 * 1024;

/// What kind of item is open, each with what its members edit together (its room's parts), by
/// the screen it is edited on. Comments and the agent's chat are written alone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// A draft, or a post scheduled (Publora's post, which the app calls a publication), in the
    /// drafts composer (Content › Drafts, Scheduled): its text, first comment and channels.
    Publication,
    /// An idea's page (Content › Ideas): its text, tags and refs.
    Idea,
    /// An issue's page (Work): its title, description and attributes.
    Issue,
    /// A project's page (Work › Projects): its name, summary, description and attributes.
    Project,
    /// A ref's peek (Content › Refs): its note.
    Ref,
    /// The org's strategy draft (Content › Strategy), one per org: its id the org's.
    OrgStrategy,
    /// A member's own strategy draft (Content › Strategy, under their name): its id theirs.
    MemberStrategy,
    /// An org skill (Settings › Skills): its SKILL.md.
    Skill,
    /// A lead's profile (Leads): the team's notes on them.
    Lead,
    /// An activity's proposal, in the review's composer: the engagement suggested for it.
    Proposal,
}

text_enum!(Kind {
    Publication => "publication",
    Idea => "idea",
    Issue => "issue",
    Project => "project",
    Ref => "ref",
    OrgStrategy => "org-strategy",
    MemberStrategy => "member-strategy",
    Skill => "skill",
    Lead => "lead",
    Proposal => "proposal",
});

/// The item a member has open: `{ kind: "idea", id: "i1" }`. Its room is its editors' shared
/// copy.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Item {
    pub kind: Kind,
    pub id: String,
}

impl Item {
    /// Whether the object takes it: an id of 1 to [`MAX_ID`] bytes. "i1" fits; "" and a
    /// 65-character id don't.
    pub fn fits(&self) -> bool {
        !self.id.is_empty() && self.id.len() <= MAX_ID
    }
}

/// What a desktop says on its socket (`live:` + JSON, tagged by `type`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "kebab-case",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum Said {
    /// The member opened `item` (and left what they had open): answered [`Told::Opened`].
    Open { item: Item },
    /// The member closed what they had open. Empty braces, not a bare variant: serde ignores
    /// the unknown fields of a bare one, which `{}` refuses like every other.
    Close {},
    /// A Yjs update to the item open, base64: logged, and relayed to the room's others.
    Update { data: String },
    /// The member's Yjs awareness (their cursor, their selection), base64: relayed, not kept.
    Awareness { data: String },
    /// The keeper's whole copy as one update, base64, holding every logged update up to the
    /// log's place `up_to` (the last it was told): those are replaced by it. Later ones stay,
    /// as the keeper may not have had them yet; one it had anyway is ignored by Yjs.
    ///
    ///   log 1, 2, 3, 4; compact up to 3 → log: the copy, 4
    Compact { data: String, up_to: i64 },
}

impl Said {
    /// Whether the object takes it: an item that fits, data within [`MAX_DATA`].
    pub fn fits(&self) -> bool {
        match self {
            Said::Open { item } => item.fits(),
            Said::Close {} => true,
            Said::Update { data } | Said::Awareness { data } | Said::Compact { data, .. } => {
                data.len() <= MAX_DATA
            }
        }
    }

    /// The message on the socket: `Said::Close {}` → `live:{"type":"close"}`.
    pub fn message(&self) -> String {
        message_of(self)
    }

    /// What a socket message says; `None` for one of another kind ("ping", "changed:…") or one
    /// that isn't a `Said`.
    pub fn read(message: &str) -> Option<Self> {
        read(message)
    }
}

/// What the org's object tells a desktop (`live:` + JSON, tagged by `type`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "kebab-case",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum Told {
    /// The answer to [`Said::Open`]: the room's log to catch up from (empty for a room just
    /// started), oldest first, its last place `seq` (0 for none), and whether this desktop
    /// keeps it.
    Opened {
        item: Item,
        keeper: bool,
        updates: Vec<String>,
        seq: i64,
    },
    /// Another member's Yjs update to `item`, at the log's place `seq`.
    Update { item: Item, data: String, seq: i64 },
    /// Another member's Yjs awareness in `item`.
    Awareness { item: Item, data: String },
    /// This desktop keeps `item`'s room now: its keeper left.
    Keeper { item: Item },
    /// Who has what open, the whole org: told after every open and close.
    Presence { members: Vec<Presence> },
}

impl Told {
    /// The message on the socket: `live:{"type":"keeper","item":{…}}`.
    pub fn message(&self) -> String {
        message_of(self)
    }

    /// What a socket message tells; `None` for one of another kind.
    pub fn read(message: &str) -> Option<Self> {
        read(message)
    }
}

/// A member with an item open: their avatar on it, in its list and on its page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Presence {
    pub member: String,
    pub email: String,
    pub item: Item,
}

/// What the object keeps on each socket (its attachment, kept while it hibernates and dropped
/// with the socket): whose it is, and what they have open since when (milliseconds, the API's
/// clock), for [`standing`] and [`keeper`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Attached {
    pub member: String,
    pub email: String,
    pub item: Option<Item>,
    pub since: i64,
}

/// Who has what open, from every socket's attachment: one per member (a member on two desktops,
/// what they opened last), sorted by member so each telling reads the same.
///
///   u2 at i1 since 5, u1 at i1 since 3, u1 at i2 since 9, u3 at nothing → [u1 at i2, u2 at i1]
pub fn standing<'a>(sockets: impl IntoIterator<Item = &'a Attached>) -> Vec<Presence> {
    // By member, the later opening replacing the earlier; a BTreeMap so they come out sorted.
    let mut latest: BTreeMap<&str, &Attached> = BTreeMap::new();
    for each in sockets {
        if each.item.is_none() {
            continue;
        }
        let later = latest
            .get(each.member.as_str())
            .is_none_or(|before| each.since > before.since);
        if later {
            latest.insert(&each.member, each);
        }
    }
    latest
        .into_values()
        .filter_map(|each| {
            Some(Presence {
                member: each.member.clone(),
                email: each.email.clone(),
                item: each.item.clone()?,
            })
        })
        .collect()
}

/// Which of `sockets` keeps `item`'s room, by its place among them: the one that has had it open
/// longest, the first of those opened in the same millisecond; `None` when no one has it open.
///
///   [u1 at i1 since 9, u2 at i2 since 1, u3 at i1 since 4] and i1 → Some(2), u3
pub fn keeper<'a>(sockets: impl IntoIterator<Item = &'a Attached>, item: &Item) -> Option<usize> {
    sockets
        .into_iter()
        .enumerate()
        .filter(|(_, each)| each.item.as_ref() == Some(item))
        // `min_by_key` keeps the first of equal keys: the earlier socket wins a tie.
        .min_by_key(|(_, each)| each.since)
        .map(|(at, _)| at)
}

/// `value` as a live message: "live:" and its JSON.
fn message_of(value: &impl Serialize) -> String {
    let json = serde_json::to_string(value).unwrap_or_default();
    format!("{PREFIX}{json}")
}

/// The value a live message holds; `None` for a message of another kind, or not of `T`.
fn read<T: DeserializeOwned>(message: &str) -> Option<T> {
    serde_json::from_str(message.strip_prefix(PREFIX)?).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn idea(id: &str) -> Item {
        Item {
            kind: Kind::Idea,
            id: id.into(),
        }
    }

    /// `member`'s socket, with `item` open since `since`.
    fn socket(member: &str, item: Option<Item>, since: i64) -> Attached {
        Attached {
            member: member.into(),
            email: format!("{member}@acme.dev"),
            item,
            since,
        }
    }

    #[test]
    fn writes_each_message_as_its_tagged_json() {
        let open = Said::Open { item: idea("i1") };
        assert_eq!(
            open.message(),
            r#"live:{"type":"open","item":{"kind":"idea","id":"i1"}}"#
        );
        assert_eq!(Said::read(&open.message()), Some(open));
        assert_eq!(Said::Close {}.message(), r#"live:{"type":"close"}"#);

        let opened = Told::Opened {
            item: idea("i1"),
            keeper: true,
            updates: vec!["AQI=".into()],
            seq: 7,
        };
        assert_eq!(
            opened.message(),
            r#"live:{"type":"opened","item":{"kind":"idea","id":"i1"},"keeper":true,"updates":["AQI="],"seq":7}"#
        );
        assert_eq!(Told::read(&opened.message()), Some(opened));

        // A compaction names the log's place it covers, `upTo` (camelCase, as every field).
        let compact = Said::Compact {
            data: "Aw==".into(),
            up_to: 3,
        };
        assert_eq!(
            compact.message(),
            r#"live:{"type":"compact","data":"Aw==","upTo":3}"#
        );
    }

    #[test]
    fn reads_nothing_from_another_message() {
        assert_eq!(Said::read("ping"), None);
        assert_eq!(Said::read("changed:leads"), None);
        assert_eq!(Told::read("live:not json"), None);
        // A told message isn't a said one, and an unknown field is refused, not ignored.
        assert_eq!(
            Said::read(r#"live:{"type":"keeper","item":{"kind":"idea","id":"i1"}}"#),
            None
        );
        assert_eq!(Said::read(r#"live:{"type":"close","item":null}"#), None);
        assert_eq!(
            Said::read(r#"live:{"type":"open","item":{"kind":"screen","id":"s1"}}"#),
            None
        );
    }

    #[test]
    fn takes_ids_and_data_within_their_bounds() {
        assert!(idea("i1").fits());
        assert!(idea(&"x".repeat(MAX_ID)).fits());
        assert!(!idea("").fits());
        assert!(!idea(&"x".repeat(MAX_ID + 1)).fits());

        let update = |length: usize| Said::Update {
            data: "A".repeat(length),
        };
        assert!(update(MAX_DATA).fits());
        assert!(!update(MAX_DATA + 1).fits());
    }

    #[test]
    fn stands_one_opening_per_member_sorted() {
        let sockets = [
            socket("u2", Some(idea("i1")), 5),
            socket("u1", Some(idea("i1")), 3),
            socket("u1", Some(idea("i2")), 9),
            socket("u3", None, 1),
        ];
        let members: Vec<(String, String)> = standing(&sockets)
            .into_iter()
            .map(|each| (each.member, each.item.id))
            .collect();
        assert_eq!(
            members,
            [("u1".into(), "i2".into()), ("u2".into(), "i1".into())]
        );
    }

    #[test]
    fn keeps_a_room_by_whoever_opened_it_first() {
        let sockets = [
            socket("u1", Some(idea("i1")), 9),
            socket("u2", Some(idea("i2")), 1),
            socket("u3", Some(idea("i1")), 4),
        ];
        assert_eq!(keeper(&sockets, &idea("i1")), Some(2));
        assert_eq!(keeper(&sockets, &idea("i2")), Some(1));
        assert_eq!(keeper(&sockets, &idea("i3")), None);

        // Opened in the same millisecond: the earlier socket keeps it.
        let tied = [
            socket("u1", Some(idea("i1")), 4),
            socket("u2", Some(idea("i1")), 4),
        ];
        assert_eq!(keeper(&tied, &idea("i1")), Some(0));
    }

    #[test]
    fn names_every_kind_as_the_window_does() {
        // The window's kinds, read in as text when the test compiles: `LIVE_KINDS` in
        // packages/common/src/app/live.ts, each a line like `"org-strategy",`.
        let window = include_str!("../../common/src/app/live.ts");
        // Every kind, by a match that fails to compile when a kind is added and not listed.
        let every = |kind: Kind| match kind {
            Kind::Publication
            | Kind::Idea
            | Kind::Issue
            | Kind::Project
            | Kind::Ref
            | Kind::OrgStrategy
            | Kind::MemberStrategy
            | Kind::Skill
            | Kind::Lead
            | Kind::Proposal => kind,
        };
        let kinds = [
            Kind::Publication,
            Kind::Idea,
            Kind::Issue,
            Kind::Project,
            Kind::Ref,
            Kind::OrgStrategy,
            Kind::MemberStrategy,
            Kind::Skill,
            Kind::Lead,
            Kind::Proposal,
        ];
        let missing: Vec<&str> = kinds
            .into_iter()
            .map(every)
            .map(Kind::as_str)
            .filter(|name| !window.contains(&format!("\t\"{name}\",")))
            .collect();
        assert!(missing.is_empty(), "LIVE_KINDS lacks {missing:?}");
    }
}
