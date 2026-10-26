# Moving to the cloud

Xsocial keeps everything in one SQLite file on the user's machine. Orgs, teams and real-time
collaboration need one shared source of truth, so the data and the business rules move to our
API (Rust, run as a Cloudflare Worker, with D1 and R2), and the desktop app keeps only what a
desktop app is for. This document is the plan: where everything goes, how people sign in and switch orgs,
how today's users move their data across without losing any, and the stages we build it in.

## 1. Who does what

**The API is the backend.** It owns the database (D1), the files (R2), the rules (what a lead
is, how activities are deduplicated, ranked, paced and scheduled), the publisher that sends
scheduled engagements through Publora, org membership and real-time change signals. Every read
and write goes through it.

**The desktop app does what only a machine can do:**

- run Claude Code: the writer (proposals) and the agent (chats), on the member's own Claude plan;
- run the long Apify collection cycles at 8am and 1pm, and research profiles;
- talk to the Chrome extension over native messaging, and serve MCP to Claude Desktop and to its
  own agent, as today;
- download the extension, update itself, start at login, read the knowledge folders on disk;
- show the window.

The window and the extension do not change shape. The window still calls `commands.rs`, the
extension still calls MCP over native messaging, and both still go through `AppState`. What
changes is that `AppState` calls the API instead of `db.*`. The API's answers keep the
JSON shapes `@xsocial/common`'s zod schemas parse today, so the screens keep working while the
storage underneath them moves.

The window never talks to the API or sees the session token: native code does the work,
the webview only renders (AGENTS.md, Desktop).

## 2. Orgs and members

Every user belongs to at least one org and works in one at a time, the **active org**. Within an
org:

- **The org owns** the leads, their activities and everything collected about them, the tags and
  importance levels, the blocklist, lead notes, saved refs, the runs and their costs, the Apify
  token and run budget, and **one Publora account**, into which all of the org's LinkedIn
  accounts are linked, so the org controls them.
- **Each lead has an owner**, one member of the org. The lead's activities go straight to its
  owner: they show in the owner's review queue, their proposals are written by the owner's
  desktop in the owner's voice (the owner's instructions and knowledge), and their engagements
  are scheduled on the owner's LinkedIn account. A lead's owner is whoever added it, or the
  member the org names for its new leads; an admin can reassign it, and its activities follow
  it.
- **Each member owns** their engagements, schedules and the responses to them, their profile
  views, their settings (instructions, model, effort, daily limit, auto-react, auto-repost,
  scheduling, time zone, knowledge folders' paths), which of the org's Publora connections is
  theirs, their knowledge (files and links) and their chats.
- **Each device keeps** what only means something on it: the knowledge folders' files (read in
  place, never uploaded), launch at login, the window's place on the screen.

Each member has one of two roles in the org. **Admins** set the org's secrets and budget, invite
and remove members, and reassign leads. **Members** add leads (which they then own), archive or
delete their own, review and engage on their own, and change their own settings. Whoever creates
an org is its first admin; an org always keeps at least one.

### Where each table goes

| Today | Goes to | Notes |
| --- | --- | --- |
| `leads` | org | `+ org_id`, `+ owner_id`; `linkedin_url` unique per org, not globally; `archived_at` keeps one out of runs and the review (0034) |
| `blocklist` | org | unique per org |
| `runs`, `scrapes`, `usage`, `researches` | org | the Apify spend is the org's; `researches + member_id` (who asked) |
| `activities`, `activity_tags` | org | review state (`settled_at`, `snoozed_until`, `archived_at`, `importance`) is the lead owner's; `removed_at` deletes one for good, its row kept so a run never adds it back (0034); `raw` moves to R2 |
| `proposals`, `choices`, `transcripts` | org | one per activity, as today, for the lead's owner; `transcripts.body` moves to R2 |
| `tags` | org | name and priority unique per org |
| `notes` (lead notes) | org | `+ member_id` (who wrote it) |
| `refs` | org | urn unique per org; `+ member_id` (who saved it) |
| `engagements`, `schedules`, `responses` | member | `+ member_id`: who engaged, on which LinkedIn account |
| `profile_views` | member | views of the member's own profile |
| `chats`, `messages` | member | `message_images.data` moves to R2 |
| `links`, knowledge files | member | the pages and files move to R2, mirrored to the desktop for Claude Code to read |
| `folders` | device | stays in the desktop's local database, with `launch-at-login` |
| `settings` | split | see below |

