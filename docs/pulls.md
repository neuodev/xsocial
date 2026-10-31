# Pull requests

An issue (docs/issues.md) is often carried out by pull requests on the org's GitHub repositories.
This puts them beside the issue and makes them quick to read. A member links an issue to its PRs,
then opens one to see its **changed files in the order to read them**: grouped by the
repository's own layers (its admins define them, in their order), ordered within each layer by
how the changes build on each other, each with a line on why it changed, the tests set apart.
Any name in them **⌘-clicks to its definition**, as in Zed: each language's own server answers,
on the member's own clone (docs/navigation.md). Members **annotate lines**, in threads (§6.5).

It is **not a review**: nothing judges the code. Claude orders the files and says why each
changed; code checks Claude's answer. Claude runs on a member's own desktop, so **building a
diff** is leased to one machine, with an expiry and a heartbeat. Who builds it shows on screen,
and any other member can start over, fencing out the first build.

Not a separate module: pull requests live on issues, as ideas do. As the rest of Work, it is
agent-first: each action of the window is an `AppState` action with its MCP tool.

## 1. Terms

| Term | What it is |
| --- | --- |
| **pull request** | GitHub's, on one of the org's listed repositories (api/src/repositories.rs): `acme/app#118`. Never stored whole: GitHub is the source of truth. |
| **link** | An issue's tie to a pull request, by repository and number. Many-to-many. |
| **layer** | One of a repository's names for where a file sits ("Schema": "SQL migrations under api/migrations"), in the repository's order. Its admins define them. |
| **diff** | One build of a PR's changed files at one head commit: a snapshot of the files, each placed in a layer, ordered, with its **why**. |
| **why** | One line on why a file was created or changed: "Adds the `issue_pulls` table linking issues to PRs." Never a verdict. |
| **checkout** | The desktop's one clone of a repository, in the app's data, switched to the head of the PR being viewed: where ⌘-click is answered (docs/navigation.md). Never the member's own copy. |
| **lease** | The building member's desktop's hold on a diff, until `lease_until`, pushed back by each heartbeat. |
| **annotation** | Lines of a changed file a member highlighted, with a comment or none, on one side (`head`: after the change; `base`: taken out) at that side's commit, with its thread of replies. Never sent to GitHub. |

