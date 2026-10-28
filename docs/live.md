# Live editing

The org's members edit an item together, as in Google Docs: each keystroke reaches everyone who
has it open within a moment, merged with theirs, their carets drawn in each other's editors in
their avatar's colour, their avatars on what they have open. It is Yjs (a CRDT: every copy
merges every edit, in any order, to the same text) over the socket each desktop already keeps to
its org's Durable Object.

## The pieces

| Where | What |
| --- | --- |
| `packages/core/src/live.rs` | the protocol both ways (`Said`, `Told`), the socket's attachment, who keeps a room (`keeper`), who has what open (`standing`) |
| `api/src/object/live.rs` | the org's object: rooms, their logs, the keeper, presence |
| `desktop/src-tauri/src/live.rs` | the app: a pipe between the window and the socket (`say`, `presences`; `monitor-live`, `monitor-presence`, `monitor-live-reset`) |
| `packages/common/src/app/live.ts` | the protocol's zod schemas, for the window |
| `packages/ui/src/live/room.ts`, `turns.ts` | `Room`: an item's shared copy, a Yjs document and awareness, over a `Wire`; a window's rooms taking turns on its one socket |
| `packages/ui/src/editor/shared.ts` | an editor bound to a part of a room's copy (`shared`), the others' carets drawn: a field's (`field.tsx`, `fillShared`) or a page's (`editor.tsx`, `fillPage`) |
| `desktop/src/live/wire.ts`, `hooks/room.ts` | the window's `Wire` (through the app), and `useRoom` |
| `desktop/src/live/item.ts`, `text.ts`, `fresh.ts` | an item's room with who writes, its saves and outside edits; its texts written live; its attributes, the freshest answer |
| `desktop/src/components/common/line.tsx` | a title, a name or a summary written live |
| `desktop/src/components/content/drafts/live.ts` | the drafts composer, written live |
| `packages/ui/src/live/tree.ts`, `desktop/src/components/content/strategy/live.ts` | a JSON document as a tree of Yjs types; the strategies, written live |
| `desktop/src/live/presence.ts`, `components/common/viewers.tsx` | who else has an item open, as avatars on its page's bar and its row or card in a list |

## The protocol

Every live message is `live:` + JSON on the socket, beside `changed:…` and `ping`:

```text
desktop → object                         object → desktop
open {item}                              opened {item, keeper, updates, seq}   (to the opener)
close                                    presence {members}                    (to everyone)
update {data}                            update {item, data, seq}              (to the room's others)
awareness {data}                         awareness {item, data}                (to the room's others)
compact {data, upTo}   (the keeper's)    keeper {item}                         (to the next keeper)
```

`data` is Yjs's bytes, base64. The object never reads them: it relays and keeps.

- **An item open is a room**: the sockets with it open. Each socket's attachment (kept while the
  object hibernates, gone with the socket) is its member, their email and the item they have
  open: presence is exactly as long-lived as the connection, with no heartbeat.