Settings split four ways:

| Org | Org secrets | Member | Device |
| --- | --- | --- | --- |
| `run-budget`, `collect-comments`, `auto-run`, `importance-*`, time zone of the 8am/1pm runs | `apify-token`, `publora-key` | `instructions`, `model`, `effort`, `daily-limit`, `auto-react`, `auto-repost`, `scheduling`, `advanced`, `publora-platform`, time zone | `launch-at-login` |

Secrets are encrypted at rest in D1 (AES-GCM, the key a secret of the API's, set with
`wrangler secret put`) and only ever leave the API as `hint()`s, with one exception: the desktop's native side receives the Apify token to
run a collection, as it holds it today. The Publora key never leaves the API, as the
publisher now runs there.

## 3. Signing in

The API is its own identity provider: accounts, passwords, sessions, orgs and invitations are
tables in D1, with no third party. An account is an email address and a password. No email is
ever sent: addresses are not verified, and there is no "forgot password" (see §7).

**Accounts are by invitation only.** Since an unverified address proves nothing, nobody can sign
up on their own; an account is created only by accepting an **invitation code**, which is made
out to one email address:

- **An org's invitation**, made by one of its admins for an email, with the role to join as:
  whoever accepts it joins that org. Accepting it is joining: someone new creates their account
  with it, and is a member at once; someone who already has an account signs in with it, and
  joins.
- **An account invitation**, with no org, made by us for an email: whoever accepts it creates
  that account, then names their first org, whose admin they are; they are offered no org to
  join. It is how today's users, and anyone starting a new org, come in. A small script makes
  one (`scripts/invite.sh <email>`): it draws the code, stores its hash in D1 with
  `wrangler d1 execute`, and prints the code.

Creating an account is the code and a password, nothing more. The app reads the code first
(`POST /v1/invitations/lookup`, with no session), shows the org it joins and the email it is
for, that email fixed, and asks only for a password.

A code is 5 random digits ("04821"), easy to read out or type from a chat, and sent however the
admin likes. It works once, for its email only, and expires after 7 days. Only its SHA-256 is
stored, though that hides little for 5 digits; what keeps a code safe is that it is short-lived,
single-use and bound to its email, and that guesses are throttled per IP (10 free, then a wait
that doubles). A code is unique among the open invitations, so a used, revoked or expired one may
be drawn again later. An admin can list and revoke the open ones.

**Passwords** are hashed with **Argon2id** (the `argon2` crate, pure Rust, built for wasm), each
with its own random salt, stored in the PHC string format, which records the parameters, so they
can be changed later and older hashes redone at the next sign-in. A password is 12 to 128
characters.

The parameters are 4 MiB of memory and 1 pass, cheaper than OWASP's 19 MiB and 2 passes on
purpose. This is an internal tool for our own team, not run at scale. The API runs on the
**Workers free plan**, which gives a request 10 ms of CPU, and OWASP's took about 18 ms a sign-in
in this Worker, measured on local workerd. These take about a tenth of that. They are still
memory-hard, which is what makes each guess at a leaked hash costly on a GPU, so they beat
PBKDF2 at the same cost.

- **Signing in** answers the same "email or password is incorrect" whether the address is
  unknown or the password wrong, and spends the same time on both (an unknown address is hashed
  against a dummy hash), so the API never tells which addresses have accounts.
- **Failed attempts are throttled** per address and per IP, so a password can't be guessed
  online: after a few failures in a row, further attempts wait.

**Sessions** are opaque tokens: 256 random bits, given to the desktop once, at sign-in, and stored
in D1 only as their SHA-256 hash, with the device's name and when they were last used.

