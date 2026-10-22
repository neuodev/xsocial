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
  are scheduled on the owner's LinkedIn account. A lead's owner is whoever added it; an admin
  can reassign it, and its activities follow it.
- **Each member owns** their engagements, schedules and the responses to them, their profile
  views, their settings (instructions, model, effort, daily limit, auto-react, auto-repost,
  scheduling, time zone), which of the org's Publora connections is theirs, their knowledge
  (files and links) and their chats.
- **Each device keeps** what only means something on it: the knowledge folders (absolute paths),
  launch at login, the window's place on the screen.

Clerk's two org roles map to what a member may do. **Admins** set the org's secrets and budget,
invite and remove members, and reassign leads. **Members** add leads (which they then own),
review and engage on their own, and change their own settings.

### Where each table goes

| Today | Goes to | Notes |
| --- | --- | --- |
| `leads` | org | `+ org_id`, `+ owner_id`; `linkedin_url` unique per org, not globally |
| `blocklist` | org | unique per org |
| `runs`, `scrapes`, `usage`, `researches` | org | the Apify spend is the org's; `researches + member_id` (who asked) |
| `activities`, `activity_tags` | org | review state (`settled_at`, `snoozed_until`, `importance`) is the lead owner's; `raw` moves to R2 |
| `proposals`, `choices`, `transcripts` | org | one per activity, as today, for the lead's owner; `transcripts.body` moves to R2 |
| `tags` | org | name and priority unique per org |
| `notes` (lead notes) | org | `+ member_id` (who wrote it) |
| `refs` | org | urn unique per org; `+ member_id` (who saved it) |
| `engagements`, `schedules`, `responses` | member | `+ member_id`: who engaged, on which LinkedIn account |
| `profile_views` | member | views of the member's own profile |
| `chats`, `messages` | member | `message_images.data` moves to R2 |
| `links`, knowledge files | member | the pages and files move to R2, mirrored to the desktop for Claude Code to read |
| `folders` | device | stays in a small local store on the desktop |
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

Clerk handles identity. Only email sign-up and sign-in are allowed, no Google or other social
connections.

The sign-in screens are our own, in the window, built from `@xsocial/ui` per DESIGN.md: sign
up (email, password, then the 6-digit code Clerk emails to verify the address), sign in, reset a
forgotten password (code by email, then a new password), sign out. Behind them, Rust talks to
Clerk's **Frontend API in its native mode** (`_is_native=true`, the client token in an
`Authorization` header instead of a cookie), the same API Clerk's iOS and Android SDKs use. The
window sends what the user typed to a command and gets back only "done", "needs a code" or an
error. Passwords and tokens never stay in the webview.