- **The log** (the object's SQLite, `log`): each update, at its place `seq`, for a newcomer to
  catch up from. It is forgotten as the last member leaves, and when a room starts empty: the
  item is saved through its routes meanwhile, so nothing is lost with it.
- **The keeper** is whoever has had the room open longest. It alone fills an empty room from
  the saved item (so it is filled once, never twice: two fills would double the text), takes
  in outside edits, and compacts the log: every 100 updates, its whole copy replaces the rows up
  to the last place it was told (`upTo`). A row after it, perhaps still on its way to the
  keeper, stays; Yjs ignores an update it already has.

## A room, in the window

`Room` opens its item, applies the log, and from then on sends each edit (gathered for 50 ms,
merged into one update) and the member's cursor (Yjs awareness). Its editors can't be typed in
until it caught up (`ready`), so nothing lands ahead of the copy the room is sending.

- **The socket comes back** (`monitor-live-reset`): the room opens again and, having a copy,
  sends it whole, which carries what was written while it was away.
- **A member leaves**: `presence` no longer names them, and the room forgets their cursor at
  once rather than when it times out (30 s).
- **Undo** is Yjs's: it undoes this member's edits only, never another's.
- **One socket, one item**: the object holds one item per socket (`update` and `close` name
  none), so a window's rooms take turns (`takingTurns`): the one made last speaks, those under
  it stay quiet, their edits kept in their copy. A ref's peek over an issue's page has the socket
  while open; as it closes, the issue's room opens again and sends its copy whole.

## Saving

What is saved is the copy as each window has it: every window's editor tells its page every
change, theirs too, and each page saves as before (autosave after a pause). All copies converge,
so whichever save lands last holds the last edit, whatever the order they land in.

An outside edit (Claude's `edit_publication` or `update_issue`, made through the routes) can't
come through the room. The item read again after a change, the keeper compares: a text that
differs from the copy's and that none of the room's windows saved is an outside edit, and the
keeper puts it in the copy, for everyone. Each window notes what it sends before it sends it
(`saves:<part>` in the copy, the latest 20), so its own saves, landing in any order, are never
taken for one. A page's markdown is compared as a page writes it (`pageMarkdown`: "* a" is
"- a"), so a text saved as written elsewhere isn't taken for an edit.

An item's attributes (an issue's status, labels, project; an idea's tags and group; a project's
lead and dates) are shared as the server answers them (`desktop/src/live/fresh.ts`): each save
answers the whole item, stamped by the server's clock (`updatedAt`), which its window puts in the
copy (`item`); every window shows whichever is newer, that or what it loaded. A change shows for
all as its save comes back; an outside edit, read again later, is newer and wins on its own; the
server answers the later of two saves with both. The copy holds the item as answered (its labels
and project spelled out, which a window couldn't make from a change), read back by its schema.

## What is live

| Item | Parts | Since |
| --- | --- | --- |
| a draft (`publication`) | its text, its first comment (`post` fields), its channels (a set) | a saved draft, opened |
| an issue, a project | its title or name (and a project's summary: `line` fields), its description (`page`), its attributes (`item`) | opened |
| an idea | its text (`page`), its tags and group (`item`) | opened |
| a ref | its note (`page`), its tags (`item`) | opened |
| the org's strategy, a member's | the whole of it, as a tree (`strategy`) | opened by an admin; by the member |
| a skill | its SKILL.md (`plain`) | a saved skill, opened |

One room holds every part of its item (`useLive`, then `useLiveText` per text and `useFresh`):
a page opens one, never one per part, as a window's socket has one item at a time. A new draft
is written alone, and shared from the next time it is opened: Tiptap binds a copy as it makes an
editor, and making it again as the first save lands would move the caret.

A strategy is one document of sections, lists and texts, edited as a whole (`useDrafting`): its
copy holds it as a tree of Yjs types (`packages/ui/src/live/tree.ts`: an object a map, a list an
array, a text a text), and a change of the form is written into it as only what differs
(`writeTree`), so two members' edits merge, even in one line. Its fields take another's typing in
while typed in (`TextEditor`'s `follows`: the span that changed, as one step the caret maps
through); they draw no other member's caret. Each window saves the draft as it edits; the keeper
takes an outside edit (the agent's) in as what changed from the room's last save.

A skill's SKILL.md, opened (a saved skill), is one Yjs text (`desktop/src/live/plain.ts`), its
textarea's caret moved through another's edit; Save saves it as everyone sees it. A new skill is
written alone. Leads' notes are lines saved on Enter, shown to all as saved; a proposal's
comment is composed in one window until scheduled, with nothing saved to share. Comments and
the agent's chat are written alone.

## Testing it alone

`packages/ui/src/live/room.test.ts` runs rooms against a relay that plays the object, and
`api/tests/live.rs` runs the protocol on the real build. To watch it in the app on one computer,
any dev copy's tray **Open another account** starts one more copy of the dev app in the next
free slot (`desktop/src-tauri/src/copies.rs`: `accounts/<n>`, its session and database its own,
the same local API): sign each in as another member of the org (invited from the first
window's Members), open the same draft, idea, issue, project or ref in all of them, and type in
any.