- The desktop keeps its token in the OS credential store (Keychain, Credential Manager), the dev
  build in a file only the user reads (channel.rs); never in the database or the webview.
- It sends it on every request as `Authorization: Bearer …`. The API looks up its hash, refuses an
  expired or revoked one (401), and slides its expiry: a session ends after 90 days unused.
- Signing out deletes the session. Changing one's password ends every other session. A user can
  see their sessions (which devices, last used) and end any.
- A token is not a JWT on purpose: every request is checked against D1 anyway (membership,
  roles), so a signature would save nothing, and a row can be revoked at once, which a signed
  token can't.

**The org a request acts in is in its path**, `/v1/orgs/<org>/…`. The API checks that the
session's user is a member of that org on every request, and reads the role from the
membership, never from the request. **Switching orgs** is the desktop asking in another org's
path; it remembers the last one per device. **Creating an org** is open to any signed-in user,
who becomes its admin.

The screens are our own, in the window, built from `@xsocial/ui` per DESIGN.md: sign in, create
an account with a code, join an org with a code, create an org, the org switcher, and, for
admins, Members (the members, their roles, invitations to make and revoke) in Settings. The window
sends what the user typed to a command and gets back only "done" or an error. Passwords and
tokens never stay in the webview.

## 4. The API

- **Rust, `workers-rs`** (the `worker` crate, built by `worker-build`), in `api/`, which replaced
  the TypeScript `/health` stub that was `worker/`. It is a pnpm workspace, so
  `pnpm api dev|test|deploy` go through turbo.
- **One Cargo workspace** at the root, with the crates `desktop/src-tauri`, `api` and, from
  stage 3, `packages/core`, which both apps depend on. They share one `Cargo.lock`, so a crate
  both sides use is the same version on both, and one `target/`. They also share the release
  profiles: `release` for the desktop, and `api` for the API (size over speed, not stripped).
  All of them build with the root `rust-toolchain.toml`.
- **`packages/core`** holds what both sides need: the kebab-case enums (from stage 3), and the
  pure rules as each domain moves (`schedule`, `pacing`, `priority`, `sources`, `ranking`,
  `coverage`, `report`, `budget`, `analytics`, `profile`, `search`, the URL canonicalisers). It compiles to
  `wasm32-unknown-unknown`, so it has no `rusqlite`, `tauri`, `tokio` or `reqwest`. The clock and
  the time zone are passed in, never read from `chrono::Local`: in a Worker, `Local` is UTC.
- **D1** holds the data. It has a fresh schema, `api/migrations/` (one migration per domain, from
  `0001_accounts.sql` on), applied by `wrangler d1 migrations`. It is not a replay of the
  desktop's 58 migrations, several of which rebuild tables with foreign keys off, which D1 does
  not allow. It keeps the model's conventions:
  STRICT tables, millisecond timestamps, UUIDs, kebab-case enums with `CHECK`s, `_view` views,
  cursor paging on `(created_at, id)`. Every query lives in `api/src/models/`, one module per
  table, as `models/` does on the desktop today. Writes that must happen together go in one D1
  `batch()`, which is atomic.
- **R2** holds the large values: activities' raw Apify items, transcripts, chat images, knowledge
  files and saved pages. They live in a private bucket, `xsocial-data`, apart from the public
  `xsocial-assets` bucket the releases are served from. Keys are `orgs/<org>/…` (a scrape's
  Apify items, `scrapes/<scrape>.json`; a proposal's transcript) or
  `orgs/<org>/members/<member>/…` (`images/<id>`, `links/<id>.md|pdf`, `files/<name>`).
- **One Durable Object per org, `Org`**, does two things:
  - It holds the members' WebSocket connections (hibernating, so it costs nothing while idle)
    and broadcasts a bare "changed" after every write to the org (routes.rs, `changes`; a few
    POSTs that only read, like leasing a proposal, tell nothing). The desktop keeps one socket
    open while signed in (`desktop/src-tauri/src/changes.rs`): on each "changed" it drops its
    cached leads, re-emits `monitor-changed`, so the window refetches as it does now, and wakes
    the writer.
  - It runs the publisher: an alarm set to the next due schedule, or the end of the pacing gap,
    sends one part through Publora and sets the next alarm. It paces each member at any hour by
    a pace learned from LinkedIn's 429s (paused, gaps stretched, a 24-hour ceiling; re-timing the
    queue), the daily limit counted in their own time zone.
