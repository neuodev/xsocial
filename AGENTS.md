# Working agreements

## Working in stages

- Split any change larger than a single focused edit into stages, each one a coherent step
  that builds and passes its checks on its own.
- Before each stage, brief the user: what you are about to do, and what you deliberately will
  not do in it. Then start at once; do not wait for feedback on the brief.
- Once a stage is done, do not commit it, and do not stage it either (`git add`): leave every
  change unstaged until the user says to commit, and `git add` only then, right before the
  commit. Stop, brief the user on what you did (what changed, what was checked, anything left
  open), and wait for their feedback before committing or starting the next stage.
- Never start the desktop app's or the extension's servers yourself (`pnpm dev`, `tauri dev`,
  Vite): the user runs them, and checks the screens.

## Workspaces

A pnpm + turbo monorepo, linted and formatted by Biome. Each workspace name is also its
commit scope.

- `desktop`: the Xsocial desktop app, built with Tauri 2 for macOS, Windows and Linux (the
  Linux build in Docker: scripts/linux/). It keeps a
  list of leads (LinkedIn profiles), collects their posts, comments and reactions of the last
  72 hours through Apify at 8am and 1pm, and shows them deduplicated. `pnpm dev` opens the
  app with hot reload, beside the extension's and the API's dev tasks; `pnpm desktop bundle`
  builds the installers. See Desktop below.
- `extension`: the Xsocial Chrome extension (Manifest V3). Its side panel (React and
  `@xsocial/ui`, built by Vite) shows whether the LinkedIn
  profile in the current tab, or the LinkedIn profile an Apollo person page links to, is a lead
  and adds it, and lists the activities waiting for the user's review, each with Claude's
  proposal, its schedules and engagements, to act on by hand on LinkedIn and mark done
  (`src/panel/review/`), and opens the Xsocial agent's chats, sending the page open beside it
  (any site) with a message the user attaches it to by typing `@page` (`src/page.ts`), for the agent to read
  through the page tools (`desktop/src-tauri/src/page.rs`); talking MCP to the desktop app through Chrome's native messaging
  (`desktop/src-tauri/src/chrome.rs`). Its settings page (the gear) can turn on auto-add, which
  makes the service worker add each such person as you open their page (`src/visit.ts`). Its service worker records the
  requests LinkedIn tabs make through `chrome.webRequest` (what was sent and the status; Chrome
  gives no answers' bodies), and each LinkedIn page once loaded, as rendered, through
  `chrome.scripting` in the extension's isolated world (`src/network.ts`, `src/snapshot.ts`).
  Nothing runs in LinkedIn's own scripts, and Chrome shows no "started debugging" bar. It
  recognises among them what the user does by hand on their leads' posts as they do it
  (`src/engaged.ts`) and what they already did as the posts load (`src/seen.ts`), and records
  it in the app as engagements (`src/record.ts`). Everything the service worker does goes through
  `log()` (`src/log.ts`), never `console.*`: buffered, kept in IndexedDB for a week, and
  exported from the settings page.
  `pnpm extension build` writes two unpacked copies, which Chrome loads from
  chrome://extensions → "Load unpacked": `extension/dist` (prod) and `extension/dist-dev` (dev);
  `pnpm extension dev` rebuilds the dev copy on every change, and `pnpm dev` runs it too.
  Load `extension/dist-dev` in Chrome once: the dev app reads its version
  from there (no download), and the dev copy reloads itself after each rebuild, told over a
  WebSocket on localhost (`src/reload.ts`, `reloader` in `vite.config.ts`). Each copy's manifest
  `key` fixes its ID, which the desktop app of the same channel allows by name (see Channels
  below).
- `api`: our backend, the API the desktop app talks to, written in Rust (`workers-rs`) and run
  as a Cloudflare Worker, compiled to WebAssembly by worker-build. It is becoming the app's
  backend: the data (D1), the files (R2), the rules and orgs move to it, and the desktop keeps
  only what a desktop app is for (docs/cloud.md). It is its own identity provider: invite-only
  accounts, Argon2id passwords, opaque sessions, and throttled sign-ins (`src/accounts.rs`);
  `scripts/invite.sh <email>` makes an account invitation (5 digits, made out to that email).
  Orgs, their members' roles and their invitations are `src/orgs.rs`; every route on an org (`/v1/orgs/<org>/…`) checks the user's
  membership first, answers 404 to anyone outside it and 403 to a member asking for an admin's
  action, and an org always keeps an admin. The routing is decided in pure code
  (`src/routes.rs`), and so are the rules (`password.rs`, `throttle.rs`, `email.rs`), tested
  natively; `src/lib.rs` sends each route to its action and turns an answer or a refusal
  (`src/http.rs`) into a `Response`.
  Each org has a Durable Object, `Org` (`src/object.rs`), which holds its members' desktops'
  WebSockets and tells them "changed" after every write to the org, and runs the org's publisher
  (`src/publisher.rs`): its alarm sends each member's scheduled engagements through Publora, paced
  in their time zone.
  Every query lives in `src/models/`, one module per table, as on the desktop. Its database is
  the D1 `xsocial` (`env.d1("DB")`), whose schema is `migrations/`, in the desktop's model style;
  `tests/migrations.rs` applies them to an in-memory SQLite and checks what each table refuses,
  and the other `tests/` call the routes over HTTP on the real build in `wrangler dev`, started
  by `packages/testing` (the crate `xsocial-testing`, a dev-dependency only, which the desktop's
  tests use too). Its tests are Rust, never TypeScript. Its tools (worker-build) are pinned in
  its Cargo.toml's `[package.metadata.tools]` and installed into `api/.tools` by `pnpm install`
  (`api/tools.sh`), never globally; `pnpm api tools` installs them again after a change or a
  clean. `pnpm api migrate:local` migrates the local D1 and `pnpm api dev` serves it through
  wrangler; `pnpm api migrate:remote` migrates the deployed D1 and `pnpm api deploy` ships it.
  `pnpm api clean` removes everything the API keeps locally: its build, its tools, its local
  D1, and its compiled crate. Its secrets (`SECRETS_KEY`, which seals the org's secrets:
  `src/cipher.rs`) are set with `wrangler secret put`, and locally in `api/.dev.vars` (copy
  `.dev.vars.example`).
- `core` (`packages/core`): the Rust crate `xsocial-core`, what the desktop app and the API
  share so they never disagree on it: the kebab-case enums their data is made of (each declared
  with `text_enum!`, its text written once for JSON, MCP's JSON Schema and, with the `sqlite`
  feature only the desktop turns on, SQLite), and in time the pure rules, each moved here with
  the first domain the API takes on that needs it. It builds for WebAssembly, so it reads no
  clock, file or network: they are passed in. The desktop re-exports each enum from the model it
  belongs to (`pub use xsocial_core::runs::{Status, Trigger};` in `models/runs.rs`).
- `common` (`packages/common`): utilities shared by the TypeScript workspaces, and the zod
  schemas of what the desktop app answers (`src/app/`), which the window and the extension's
  panel both read, as the window's commands and MCP answer the same JSON.
- `ui` (`packages/ui`): the React UI shared by the desktop window and the extension's panel:
  DESIGN.md's tokens and Tailwind setup (`@xsocial/ui/styles.css`, imported once by each app's
  entry) and its primitive components. See Design below.

