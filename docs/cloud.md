# The cloud

Orgs, teams and real-time collaboration need one shared source of truth, so the data and the
business rules live in our API (Rust on a Cloudflare Worker, with D1 and R2), and the desktop app
keeps only what a desktop app is for. This document says where everything lives, how people sign
in and switch orgs, how a device's local data moved across, and what is still open.

## 1. Who does what

**The API is the backend.** It owns the database (D1), the files (R2), the rules (what a lead is,
how activities are deduplicated, ranked, paced and scheduled), the publisher that sends scheduled
engagements through Publora, org membership and real-time change signals. Every read and write
goes through it.

**The desktop app does what only a machine can do:** run Claude Code (the writer's proposals and
the agent's chats, on the member's own Claude plan); run the Apify collection at 8am and 1pm, and
research profiles; talk to the Chrome extension over native messaging and serve MCP to Claude
Desktop and its own agent; download the extension, update itself, start at login, read the
knowledge folders on disk; and show the window.

The window still calls `commands.rs`, the extension still calls MCP, and both go through
`AppState`, which calls the API (`remote/`). The API's answers keep the JSON shapes
`@xsocial/common`'s zod schemas parse. The window never talks to the API or sees the session
token: native code does the work, the webview only renders (AGENTS.md, Desktop).

## 2. Orgs and members

Every user belongs to at least one org and works in one at a time, the **active org**.

- **The org owns** the leads, their activities and all collected about them, the tags and
  importance levels, the blocklist, lead notes, saved refs, the runs and their costs, the Apify
  token and run budget, and **one Publora account** linking all its members' LinkedIn accounts.
- **Each lead has an owner**, one member: its activities go to the owner's review, its proposals
  are written by the owner's desktop in the owner's voice, its engagements go out on the owner's
  LinkedIn account. The owner is whoever added it, or the member the org names for new leads
  (`defaultOwnerId`; one no longer in the org is passed over); an admin reassigns leads, many at
  once (`PUT …/leads/owner`), and their activities follow.
- **Each company has an assignee**, any member or none (whoever added it at first); any member
  follows, assigns or removes one, and links leads to it. The desktop fills it in from HarvestAPI.
- **Each member owns** their engagements, schedules and responses, their profile views, their
  settings, which of the org's Publora connections is theirs, their knowledge and their chats.
- **Each device keeps** what only means something on it: the knowledge folders' files (read in
  place, never uploaded), launch at login, the window's place on the screen.

**Admins** set the org's secrets and budget, invite and remove members, and reassign leads.
**Members** add leads (which they then own), archive or delete their own, review and engage on
their own, and change their own settings. An org's creator is its first admin; it always keeps one.

### Where each table lives

| Table | Lives | Notes |
| --- | --- | --- |
| `leads` | org | `owner_id`; `linkedin_url` unique per org; `archived_at` keeps one out of runs and the review (0034) |
| `blacklist` | org | the desktop's blocklist, unique per org |
| `companies`, `employees` | org | `linkedin_url` unique per org, `assignee_id`; a lead works at many; HarvestAPI's item in R2 (0052) |
| `runs`, `scrapes`, `usage`, `researches`, `company_lookups` | org | the Apify spend is the org's; a research or a company's look-up names who asked |
| `activities`, `activity_tags` | org | review state (`settled_at`, `snoozed_until`, `archived_at`, `importance`) is the owner's; `removed_at` deletes one, its row kept so no run adds it back (0034); raw items in R2 |
| `proposals`, `choices`, `transcripts` | org | one per activity, for the lead's owner; transcript bodies in R2 |
| `tags`, `notes`, `refs` | org | names, urns unique per org; a note or ref names its member |
| `lead_tags`, `company_tags`, their `…_links` | org | names unique per set; each with what it means, for the agent to tag by (0053) |
| `engagements`, `schedules`, `responses` | member | who engaged, on which LinkedIn account |
| `profile_views` | member | views of the member's own profile |
| `chats`, `messages` | member | message images in R2 |
| `links`, knowledge files | member | in R2, mirrored to the desktop for Claude Code to read |
| `settings` | split | below; the desktop's local database keeps only launch at login |