- **The client token** (long-lived, identifies this app's Clerk client and its sessions) is kept
  in the operating system's credential store (macOS Keychain, Windows Credential Manager), one
  entry per channel, never in a file or in the database.
- **The session token** (a JWT that lives about a minute) is minted from it on demand and sent to
  the API on every request as `Authorization: Bearer …`. Its claims carry the user's id and the
  active org's id and role.
- **The API verifies it without calling Clerk:** the signature against Clerk's published keys
  (JWKS, cached), the expiry, the issuer, and the authorised party. The org in the token is the
  org the request acts in; nothing in the request body can name another.

**Switching orgs** sets the session's active org at Clerk and mints a new token. **Creating an
org**, inviting by email and removing members go through the API, which calls Clerk's Backend
API with our secret key and keeps a copy of orgs and members in D1. Leads need that copy, so
their `owner_id` can reference a member. Clerk's webhooks (signed, verified by the API) keep
the copy in step when something changes in Clerk itself, such as an invitation accepted from
the email. Every user must belong to an org, so the first sign-in offers to create one.

**Clerk dashboard settings** (by hand, once per Clerk instance, dev and prod):

- Email address required, sign-in with email + password, email verification code on.
- All social connections off. Phone and username off.
- Native API on (Configure → Native applications), or every native request is refused.
- Organizations on, members may create orgs, membership required.
- Bot protection on sign-up off, as it needs a browser CAPTCHA; we rate-limit sign-ups instead.
- Session token: the default claims, which include the active org (`o.id`, `o.rol`).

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
- **D1** holds the data. It has a fresh schema, `api/migrations/0001_init.sql`, applied by
  `wrangler d1 migrations`. It is not a replay of the desktop's 58 migrations, several of which
  rebuild tables with foreign keys off, which D1 does not allow. It keeps the model's conventions:
  STRICT tables, millisecond timestamps, UUIDs, kebab-case enums with `CHECK`s, `_view` views,
  cursor paging on `(created_at, id)`. Every query lives in `api/src/models/`, one module per
  table, as `models/` does on the desktop today. Writes that must happen together go in one D1
  `batch()`, which is atomic.
- **R2** holds the large values: activities' raw Apify items, transcripts, chat images, knowledge
  files and saved pages. They live in a private bucket, `xsocial-data`, apart from the public
  `xsocial` bucket the releases are served from. Keys are `orgs/<org>/…` or
  `orgs/<org>/members/<member>/…`.
- **One Durable Object per org, `Org`**, does two things:
  - It holds the members' WebSocket connections (hibernating, so it costs nothing while idle)
    and broadcasts a bare "changed". The desktop re-emits it as `monitor-changed`, so the
    window refetches as it does now.
  - It runs the publisher: an alarm set to the next due schedule, or the end of the pacing gap,
    sends one part through Publora and sets the next alarm. It keeps today's rules (working
    hours, 10–20 minute gaps, the daily limit) in each member's own time zone.
- **Leases replace the desktop's in-process locks and its "mark interrupted at startup" step.** A
  run's slot, a proposal being written and a schedule being sent are each claimed in D1 with an
  expiry. A desktop that crashes leaves an expired lease, which the next claim (or the `Org`
  alarm) takes over or fails, so two desktops in one org never run the same 8am slot or write
  the same proposal.
- **Routes** are JSON under `/v1/…`, one per `AppState` action. A route reads the org and member
  from the verified token and refuses (403) anything not theirs: another org's row, or another
  member's chat or engagements.

### The desktop's long work, against the API

- **Collection (8am/1pm):** the desktop's scheduler asks the API for the slot's lease. If it
  gets it, the desktop runs the Apify checks as today with the org's token, and posts each
  lead's results as they arrive. The API deduplicates, stores and opens proposals. Several
  members' desktops can all have auto-run on; one runs the slot.
- **Writing:** the desktop's writer asks for the next proposal to write among the leads its
  member owns, with a lease. It downloads the images, runs Claude Code on the request the API
  hands it (the prompt, the schema, the image URLs), and posts back the answer and the
  transcript. The API validates the answer (`accept`, `ranking::read`), stores it, and plans
  any automatic reaction or repost. A proposal waits while its owner's desktop is off.
- **Chats:** the messages are stored in the API. Claude Code's session stays on the desktop
  that started it; on another machine the chat continues in a fresh session, as already
  happens when a session is lost.
- **Knowledge:** files and pages live in R2. The desktop mirrors the member's copy to
  `<app data>/knowledge`, which is where Claude Code reads them from.

The desktop needs the network: Apify, Publora and Claude already do. When the API can't be
reached, the window says so, and a scheduled collection retries as it does when Apify fails
(three tries, 15 minutes apart).

## 5. Moving today's data across

Each user's local database moves into an org of their choosing, once, from the app, without
losing a row, and safe to stop and restart at any point.

**Nothing local is changed or deleted.**

- Before the import starts, the app copies `xsocial.db` to
  `xsocial-backup-<yyyy-mm-dd>.db` beside it, using SQLite's online backup API. That is a
  consistent copy, even of a database in WAL mode.
- The import reads only that copy, opened read-only.
- The original stays where it is after the move, so an older version of the app can still open
  it, and so can we, should a user need something from it.

