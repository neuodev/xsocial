# Navigation: ⌘-click to a definition

A pull request's changed files (docs/pulls.md) are read as in an editor: any name in a patch
⌘-clicks to its definition, wherever it is (in the diff, elsewhere in the repository, in a
dependency, in std), and the peek it opens ⌘-clicks on in turn. The answer is exact, not a guess
by name. It comes from each language's own server, as in Zed, run on the member's own desktop
against a private clone of the repository at the diff's head commit.

This leans on a fact about the org: every member is a developer, with the repositories checked
out and the toolchains installed, editing mostly in Zed, which keeps the language servers on disk
already. Nothing here downloads a server of its own.

Each member's desktop answers its own ⌘-clicks, live. It is not part of building a diff, nor
leased: a diff anyone built is navigable by every member who has the repository.

## 1. Terms

| Term | What it is |
| --- | --- |
| **checkout** | The desktop's one clone of a repository, in the app's data (`checkouts.rs`), switched to the head of the PR being viewed. Never the member's own working copy. |
| **own copy** | The member's own clone (`~/code/app`), which they work in. Only ever read from, to make the checkout fast. |
| **language server** | A language's program answering editors' questions over LSP (rust-analyzer). |
| **peek** | A file shown beside the diff at a definition, read from the checkout, its names ⌘-clickable in turn. |

## 2. Checkouts (`checkouts.rs`)

- **Where the member's own copy is:** Settings › GitHub shows, on each repository's row, "On this
  Mac: ~/code/app (Change)". The member picks the folder once. It is checked to be a git
  repository whose `origin` is that repository on GitHub. The path is kept as a member setting
  on the API (`member_settings.checkouts`, a JSON array, as `folders` is: 0033_folders.sql), and
  each device uses the paths that exist on it.
- **The clone:** `<app data>/checkouts/<owner>/<name>/`, one per repository, made once with
  `git clone --reference <own copy> --dissociate <its origin URL>`. That takes seconds,
  borrowing the objects the own copy has, and keeps no tie to it. Cloning from the own copy's
  `origin` (SSH or HTTPS) means the member's own git credentials do the fetching. The org's
  GitHub token stays on the API. With no own copy, it is cloned from
  `https://github.com/<owner>/<name>.git`, with the same credentials.
- **The own copy is never touched.** Nothing is fetched into it or checked out in it: the
  member may be mid-change, Zed watches it, and `pnpm dev` would reload whatever it switched to.
