# Chat

An org's members talk to each other in the app, the way they do in Slack: in **channels**
(`#sales`, `#product`), open to the org or private to a few; in **direct messages**, one to one
or a small group; and in **threads**, the replies to one message, kept beside it so a channel
reads as its topics. Messages arrive live, unread ones are counted, mentions notify. This
document is the design: the terms, the model, how a message travels, and the stages that build it.

## 1. Terms

The words `channels`, `chats` and `messages` are taken in the code (Publora's accounts, and the
member's chats with the agent), so the code says **conversation** where the window says channel
or DM, as Slack's own API does. The window says Chat, channel, DM and thread.

- **Conversation**: a channel or a DM (`ConversationKind`, core: `channel`, `direct`), in one
  org, between its members only.
- **Channel**: named (`#sales`: lower-case, digits and `-`, at most 80 characters, unique per
  org), with a topic, and a `ChannelAccess` (core): `public`, which every member sees, browses
  and joins, or `private`, which only its members see, joined by being added.
- **DM**: between 1 and 9 members besides oneself, no name, made by opening it with them; the
  same people always find the same DM (keyed by its members), so there is never a second. A DM
  with oneself is the member's notes. Its members are fixed: adding one opens another DM.
- **Message**: what a member wrote in a conversation: its text (Markdown, as the app's editors
  write it), files, mentions and reactions; edited or deleted by its author only.
- **Thread**: the replies to one message, its **root**. A reply is a message with the root's id
  (`thread`); a thread never nests. A reply may also be shown in the conversation ("Also send to
  #sales"), as Slack's is.

## 2. Who sees what

| | Public channel | Private channel | DM |
| --- | --- | --- | --- |
| Listed for | every member | its members | its members |
| Read by | every member (joined or not, as Slack previews) | its members | its members |
| Joined by | joining it | being added by one of its members | opening it |
| Left by | leaving it | leaving it | never: muted or hidden instead |
| Renamed, topic, archived by | any of its members; archived by an admin too | its members | no one |

A member removed from the org leaves every conversation; their messages stay, under their name.
Each route enters the org first (orgs.rs, `enter`), then the conversation: one the member can't
see is a 404, as if there were none. An org's admins read no private channel or DM they aren't in.

`#general` is made with the org, every member joins it on joining the org, and none can leave,
rename or archive it: it is where everyone is reachable.

## 3. The model

Tables on the API (`migrations/`, the desktop's model style: STRICT, UUIDs, millisecond times,
no `CHECK`s; one module a table in `src/models/conversations/`):

- **`conversations`**: `{ id, org, kind, name, topic, access, direct_key, created_by,
  created_at, archived_at }`; a DM's `direct_key` is its members' ids sorted and joined, unique
  per org, the one place that DM is found.
- **`conversation_members`**: `{ conversation, member, joined_at, read_up_to, muted, hidden }`.
  `read_up_to` is the last message the member read there: unread is what came after it.
- **`conversation_messages`**: `{ id, conversation, author, thread, text, also_in_conversation,
  edited_at, deleted_at, created_at }`; a root keeps `{ reply_count, replied_at, repliers }` (the
  first few, for the "3 replies" line under it), updated as each reply lands.
- **`conversation_reactions`**: `{ message, member, emoji }`, one per member and emoji.
- **`conversation_files`**: `{ id, message, name, media_type, size }`, its bytes in R2
  (`orgs/<org>/conversations/<conversation>/<file>`): uploaded first, then attached to the
  message its uploader writes with it (at most 10, 10 MB each); unsent, its uploader's alone.
- **`conversation_mentions`**: `{ message, member }`, each `@member`, and every member of the
  conversation for `@channel` and `@here` alike (the desktop notifies `@here` only if the member
  is online, §4), for "Mentions" and the badges.
- **`thread_followers`**: `{ root, member, read_up_to }`: a root's author and whoever replied
  or was mentioned follow its thread; anyone may follow or unfollow it.

A deleted message keeps its row (its text emptied, `deleted_at` set) when it is a root with
replies, shown as "This message was deleted", else goes. An edit keeps no history.

What both sides share lives in **core** (`conversations/`): the enums above, a channel's name rule
(`Sales Team` → `sales-team`), a DM's key, the shapes answered, the live protocol (§4), and
finding mentions in a text: a member by the composer's reference marker, `@[Galal](member:<id>)`,
so two of one name are told apart; everyone by the words `@channel` and `@here`; none in code.

## 4. How a message travels

Every desktop already keeps one WebSocket to its org's Durable Object (`Org`, `src/object.rs`),
for "changed" and live editing (docs/live.md). Chat rides on it: a message must arrive within a
moment, with no re-fetch, and only for those who may read it.

```text
desktop ──POST /v1/orgs/<org>/conversations/<id>/messages──> Worker ──saves (D1, R2)
                                                              └──/chat {to: [members], event}──> Org
Org ──"chat:{event}"──> the sockets of those members ──> their desktops ──chat-event──> windows
```

1. The desktop sends the message through the route, which checks the author may write there,
   saves it, its files, mentions and its root's counts, and answers it whole.
2. The Worker hands the object who may read it (the conversation's members; every member for a
   public channel, whose non-members see it only if it is open) and what happened.
3. The object sends `chat:` + JSON to each of those members' sockets (their attachment names
   the member, as live editing's does), beside `changed:…` and `live:…`. It never reads or keeps
   messages: the API is their one store, and the object only relays.

What the object sends (`ChatEvent`, core): `message-saved` (new or edited; a reply with its
root after it), `message-deleted`, `reaction-added`, `reaction-removed`, `marked-read` (to the
member's other devices, so a message read on one is read on all), `conversation-changed` (made,
renamed, archived, a member in or out, sent to its members before and after) and
`member-typing`. A desktop reports (`DesktopEvent`) only `member-typing {conversation, thread}`:
the object relays it to the conversation's others online, at most once each 3 s, gone 6 s after
the last. **Online** is having a socket open, as live
editing's presence is: no heartbeat.

A desktop whose socket comes back reads each open conversation again from its last message on,
so nothing said meanwhile is lost; the socket only spares it reading when nothing was missed.

## 5. Reading, unread and notifications

- **Paged by cursor** (AGENTS.md): a conversation's messages newest first, by `(created_at, id)`,
  a page from a message back; scrolling up asks the next (`usePages`), and opening a message
  from a mention reads around it. A thread's replies, oldest first, the same way.
- **Unread**: a conversation's count is its messages after the member's `read_up_to`, replies
  shown in it only; a thread's, its replies after the follower's. Reading moves the mark, sent
  as the member reaches the bottom; "Mark unread" moves it back to a message.
- **Badges**: a channel with unread shows bold; a DM, a mention or a followed thread's reply
  counts a number, summed on the Dock and tray icon. A muted conversation counts only mentions.
- **Notifications** (the desktop, the OS's own, `tauri-plugin-notification`): a DM, a mention,
  a reply in a followed thread, unless the member has it open and the window focused, the
  conversation muted, or their **Do not disturb** on. Clicking one opens the message.

## 6. The desktop and the window

The desktop does what it does for every domain: one `impl Remote` block (`remote/
conversations.rs`) reading answers into its models, every action once on `AppState`, the window's
commands and the MCP tools thin wrappers over it (AGENTS.md), so Claude sees the conversations
the member is in. The socket's `chat:` messages become the `chat-event` event for the window, and
notifications are raised from them natively.

The **Chat** page, as Slack is laid out (DESIGN.md's tokens throughout):

- **The sidebar**: Channels, then Direct messages, each with its unread; above them Threads (the
  followed ones with new replies) and Mentions; `+` browses and makes channels, opens a DM.
- **The conversation**: its name and topic, its members' avatars, the messages grouped by author
  and minute, day dividers, a "New" line at the first unread, the typing line, and the composer
  (the app's Tiptap editor: Markdown, `@` to mention, `:` for emoji, files by drag or paste,
  Enter sends, Shift-Enter a new line).
- **The thread pane**, opened from a message's replies: its root, its replies, its composer
  (with "Also send to #channel").
- **A message**: its author's avatar and name, time, text, files, reactions (click to add or take
  back one's own), "(edited)", and on hover react, reply in thread, edit and delete one's own,
  copy its link.

Every action is optimistic: a sent message shows at once, greyed until the route answers it,
then in its place; a failure marks it "Not sent · Retry". Reactions, reads and edits likewise.

## 7. Stages, and what is still open

Each stage builds and passes alone:

1. This document.
2. **core**: `ConversationKind`, `ChannelAccess`; a channel's name rule; mentions found in a
   text; a DM's key; the shapes answered; the live protocol (`DesktopEvent`, `ChatEvent`), with its tests.
3. **api, conversations**: migrations, channels (made, browsed, joined, left, renamed, archived,
   members added), DMs opened, `#general` for every org and member.
4. **api, messages**: written, edited, deleted, paged; threads and their counts; reads; all
   relayed through the object (§4), typing too, tested on the real build.
5. **api, the rest**: reactions, files (R2), mentions, thread followers, unread counts.
6. **desktop**: `Remote`, `AppState`'s actions, their commands and MCP tools, `chat-event`,
   notifications and badges.
7. **window**: the Chat page: sidebar, conversation, composer, thread pane.
8. **window**: Threads, Mentions, browsing channels, muting, Do not disturb.

Open, to decide before the stage that needs it:

- **Search** (after 8): across what a member can read, by D1's full-text search (FTS5), or
  later.
- **The panel** (after 8): whether the extension's side panel shows Chat too.
- **Link previews** (after 8): fetched by whom, so no member's address leaks to the site.
- **Outside people** (later): a channel shared with another org or a guest, as Slack Connect.
- **Calls** (later): huddles, voice or video.