**The app holds still while it imports.** The scheduler, writer and publisher stop, and the window
shows only the import's progress, so nothing changes locally between the copy and the switch. If
the app quits mid-import, it opens straight back into the import and continues.

**Every step can be repeated.** Each step is idempotent, so running it again changes nothing:

- **Rows keep their ids.** Every local row has a UUID, or an older 32-hex random id. Either is
  unique across all users, so it can be the row's id in D1 too. Rows are written with
  `INSERT … ON CONFLICT (id) DO NOTHING`, so a row already sent is skipped, never duplicated
  or overwritten.
- **Rows go in dependency order** (leads, runs, scrapes, activities, proposals, choices, tags,
  … chats, messages), in chunks that fit D1's limits (100 bound values a statement). Each chunk
  is one atomic `batch()`, so it either fully lands or doesn't land at all.
- **Progress is kept on the API:** one `imports` row per user, org and device, with the last
  id sent for each table. A restart resumes after it. Restarting from zero is also safe; it
  only takes longer.
- **Files go to R2 under keys made from their row's id** (`…/messages/<id>/images/<position>`),
  so uploading one again overwrites it with the same bytes.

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

- When every table is sent, the app asks the API for, per table, how many of this import's
  rows it holds, and a hash of their ids. It compares those with the local copy, counting merged
  rows as present.
- Only when they all match does the import end and the app switch to the API for good.
- Any mismatch shows which table differs and offers to try again, which resends only what's
  missing. Until the switch, the local database is still the app's source of truth.

**What stays behind.**

- **Knowledge folders** stay as device settings on the same machine, re-read from disk.
- **Claude Code chat sessions** stay in Claude Code's own history and resume on that machine.
- **The legacy `usage` table** is imported read-only, so the cost history before scrapes recorded
  their own costs is kept.

## 6. Stages

Each stage builds, passes its checks and is reviewed on its own. The API stages (2–4, 6–8)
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
4. **Schema and auth in the API.**
   - The D1 schema, org-scoped.
   - Clerk token verification (JWKS), the request's org, member and role, and the
     orgs/members copy kept by Clerk's webhooks.
   - Tests for every refusal.
5. **Signing in on the desktop.**
   - The Clerk Frontend API client in Rust, and the client token in the OS credential store.
   - Sign up, verify, sign in, reset and sign out screens.
   - The app still runs on its local database; signing in only proves who you are.
6. **Orgs.** Create, switch, invite and remove, in the API (Clerk's Backend API) and in the
   window: the org switcher, and a Members page in Settings.
7. **The data routes, domain by domain**, each with its tests against a local D1:
   leads, blocklist, tags and notes; runs, scrapes and activities (collection ingest);
   proposals and the writer's protocol; review; engagements, responses, profile views and refs;
   settings and secrets; analytics, costs, coverage and usage.
8. **The `Org` Durable Object.** Real-time "changed" over WebSockets, and the publisher with its
   pacing, in each member's time zone.
9. **The import**, on both sides: the backup copy, chunked idempotent upload, id mapping,
   verification, resume. Tested on copies of real databases, interrupted at random points.
10. **The switch.**
    - `AppState` calls the API instead of `models/`, and the scheduler, writer and chats run
      against it.
    - Knowledge is mirrored from R2, and the desktop keeps a WebSocket to its org.
    - `rusqlite` stays only for the import.
11. **Lead owners.** Assigning and reassigning leads in the window and the extension, and each
    member's queue showing only their leads.

## 7. Open questions

- **A member leaves the org.** Their leads need a new owner. Proposal: until an admin reassigns
  them, they go to the admin who removed the member, and their open schedules are cancelled.
- **An extension visit adds a lead the org already has under another owner.** Proposal: the
  lead keeps its owner, and the panel shows whose it is.
- **Real-time beyond "changed".** Presence, or two people editing the same notes, are
  collaboration features we haven't scoped. The `Org` object is where they'd go.
- **Billing.** Apify and Publora are paid for by the org that holds the keys; we don't charge
  anyone yet.