- **Leases replace the desktop's in-process locks and its "mark interrupted at startup" step.** A
  run's slot, a proposal being written and a schedule being sent are each claimed in D1 with an
  expiry. A desktop that crashes leaves an expired lease, which the next claim (or the `Org`
  alarm) takes over or fails, so two desktops in one org never run the same 8am slot or write
  the same proposal.
- **Routes** are JSON under `/v1/…`, one per `AppState` action; an org's data under
  `/v1/orgs/<org>/…`. A route reads the user from the session and their role from their
  membership of the org in the path (§3), and refuses anything not theirs: no session or an
  expired one (401), an org they are not a member of, another org's row, another member's chat
  or engagements, or an admin's action by a member (403). An org's data that isn't theirs
  answers 404, as if it didn't exist, so ids can't be probed.

### The desktop's long work, against the API

- **Collection (8am/1pm):** the desktop's scheduler asks the API for the slot's lease. If it
  gets it, the desktop runs the Apify checks as today with the org's token, and posts each
  lead's results as they arrive. The API deduplicates, stores and opens proposals. Several
  members' desktops can all have auto-run on; one runs the slot.
- **Writing:** the desktop's writer asks for the next proposal to write among the leads its
  member owns, with a lease. It builds the prompt (it needs the member's knowledge, which the
  desktop mirrors), downloads the images, runs Claude Code, reads the answer with its
  self-checks (`engagement::read`, `ranking::read`), and posts back what Claude wrote and the
  transcript. The API checks it again against the shape every proposal has
  (`xsocial_core::proposals::proposed`), stores it, and plans any automatic reaction or repost.
  A proposal waits while its owner's desktop is off.
- **Chats:** the messages are stored in the API. Claude Code's session stays on the desktop
  that started it, which the chat names beside it (`session_device`); on another machine the
  chat continues in a fresh session, as already happens when a session is lost.
- **Knowledge:** files and pages live in R2. The desktop mirrors the member's copy to
  `<app data>/knowledge` before Claude Code reads it: what is new or changed is downloaded, and
  what the API no longer has is deleted. So no knowledge action runs while the import holds the
  device (§5): the uploads it has still to send would be deleted.

The desktop needs the network: Apify, Publora and Claude already do. When the API can't be
reached, the window says so, and a scheduled collection retries as it does when Apify fails
(three tries, 15 minutes apart).

## 5. Moving today's data across

Each user's local database moves into an org of their choosing, once, from the app, without
losing a row, and safe to stop and restart at any point.

**Nothing local is changed or deleted.**

- Before the import starts, the app copies `xsocial.db` to
  `xsocial-backup-<yyyy-mm-dd>.db` beside it, with `VACUUM INTO`, one consistent read of the
  whole database, even in WAL mode.
- The import reads only that copy, opened read-only, and the knowledge folder (each link's saved
  page, and the uploads), which nothing changes while the device is held.
- The original stays where it is after the move, so an older version of the app can still open
  it, and so can we, should a user need something from it.

**The app holds still while it imports.** The scheduler, writer and publisher stop, and the window
shows only the import's progress, so nothing changes locally between the copy and the switch. If
the app quits mid-import, it opens straight back into the import and continues.

**Every step can be repeated.** Each step is idempotent, so running it again changes nothing:

- **Rows keep their ids.** Every local row has a UUID, or an older 32-hex random id. Either is
  unique across all users, so it can be the row's id in D1 too. Rows are written with
  `INSERT … ON CONFLICT DO NOTHING`, so a row already sent is skipped, never duplicated
  or overwritten.