Run any workspace script from the root as `pnpm <workspace> <script>`, e.g. `pnpm api test`. It goes through turbo, so the workspaces it depends on are rebuilt
first. Arguments for the script go after `--`: `pnpm desktop tauri -- info`.
Every workspace script must therefore be declared as a task in `turbo.json`, and a new
workspace needs its own entry in the root `package.json` scripts.

## Code style

- Write clean, readable, maintainable code. Document it so that someone new to the codebase
  can understand what it does and decide what to change. Include examples for every edge
  case and calculation.
- Prefer declarative code to imperative code.
- Enum values are lower kebab-case everywhere: TypeScript unions, Rust enums' serialized
  values (`#[serde(rename_all = "kebab-case")]`), SQL `CHECK`s, JSON payloads and API
  parameters (`full-time`, `awaiting-approval`, `in-progress`; never `full_time` or
  `InProgress`).
- File names are a single lower-case word; the folder carries the context
  (`components/header.tsx`, `auth/session.ts`, `test/fixtures.ts`; not
  `app-header.tsx` or `auth-session.ts`). The only exceptions are names a framework or
  tool fixes: `vite.config.ts`, `tauri.conf.json`, `Cargo.toml`, Rust's `main.rs`/`lib.rs`.

## Rust: one edit at a time, explained

