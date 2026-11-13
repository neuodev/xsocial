# Working agreements

## Working in stages

- Split any change larger than one focused edit into stages, each building and passing alone.
- Before each stage, brief the user on what you'll do and deliberately won't; then start at once.
- Once a stage is done, neither commit nor stage it (`git add`, only right before a commit the
  user asked for). Stop, brief the user on what you did (what changed, what was checked, what is
  left open), and wait for their feedback before committing or starting the next stage.
- Never start the desktop app's or the extension's servers yourself (`pnpm dev`, `tauri dev`,
  Vite): the user runs them, and checks the screens.
- Never block on a command that takes a while (tests, checks, typechecks, lints, builds): start
  it in the background and go on with the plan as if it passed, or answer the user meanwhile.
  Never wait or poll for it (no `sleep`, no `until` loop); read its result when it reports, and
  fix what failed then.

## Workspaces

A pnpm + turbo monorepo, linted and formatted by Biome; each workspace's name is its commit
scope. Run its scripts from the root as `pnpm <workspace> <script>` (`pnpm api test`; arguments
after `--`: `pnpm desktop tauri -- info`), through turbo, which rebuilds its dependencies first:
so every script is a `turbo.json` task, and a new workspace needs a root `package.json` script.

- `desktop`: the app, Tauri 2, for macOS, Windows and Linux (built in Docker: scripts/linux/).
  It collects the leads' (LinkedIn profiles') posts, comments and reactions of the last 72 hours
  through Apify at 8am and 1pm, deduplicated. `pnpm dev` runs it with hot reload beside the
  extension's and API's dev tasks; `pnpm desktop bundle` builds the installers. See Desktop.
- `extension`: the Chrome extension (MV3), talking MCP to the app by native messaging (`chrome.rs`).
  - Its side panel (React, `@xsocial/ui`, Vite) adds as a lead the LinkedIn profile in the tab
    (or an Apollo person page's), lists the activities to review with their proposals, to act on
    by hand and mark done (`src/panel/review/`), and opens the agent's chats, sending the page
    beside it when a message says `@page` (`src/page.ts`, read by `desktop/src-tauri/src/page.rs`).
    Its settings can turn on auto-add, of each such profile as it opens (`src/visit.ts`).
  - Its service worker sees LinkedIn's requests (`chrome.webRequest`: what was sent and the
    status, no bodies) and each page as rendered (`chrome.scripting`, isolated world;
    `src/network.ts`, `src/snapshot.ts`), never running in LinkedIn's scripts or showing a
    debugging bar. It records as engagements what the user does (`src/engaged.ts`) and did
    (`src/seen.ts`) on their leads' posts (`src/record.ts`), and logs only through `log()`
    (`src/log.ts`), never `console.*`: kept in IndexedDB a week, exported from the settings.
  - `pnpm extension build` writes `extension/dist` (prod) and `extension/dist-dev` (dev), loaded
    once from chrome://extensions → "Load unpacked". `pnpm extension dev` (in `pnpm dev`) rebuilds
    the dev copy, which the dev app reads its version from, and which reloads itself (`reloader`
    in `vite.config.ts`, `src/reload.ts`); each copy's manifest `key` fixes the ID its app allows.