- **Rows go in dependency order** (`xsocial_core::imports::Table`: leads, …, activities,
  proposals, …, refs, then chats, messages, their images, links and files), in chunks of up to
  500 rows (100 of those that carry an Apify item or bytes). A chunk's rows go into one statement
  as a JSON array (`INSERT … SELECT … FROM json_each(?)`), so a chunk costs a few queries
  whatever its size. Each chunk is one atomic `batch()`, so it either fully lands or doesn't
  land at all.
- **Progress is kept on the API:** one `imports` row per user, org and device, with the last
  id sent for each table. A restart resumes after it. Restarting from zero is also safe; it
  only takes longer.
- **Files go to R2 under keys made from their row's id** (an image's `…/images/<id>`, a saved
  page's `…/links/<id>.md`; an upload's by its name), so uploading one again overwrites it with
  the same bytes. An upload whose name the member has in the org already keeps the org's.

**Natural keys can already be taken.** When a second member imports into an org that already has
some of the same leads, tags or refs, their rows meet the per-org unique keys. A
`linkedin_url`, a tag's name or a ref's urn can already be there, under another id.

- The API doesn't fail the chunk or duplicate the row. It maps the local id to the existing
  one and records the mapping in `import_ids (import, table, local_id, remote_id)`.
- Every row sent after that is rewritten through the mapping, so an activity of a merged lead
  points at the org's lead. The mapping is stored before the chunk that relies on it, so a
  retry maps the same way.
- An existing lead keeps its owner. Activities collected by both members are deduplicated by
  their key `(lead_id, kind, external_id)`, as today.

**Imported data belongs to the importer:** their leads are theirs to own, and their engagements,
chats, knowledge and settings are theirs. The local Apify token and Publora key fill the org's
secrets only if the org has none yet.

**It is verified before the switch.**

- When every table is sent, the app asks the API, a thousand ids at a time, which of the copy's
  rows it lacks (`POST …/imports/<id>/check`). A row landed, merged into the org's or left out
  with a reason counts as there. It sends those it lacks again, and asks again.
- Only when none lacks does the import end and the app switch to the API for good.
- Rows still lacking fail the import with which table, for the user to try again, which resends
  only what's missing. Rows left out (a link to no LinkedIn profile, a saved page gone from the
  disk) are listed with why.

**What stays behind.**

- **Knowledge folders' files** stay on disk; their paths move to member settings on first sync.
- **Claude Code chat sessions** stay in Claude Code's own history and resume on that machine: an
  imported chat's session is named as the importing device's.
- **The legacy `usage` table** is imported read-only, so the cost history before scrapes recorded
  their own costs is kept.

## 6. Stages

Each stage builds, passes its checks and is reviewed on its own. The API stages (2–5, 7–8)
can merge to `main` as they go: no released app talks to the API until stage 10. The desktop
keeps its local database through stage 9. Stage 10 switches it over and ships with the import
(stage 9) in one release, so every user who updates is offered the move at once.

1. **This plan.**
2. **The Rust API.**
   - `workers-rs` replaces the TS stub, with `/health` and its test. The workspace is `api`, its
     crate `xsocial-api`.
   - The root `rust-toolchain.toml`, which adds the wasm target, and one Cargo workspace at the
     root.
   - Turbo tasks, and AGENTS.md updated: Rust no longer lives only in `desktop/src-tauri`.
   - The bindings (D1, R2, Durable Objects) come with the first code that uses them. So do the
     two environments: dev runs `wrangler dev` locally, with its own local D1, and prod is
     deployed. Each one's URL is named per channel in `channel.rs`, from stage 5.
3. **`packages/core`.** A crate that compiles to wasm, with the kebab-case enums the data is
   made of (`text_enum!`, its SQLite half behind a `sqlite` feature only the desktop turns on).
   The desktop uses it, with no change in behaviour, and every existing test still passes. The
   pure rules stay on the desktop for now: they read the models' row types, which stage 4
   reshapes for D1, so each moves to `core` with the domain (stages 7–8) that first needs it on
   the API, with the clock and time zone passed in.