- **Switching:** a member views one PR at a time, so one clone serves them all. As a PR's page
  opens, its head is fetched by its commit (`git fetch origin <sha>`, or `pull/<number>/head`
  when GitHub won't serve the commit alone) and checked out detached
  (`git checkout --detach <sha>`). The switch keeps `node_modules`, the build and the language
  servers' index, which only catch up on what changed.
- **Dependencies**, for definitions in them: `cargo fetch`, with the build in the clone's own
  `target/`. The lockfile's package manager installs from the lockfile with its scripts off
  (`pnpm install --frozen-lockfile --ignore-scripts`; `npm ci`; `yarn`). Each runs after a
  switch only when its lockfile changed. Definitions inside the repository work before either is
  done.
- **The differ** (docs/pulls.md, §6.1) never uses the checkout: it works in the background,
  maybe on another PR than the one viewed, and reads only the API's patches.
- **Disk:** a clone and its build, gigabytes for a Rust repository. Settings shows the size, with
  "Remove". A repository taken off the org's list has its checkout removed.

## 3. Language servers (`lsp/`)

| Language | Files | Server |
| --- | --- | --- |
| Rust | `.rs` | rust-analyzer, the checkout's toolchain's (`rustup which rust-analyzer`, so `rust-toolchain.toml` holds) |
| TypeScript, JavaScript | `.ts` `.tsx` `.js` `.jsx` `.mjs` `.cjs` | vtsls (Zed's), with the checkout's own `typescript` |
| JSON | `.json` `.jsonc` | vscode-json-language-server (Zed's `json-language-server`): `$ref`s, schemas |
| YAML | `.yml` `.yaml` | yaml-language-server (Zed's): aliases to their anchors, schemas |
| SQL | `.sql`, and SQL in strings | our own resolver (§4): its servers know no schema |

- **Found** in order: the repository's own (`node_modules/.bin`), rustup's, on `PATH`, then Zed's.
  Zed keeps them in `~/Library/Application Support/Zed/languages/<server>/` (macOS),
  `~/.local/share/zed/languages/` (Linux) and `%LOCALAPPDATA%\Zed\languages\` (Windows), all
  listed in `lsp/servers.rs`. One missing is named, with how to get it: "rust-analyzer isn't
  installed: `rustup component add rust-analyzer`, or open acme/app in Zed once".
- **The client:** LSP over stdio, JSON-RPC in `Content-Length` frames, with the `lsp-types`
  crate's types. It sends `initialize` (the checkout as root), `didOpen` as files are asked
  about, then `textDocument/definition`.
- **Its life:** started per checkout and language as a PR page that needs it opens, so it warms
  while the member reads; stopped 10 minutes after the last such page closed. A switch to
  another PR keeps it running: it is told which files changed (`didChangeWatchedFiles`, from
  `git diff --name-only <old> <new>`) and catches up, rather than indexing all over again.
- **rust-analyzer** runs with build scripts and proc macros on, so names a macro makes
  (`text_enum!`, `#[tauri::command]`) resolve, building in the checkout's `target/`.
- **Indexing:** a first index takes rust-analyzer a minute or more on a large workspace. The
  page's header says "Indexing acme/app · rust-analyzer", from its `$/progress`. A ⌘-click
  meanwhile waits, the name underlined until it is answered.

## 4. Beyond the servers (pure rules, tested)

- **SQL** (`lsp/sql.rs`): reads the checkout's `*.sql` for `CREATE TABLE`, `VIEW`, `INDEX`,
  `TRIGGER` and `ALTER TABLE … ADD COLUMN`. A table, view, index or column then jumps to where it
  was made: from a migration, and from a query in a Rust or TypeScript string
  (`"SELECT … FROM issue_pulls"`), where the language server finds nothing.
  - A table made anew under another name and renamed (0035's `org_secrets_next`) goes to the
    statement that last made it.
  - A column of several tables offers each, its query's `FROM` table first.
- **Paths in strings:** in JSON and YAML, a string naming a file of the repository, relative to
  its file or the root, opens it: `"extends": "./tsconfig.base.json"`, `"main": "src/main.ts"`,
  `uses: ./.github/actions/setup`.
- **Packages:** a dependency in `package.json` opens its package's `package.json`.
  `"@xsocial/ui": "workspace:*"` opens the workspace's; one from the registry opens
  `node_modules/<name>/`'s.

## 5. The window

- **Targets:** every name in a patch line or a peek. Holding ⌘ underlines the one under the
  pointer, as Zed does; ⌘-click (Ctrl-click on Windows and Linux) asks. The window sends
  `{ diffId, path, line, column }` on the head side, and the desktop answers locations.
- **One location** inside a changed part of the diff scrolls there and flashes the line. Anywhere
  else, it opens the **peek**, beside the diff: the file at that line, from the checkout, or from
  outside the repository, named so ("rust std · vec.rs", "node_modules · zod").
- **Several** open a list (path:line and the line's text) to pick from; **none** says, by the
  name, "No definition of `remote` found".
- **History:** each jump is a step: ⌘[ and ⌘] go back and forth, Esc closes the peek.
- **All in Xsocial:** nothing opens in an editor; the peek is where a definition is read.
- **Removed lines** have no place at the head; they aren't targets yet (§7).
- **Without a checkout** on this device, names aren't targets. The page says once "⌘-click needs
  acme/app on this Mac", with "Set up" opening Settings › GitHub.
- **The agent:** `find_definition { diffId, path, line, column }` takes the same path and answers
  each location with the lines around it, so a chat follows code as ⌘-click does.

## 6. Why this way

- **Exact, not by name:** types, traits, imports, re-exports and macros resolve as the compiler
  sees them; `new` goes to the right `new`. The members have the toolchains and Zed's servers
  already, so it costs them nothing to install.
- **A clone of its own, never their copy:** switching their copy to a PR would disturb their
  work, Zed and their dev servers. A clone borrowing its objects costs seconds and some disk.
- **One clone, switched:** a member views one PR at a time, so one clone per repository is
  enough, and switching it keeps its dependencies, build and index warm.
- **Live on each viewer's desktop, not computed by the builder:** a peek can lead anywhere (std,
  a dependency), which no stored index covers. Nothing to store or keep in step on the API.
- **What it costs:** disk (gigabytes for a Rust repository), a first index of a minute or more,
  and a dependency install (scripts off).

## 7. Stages, and what waits

Docs/pulls.md's stage 7, after the PR's page, in steps reviewed one at a time:

1. **Checkouts:** the member setting and its route, the clone, switching, the dependencies;
   Settings' "On this Mac".
2. **The client and two servers:** discovery, life, `definition`, for Rust and TypeScript.
3. **⌘-click:** the targets in the diff component, the peek, the history, the indexing line.
4. **JSON, YAML, SQL:** their servers, the paths, packages, the SQL resolver.
5. **The agent:** `find_definition`.

Waits: the base side (removed lines, read at the base commit), and the rest the same
servers already answer: find references, hover, type definitions.

## 8. Open questions

1. **Dependencies:** install them on their own, scripts off (recommended), or ask the first time?
2. **Next:** find references and hover come from the same servers: worth adding right after
   definitions?