The code says `pull` (`issue_pulls`, `api/src/pulls.rs`), `diff` (`diffs`, `api/src/diffs/`, the
desktop's `differ/`) and `checkout` (`checkouts.rs`). The window says "Pull request" and "Changed
files", its button "Prepare for review": it readies the PR for the member's own review, never
reviews it itself.

## 2. What is in, what waits

| In | Waits (§8) |
| --- | --- |
| Linking an issue to PRs of the listed repositories, from a picker (search, latest updated first) | Linking automatically from "Fixes #42" |
| Each repository's layers, named, described and ordered by its admins | An org-wide default to copy from |
| A diff: the snapshot, tests set apart, files by layer and in order, a why per file | Verdicts, anything written back to GitHub |
| Annotations: lines highlighted, commented or not, replied to, resolved by any member | Suggested changes; moving an outdated one onto the new lines |
| ⌘-click to a definition, exact, by each language's server on the member's checkout | Find references, hover; the base side's definitions |
| The build leased to the member's desktop, who builds it shown, anyone starting over | Building on whichever desktop is free |
| A diff marked outdated once the PR moves on | Ordering only what changed since the last diff |

## 3. The data

All of it the org's: any member links, reads, annotates and starts a diff, once in the org
(`orgs::enter`). Only admins change a repository's layers, as they change the repository.

### 3.1 Enums and rules (`packages/core/src/diffs/`, `annotations.rs`)

`diffs::Status`: `waiting`, `building`, `built`, `failed`, `superseded`; `annotations::Side`:
`head`, `base`. The pure rules, tested natively, shared by the API and the desktop:

- **`is_test(path)`**: a test by path alone, in any language: `tests/`, `__tests__/`, `test/` and
  `spec/` folders; `*.test.*`, `*.spec.*`, `*_test.go`, `test_*.py`, `*Test.java`; `*.snap`.
  `api/tests/drafts.rs` is one; `src/testing.rs` is not. Inline test modules stay in their file.
- **`layers::check_layers`**: 0 to 12 layers, each with an id kept through renames and moves, a
  name trimmed, 1 to 40 characters, unique whatever its case, "Other" reserved; a description in
  markdown, 1 to 300 characters.
- **`check(groups, layers, files)`**: Claude's answer places every file not a test once, in a
  layer by id (null for Other, last: docs, CI, a lock file), with a why of 1 to 200 characters,
  and no other path; else a problem ("`api/src/lib.rs` is placed in no layer"). `ordered` sorts.
- **`claimable(status, lease_until, now)`**: `waiting`, or `building` with its lease run out.
- **Sizes:** every file GitHub lists, up to its 3,000 a PR (past that, the diff says GitHub
  listed only the first 3,000); however many, all are ordered (§6.1, in passes). An annotation
  spans 1 to 1,000 lines (`lines_problem`); a PR holds 1,000, a thread 500 replies, read whole.

### 3.2 Tables (`api/migrations/0045_pulls.sql` to `0049_annotations.sql`)

- `issue_pulls`: `issue_id`, `repository_id`, `number`, `created_by`, `created_at`, keyed by the
  first three, cascading from the issue and the repository. Title and state are read live (§4).
- `repository_layers`: `id`, `repository_id`, `position` (from 0), `name`, `description`; name
  and position unique per repository. Cascades from the repository.
- `diffs`: `repository_id`, `number`, `head_sha`, `base_sha`, `status`, `started_by` (the member
  building it), `lease_id` (set exactly while building), `lease_until`, `heard_at`, `leased_on`
  (the device's name), `attempts`, `layers` (JSON: copied when it starts, so editing them later
  leaves it as it was), `groups` (JSON, once built), `files`, `truncated`, `error`,
  `superseded_by`, timestamps. **One active** diff per PR: a unique index on `(org_id,
  repository_id, number)` where `status IN ('waiting', 'building')`.
- R2 keeps the snapshot GitHub answered (path, status, +/−, patch), too big for a row, at
  `orgs/<org>/diffs/<id>.json`, never changing (a force-push leaves it), gone with its repository.
- `pull_views`: each member's files viewed, by the PR and path, with the SHA-256 of the change
  marked: viewed across starting over, unviewed once its change changes (`diffs/views.rs`).
- `annotations`: the PR, `path`, `side`, `start_line`, `end_line`, `commit_sha`, `body` (null:
  only highlighted), `resolved_by` and `resolved_at` (together); `annotation_replies` under each.
  Kept by the PR, not a diff, so they outlive starting over; gone with the repository.

## 4. The API

Routes under `/v1/orgs/<org>/…` (`api/src/pulls.rs`, `diffs/`, `annotations.rs`; layers in
`repositories.rs`), queries in `api/src/models/`. GitHub is asked only here, with the org's
token (src/github.rs, `token`), which never leaves the API:

```text
GET    pulls?search=&repository=&cursor=     the listed repositories' PRs, latest updated first
GET    issues/<id>/pulls                     its PRs, live (title, state, author, branch, head,
                                             +/−, updated), with their diffs' state
POST   issues/<id>/pulls     { "repositoryId", "number" } or { "url" } → 201
DELETE issues/<id>/pulls/<repository-id>/<number>
GET    repositories/<id>/layers              PUT the same { "layers": [ { "name", "description" } ] }
POST   repositories/<id>/pulls/<number>/diffs     start one, superseding the active one → 201
GET    diffs/<id>                            its status, who builds it, its layers and whys
GET    diffs/<id>/files                      the snapshot, from R2
POST   diffs/lease           { "device" }    the oldest claimable of mine, with a lease (204: none)
POST   diffs/<id>/lease      { "lease" }     the heartbeat: a new `lease_until` (409: fenced)
POST   diffs/<id>/answer     { "lease", "groups" }   (409: fenced; 400: `check` refused)
POST   diffs/<id>/fail       { "lease", "error" }
GET    diffs/<id>/views      PUT { "paths", "viewed" }: the member's files viewed, a folder at once
GET    repositories/<id>/pulls/<number>/files     its files now, GitHub's order, before any diff
GET    repositories/<id>/contents?path=&ref=<sha> a file at a commit: { "text" } (null: not there)
GET    repositories/<id>/pulls/<number>/annotations   POST { path, side, startLine, endLine,
                                             commit, body }: any member's, with their replies
PUT    annotations/<id> { body }  …/resolved { resolved }  DELETE   POST …/replies { body }
PUT    annotation-replies/<id> { body }  DELETE   (its writer edits; its writer or an admin deletes)
```

- **The picker:** GitHub's search (`is:pr repo:acme/app <search> sort:updated-desc`) over GraphQL,
  paged by GitHub's cursor; an issue's PRs from one query, an alias each ("Not found on GitHub").
- **Layers** are put whole, in order, in one batch: no reorder route, no half-saved order.
- **Starting a diff** reads the PR's head and base, its files (100 a page), then the head again,
  reading once more if it moved (a 409 after). It puts `files.json` in R2, then one batch marks
  the active diff `superseded` (`superseded_by` the new one) and makes the new one `waiting`.
- **Topics:** `changes::topics_of` gains `Diffs` and `Annotations`; links are `Issues`, layers
  `Repositories`. The org's object tells the desktops "changed" on each write, waking differs.

## 5. The lease, fenced

A diff is built by the desktop of the member who started it; everyone sees who, and any member
may start over. Each write from a desktop carries its lease, a **fencing token**: the API takes
it only while the diff is still `building` under that very lease, guarded by `status =
'building' AND lease_id = ?` in the statement itself. Whatever happened meanwhile (the lease ran
out, another desktop took over, another member started over), the old holder's next write is
refused, and its work never lands on top of a newer build.

| `LEASE_MS` 2 minutes | heartbeat every 30 seconds | `MAX_ATTEMPTS` 3 |
| --- | --- | --- |
| A desktop that slept or quit holds the diff up 2 minutes at most. | Four a lease: losing one or two to the network keeps it. | A diff whose lease ran out three times is `failed`, its reason shown. |

1. **Lease.** One statement, guarded by `claimable`, leases the oldest diff the member started
   (`building`, a new `lease_id`, `lease_until`, `attempts + 1`): of two desktops, one wins.
2. **Heartbeat, answer, fail:** each guarded by the lease, as the proposals' answers are.
3. **Fenced.** A 409 says why ("Omar started over at 14:02"); the desktop stops Claude at once.
4. **Starting over** supersedes the active diff in the starting batch (§4) and removes its
   snapshot (its files answer 410); its desktop is fenced on its next heartbeat, within 30 s.
5. **Expiry** is found when a lease is next asked for (only the starter's desktops ask): the same
   statement takes a lease run out as a waiting diff; the third run out fails it (`stuck`). The
   window reads it from `lease_until` ("Waiting for Ahmed's desktop · 6m"). The org's object
   could ring at the soonest `lease_until` (`object.rs`, `soonest`), should a page need it.

## 6. The desktop

`remote/` (`pulls.rs`, `diffs.rs`, `annotations.rs`), actions on `AppState` (`state/…`),
commands (`commands/…`), MCP tools (`mcp/…`), as every domain.

### 6.1 The differ (`differ/`: `run.rs`, `build.rs`, `plan.rs`, `prompt.rs`, `answer.rs`)

Built as `writer.rs`: one diff at a time, woken by "changed" on `Diffs` and every 5 minutes, idle
while signed out or while the device is held. Under one lease, its heartbeat beside the rest
(`tokio::select!`):

1. Lease a diff; download its snapshot. The checkout (docs/navigation.md) stays out of it: it is
   on the PR the member is viewing, which may be another.
2. **Order** (Claude): each patch not a test (`is_test`) written as a file, with an index of
   paths, sizes, the layers and the repository's context. Claude Code reads the index, opens the
   patches it needs, and answers JSON **keyed by file** (every path required, no other allowed),
   each its layer, its place in the layer (a helper before its callers, a type before its users,
   a route table last) and its why. `check` reads it; refused, it is retried once with the
   problem. **A large PR** (over 150 files) goes in passes, so no answer outgrows Claude's
   context: placing passes of 300 files, then one per layer ordering it from its own patches (a
   layer over 150 split by folder); code checks each and joins them in the layers' order.
3. Answer, and delete the patches' folder; else fail, saying why.

### 6.2 ⌘-click (docs/navigation.md)

Not part of the build, nor leased: each member's desktop answers its own ⌘-clicks, live, from
its checkout at the diff's head, through each language's server (rust-analyzer, TypeScript's,
JSON's and YAML's, as Zed runs them) and our own resolver for SQL. A definition in the diff
scrolls there; any other opens a peek beside it, ⌘-clickable in turn.

### 6.3 The window

- **Settings › GitHub:** each repository's row gains its **Layers**: name and description,
  dragged into order, saved whole, by admins.
- **The issue's sidebar** gains a **Pull requests** card after Properties: each PR as
  `⎇ acme/app#118 Title`, its state (open, draft, merged, closed) and its diff's; "+" opens the
  picker: a repository filter, the search, latest updated first, scrolling (`usePages`, `More`).
- **A PR opens on its own page** in the issue's place (`Work › #42 › acme/app#118`, Esc back): its
  title, branch, author and +/−, then its changed files. Its primary `Button`, "Prepare for
  review", is at the bar's end. Before it is prepared, its files show as any diff viewer's: as
  GitHub lists them now (`pulls/<n>/files`), one "Changed files" heading, no viewed boxes.
- **Changed files:** each layer a heading (`Schema · 2 files`), its files in order, each a folding
  card (path, +/−, why) over its patch as a unified diff, coloured from the whole files; then
  Other; then **Tests** (12), folded. A file tree down the side mirrors the order. The diff is
  our own, in `@xsocial/ui`, each name a ⌘-click target. An SVG shows drawn, before | after
  (`contents` at base and head; an `<img>` of a data URL, so no script runs), "Raw | Rendered".
- **Who builds it**, in the bar with a spinner: here, how far Claude is ("Ordering the files ·
  read 23 of 57"); elsewhere "Waiting for Ahmed's desktop", or the failure. Another's "Prepare for
  review" asks "Stop Ahmed's and start over?". **Outdated** once the PR moved on; each order built
  before stays readable from the bar's picker ("1d5fe91 · 2 days ago"), its commit beside the new.

### 6.4 The agent

`search_pull_requests`; `list_issue_pull_requests`, `link_pull_request`, `unlink_pull_request`
(by `#42` and `acme/app#118` or a URL); `start_pull_request_diff`, `list_pull_request_diffs`,
`read_diff` (its layers and whys), `read_diff_files` (every path, the patches asked for, 20 at
most); `find_definition` (a name in a diff, as ⌘-click); `list_repository_layers`; by a layer's
id, `add_`, `update_`, `edit_` (its description by pieces), `remove_repository_layer` (admins).
Its prompt learns that ordering runs on the member's desktop and takes minutes, and never to stop
another member's build without saying so.

### 6.5 Annotations (`pulls/selection.ts`, `threads.ts`, `thread.tsx`, `anchors.ts`)

A press on a line's number selects it, a drag or shift-press more (Esc lets go); an SVG's side is
annotated whole (💬). The box comments (⌘↵) or **Highlight**s alone: lines after the change when
any is selected (`head`), else those taken out (`base`). An open one tints its lines, its thread
after the last: replies, ✓ resolve, "…" edit or delete; headers and the tree count open ones. One
whose side moved on (a push) sits where its lines' text reads now, else is **outdated**, at its
file's end. Optimistic. Tools: `annotate_pull_request`, `list_pull_request_annotations`, `edit_`,
`resolve_`, `remove_`, `reply_to_annotation`, `edit_`, `remove_annotation_reply`.

## 7. Stages

Each builds, passes its checks and is reviewed on its own; one too large splits into a, the API
(with core), and b, the desktop.

1. **This plan.**
2. **Links.** 2a: core's PR names, `0045_pulls.sql`, the picker's search, link, unlink and live
   details, on the GitHub stand-in (packages/testing). 2b: remote, actions, commands, tools. 2c:
   the sidebar card and the picker.
3. **Layers.** `check_layers`, `0046_layers.sql`, the routes, the tool, Settings' list.
4. **Diffs, on the API.** Core's `diffs`, `0047_diffs.sql`, the snapshot, starting over (4a);
   the fenced lease (4b), tested with two desktops racing and a superseded answer refused.
5. **The differ.** The actions, commands and tools (5a); the lease, heartbeat, working folder,
   the passes, Claude's prompt and answer (5b; its pure part has no caller without the loop).
6. **The PR's page.** The diff component, layers, Other and Tests, who builds it, outdated.
7. **⌘-click.** docs/navigation.md's stages: checkouts, the language servers, the peek.
8. **The agent at work.** The prompt's section; a pull request card in the panel.
9. **Annotations.** Core's rules, `0049_annotations.sql`, the routes and tools (9a); the page (9b).

## 8. Settled

Layers are per repository; tests are kept, folded at the end; a large PR is ordered whole, in
passes (§6.1); any member may start over, after a confirmation; ⌘-click is exact, by each
language's server on the member's checkout, for Rust, TS/JS/TSX, SQL, JSON and YAML. Links are
made by hand only (§2). Annotations stay in Xsocial, the whole org seeing them.
