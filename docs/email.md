# Email

Xsocial reads and sends email the way Apple Mail and Thunderbird do: each person sees their
mailboxes, each mailbox's folders (Inbox, Sent, Drafts, Archive, Trash, Junk and their own),
reads threads, flags, files and deletes messages, and writes, replies and forwards. And an org
runs its own domain on **its own Cloudflare account**, shared with one API token: its admins
create mailboxes there (`galal@xhire.net`, `ahmed@xhire.net`, `contact@xhire.net`), give each to
a member or invite a new one by email, and everyone signs in with any mailbox they hold. This
document is the design: the kinds of mailbox, where each one's mail lives, the one model they
share, how mailboxes meet accounts, and the stages that build it.

## 1. Two kinds of mailbox

A **mailbox** is one address a person reads and sends from; its kind (`MailboxKind`, a
`text_enum!` in core) says how.

- **`imap`**: any mailbox that speaks IMAP and SMTP (Gmail, iCloud, Fastmail, Outlook, a
  company's server), added by a member for themselves: its host, port, user name and password
  (an app password where the provider asks for one). Its server is the truth and the desktop is
  its client, as Apple Mail is. Signing in with Google or Microsoft (OAuth) comes later (§8).
- **`cloudflare`**: an address on one of the org's domains, created by an admin (§4). Cloudflare
  receives its mail (Email Routing) and sends it (Email Sending) through the org's token; having
  no server of its own, **its mail lives on our API**. Our own Cloudflare account is one more
  org's token, with no privilege over anyone's.

Each mailbox has one **holder**, a member, the only one who reads it; the org sees none of
another member's mail. A mailbox read by several (`contact@` for a team) comes later (§8).

## 2. Where everything lives

| | `imap` | `cloudflare` |
| --- | --- | --- |
| Mail | the provider's IMAP server | our API: D1 rows, R2 raw messages |
| Read by | the desktop, over IMAP (TLS) | the desktop, from our API (`Remote`) |
| New mail | IMAP `IDLE` on the Inbox, held by the desktop | our API's `email` event, then "changed" |
| Sent by | the desktop, over SMTP; a copy appended to Sent | our API, through Cloudflare's REST API |
| Settings, on our API | host, port, user; the holder | the address, its domain; the holder |
| Secret, sealed on our API | the mailbox's password | the org's Cloudflare token |

Why the desktop talks IMAP itself: it is a client of someone else's server, the desktop's job
(docs/cloud.md, §1), and a Worker cannot hold an `IDLE` connection open for hours. Why settings
and secrets are on our API: a member's second device finds their mailboxes without asking again,
and the API sends a Cloudflare mailbox's mail itself. Secrets are sealed by `cipher.rs`, bound to
their org and mailbox; they leave the native side only as `hint()`s, and Claude never handles
them, nor tokens, passwords or invitations (AGENTS.md, Desktop: account actions are window-only).

## 3. One model

Both kinds read into the same types (the desktop's `models/mail/`, the window's zod schemas in
`@xsocial/common`), so the window, the panel and MCP never know which kind they show.

- **Mailbox**: `{ id, kind, address, name, holder }`, and its kind's settings.
- **Folder**: `{ id, mailbox, name, role, unread }`. `FolderRole` (core) is `inbox`, `sent`,
  `drafts`, `archive`, `trash`, `junk` or `custom`: IMAP's special-use flags (`\Sent`, RFC 6154)
  give the role; a Cloudflare mailbox has the six and the custom folders its holder makes.
- **Message**: `{ id, mailbox, folder, thread, header: { messageId, inReplyTo, references },
  from, to, cc, subject, sentAt, snippet, flags, attachments }`; its body (`{ text, html }`) and
  attachments' bytes read apart, when opened. An IMAP message's id is its mailbox, folder,
  `UIDVALIDITY` and `UID`; a Cloudflare message's a UUID.
- **Flags** (`MailFlag`, core): `seen`, `flagged`, `answered`, `draft`, `deleted`, IMAP's own.
- **Thread**: messages joined by `References` and `In-Reply-To` (RFC 5322), else by subject with
  its `Re:` / `Fwd:` stripped within 30 days: core's `thread_key`, one rule for both kinds.

What both share lives in **core**, built for WebAssembly so the API runs the desktop's rules:
the enums above, address parsing (`api/src/email.rs` moves there, gaining display names: `"Galal
Qassas <galal@xhire.net>"`), threading, a reply's subject and headers, reading a raw message
(MIME) into a Message (`mail-parser`, pure Rust, no I/O) and building one (`mail-builder`).

## 4. Cloudflare: the org's domains

**Connecting** (an admin, in the window): they make a Cloudflare API token from a link that
pre-fills its permissions (Email Routing and Email Sending on the account and its zones, zones
read) and paste it; the API checks it, seals it as the org's, lists the account's zones, and the
admin picks the domains (`mail_domains`). For each, the API turns on Email Routing (its MX
records) and Email Sending, if they are not yet. Email Sending asks the account to be on Workers
Paid. Nothing is deployed in their account; a domain's mail we don't create a mailbox for stays
as it was.

**Creating a mailbox** (`galal@xhire.net`): the API, with the token,

1. stores it, unique across every org, with an unguessable **endpoint** of ours,
   `<mailbox-id>@mail.xsocial.ahmedghait.com`, which our Worker receives (Email Routing on our
   zone, its catch-all to `xsocial-api`);
2. adds the endpoint as a destination address of their Cloudflare account; Cloudflare mails it
   a link to verify, which reaches our Worker like any mail, and which the Worker follows itself
   (or, if Cloudflare asks for more than a visit, shows the admin to click);
3. adds the rule `galal@xhire.net → forward → <endpoint>`.

Removing a mailbox deletes the rule and the destination, then its mail (rows and R2 objects).

**Receiving** (`#[event(email)]` in `src/lib.rs`, the logic in `src/mail/receive.rs`):

1. The envelope's recipient (the endpoint) names the mailbox; none → `setReject`.
2. The raw message, read once (its stream is single-use, at most 25 MiB), goes to R2 as
   `mail/<org>/<mailbox>/<message>.eml`.
3. core reads it into a Message (its headers as the sender wrote them: forwarding changes only
   the envelope), stored in the Inbox, unread, with its thread and its attachments' names, types
   and sizes (their bytes stay in the `.eml`). One whose `Message-ID` the mailbox holds already is
   stored once.
4. The org's object tells the holder's desktops "changed".

**Sending** (`POST /v1/orgs/<org>/mailboxes/<mailbox>/messages`): the API checks the sender holds
the mailbox, builds the message (core), sends it through the org's token (`POST
/accounts/<id>/email/sending/send_raw`, at most 50 recipients), then stores it in Sent; a failure
answers the holder and stores nothing. Drafts are messages in Drafts, saved as the holder writes.

**Reading**, the routes the desktop's `Remote` calls, one module a table in `src/models/mail/`:
the member's mailboxes, a mailbox's folders with their unread counts, a folder's messages paged
by cursor (`(sent_at, id)`, newest first), a message's body (from R2, parsed), flags set,
messages moved, folders made.

`wrangler dev` receives no real mail: the tests hand the Worker a message through its local email
endpoint, and point Cloudflare's REST API at a stand-in, as they do Publora's.

## 5. Mailboxes and people

An admin creating a Cloudflare mailbox gives it, in the same step, to one of two:

- **An existing member** (`ahmed@xhire.net` to Ahmed): they hold it at once.
- **A new account** (`galal@xhire.net` for Galal): the API makes an org invitation for the
  mailbox's address (the one its account is created with, `invitations.email`), with the role the
  admin chose, and **mails its code to the personal address the admin gives**
  (`galalqassas0@gmail.com`), from the org's domain through its token: from the inviting admin's
  own mailbox there if they hold one, else `no-reply@<domain>`. Galal opens the app, enters the
  code, sets a password, and his account is `galal@xhire.net`, holding that mailbox. The mail
  says whom it is from, the org, the code, its 7 days, and where to download the app.

Since the org can now send mail, **any** org invitation can be mailed the same way, rather than
its code read out; and resending one mails a fresh code.

**Signing in with any address**: a person signs in with their account's own email or any
Cloudflare mailbox they hold (`ahmed@neuodev.com` or `ahmed@xhire.net`, the same password).
Sign-in looks the address up in `users.email`, then in the mailboxes; an address is one person's
across both, which creating a mailbox checks. Failed attempts are throttled by the account they
reach, not the address typed, so taking turns between addresses guesses no faster. An IMAP
mailbox signs in no one: we never saw its owner prove it.

**Taking a mailbox away**, giving it to someone else, or a member leaving the org, ends their
holding it and signing in with it; its mail stays the mailbox's, for its next holder. An account
whose only address was that mailbox keeps it as its email until the person changes it.

## 6. The desktop

`src-tauri/src/mail/` holds one small trait every kind implements, so `AppState` asks a mailbox
for its folders or messages without knowing its kind:

```rust
/// What the window and MCP do with any mailbox, whatever its kind.
trait MailClient {
    async fn folders(&self) -> Result<Vec<Folder>>;
    async fn messages(&self, folder: &FolderId, cursor: Option<Cursor>) -> Result<Page<Message>>;
    async fn body(&self, message: &MessageId) -> Result<Body>;
    async fn send(&self, draft: &Draft) -> Result<Message>;
    async fn set_flags(&self, message: &MessageId, flags: &FlagChange) -> Result<()>;
    async fn move_to(&self, message: &MessageId, folder: &FolderId) -> Result<()>;
}
```

- **`mail/cloudflare.rs`** calls our API's mail routes through `Remote` (one `impl Remote`
  block, `remote/mail.rs`), which also reads every mailbox's settings and the org's domains.
- **`mail/imap.rs`** talks IMAP over TLS (`async-imap`, on the tokio the app already runs), and
  **`mail/smtp.rs`** sends (`lettre`), appending the sent message to Sent; a watcher per mailbox
  holds `IDLE` on the Inbox.
- Either kind's new mail emits `mail-changed`, as the API's "changed" becomes `monitor-changed`.
- **Cache**: none on disk at first: headers are fetched a page at a time and kept in memory for
  the session. An offline cache (and search over it) is open (§8), the local database going.

Every action lives once on `AppState`, the window's commands and the MCP tools thin wrappers over
it (AGENTS.md); connecting a domain, adding a password and inviting are window-only.

## 7. The window

- **Mail**, a page in three panes, as Apple Mail is laid out: the mailboxes and their folders (a
  unified Inbox first, unread counts), the folder's threads (paged with `usePages`, ending with
  `More`), and the open thread. Writing opens a composer (from, to, cc, bcc, subject, body,
  attachments) over the scrim; its primary action is `Send`.
- **Org → Mail**, for admins: the Cloudflare token (its `hint()`), the domains, and each domain's
  mailboxes with their holders; `+ Mailbox` takes the address, then a member or a new person's
  name, role and personal address.
- **Settings → Mail**: the member's own IMAP mailboxes, added and removed.

Everything follows DESIGN.md and is optimistic: reading marks seen, archiving and deleting leave
the list at once, a failure toasts and the reload undoes it. An HTML body renders in a sandboxed
`iframe` (no scripts, no forms), its remote images blocked until the member loads them, so
opening a message tells no tracker it was read.

## 8. Stages, and what is still open

Each stage builds and passes alone:

1. This document.
2. **core**: `MailboxKind`, `FolderRole`, `MailFlag`; addresses (moved from `api/src/email.rs`);
   `thread_key`; reply headers; reading and building a message (`mail-parser`, `mail-builder`),
   checked to build for `wasm32-unknown-unknown`.
3. **api, domains and mailboxes**: migrations (`mail_domains`, `mailboxes`, `mail_folders`,
   `mail_messages`, `mail_attachments`), the org's token, creating and removing a mailbox (§4).
4. **api, receiving**: the `email` event at the endpoint, the verification link, the reading
   routes.
5. **api, sending**: `send_raw` through the org's token, drafts, flags, moves, folders.
6. **api, people**: giving a mailbox to a member, inviting a new account by email, signing in
   with any address held (§5).
7. **desktop, Cloudflare**: `MailClient`, its Cloudflare kind over `Remote`, `AppState`'s
   actions, their commands and MCP tools.
8. **desktop, IMAP**: adding a mailbox (settings and sealed password on our API), IMAP, SMTP,
   `IDLE`.
9. **window**: Mail, Org → Mail, Settings → Mail.

Open, to decide before the stage that needs it:

- **Verifying the endpoint** (stage 4): whether visiting Cloudflare's link alone verifies it;
  tried on a real account first.
- **The IMAP password** (stage 8): sealed on our API (above), or only in each device's keychain,
  typed again on every device, as Apple Mail does.
- **OAuth** (after 8): Gmail and Outlook push towards it over app passwords; each needs our app
  registered with Google and Microsoft.
- **A cache on disk** (after 9): offline reading and fast search, against the local database
  going away.
- **Shared mailboxes** (after 9): one mailbox read by several members, with who answered what.