| Org | Org secrets | Member | Device |
| --- | --- | --- | --- |
| `run-budget`, `collect-comments`, `auto-run`, `importance-*`, the runs' time zone | `apify-token`, `publora-key` | `instructions`, `model`, `effort`, `daily-limit`, `auto-react`, `auto-repost`, `scheduling`, `advanced`, `publora-platform`, time zone, knowledge folders' paths | `launch-at-login` |

Secrets are encrypted at rest (AES-GCM, the key the API's `SECRETS_KEY`) and leave the API only
as `hint()`s, but for the Apify token, which the desktop needs to run a collection. The Publora
key never leaves it: the publisher runs there.

## 3. Signing in

The API is its own identity provider: accounts, passwords, sessions, orgs and invitations are D1
tables, with no third party. An account is an email and a password. No email is ever sent:
addresses are not verified, and there is no "forgot password" (§6).

**Accounts are by invitation only**, as an unverified address proves nothing. An invitation is a
code made out to one email:

- **An org's**, made by an admin with the role to join as. Someone new creates their account
  with it and is a member at once; someone with an account signs in and joins.
- **An account invitation**, with no org, made by us (`scripts/invite.sh <email>` draws the code,
  stores its hash with `wrangler d1 execute`, and prints it): whoever accepts it creates the
  account, then names their first org, whose admin they are.

The app reads the code first (`POST /v1/invitations/lookup`, no session), shows the org and the
email, fixed, and asks only for a password. A code is 5 random digits ("04821"), sent however the
admin likes; it works once, for its email, for 7 days. Only its SHA-256 is stored; what keeps it
safe is that it is short-lived, single-use, bound to its email, and that guesses are throttled
per IP (10 free, then a wait that doubles). Admins list and revoke the open ones.

**Passwords**, 12 to 128 characters, are hashed with **Argon2id** (the `argon2` crate, pure Rust)
with their own salt, in the PHC format, which records the parameters so they can change and older
hashes be redone at the next sign-in. The parameters, 4 MiB and 1 pass, are cheaper than OWASP's
19 MiB and 2 passes on purpose: the **Workers free plan** gives a request 10 ms of CPU, and
OWASP's took about 18 ms on local workerd; these take a tenth of that and stay memory-hard.

- **Signing in** answers the same "email or password is incorrect" for an unknown address and a
  wrong password, in the same time (an unknown one is hashed against a dummy), so no address is
  revealed. **Failed attempts are throttled** per address and per IP.
- **Sessions** are opaque tokens: 256 random bits, given once at sign-in, stored only as their
  SHA-256 with the device's name and when last used. The desktop keeps its token in a file only
  the user reads, in its data folder (`vault.rs`; not the Keychain, which asked for the user's
  password after every update of an ad hoc signed app), and sends it as
  `Authorization: Bearer …`. A session ends after 90 days unused; signing out deletes it; a new
  password ends every other one; a user sees and ends their sessions. Not a JWT: every request is
  checked against D1 anyway, and a row is revoked at once.
- **The org a request acts in is in its path**, `/v1/orgs/<org>/…`: membership is checked on
  every request, the role read from it, never from the request. Switching orgs is asking in
  another org's path; the desktop remembers the last one. Any signed-in user may create an org.

The screens are the window's own (`@xsocial/ui`, DESIGN.md): sign in, create an account or join
with a code, create an org, the org switcher, and for admins, Members in Settings. The window
sends what was typed to a command and gets back only "done" or an error.

## 4. The API

- **Rust, `workers-rs`**, in `api/`, a pnpm workspace (`pnpm api dev|test|deploy`). **One Cargo
  workspace** at the root holds `desktop/src-tauri`, `api` and `packages/core`: one `Cargo.lock`,
  one `target/`, the release profiles (`release` for the desktop, `api` for size), the root
  `rust-toolchain.toml`.
- **`packages/core`** holds what both sides need: the kebab-case enums and the pure rules
  (`schedule`, `pacing`, `priority`, `sources`, `ranking`, `coverage`, `report`, `budget`,
  `analytics`, `profile`, `search`, the URL canonicalisers). It builds for wasm, with no
  `rusqlite`, `tauri`, `tokio` or `reqwest`; the clock and time zone are passed in (in a Worker,
  `chrono::Local` is UTC).
- **D1** holds the data: its own schema, `api/migrations/`, applied by `wrangler d1 migrations`,
  in the desktop's model style (STRICT tables, millisecond timestamps, UUIDs, kebab-case enums
  with `CHECK`s, `_view` views, cursor paging on `(created_at, id)`). Every query lives in
  `api/src/models/`, one module per table; writes that go together are one atomic `batch()`.
