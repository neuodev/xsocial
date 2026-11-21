# Working agreements

## Working in stages

- Split any change larger than one focused edit into stages, each building and passing alone.
- Before each stage, brief the user on what you'll do and deliberately won't; then start at once.
- Never commit, nor stage (`git add`), unless the user said "commit" for that change; a stage
  approved, or "continue", is not it. Once a stage is done, stop, brief the user (what changed,
  what was checked, what is left open), and wait for their word before the next stage.
- Never start the app's or the extension's servers (`pnpm dev`, `tauri dev`, Vite): the user does.
- Never block on a long command (tests, checks, typechecks, lints, builds): run it in the
  background and go on as if it passed, or answer the user; never wait or poll for it (no `sleep`,
  no `until` loop): read its result when it reports, and fix what failed then.

## Workspaces

A pnpm + turbo monorepo, linted and formatted by Biome; a workspace's name is its commit scope.
Run its scripts from the root, `pnpm <workspace> <script>` (`pnpm desktop tauri -- info`), through
turbo, which rebuilds its dependencies first: each is a `turbo.json` task and a root script.

- `desktop`: the app, Tauri 2, for macOS, Windows and Linux (built in Docker: scripts/linux/).
  It collects the leads' (LinkedIn profiles') posts, comments and reactions of the last 72 hours
  through Apify at 8am and 1pm, deduplicated. `pnpm dev` runs it with hot reload beside the
  extension's and API's dev tasks; `pnpm desktop bundle` builds the installers. See Desktop.
- `extension`: the Chrome extension (MV3), talking MCP to the app by native messaging (`chrome.rs`).
  - Its side panel (React, `@xsocial/ui`, Vite) adds the tab's LinkedIn profile (or Apollo
    person) as a lead, or each as it opens with auto-add on (`src/visit.ts`); lists the activities
    to review, to act on by hand and mark done (`src/panel/views/review/`); and opens the agent's
    chats, sending the page when a message says `@page` (`src/page.ts`, read by
    `src-tauri/src/page.rs`).
  - Its service worker sees LinkedIn's requests (`chrome.webRequest`: sent and status, no bodies)
    and each page as rendered (`chrome.scripting`, isolated world; `src/network.ts`,
    `src/snapshot.ts`), never in LinkedIn's scripts or with a debugging bar. It records as
    engagements what the user does (`src/engaged.ts`) and did (`src/seen.ts`) on their leads'
    posts (`src/record.ts`); it logs only through `log()` (`src/log.ts`), never `console.*`:
    kept in IndexedDB a week, exported from the settings.
  - `pnpm extension build` writes `extension/dist` (prod) and `dist-dev` (dev), loaded once from
    chrome://extensions → "Load unpacked"; `pnpm extension dev` rebuilds the dev copy, which the
    dev app reads its version from and which reloads itself (`reloader`, `src/reload.ts`). Each
    copy's manifest `key` fixes the ID its app allows.
