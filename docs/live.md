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
| `desktop/src/live/item.ts`, `page.ts` | an item's room with who writes, its saves and outside edits; a page of text written live |
| `desktop/src/components/content/drafts/live.ts` | the drafts composer, written live |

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

## What is live

| Item | Parts | Since |
| --- | --- | --- |
| a draft (`publication`) | its text, its first comment (`post` fields), its channels (a set) | a saved draft, opened |
| an idea, an issue, a project, a ref | its page of text (`page`: the idea's text, the description, the ref's note) | opened |

A new draft is written alone, and shared from the next time it is opened: Tiptap binds a copy as
it makes an editor, and making it again as the first save lands would move the caret. Next
(core's `live::Kind`, each by its screen): these items' attributes (an issue's status, its
refs) in their copy, the org's strategy and each member's, skills, leads' notes and proposals.
Comments and the agent's chat are written alone.

## Testing it alone

`packages/ui/src/live/room.test.ts` runs rooms against a relay that plays the object, and
`api/tests/live.rs` runs the protocol on the real build. To watch it in the app on one computer,
any dev copy's tray **Open another account** starts one more copy of the dev app in the next
free slot (`desktop/src-tauri/src/copies.rs`: `accounts/<n>`, its session and database its own,
the same local API): sign each in as another member of the org (invited from the first
window's Members), open the same draft, idea, issue, project or ref in all of them, and type in
any.