- **R2** holds the large values in a private bucket, `xsocial-data` (the releases are in the
  public `xsocial-assets`): `orgs/<org>/…` (a scrape's Apify items, `scrapes/<scrape>.json`; a
  transcript) or `orgs/<org>/members/<member>/…` (`images/<id>`, `links/<id>.md|pdf`,
  `files/<name>`).
- **One Durable Object per org, `Org`**, holds the members' hibernating WebSockets and tells them
  what changed after every write (`routes.rs`, `changes`; the few POSTs that only read, and a
  write whose answer says it changed nothing, `http::unchanged_if`, tell nothing). The desktop
  keeps one socket open while signed in (`changes.rs`): it drops its cached
  leads, re-emits `monitor-changed`, and wakes the writer. It also runs the publisher: an alarm
  at the next due schedule, or the pacing gap's end, sends one part through Publora and sets the
  next. Each member is paced at any hour by what LinkedIn's 429s taught (paused, gaps stretched,
  a 24-hour ceiling), their daily limit counted in their own time zone.
- **Live editing rides the same sockets** (core's `live`, `object/live.rs`): a desktop says
  `live:` + JSON on its socket as it opens or closes an item, and sends its Yjs updates and
  cursor. Each socket's attachment is its member and the item open (presence, surviving
  hibernation, gone with the socket); each item open is a room, its updates relayed to the
  others and logged in the object's SQLite until the last one leaves, its longest-standing
  member its keeper. Never in D1, never a `changed:`: the item is saved through its routes.
- **Leases replace in-process locks.** A run's slot, a proposal being written and a schedule
  being sent are each claimed in D1 with an expiry; a crashed desktop's lease expires and the
  next claim (or the alarm) takes it over, so two desktops never run one slot or write one
  proposal.
- **Routes** are JSON under `/v1/…`, one per `AppState` action. A route reads the user from the
  session and the role from the membership, and refuses what isn't theirs: no session (401),
  an admin's action by a member (403), and anything of an org they're not in, or another org's
  row, as 404, as if it didn't exist, so ids can't be probed.

### The desktop's long work

- **Collection (8am/1pm):** the scheduler asks for the slot's lease; with it, the desktop runs
  the Apify checks with the org's token and posts each lead's results as they arrive. The API
  deduplicates, stores and opens proposals. Archived leads are never checked. Several desktops
  may have auto-run on; one runs the slot.