- `api`: our backend, Rust (`workers-rs`) on a Cloudflare Worker, built to WebAssembly by
  worker-build: data (D1), files (R2), rules and orgs; the desktop keeps its own (docs/cloud.md).
  - Its own identity provider (`src/accounts.rs`): invite-only accounts, Argon2id passwords,
    opaque sessions, throttled sign-ins; `scripts/invite.sh <email>` makes an invitation (5
    digits, for that email), `scripts/reset.sh <email>` a temporary password. Orgs (`src/orgs.rs`):
    each `/v1/orgs/<org>/…` route checks membership first (404 outside, 403 to a member asking an
    admin's action); an org keeps an admin.
  - Routing (`src/routes.rs`) and rules (`password.rs`, `throttle.rs`, …) are pure, tested
    natively; `src/lib.rs` runs each route, turning an answer or refusal (`src/http.rs`) into a
    `Response`. Every query lives in `src/models/`, one module per table; the D1 `xsocial`'s
    schema is `migrations/`, in the desktop's model style.
  - Each org's Durable Object, `Org` (`src/object.rs`), holds its desktops' WebSockets, tells
    them "changed" after each write that changed something, runs the publisher, whose alarm
    (`src/publisher.rs`) sends members' scheduled engagements via Publora, paced in their zone,
    and relays live editing on the same sockets (`src/object/live.rs`, docs/live.md).
  - Tests are Rust, never TypeScript: `tests/migrations.rs` checks what each table's keys refuse
    on an in-memory SQLite; the rest call the routes on the real build in `wrangler dev`, started
    by `packages/testing` (crate `xsocial-testing`, a dev-dependency the desktop's tests use too).
  - Its tools (worker-build), pinned in Cargo.toml's `[package.metadata.tools]`, go into
    `api/.tools` with `pnpm install` (`api/tools.sh`), never globally; `pnpm api tools` again
    after a change or a clean. `pnpm api migrate:local` / `dev` run it locally, `migrate:remote` /
    `deploy` ship it, `clean` removes its build, tools, local D1 and crate. Secrets (`SECRETS_KEY`,
    sealing the org's: `src/cipher.rs`) go in by `wrangler secret put`, locally `api/.dev.vars`.
- `core` (`packages/core`): crate `xsocial-core`, what the app and the API share so they never
  disagree: their data's kebab-case enums, each declared with `text_enum!` (its text written once
  for JSON, MCP's JSON Schema and, under the desktop's `sqlite` feature, SQLite), and the pure
  rules, each moved here with the first API domain needing it. Built for WebAssembly, it reads no
  clock, file or network. The desktop re-exports each enum from its model (`models/runs.rs`).
- `common` (`packages/common`): the TypeScript workspaces' shared utilities, and the zod schemas
  of what the app answers (`src/app/`), which the window and the panel both parse.
- `ui` (`packages/ui`): the React UI of the window and the panel: DESIGN.md's tokens, the
  Tailwind setup (`@xsocial/ui/styles.css`, imported once per app) and the primitives.

## Code style

- Write clean, declarative code, documented so someone new to it understands what it does and
  what to change: each function, type, constant and field, and each group of lines in a body
  that computes or decides something, directly above it, in JSDoc (`/** … */`) in TypeScript,
  shown on hover (`//` only for a one-line aside), in Rust `///` (`//` in bodies, where `///`
  can't sit). Every edge case and calculation gets an example in real values (`4 steps → (1200 −
  2 × 80 − 3 × 60) / 4 = 215 px`); a body too long to document so is split into named functions.
- Names say exactly what they are, in every language, never vague (`attempt`, `found`, `data`,
  `each`) or two things (`runOrToast`): a function's the one thing it does (`toastFailure`), a
  variable's or constant's what it holds (`publishingKey`); a field, parameter or tool input is one
  word when one says it, nesting what shares a word (`{ instructions: { md, html } }`); a map
  (`Record`, `Map`) is `<value>By<key>`, the value singular (`capByStage`; never `caps`).
- A function takes three parameters at most (`self` aside), in every language: more become one
  struct or object (`plan_boost(call, &BoostToPlan { … })`), in TypeScript two with a boolean too.
- No magic numbers: one that means something (a threshold, a limit) is a named constant giving
  its unit (`if (gap > MAX_GAP_MONTHS)`); plain arithmetic needs none (`i + 1`).
- Migrate as you go: much of the code predates these rules (and the TypeScript and React ones).
  A change brings each file it touches up to them in the same change, ahead of the change itself
  (in a file over 500 lines, only the functions it changes): every name renamed to say what it
  is, a table touched rebuilt without its `CHECK`s (SQLite drops none), their rules in code first.
- Enum values are lower kebab-case everywhere (TypeScript unions, Rust's `#[serde(rename_all =
  "kebab-case")]`, SQL rows, JSON, API parameters): `in-progress`, never `in_progress`.
- File names are one lower-case word, the folder carrying the context (`auth/session.ts`, not
  `auth-session.ts`), but for names a tool fixes (`vite.config.ts`, `Cargo.toml`, `main.rs`).

## Rust: one edit at a time, explained

Rust lives in `desktop/src-tauri` (the app), `api` (the backend) and `packages/core` (shared): one
Cargo workspace (the root `Cargo.toml`: one `Cargo.lock`, `target/` and the release profiles), its
toolchain pinned in `rust-toolchain.toml`. Its people are new to Rust. When writing or changing it:

- Make one focused edit at a time, never batching unrelated ones, and explain each in the
  conversation: its **syntax** a TypeScript developer would not recognise (ownership, `&`/`&mut`,
  lifetimes, `Result`/`Option` and `?`, `match`, traits and `impl`, derives and macros, `async` and
  `Send`, `Arc`/`Mutex`, shadowing); its **methodology** (what it does, how it fits its module and
  the app); **why this way** (the trade-off, what the obvious alternative costs); and **idiomatic
  Rust** (errors as `Result`, no `unwrap` outside tests, small traits, borrowing over cloning,
  modules over giant files, `#[cfg(test)]` unit tests).