Rust lives in `desktop/src-tauri`, the desktop app, in `api`, the backend, and in `packages/core`,
what the two share: one Cargo workspace
(the root `Cargo.toml`, with its one `Cargo.lock`, its `target/` and the release profiles), built
with the toolchain pinned in the root `rust-toolchain.toml`. The people on this project are not
experienced Rust programmers. When writing or changing Rust:

- Make one focused edit at a time. Do not batch unrelated Rust changes into a single step.
- After each edit, explain it in the conversation:
  - **Syntax**: any construct a TypeScript developer would not recognise (ownership and
    borrowing, `&` and `&mut`, lifetimes, `Result`/`Option` and `?`, `match`, traits and
    `impl`, derives and attribute macros like `#[tauri::command]`, `async` and `Send`,
    `Arc`/`Mutex`, `let` vs `let mut`, shadowing).
  - **Methodology**: what the code does and how it fits the surrounding module and the
    Tauri app (commands, state, plugins, capabilities).
  - **Why this way**: the trade-off, and what the obvious alternative would have cost.
  - **Idiomatic Rust**: how an experienced Rust developer would write it, and the convention
    behind it (errors as values with `Result`, no `unwrap` outside tests, small traits,
    borrowing over cloning, modules over giant files, `#[cfg(test)]` unit tests).
- Prefer the standard library and Tauri's (or, in the API, `workers-rs`'s) own APIs. Add a
  crate only when they clearly fall short, and say why.
- Code must pass, from the root, `cargo fmt --all`, `cargo clippy --workspace --all-targets --
  -D warnings` and `cargo test --workspace` (`pnpm typecheck` runs `cargo check` through turbo).
  For `api` and `core`, also run clippy for the target they ship as, in their folder:
  `cargo clippy --lib --target wasm32-unknown-unknown -- -D warnings` (only the library is
  built for wasm; the tests run natively). `cargo test` in `api/` also runs its HTTP tests,
  which start `wrangler dev` (packages/testing), so it needs `pnpm install` first.

## Editing files

- Author files with the Write and Edit tools, never Bash heredocs, `sed -i` or `echo >`.
  Bash is for running things: builds, tests, git, searches.

## TypeScript

- Import local modules through `@/` with no extension: `@/config`, not `./config.js`.
- A single-statement `if` goes on one line, without braces:
  `if (!value) throw new Error("API_URL must be set");`
- No placeholder fallbacks (`?? ""`, `|| 0`) to paper over a missing value. Handle the
  missing case explicitly, or return `null` and let the caller decide.
- Use `safe` / `safeAsync` from `@xsocial/common` instead of ad-hoc `try`/`catch`.
- Never cast (`as T`). Parse unknown data with a strict zod schema (`z.strictObject`) and
  derive the type from it (`z.infer<typeof Schema>`), not the other way round.
- Never index arrays with `[i]`; use `.at(i)` and handle the `undefined` it can return.
- More than three parameters, or two or more with a boolean or number among them, become one
  object parameter: `saveDraft({ orgId, createdBy, id, draft })`.
- A ternary is only for a simple expression that fits on one line. Anything longer (nested,
  multi-line, JSX branches, an `await` inside) becomes a small function or component with
  early returns.

## React

- Compose declaratively: a component reads as its parts (`<Header />`, `<Messages />`,
  `<Composer />`), and each part decides itself whether to render.
- No `&&` or ternaries in JSX; branch with flat early-return `if`s.
- A `.map` renders one component per item: `items.map((item) => <Item key={…} item={item} />)`,
  never inline markup.
- Shared UI takes what varies as props and embeds anywhere.
- Loading is a skeleton in the shape of the content on its way, never a spinner or
  "Loading…" text; keep that text for screen readers only (`sr-only`). The one spinner is a
  button waiting on what it submitted: `Button`'s `busy`.
- No `{/* … */}` comments in JSX. Explain markup in a comment above the component, or move
  the commented part into a small component whose name says it.

## Desktop

- Native code does the work; the webview only renders. The API calls, Apify, Claude Code, the
  schedule and anything touching the operating system live in Rust (`desktop/src-tauri/src`). The React
  side (`desktop/src`) calls the commands in `commands.rs` through `api.ts`, parses every
  answer with a strict zod schema, and re-fetches on the `monitor-changed` event.
- The org's data lives on the API (docs/cloud.md). The app reaches it as the signed-in user,
  in the org they work in, through `Remote` (`remote/`, from `account.remote()`): one module per
  domain, each an `impl Remote` block over the API's routes, reading the answers into the app's
  own types (`models/`), so the window and MCP receive the same JSON as before. The API tells
  the app "changed" over a WebSocket (`changes.rs`), which re-emits `monitor-changed`.
