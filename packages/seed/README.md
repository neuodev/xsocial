# Seed

A small, real org for the dev app, so any worktree opens on something alive instead of an empty
app: a subset of the **Xhire** org, exported from the deployed API to JSON (`data/`) and committed.

## Use it

```sh
pnpm seed      # stop `pnpm dev` first; then `pnpm dev`
```

It makes this worktree's local API anew (`api/.wrangler/state`): its database, at this branch's
latest migration, with every row of `data/` loaded, then signs the dev app in. The app opens
signed in as the org's first admin, in Xhire.

- Every time is moved to now: what was a day old when exported is a day old today. Days move
  by whole days: what was due two days after the export is due two days from today.
- Only the columns this branch's tables have are loaded; a column it added takes its default.
- It refuses while the local API is serving (127.0.0.1:8797), as it replaces its database.
- Nothing of another worktree's, nor anything deployed, changes.

## Users

| email               | role   | password               |
| ------------------- | ------ | ---------------------- |
| `member1@xhire.dev` | admin  | `xsocial-dev-password` |
| `member2@xhire.dev` | member | `xsocial-dev-password` |

`pnpm seed` signs the app in as `member1@xhire.dev`; sign in as either with the password above
after signing out. Both only work on a local API seeded from this repository.

## Moving between worktrees

The dev app keeps one session for every worktree (its data folder is the dev build's, not the
worktree's). `pnpm seed` gives every worktree's database that same session, so the app stays
signed in moving between seeded worktrees. A worktree not seeded yet doesn't know it: the app
opens signed out there until you run `pnpm seed` in it.

## What is in it

The latest activities of Xhire (and the latest engaged with and scheduled), with their
proposals, choices, tags, engagements and schedules; their leads and more, about 280; the latest
runs and their scrapes; the latest chats; and all of its tags, notes, ideas, refs, strategy and
settings. `data/manifest.json` says when it was exported and at which migration.

Its tasks (the `issue*.json` files and `projects.json`: 16 issues in 3 projects, with labels,
sub-issues, comments and links to the ideas) were written by hand, in the export's form, as
Xhire had none when it was exported. The next export, once the issues' migrations are deployed,
takes Xhire's own in their place. So were its GitHub repository, `neuodev/xhire`, and its 12
layers (`repositories.json`, `repository_layers.json`; docs/pulls.md), which order a pull
request's changed files from Infrastructure to Web screens. The GitHub token isn't seeded: an
admin adds one in Settings, under GitHub.

What is never exported: the org's secrets, sessions, invitations, and what lives in R2 rather
than rows (skills, files, images). What is changed on the way out (`src/scrub.rs`):

- each member's email becomes `member<n>@xhire.dev`, and their password the one above, wherever
  a text names them too;
- home folders in paths become `/Users/you/…`, and what the agent read of a member's files is
  dropped (the call stays);
- chats' Claude sessions and members' folders are cleared; long tool outputs are clipped;
- the org develops against the dev API's pretend Publora, as its key isn't kept.

Leads' LinkedIn content (names, headlines, posts) is kept as it was.

## Export it again

```sh
pnpm seed:export   # needs `wrangler login` to the account the API is deployed on
```

Reads Xhire from the deployed API's database, with `SELECT`s only, and replaces `data/` once
every table is read (a dropped connection leaves the last export as it was). Review the diff,
then commit `data/`. What is kept is `src/subset.rs`'s; each table is read in the order it loads.