- Prefer std's and Tauri's (`workers-rs`'s) own APIs; add a crate only where they fall short.
- Code passes `cargo fmt`, `cargo clippy --all-targets -- -D warnings` and `cargo test`, and in
  `api` and `core` `cargo clippy --lib --target wasm32-unknown-unknown -- -D warnings`. API tests
  run on its real build in `wrangler dev` (`xsocial_testing::shared`): `pnpm install` first.
- Check only what you changed, never a whole workspace or package: the API's test files touched,
  through cargo (`pnpm api test -- --test diffs reads_a`, `-- --lib` for src/; api/tests.sh is the
  release's); the desktop's by name (`cargo test -p xsocial --lib remote::…::drafts_…`); clippy
  on the crate changed; Biome and vitest on the files touched; `tsc` only in the workspaces touched.

## Editing files

- Author files with Write and Edit, never heredocs, `sed -i` or `echo >`: Bash only runs things,
  a workspace's binaries through `pnpm exec` from inside it, never `npx`.
- A doc file (`*.md`) never grows beyond 250 lines, whatever it costs: when one grows, don't
  append to it; reframe it and reword it tighter, so it says everything it must within the limit.

## TypeScript

- Import local modules through `@/` with no extension: `@/config`, not `./config.js`.
- A one-statement `if` is one line, braceless: `if (!value) throw new Error("API_URL must be set");`
- No placeholder fallbacks (`?? ""`, `|| 0`) over a missing value: handle it, or return `null`.
- Use `safe` from `@xsocial/common`, never `try`/`catch`: one promise is `safe(save(row))`; a
  function only for a block of statements, one handed in as a value, or a retry policy.
- A condition never does the work it tests: an awaited or changing call goes into a `const` named
  for its answer (`const saved = await save(row); if (!saved) …`); a mere read stays inline.
- Never cast (`as T`): parse unknown data with a strict zod schema (`z.strictObject`), its type
  `z.infer<typeof Schema>`. Never index arrays with `[i]`: `.at(i)`, handling its `undefined`.
- An id is never a plain `string`: each kind has a branded schema in `packages/common/src/ids.ts`
  (`LeadIdSchema`, `LeadId`), parsed where the string enters (an answer, a row, an event).
- Minimise destructuring: read a field where it is used (`item.leave`), not unpacked into locals;
  destructure only a tuple's items and a function's object parameter.
- Logic over arrays and objects is remeda's (`pipe`, `filter`, `firstBy`, `times`…): never a loop,
  `reduce` or helper of our own that one of its utils already is.
- A ternary only for a simple one-line expression; anything longer (nested, multi-line, JSX
  branches, an `await`) becomes a small function or component with early returns.

## React

- Compose declaratively: a component reads as its parts (`<Header />`, `<Messages />`), each
  deciding itself whether to render; shared UI takes what varies as props and embeds anywhere.
- No `&&` or ternaries in JSX; branch with flat early-return `if`s. A `.map` renders one
  component per item (`items.map((item) => <Item key={…} item={item} />)`), never inline markup.
- Loading: a skeleton in the content's shape at first (never "Loading…", but `sr-only`); after,
  the last answer (`useCommand`'s `cache`), reloaded behind a bar `Spinner` (or `Button`'s `busy`).
- Every action is optimistic, as a rule of thumb: it shows at once (`useOptimistic`, or a hook of
  `hooks/optimistic/`, home of every such hook), the command runs, then it awaits the reload,
  holding until the truth replaces it; a failure toasts, the reload undoes it. A blocking action
  (waiting on its answer to show it) in a file you touch is made optimistic too, related or not.
- No `{/* … */}` in JSX: explain markup above the component, or in a small component's name.
- Classes varying by a prop or state are `cva` variants (`className={row({ open })}`), never a
  function, record, ternary or template string picking them; their type is `VariantProps`'.

## Desktop

- Native code does the work, the webview only renders: the API calls, Apify, Claude Code, the
  schedule, all that touches the OS are Rust (`src-tauri/src`); React (`src`) calls `commands.rs`
  through `api.ts`, parses each answer with a strict zod schema, re-fetching on `monitor-changed`.
- The org's data lives on the API (docs/cloud.md), reached as the signed-in user in their org
  through `Remote` (`remote/`, from `account.remote()`): one `impl Remote` block per domain,
  reading answers into the app's types (`models/`), so the window and MCP get the same JSON. The
  API's "changed" (a WebSocket, `changes.rs`) is re-emitted as `monitor-changed`.
- The local database keeps only what the device's one import to the cloud reads (backup.rs) and
  launch at login; knowledge folders are member settings on the API, read from disk. Its model
  style, the API's too: `migrations/` the only schema (STRICT tables, millisecond timestamps,
  UUIDs, `text_enum!` enums; no `CHECK`: the code enforces what a value may be, in core, serde and
  zod), `db.rs` migrating it, `models/` a module per table with every query; `_view` ends a view.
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
- A list that can grow long is paged by cursor, never offset and limit, scrolling infinitely: a
  page from an item on, by a stable key (`(created_at, rowid)`), the next page's first id its
  `next` (null after the last), taken back as `from` / `cursor` by the command and the tool
  (`models/proposals/read.rs`, `page`). The window and the panel load it with `usePages`
  (`@xsocial/ui`; the window's `hooks/pages.ts`), ending with `More`, asking for the next page.
- Errors not tied to one field show as toasts (`toast()` in `desktop/src/toasts.ts`, which
  `useCommand` and `toastFailure` raise for you); done showing nowhere else, `toastDone()`.
- The app bundles its channel's built extension (`bundle.resources` in `tauri.conf.json` and
  `tauri.dev.conf.json`), so `extension/dist` and `extension/dist-dev` must exist before any
  `cargo` command: turbo builds them for `pnpm desktop …`; else run `pnpm extension build`.
- The app's version is `desktop/package.json`'s (`tauri.conf.json` points to it;
  `src-tauri/Cargo.toml` repeats it, a test failing if they differ: bump both). Releases are
  tagged with it (`scripts/release.sh`): bump it in a PR first (README). The installed app updates
  itself to each release (`updates.rs`); the dev build never does. It works with exactly the
  extension version it bundles, `extension/manifest.json`'s: bump it in every extension change,
  so an older copy's panel asks for the new one (`extension.rs`, `check_extension`).

## Channels

- Two copies of the app and extension live side by side without touching: `prod`, the installed
  app (release build, `pnpm desktop bundle`) with `extension/dist`, and `dev` (debug build, `pnpm
  dev`) with `extension/dist-dev`. Each has its own name ("Xsocial", "Xsocial Dev"), identifier
  (`net.neuodev.xsocial`, `…xsocial.dev`: the data folder, the MCP socket or pipe, the native
  host), extension ID, Claude Desktop entry (`xsocial`, `xsocial-dev`), download folder and icon.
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
- Charts are Recharts' own, configured and styled, drawn by hand only where it can't. What
  narrows step by step (a funnel, leads moving between stages) is `Flow` (its Sankey), never bars.
- An overlay taking focus (a dialog, a picker) dims what is behind it with the full `scrim`.
- A page's one primary action is the labelled primary `Button`, its `icon` before its label
  (`⇪ Publish`), shown disabled rather than hidden; every other action is an `IconButton`.

## Dependencies

- Pin exact versions (`"zod": "4.6.5"`, never `^` or `~`): `savePrefix: ""` makes `pnpm add` do
  it, hand edits must too. Depend on other workspace packages with `"workspace:*"`.
- Rust crates are pinned by the root's one committed `Cargo.lock`: `cargo update -p <crate>`.

## Commits

- [Conventional Commits](https://www.conventionalcommits.org/): `<type>(<scope>): <summary>`
  (`feat(desktop): show the connection status in the title bar`; types `feat`, `fix`, `docs`,
  `refactor`, `perf`, `test`, `build`, `ci`, `chore`), scoped to the one workspace it stays in,
  else none; imperative, lower case, no period. Breaking: `!` and a `BREAKING CHANGE:` footer.
- Never commit to `main`. Before a change's first commit, branch off `main`, named
  `<type>/<short-kebab-summary>` after its commit type (`git switch -c feat/post-composer`).
- Commit only when the user says to commit (see Working in stages), never on your own. Never
  push unasked; merge a PR by rebase (`gh pr merge --rebase`), never with a merge commit.