- `api`: our backend, Rust (`workers-rs`) on a Cloudflare Worker, built to WebAssembly by
  worker-build: data (D1), files (R2), rules and orgs; the desktop keeps its own (docs/cloud.md).
  - Its own identity provider (`src/accounts.rs`): invite-only accounts, Argon2id passwords,
    opaque sessions, throttled sign-ins; `scripts/invite.sh <email>` makes an invitation (5
    digits, made out to that email), `scripts/reset.sh <email>` a temporary password. Orgs (`src/orgs.rs`): every `/v1/orgs/<org>/…` route checks
    membership first (404 outside, 403 to a member asking an admin's action); an org keeps an admin.
  - Routing (`src/routes.rs`) and rules (`password.rs`, `throttle.rs`, …) are pure, tested
    natively; `src/lib.rs` runs each route, turning an answer or refusal (`src/http.rs`) into a
    `Response`. Every query lives in `src/models/`, one module per table; the D1 `xsocial`'s
    schema is `migrations/`, in the desktop's model style.
  - Each org's Durable Object, `Org` (`src/object.rs`), holds its desktops' WebSockets, tells
    them "changed" after each write that changed something, runs the publisher, whose alarm
    (`src/publisher.rs`) sends members' scheduled engagements via Publora, paced in their zone,
    and relays live editing on the same sockets (`src/object/live.rs`, docs/live.md).
  - Tests are Rust, never TypeScript: `tests/migrations.rs` checks what each table refuses on an
    in-memory SQLite; the rest call the routes on the real build in `wrangler dev`, started by
    `packages/testing` (crate `xsocial-testing`, a dev-dependency the desktop's tests use too).
  - Its tools (worker-build) are pinned in Cargo.toml's `[package.metadata.tools]`, installed
    into `api/.tools` by `pnpm install` (`api/tools.sh`), never globally; `pnpm api tools` again
    after a change or a clean. `pnpm api migrate:local` and `pnpm api dev` run it locally;
    `pnpm api migrate:remote` and `pnpm api deploy` ship it; `pnpm api clean` removes its build,
    tools, local D1 and compiled crate. Secrets (`SECRETS_KEY`, sealing the org's: `src/cipher.rs`)
    go in with `wrangler secret put`, locally in `api/.dev.vars` (from `.dev.vars.example`).
- `core` (`packages/core`): crate `xsocial-core`, what the app and the API share so they never
  disagree: the kebab-case enums of their data, each declared with `text_enum!` (its text written
  once for JSON, MCP's JSON Schema and, under the desktop's `sqlite` feature, SQLite), and the
  pure rules, each moved here with the first API domain needing it. It builds for WebAssembly,
  reading no clock, file or network: they are passed in. The desktop re-exports each enum from
  its model (`pub use xsocial_core::runs::{Status, Trigger};` in `models/runs.rs`).
- `common` (`packages/common`): the TypeScript workspaces' shared utilities, and the zod schemas
  of what the app answers (`src/app/`), which the window and the panel both parse.
- `ui` (`packages/ui`): the React UI of the window and the panel: DESIGN.md's tokens, the
  Tailwind setup (`@xsocial/ui/styles.css`, imported once per app) and the primitives.

## Code style

- Write clean, declarative code, documented so someone new to it understands what it does and
  what to change, with examples for every edge case and calculation.
- Document inside bodies too: each group of lines that computes or decides something gets a
  `//` block directly above it (in Rust too: `///` can't sit on a statement), saying what it is,
  with an example in real values for every calculation (`4 steps → (1200 − 2 × 80 − 3 × 60) / 4 =
  215 px`). A body too long to document this way is split into small named functions.
- Migrate as you go: much of the code predates this way of documenting. A change brings each file
  it touches up to it (docs, examples, bodies documented group by group; in a file over 500 lines,
  only the functions it changes) in the same change, ahead of the change itself.
- Enum values are lower kebab-case everywhere: TypeScript unions, Rust enums' serialized values
  (`#[serde(rename_all = "kebab-case")]`), SQL `CHECK`s, JSON payloads and API parameters
  (`full-time`, `awaiting-approval`, `in-progress`; never `full_time` or `InProgress`).
- File names are a single lower-case word; the folder carries the context
  (`components/header.tsx`, `auth/session.ts`; not `app-header.tsx` or `auth-session.ts`), except
  names a framework or tool fixes: `vite.config.ts`, `tauri.conf.json`, `Cargo.toml`, `main.rs`.

## Rust: one edit at a time, explained

Rust lives in `desktop/src-tauri` (the app), `api` (the backend) and `packages/core` (what they
share): one Cargo workspace (the root `Cargo.toml`, with one `Cargo.lock`, one `target/` and the
release profiles), built with the toolchain pinned in the root `rust-toolchain.toml`. The people
on this project are not experienced Rust programmers. When writing or changing Rust:

- Make one focused edit at a time. Do not batch unrelated Rust changes into a single step.
- After each edit, explain it in the conversation:
  - **Syntax**: what a TypeScript developer would not recognise (ownership and borrowing, `&` and
    `&mut`, lifetimes, `Result`/`Option` and `?`, `match`, traits and `impl`, derives and macros
    like `#[tauri::command]`, `async` and `Send`, `Arc`/`Mutex`, `let mut`, shadowing).
  - **Methodology**: what the code does, and how it fits its module and the Tauri app.
  - **Why this way**: the trade-off, and what the obvious alternative would have cost.
  - **Idiomatic Rust**: how an experienced Rust developer would write it, and why (errors as
    `Result` values, no `unwrap` outside tests, small traits, borrowing over cloning, modules
    over giant files, `#[cfg(test)]` unit tests).
- Prefer std's and Tauri's (`workers-rs`'s) own APIs; add a crate only where they fall short.
- Code must pass `cargo fmt`, `cargo clippy --all-targets -- -D warnings` and `cargo test`; for
  `api` and `core`, also `cargo clippy --lib --target wasm32-unknown-unknown -- -D warnings` in
  their folder (only the library is built for wasm). Tests through the API run on its real build
  in `wrangler dev` (`xsocial_testing::shared`, `remote::tests::Test`): `pnpm install` first.
- Check only what you changed, never a whole workspace or package: the API's test files touched,
  through cargo (`pnpm api test -- --test diffs reads_a`, `-- --lib` for src/; api/tests.sh is the
  release's); the desktop's by name (`cargo test -p xsocial --lib remote::…::drafts_…`); clippy
  on the crate changed; Biome and vitest on the files touched; `tsc` only in the workspaces touched.

## Editing files

- Author files with Write and Edit, never heredocs, `sed -i` or `echo >`: Bash only runs things.
- A doc file (`*.md`) never grows beyond 250 lines, whatever it costs: when one grows, don't
  append to it; reframe it and reword it tighter, so it says everything it must within the limit.

## TypeScript

- Import local modules through `@/` with no extension: `@/config`, not `./config.js`.
- A single-statement `if` goes on one line, without braces:
  `if (!value) throw new Error("API_URL must be set");`
- No placeholder fallbacks (`?? ""`, `|| 0`) over a missing value: handle it, or return `null`.
- Use `safe` / `safeAsync` from `@xsocial/common` instead of ad-hoc `try`/`catch`.
- Never cast (`as T`): parse unknown data with a strict zod schema (`z.strictObject`) and derive
  the type from it (`z.infer<typeof Schema>`). Never index arrays with `[i]`: use `.at(i)` and
  handle its `undefined`.
- More than three parameters, or two or more with a boolean or number among them, become one
  object parameter: `saveDraft({ orgId, createdBy, id, draft })`.
- A ternary only for a simple one-line expression; anything longer (nested, multi-line, JSX
  branches, an `await`) becomes a small function or component with early returns.

## React

- Compose declaratively: a component reads as its parts (`<Header />`, `<Messages />`), each
  deciding itself whether to render; shared UI takes what varies as props and embeds anywhere.
- No `&&` or ternaries in JSX; branch with flat early-return `if`s. A `.map` renders one
  component per item (`items.map((item) => <Item key={…} item={item} />)`), never inline markup.
- Loading: a skeleton in the content's shape at first (never "Loading…", but `sr-only`); after,
  the last answer (`useCommand`'s `cache`), reloaded behind a bar `Spinner` (or `Button`'s `busy`).
- Every action is optimistic: its outcome shows at once (React's `useOptimistic`, set in a
  `startTransition`), the command runs, then the action awaits the reload (`await reload()`), so
  the change holds until the truth replaces it; a failure toasts, the reload undoes it.
- No `{/* … */}` in JSX: explain markup above the component, or in a small component's name.

## Desktop

- Native code does the work; the webview only renders. The API calls, Apify, Claude Code, the
  schedule and all that touches the OS are Rust (`desktop/src-tauri/src`); React (`desktop/src`)
  calls `commands.rs` through `api.ts`, parses every answer with a strict zod schema, and
  re-fetches on `monitor-changed`.
- The org's data lives on the API (docs/cloud.md), reached as the signed-in user in their org
  through `Remote` (`remote/`, from `account.remote()`): one `impl Remote` block per domain,
  reading answers into the app's types (`models/`), so the window and MCP get the same JSON. The
  API's "changed" (a WebSocket, `changes.rs`) is re-emitted as `monitor-changed`.
- The local database keeps only what the device's one import to the cloud reads (backup.rs)
  and launch at login; knowledge folders are member settings on the API, read from disk. Its
  model style: `migrations/` is the only schema (STRICT tables, millisecond timestamps, UUIDs,
  kebab-case enums with `CHECK`s), `db.rs` opens and migrates it, `models/` has one module per
  table (`db.settings().launch_at_login()`) and every query; enums use `text_enum!`. A view's
  name ends in `_view` (`proposals_engaged_view`), as it can't be written to.
- Keep pure rules apart from effects so they are tested without a clock, a network or a
  window: `schedule.rs` (when to run), `sources.rs` (reading Apify items), `monitor::store`.
- Every action lives once, on `AppState` (`state.rs`). The window's commands (`commands.rs`) and
  the MCP tools (`mcp.rs`) are thin wrappers over it, so a feature added for one is added for
  both: give a new window command its MCP tool, so Claude keeps full visibility.
- MCP is for Claude Desktop (chat, Cowork) and the extension only, on a channel only this user
  opens (`ipc.rs`: a 0600 Unix socket, a named pipe on Windows), never the network: `xsocial
  --mcp` (`bridge.rs`) pipes Claude's stdio in, and Chrome starts the same executable as the
  native host (`chrome.rs`), each starting the app if needed.
- Secrets (the Apify token) leave the native side only as `hint()`s; the session token never.
  Claude never handles a password or invitation code: such account actions are window-only.
- No one uses the app signed out: the window opens on signing in (`Door` in `app.tsx`), MCP
  refuses its tools, and all background work waits on `Presence` (`account.rs`).
- Any list that can grow long is paged by cursor, never offset and limit, and scrolls
  infinitely: a page from a given item on, by a stable key (`(created_at, rowid)`), with the next
  page's first id as `next` (null after the last), taken back as `from` / `cursor` by the command
  and the tool (`models/proposals/read.rs`, `page`). The window and the panel load it with
  `usePages` (`@xsocial/ui`; the window's `hooks/pages.ts` reloads on `monitor-changed`), ending
  it with `More`, which asks for the next page as it scrolls near.
- Errors not tied to one field show as toasts (`toast()` in `desktop/src/toasts.ts`, which
  `useCommand` and `attempt` raise for you); something done that shows nowhere else, `toastDone()`.
- The app bundles its channel's built extension (`bundle.resources` in `tauri.conf.json` and
  `tauri.dev.conf.json`), so `extension/dist` and `extension/dist-dev` must exist before any
  `cargo` command: turbo builds them for `pnpm desktop …`; else run `pnpm extension build`.
- The app's version is `desktop/package.json`'s, written there only (`tauri.conf.json` points to
  it; `src-tauri/Cargo.toml` repeats it, and a test fails if they differ: bump both). Releases are
  tagged with it (`scripts/release.sh`), so bump it in a PR first (see the README). The installed
  app updates itself to each release (`updates.rs`); the dev build never does.
- The app works with exactly the extension version it bundles, `extension/manifest.json`'s,
  written there only: bump it in every extension change, so an older copy's panel asks for the
  new one (`extension.rs`, `check_extension`).

## Channels

- Two copies of the app and extension live side by side on one machine without touching:
  `prod`, the installed app (release build, `pnpm desktop bundle`) with `extension/dist`, and
  `dev`, the app under development (debug build, `pnpm dev`) with `extension/dist-dev`. Each has
  its own name ("Xsocial", "Xsocial Dev"), identifier (`net.neuodev.xsocial`, `…xsocial.dev`,
  naming the data folder, the MCP socket or pipe and the native host), extension ID, Claude
  Desktop entry (`xsocial`, `xsocial-dev`), download folder and icon (ink tile, blue blueprint).
- Every such name lives in one table per side, `desktop/src-tauri/src/channel.rs` and
  `extension/src/channel.ts`: add a new one there, never as a literal, and keep the two in step.
  `pnpm dev` applies `tauri.dev.conf.json` over `tauri.conf.json`; the app refuses to start when
  its build and its config name different channels. The dev tray's "Open another account" runs
  one more dev copy, signed in apart in `accounts/<n>` (`copies.rs`), to try live editing alone.

## Design

- All UI follows [DESIGN.md](DESIGN.md) (colours, typography, radii, spacing, components, do's
  and don'ts): its tokens, never ad-hoc values. Read it before building or changing a screen.
- The tokens, Tailwind setup and primitives (`Button`, `Notice`, `Skeleton`, `Avatar`, `Pill`,
  `Select`, `Page`, `Clamped`) live in `@xsocial/ui` for the window and the panel; a new
  primitive goes there, not in one app. Components that know an app (its API, toasts) stay in it.
- The X mark lives in [brand/](brand/README.md): use `Logo` and `Mark`, never a hand-drawn copy.
- Anything that narrows step by step (a funnel, leads or activities moving between stages) is a
  flow chart, `Flow` (Recharts' Sankey); never stacked bars, a list of bars or a row of tiles.
- Charts are Recharts' own: configure and style them, drawing by hand only what it can't.
- An overlay taking focus (a dialog, a picker) dims what is behind it with the full `scrim`.
- A page's one primary action is the labelled primary `Button`, its `icon` before its label
  (`⇪ Publish`), shown disabled rather than hidden; every other action is an `IconButton`.

## Dependencies

- Pin exact versions (`"zod": "4.6.5"`, never `^` or `~`), so every upgrade is a deliberate
  manifest change. `savePrefix: ""` makes `pnpm add` do this; hand edits must too.
- Depend on other workspace packages with `"workspace:*"`.
- Rust crates are pinned by the root's committed `Cargo.lock`, one for the whole workspace;
  upgrade them deliberately with `cargo update -p <crate>`.

## Commits

- [Conventional Commits](https://www.conventionalcommits.org/): `<type>(<scope>): <summary>`,
  e.g. `feat(desktop): show the connection status in the title bar`. Types: `feat`, `fix`,
  `docs`, `refactor`, `perf`, `test`, `build`, `ci`, `chore`.
- Scope a change to its workspace when it stays in one, none when it spans several. Summary in
  the imperative, lower case, no trailing period. Breaking: `!` and a `BREAKING CHANGE:` footer.
- Never commit to `main`. Before a change's first commit, branch off `main`, named
  `<type>/<short-kebab-summary>` after its commit type (`git switch -c feat/post-composer`).
- Commit after every meaningful change once the user has seen it (see Working in stages). Never
  push unasked; merge a PR by rebase (`gh pr merge --rebase`), never with a merge commit.