4. **Accounts in the API**, in two parts. Its tests are Rust, never TypeScript.
   - 4a: the D1 binding (`xsocial`) and the first migration: users, sessions, orgs, members,
     invitations and throttles, with `tests/migrations.rs` checking what each table refuses on
     an in-memory SQLite.
   - 4b: Argon2id passwords, sessions, throttling, and the routes to accept an invitation, sign
     in, sign out, list and end sessions, and change one's password; `scripts/invite.sh <email>` for
     account invitations. Tested in Rust over HTTP against the real build in `wrangler dev`,
     with its own local D1, for every refusal.
5. **Orgs in the API.** Create an org, list one's orgs, the members and their roles, invite
   (make, list, revoke codes), join with a code, change a role, remove a member; and the
   membership check every `/v1/orgs/<org>/…` route goes through.
6. **Signing in and orgs on the desktop.**
   - The API client in Rust, with the session token in the OS credential store.
   - The screens: sign in, create an account with a code, join or create an org, the org
     switcher, Members in Settings, sign out.
   - The app still runs on its local database; signing in only proves who you are.
7. **The data routes, domain by domain**, each with its tests against a local D1:
   leads, blocklist, tags and notes; runs, scrapes and activities (collection ingest);
   proposals and the writer's protocol; review; engagements, responses, profile views and refs;
   settings and secrets; analytics, costs, coverage and usage.
8. **The `Org` Durable Object.** Real-time "changed" over WebSockets, and the publisher with its
   pacing, in each member's time zone.
9. **The import**, on both sides: the backup copy, chunked idempotent upload, id mapping,
   verification, resume. Tested on copies of real databases, interrupted at random points.
10. **The switch**, domain by domain, each with the desktop's tests run against the shared
    `wrangler dev` (packages/testing, `shared`):
    - 10a: leads, blocklist, tags and notes; 10b: the collection (runs, scrapes, the scheduler's
      slots); 10c: the writer's leases; 10d: review, engagements and schedules, with the
      publisher on the API; 10e: views, refs, settings and analytics; 10f: chats and knowledge,
      mirrored from R2; and the import of chats, messages, images, links and files.
    - 10g: the desktop keeps a WebSocket to its org (`changes.rs`).
    - 10h: the local queries nothing runs any more are gone. `rusqlite` stays for the import's
      copy, and for launch at login (the knowledge folders' paths moved to member settings).
11. **Lead owners.** Each member's review, writing and proposals were their own leads' from
    stage 7. An admin gives leads to a member, many at once (`PUT /v1/orgs/<org>/leads/owner`;
    the Leads screen's "Assign to…" on the leads picked, each row showing its owner's avatar),
    and names the member the org's new leads go to, whoever adds them (`defaultOwnerId` in the
    org's settings; "New leads go to" in Settings, Org). With none named, or one no longer in the
    org, a lead is its adder's.

## 7. Open questions

- **A forgotten password.** With no emails, a user can't reset their own. Proposal: we reset it
  by hand, with a script like `scripts/invite.sh` that makes a one-time reset code for that
  account, after checking with them who they are; using it sets a new password and ends their
  sessions. Until then, a forgotten password locks the account.
- **Argon2id's cost on Cloudflare.** It was measured on local workerd (§3), not on Cloudflare's
  machines. The first deploy should check a sign-in stays within the free plan's 10 ms. If not,
  lower the memory, or move to Workers Paid.
- **A member leaves the org.** Their leads need a new owner. Proposal: until an admin reassigns
  them, they go to the admin who removed the member, and their open schedules are cancelled.
- **An extension visit adds a lead the org already has under another owner.** Proposal: the
  lead keeps its owner, and the panel shows whose it is.
- **Real-time beyond "changed".** Presence, or two people editing the same notes, are
  collaboration features we haven't scoped. The `Org` object is where they'd go.
- **Billing.** Apify and Publora are paid for by the org that holds the keys; we don't charge
  anyone yet.
