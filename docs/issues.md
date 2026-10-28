# Issues

Xsocial's members follow leads and write content; Work is where they agree on who does what, in
Linear's way. A top-level **Work** screen keeps the org's **issues** (a piece of work, with a
status, an assignee, a priority, labels, sub-issues, comments), its **projects** (a larger outcome
some issues belong to) and its **backlog**. An idea of the Ideas board is linked to the issues
that carry it out, so the board shows who is on it.

It is agent-first, as Content is (docs/content.md): every action of the screen is an `AppState`
action with its MCP tool, so "make an issue for Omar to draft the hiring post, high priority",
"what's on my plate this week?" and "move the launch issues to done" work from any agent.

## 1. Terms

| Term | What it is |
| --- | --- |
| **issue** | A piece of work: a title, a description (markdown), a status, a priority, an assignee or none, labels, a project or none, a parent issue or none. |
| **sub-issue** | An issue with a parent: a step of a larger one. It is an issue in every other way. |
| **project** | A larger outcome, with a lead, a status, dates; issues may belong to one, and need not. |
| **backlog** | The issues not yet planned: those whose status is `backlog`. |
| **label** | One of the org's names for kinds of issues ("Bug", "Design"), apart from the leads' tags and the content tags. |
| **comment** | A member's message on an issue, in markdown. |

"Work" names the screen only (never "Tasks"); the code, routes and tools say **issue**, as Linear
does (this doc, `api/src/issues/`, `add_issue`), so nothing reads "task" in one place and "issue"
in another; "task" is the strategy's word (a brief's `org-post`, `comment`). "Label", where the request said "tag":
`tags` already names the leads' (priority for review) and `content_tags` the content's, and an
issue's kinds mean neither.

## 2. What is in, what waits

| In | Waits (§8) |
| --- | --- |
| Issues: number, title, description, status, priority, assignee, labels, project, due date | Custom statuses per org, estimates, cycles |
| Sub-issues, nested, never in a loop | Relations (blocks, duplicates), recurring issues |
| Projects: name, summary, description, status, priority, lead, start and target dates | Project members, milestones, health, timeline, initiatives |
| Comments on issues | An activity timeline (who changed what), subscribers, an inbox |
| Ideas linked to issues, both ways on screen | Links to refs, publications, leads |
| A list grouped by status, its groups folding; filters; My issues; Backlog | A board (the user wants the list only), saved views, sub-grouping |

## 3. The data

All of it the org's: any member reads and changes any of it, once in the org (`orgs::enter`; a
404 outside it), as ideas are. Every table carries `org_id` and the `UNIQUE (org_id, id)` that
composite foreign keys need, as `0017_ideas.sql` does.

### 3.1 Enums (`packages/core/src/issues/`)

Fixed, kebab-case, `text_enum!` with SQL `CHECK`s, in Linear's order:

| enum | values |
| --- | --- |
| `issues::Status` | `backlog`, `todo`, `in-progress`, `in-review`, `done`, `canceled` |
| `issues::Priority` | `none`, `urgent`, `high`, `medium`, `low` |
| `projects::Status` | `backlog`, `planned`, `in-progress`, `completed`, `canceled` |

- **Open** is `backlog`, `todo`, `in-progress`, `in-review`; **closed** is `done`, `canceled`.
  `issues::Status::is_closed` decides it once, for the lists, My issues and a project's progress.
- An issue's `completed_at` is set when it moves to closed and cleared when it moves back; its
  `started_at` is set the first time it reaches `in-progress`. The pure rule
  (`issues::stamps(before, after, now)`) is in core and tested there.
- Fixed statuses keep the backlog, the list's groups and the agent's words the same in every
  org. Custom ones, as the idea groups are, are a migration away when an org needs them (§8).

### 3.2 Tables (`api/migrations/0036_issues.sql`, then one per stage)

- `issue_labels`: the org's labels. `name` trimmed, 1 to 40, unique `COLLATE NOCASE`; no colour,
  as content tags have none (DESIGN.md names no tag colours: a `Pill` shows them all alike).
- `projects`: `name` (1 to 80, unique in the org), `summary` (0 to 255), `description`
  (markdown, 0 to 20,000), `status`, `priority`, `lead_id` (a member or null), `start_on` and
  `target_on` (`YYYY-MM-DD` or null, start not after target), `created_by`, timestamps.
- `issues`: `number` (the org's next, from 1), `title` (1 to 255), `description` (0 to
  20,000), `status`, `priority`, `assignee_id` (a member or null), `project_id` (or null),
  `parent_id` (or null), `due_on` (or null), `created_by`, `started_at`, `completed_at`,
  timestamps. `UNIQUE (org_id, number)`.
- `issue_label_links`: an issue's labels, each once, cascading from both sides.
- `issue_comments` (stage 4): `issue_id`, `created_by`, `body` (1 to 10,000), timestamps.
- `issue_ideas` (stage 6): an issue's ideas, each once, cascading from both sides.

How each link goes when its other end does:

| removed | what follows |
| --- | --- |
| a project | its issues stay, with no project (`ON DELETE SET NULL`) |
| a parent issue | its sub-issues stay, as top-level issues (`SET NULL`) |
| an issue | its labels, comments and idea links go with it (`CASCADE`) |
| an idea | its links go; the issues stay |
| a label | its links go |
| a member leaving the org | their issues are unassigned and their projects lose their lead, in the same batch as the `DELETE` (`orgs.rs`, `remove`) |

A nullable single-column foreign key (`project_id REFERENCES projects (id) ON DELETE SET NULL`)
is used where the row stays, as `publication_sources.idea_id` is: a composite key would null
`org_id` too. The route checks the project is the org's before it is set.

### 3.3 Rules (pure, in core, tested natively)

- **Numbers:** each org's counter (`issue_numbers.last`) goes up by one in the batch that adds
  the issue, which reads it, so two issues made at once never share one; `MAX(number) + 1` would
  give a removed last issue's number again. Shown as `#42`.
- **Sub-issues:** the parent must be the org's, not the issue itself, and not one of its own
  sub-issues: setting `#7`'s parent to `#9` when `#9` sits under `#8` under `#7` is refused
  ("#9 is under #7 already"). The chain is read up from the new parent (a recursive CTE) and the
  pure `issues::loops(issue, ancestors)` decides; depth is at most 5.
- **Ordering:** a list is ordered by status (in §3.1's order), then priority (`urgent` first,
  `none` last), then newest first; paged by cursor on that key and `id` (AGENTS.md).
- **Sizes**, as the ideas' are: titles 255, descriptions 20,000, comments 10,000, labels per issue 20.

## 4. The API

Routes under `/v1/orgs/<org>/…`, each in a module of `api/src/issues/` (one per resource, as
`api/src/content/` is), queries in `api/src/models/issues/`:

```text
GET    issues?status=&assignee=&project=&label=&priority=&parent=&search=&from=&limit=
POST   issues                 { "title", "description", "status", "priority", "assigneeId",
                                "projectId", "parentId", "labelIds", "dueOn", "ideaIds" } → 201
GET    issues/<id-or-number>  the issue, its sub-issues, labels, ideas
PUT    issues/<id>            any of POST's fields; what it leaves out stays
DELETE issues/<id>
GET    issues/<id>/comments?from=   POST  issues/<id>/comments   { "body" }
PUT    issue-comments/<id>    { "body" }  (its writer only)   DELETE issue-comments/<id> (its writer or an admin)
GET    projects?status=        POST projects   GET|PUT|DELETE projects/<id>   (with issue counts by status)
GET    issue-labels            POST issue-labels   PUT|DELETE issue-labels/<id>
```

- `assignee=me`, `assignee=none`; `status=open` and `status=closed` stand for their sets; `parent=none`
  keeps to top-level issues. The backlog is `status=backlog`; My issues is `assignee=me&status=open`.
- `GET ideas` answers each idea's linked issues (id, number, title, status, assignee), so the
  board shows them without a call per card.
- `changes::topics_of` gains `issues`, `projects` and `issue-labels` (topics `Issues`, `Projects`,
  `IssueLabels`); comments are `Issues`. The window reloads only what shows them.
- Tests: `tests/migrations.rs` for each `CHECK` and cascade; HTTP tests for each route, the loop
  refusal, numbering, and a member leaving.

## 5. The desktop

`remote/issues.rs`, `remote/projects.rs` (one `impl Remote` per domain), actions on `AppState`
(`state/issues.rs`), commands (`commands/issues.rs`), MCP tools (`mcp/issues.rs`), as every domain.

### 5.1 The Work screen

A sidebar screen, **Work** (`ListChecks`), between Content and Runs, made of pages:

```text
▢ Work
│ ◎ My issues     4      assigned to me, open
│ ☰ Issues               every open issue but the backlog: todo, in progress, in review
│ ◌ Backlog       12     status backlog
│ ▦ Projects
```

- **An issues page** is a list grouped by status (Linear's), each row `#42 ◔ !! Title (Bug) 📁 Launch  ·
  Oct 30  (OG)`; only a list, never a board. Each group's header folds it (remembered per
  list). Filters in the bar: assignee, project, label, priority, search.
  "+ New issue" is the page's primary `Button`.
- **An issue** opens on its own page in the list's place, Linear's (`Work › My issues › #42`,
  Esc going back): its parent, title and description (the `MarkdownEditor`, autosaved), its
  sub-issues ("+"), and its activity (made, started, closed, between its comments; a box to
  write one); beside them a sidebar of cards (`sidebar.tsx`): Properties (status, priority,
  assignee, labels, due date, project, parent, ideas: each named beside its value, which opens
  its picker), then its ideas.
- **New issue** is a dialog: title, description, the same pickers and "Create issue", closing once
  made (no "Create more"). Opened from a project, a parent issue or an idea, it starts linked to it.