- **Writing:** the writer leases the next proposal among its member's leads, builds the prompt
  (with the member's mirrored knowledge), downloads the images, runs Claude Code, reads the answer
  with its self-checks (`engagement::read`, `ranking::read`), and posts it with the transcript.
  The API checks its shape again (`xsocial_core::proposals::proposed`), stores it, and plans any
  automatic reaction or repost. A proposal waits while its owner's desktop is off.
- **Chats:** messages live in the API; Claude Code's session stays on the device that started it
  (`session_device`), and another machine continues the chat in a fresh session.
- **Knowledge:** files and pages live in R2; the desktop mirrors the member's copy to
  `<app data>/knowledge` before Claude Code reads it, downloading what changed and deleting what
  the API no longer has.

The desktop needs the network, as Apify, Publora and Claude already do. When the API can't be
reached the window says so, and a scheduled collection retries (three tries, 15 minutes apart).

## 5. Moving a device's data across

Each user's local database moves into an org of their choosing, once, from the app, without
losing a row, and safe to stop and restart at any point (`backup.rs`, api/src/imports.rs).

- **Nothing local is changed or deleted.** The app first copies `xsocial.db` to
  `xsocial-backup-<yyyy-mm-dd>.db` beside it (`VACUUM INTO`, one consistent read even in WAL
  mode); the import reads only that copy, read-only, and the knowledge folder. The original stays.
- **The app holds still while it imports:** the scheduler, writer and publisher stop, and the
  window shows only the progress. If the app quits, it reopens into the import and continues.
- **Every step can be repeated.** Rows keep their ids (UUIDs, or older 32-hex random ids, unique
  across users) and go in with `INSERT … ON CONFLICT DO NOTHING`, in dependency order
  (`xsocial_core::imports::Table`), in chunks of up to 500 rows (100 with an Apify item or bytes),
  each chunk one JSON-array statement in one atomic `batch()`. Progress is one `imports` row per
  user, org and device, with the last id sent per table. Files go to R2 under keys made from
  their row's id, so sending one again writes the same bytes; an upload whose name the member
  has in the org keeps the org's.
- **Natural keys can be taken already.** A second member importing the same lead, tag or ref
  meets the org's unique keys: the API maps the local id to the existing one
  (`import_ids (import, table, local_id, remote_id)`), stored before the chunk relying on it, and
  rewrites every later row through it. An existing lead keeps its owner; shared activities are
  deduplicated by `(lead_id, kind, external_id)`.
- **Imported data belongs to the importer.** The local Apify token and Publora key fill the
  org's secrets only if it has none.
- **It is verified before the switch.** The app asks, a thousand ids at a time, which of the
  copy's rows the API lacks (`POST …/imports/<id>/check`), resends those, and asks again; only
  when none lacks does it switch for good. Rows still lacking fail the import, naming the table;
  rows left out (a link to no profile, a page gone from disk) are listed with why.
- **What stays behind:** the knowledge folders' files (their paths moved to member settings),
  Claude Code's own session history (an imported chat names the importing device), and the
  legacy `usage` table, imported read-only so older costs are kept.

### How it was built

In stages, each reviewed and merged on its own, the API's ahead of any released app using it:
the Rust API and one Cargo workspace; `packages/core`; accounts (D1, Argon2id, sessions,
throttles, invitations); orgs and membership; signing in and orgs on the desktop; the data routes,
domain by domain; the `Org` Durable Object; the import; the switch, domain by domain against the
shared `wrangler dev` (packages/testing), ending with the local queries removed (`rusqlite` stays
for the import's copy and launch at login); then lead owners. The switch and the import shipped
in one release, so every user who updated was offered the move at once.

## 6. Open questions

- **A forgotten password.** With no emails, a user can't reset their own. For now, once we've
  checked who they are, `scripts/reset.sh <email> [--remote]` sets a temporary password, ends
  their sessions and clears their throttle; they change it in the app. Proposal: a one-time
  reset code instead, so we never know their password.
- **Argon2id's cost on Cloudflare** was measured on local workerd (§3). If a sign-in exceeds the
  free plan's 10 ms there, lower the memory, or move to Workers Paid.
- **A member leaves the org.** Proposal: their leads go to the admin who removed them until
  reassigned, and their open schedules are cancelled.
- **An extension visit adds a lead the org has under another owner.** Proposal: it keeps its
  owner, and the panel shows whose it is.
- **Real-time beyond "changed"**: presence, or two people editing the same notes, would go in
  the `Org` object; not scoped yet.
- **Billing.** Apify and Publora are paid by the org holding the keys; we charge no one yet.