- The local database keeps only what the move to the cloud reads (backup.rs, the import of a
  device's data, once) and what means something on the device alone (launch at login, the
  knowledge folders). It follows xhire's model style in Rust: `migrations/` is the only source
  of the schema (STRICT tables, millisecond timestamps, UUIDs, kebab-case enums with `CHECK`s),
  `db.rs` opens and migrates it, and `models/` holds one module per table, reached as
  `db.settings().launch_at_login()`. Every query lives in a model; enums use `text_enum!`. A
  view's name ends in `_view` (`proposals_engaged_view`), so a query shows at a glance whether
  it reads a table, which it can write to, or a view, which it cannot.
- Keep pure rules apart from effects so they are tested without a clock, a network or a
  window: `schedule.rs` (when to run), `sources.rs` (reading Apify items), `monitor::store`.
- Every action lives once, on `AppState` (`state.rs`). The window's commands (`commands.rs`)
  and the MCP tools (`mcp.rs`) are thin wrappers over it, so a feature added for one is added
  for both: give a new window command its MCP tool, so Claude keeps full visibility.
- MCP is for Claude Desktop (chat and Cowork) and the Chrome extension only. The app serves it
  on a private channel only this user can open (`ipc.rs`: a 0600 Unix socket, or a named pipe on
  Windows), never on the network; `xsocial --mcp` (`bridge.rs`) pipes Claude's stdio into it,
  and Chrome starts the same executable as the extension's native messaging host (`chrome.rs`),
  each starting the app if it is not running. Secrets (the Apify token) never leave the native side in full, to the window or
  to MCP: only `hint()`s of them.
- The session token never leaves the native side, and Claude never handles a password or an
  invitation code: account actions that take one are window-only, never MCP tools.
- No one uses the app signed out: the window opens on signing in (`Door` in `app.tsx`), MCP
  refuses its tools, and background work waits on `Presence` (`account.rs`). New background
  work waits on it too.
- Any list that can grow long is paged by cursor, never by offset and limit, and scrolls
  infinitely: the model answers up to a page from a given item on, ordered by a stable key
  (`(created_at, rowid)`), with the id of the next page's first item as `next` (null after the
  last); the command and the MCP tool take it back as `from` / `cursor`
  (`models/proposals/read.rs`, `page`). The window and the extension's panel load it with
  `usePages` from `@xsocial/ui` (the window through `desktop/src/hooks/pages.ts`, which reloads
  on `monitor-changed`) and end the list with `More`, which asks for the next page as it
  scrolls near.
- Errors not tied to one field show as toasts (`toast()` in `desktop/src/toasts.ts`);
  `useCommand` and `attempt` raise them for you.
- Every Rust change passes `cargo fmt`, `cargo clippy --all-targets -- -D warnings` and
  `cargo test` in `desktop/src-tauri`. The tests of what goes through the API run against one
  real build of it per test binary, in `wrangler dev` (`xsocial_testing::shared`, started on
  first use and stopped with the binary), each test with people and orgs of its own
  (`remote::tests::Test`), so they need `pnpm install` first, as the API's do.
- The app bundles the built extension of its channel (`bundle.resources` in `tauri.conf.json`
  and `tauri.dev.conf.json`), so `extension/dist` and `extension/dist-dev` must exist before any
  `cargo` command: turbo builds them first for every `pnpm desktop …` task; run
  `pnpm extension build` once before calling `cargo` directly.
- The app's own version is the `version` in `desktop/package.json`, the only place it is written
  (`tauri.conf.json` points to it; `src-tauri/Cargo.toml` repeats it so cargo names the same version, and a
  test fails when the two differ, so bump both). A GitHub release must be tagged
  with it (`scripts/release.sh` tags it), so bump it in a PR before releasing (see the README). The
  installed app updates itself to each release (`updates.rs`); the dev build never does.
- The app works with exactly the extension version it bundles: the `version` in
  `extension/manifest.json`, the only place it is written. Bump it in every change to the
  extension, so the panel of an older copy in Chrome asks the user to download the new one
  (`extension.rs`, `check_extension`).

## Channels

- Two copies of the app and the extension live side by side on one machine without touching
  each other: `prod`, the installed app (a release build, `pnpm desktop bundle`) and its
  extension (`extension/dist`), and `dev`, the app under development (a debug build,
  `pnpm dev`) and its extension (`extension/dist-dev`).