- **Projects** is Linear's table (name and summary, priority, lead, target date, issues,
  progress); a project opens on a page of its own with Overview (name, summary, description) and
  Issues (an issues page) tabs, beside the same sidebar: Properties (status, priority, lead,
  dates, progress) and Activity (who made it).

### 5.2 Ideas, linked

- An idea card shows its issues' status icons and assignees' avatars (`(◔ OG)`), from `GET ideas`.
- An idea opens on its own page, as an issue does (`content/page.tsx`): its text, its activity, and
  a sidebar of Properties (status, tags, writer, edited) and **Issues**: each linked issue (number,
  title, status, assignee, opening its page), "+" (one made from the idea, linked to it) and
  "Link an issue" (a search picker).
- The issue's page lists its ideas in its sidebar, each opening the idea's page in Content.

### 5.3 The agent

| part | tools |
| --- | --- |
| issues | `list_issues` (every filter of the route), `get_issue` (by id or `#42`), `add_issue`, `update_issue`, `edit_issue` (its description, by pieces: core's `edits`, a diff in the panel), `remove_issue` |
| comments | `list_issue_comments`, `comment_on_issue` (as the member), `update_issue_comment`, `remove_issue_comment` |
| projects | `list_projects`, `get_project`, `add_project`, `update_project`, `edit_project` (its description, by pieces), `remove_project` |
| labels, ideas | `list_issue_labels`, `add_issue_label`, `rename_issue_label`, `remove_issue_label`; an issue's `ideaIds` in `add_issue` / `update_issue` |

- Its prompt (`assistant.rs`) gains a Work section: resolve "Omar" through `list_org_members`, "my"
  as the member, "#42" by number; never delete unless asked in the chat (as for publications).
- Each tool's answer holds the issue's number and title, so the panel can show an issue card
  ("Open in Work") as it does publications'.

## 6. Comments: apart from ideas', on purpose

**Recommendation: a table per subject (`issue_comments` now, `idea_comments` in the other
work), sharing their rules and their UI, not their table.**

- **Integrity.** A unified `comments (subject_kind, subject_id, …)` can't have a foreign key to
  two tables: deleting an issue would leave its comments behind unless every delete remembers to
  clear them. A table per subject cascades with its parent, as every link here does (§3.2).
- **They will differ.** Issue comments sit in an issue's work log (later its activity timeline,
  §8) and stay with the issue; idea comments are feedback on a draft (likely resolved, or
  anchored to a passage). One table would carry each one's columns as nulls for the other.
- **What they share, shared once** (done with ideas' comments, `0042_idea_comments.sql`): the
  rules of a body (1 to 10,000 characters of markdown) and of a reply in `xsocial_core::comments`;
  the thread's UI in the window's `components/comments/` (`Thread`, given what it is on and its
  `Talk`, the calls reading and writing its comments); the same routes, tools and rights each.
- **One list later** (e.g. "comments mentioning me") is a `UNION ALL` view over the tables (a
  `_view`), not a reason to merge them.
- **Threads, Linear's** (`0041_comment_replies.sql`): a comment replies to one opening a thread on
  the same issue (`replyTo`), one level deep (core's `reply_problem`); a page holds threads, each
  with its replies; removing an opener removes its replies. Each thread is a card, a reply box at
  its foot.

## 7. Stages

Each stage builds, passes its checks and is reviewed on its own; one too large splits into a, the
API (with core), and b, the desktop.

1. **This plan.**
2. **Issues.** 2a: core's enums and rules, `0036_issues.sql` (`issue_labels`, `issues`,
   `issue_label_links`, without projects), the routes and their tests, the topics. 2b: remote,
   actions, commands, tools. 2c: the Work screen with My issues, Issues and Backlog as lists;
   the issue's peek; new issue; labels.
3. **Sub-issues.** The loop rule, the parent picker, sub-issues in the peek, `parent=` filter.
4. **Comments.** `issue_comments`, its routes and tools, the peek's thread.
5. **Projects.** `projects`, `issues.project_id`, the routes and tools, the Projects page and a
   project's page, the project picker and filter, a member leaving clearing leads.
6. **Ideas, linked.** `issue_ideas`, the links in both peeks, cards' badges, "+ Create issue"
   from an idea, an issue's `ideaIds`.
7. **The agent at work.** The prompt's section, the panel's issue card, the screen's asks
   ("Break this into sub-issues"). (A board view was built here, then removed: list only.)

## 8. Open questions

1. **Numbers' prefix:** `#42` for now; a prefix per org (`ACM-42`, Linear's team key) is an org
   setting away, if issues get cited outside the app.
2. **Custom statuses:** fixed (§3.1) until an org asks; then an `issue_states` table, as the
   idea groups are, each mapped onto one of the six for "open" and "closed".
3. **Who may delete:** any member, as for ideas; or the issue's creator and admins?
4. **Assigning someone else:** any member may, as in Linear; notifying them (an inbox, an email)
   is not planned yet.
5. **One idea, many issues:** allowed (an idea may need a draft and a picture); and one issue
   may carry several ideas (a series). Should an idea's group move when its issue is done?
   Not automatically, for now.