- Each has its own name ("Xsocial", "Xsocial Dev"), identifier (`net.neuodev.xsocial`,
  `…xsocial.dev`, which names the data folder, the MCP socket or pipe and the Chrome native
  host), extension ID, Claude Desktop entry (`xsocial`, `xsocial-dev`), extension download
  folder and icon (the ink tile for prod, the blue blueprint for dev; see brand/).
- Every such name lives in one table per side: `desktop/src-tauri/src/channel.rs` and
  `extension/src/channel.ts`. Add a new one there, never as a literal, and keep the two tables
  in step. `pnpm dev` applies `tauri.dev.conf.json` over `tauri.conf.json`; the app
  refuses to start when its build and its config name different channels.

## Design

- All UI must follow [DESIGN.md](DESIGN.md): its colours, typography, radii, spacing and
  components, and its do's and don'ts. Use its tokens instead of ad-hoc values, and read it
  before building or changing any screen.
- The design tokens, the Tailwind setup and the primitive components (`Button`, `Notice`,
  `Skeleton`, `Avatar`, `Pill`, `Select`, `Page`, `Clamped`) live in `@xsocial/ui`. Use them in
  the desktop window and the extension's panel alike, and add a new primitive there rather
  than to one app. Components that know an app (its API, its toasts) stay in that app.
- The X mark lives in [brand/](brand/README.md). In a window or panel, use `Logo` and `Mark`
  from `@xsocial/ui`, never a hand-drawn copy.
- Anything that narrows or splits step by step (a funnel, leads or activities going from one
  stage to the next) is a flow chart, `Flow` from `@xsocial/ui` (Recharts' Sankey): blocks for
  each stage's outcomes, bands as wide as how many went each way. Never stacked bars, a list of
  bars or a row of tiles.
- Charts are Recharts' own wherever it has the chart: configure and style it, and draw by hand
  only what it cannot (a block's colour and label), rather than rebuilding what it does.

## Dependencies

- Pin exact versions (`"zod": "4.6.5"`, never `^` or `~`), so every upgrade is a deliberate
  manifest change. `savePrefix: ""` makes `pnpm add` do this; hand edits must too.
- Depend on other workspace packages with `"workspace:*"`.
- Rust crates are pinned by the committed `Cargo.lock` at the root, one for the whole workspace;
  upgrade them deliberately with `cargo update -p <crate>`.

## Commits

- [Conventional Commits](https://www.conventionalcommits.org/): `<type>(<scope>): <summary>`,
  e.g. `feat(desktop): show the connection status in the title bar`. Types: `feat`, `fix`,
  `docs`, `refactor`, `perf`, `test`, `build`, `ci`, `chore`.
- Scope a change to its workspace when it stays inside one; omit the scope when it spans
  several.
- Summary in the imperative mood, lower case, no trailing period.
- Mark breaking changes with `!` after the type/scope and a `BREAKING CHANGE:` footer.
- Never commit to `main`. Before the first commit of a change, create a branch for it off
  `main` (`git switch -c feat/post-composer`), named `<type>/<short-kebab-summary>` after
  the change's commit type, and commit there.
- Commit after every meaningful change once the user has seen it (see Working in stages). Never
  push; pushing is the user's call.

<!-- BEGIN:turborepo-agent-rules -->

# This is NOT the Turborepo you know

Turborepo configuration, task behavior, and CLI commands can vary between installed versions and may differ from your training data. Resolve the `turbo` package from this file's directory or relevant workspace; in monorepos, it may not be visible from the repository root. For example, run `node -p "require.resolve('turbo/package.json')"` from a workspace that depends on `turbo`.

Read `docs/README.md` inside that installed package first, then read the relevant pages from its `docs/` directory before changing Turborepo configuration or commands. Heed deprecation notices. These bundled docs match the installed package version and are available without network access.

This block is written and re-added by `turbo` before repository-scoped commands when an AI agent is detected. In the Turborepo source repository, its template is defined in `crates/turborepo-cli/src/cli/agent_guidance.rs`. Removing the managed block while updates are enabled means a later qualifying invocation will add it again. Set `"agentGuidance": false` in the root `turbo.json` or `turbo.jsonc` to opt out; this does not remove an existing block. Keep the block committed with your work to avoid an uncommitted change on the next agent invocation.
<!-- END:turborepo-agent-rules -->
