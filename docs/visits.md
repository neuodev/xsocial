# Visits: a healthy pace of LinkedIn pages

LinkedIn has started warning our users that they are "viewing a lot of profile data". They break
no rule: working with Claude, they simply view more profiles in a day than LinkedIn believes a
person does. This plan counts what a member's LinkedIn account views, from **two sources kept
apart**: the pages **Xsocial opens** for them, and their **own browsing** on LinkedIn. It weighs
both, together, against **healthy limits the org sets per LinkedIn plan**, over the last day,
week and month, and keeps the count in sight at the top of the side panel, in Linear's style, so
no one crosses a limit without seeing it coming, and everyone sees how much of it is Xsocial's.

## 1. Terms

| Term | What it is |
| --- | --- |
| **visit** | One LinkedIn page the member's account viewed, once, whoever made it open. |
| **source** | Who made it open: **`xsocial`** (the side panel, the window or an agent's link opened it) or **`own`** (the member, typing or clicking on LinkedIn). |
| **origin** | For an `xsocial` visit, where it was opened from: `panel`, `window` or `agent`. |
| **open** | Xsocial opening a LinkedIn address, recorded where it is opened. |
| **load** | A LinkedIn page the extension saw load in Chrome, recorded by the service worker. |
| **kind** | What the page is: `profile` (`/in/…`, its sub-pages too), `post`, `company`, `search` (people search), `feed`, `messaging` or `other`. |
| **period** | `day`, `week` or `month`: the last 24 hours, 7 days or 30 days, rolling. |
| **plan** | The member's LinkedIn subscription: `free`, `premium` or `sales-navigator`. |
| **limit** | The most **profile views** a member may make in a period before Xsocial warns them: per plan and period, set per org. |
| **level** | Where a count stands against its limit: `calm` (under 80%), `near` (80% or more) or `over` (100% or more). |

Why rolling periods: what LinkedIn reacts to is a burst, and a calendar month lets 900 views on
the 30th be followed by 900 more on the 1st. Why a limit only warns, never blocks nor caps: the
member may have a good reason to open the page, and LinkedIn, not Xsocial, is the one to refuse.

## 2. Making both sources make sense

**What the limit weighs.** LinkedIn sees one account, not two sources: its warning counts every
profile the account views, Xsocial's and the member's alike. So the limit weighs **both
together**, and the screens always show the split ("134 profiles today: 90 Xsocial, 44 yours").
It counts **profiles only**: the warning is about profile data, and LinkedIn's documented limit is
on profile views and searches. The feed, messages and notifications are part of normal use, so
counting them would make the number meaningless; every kind is still recorded and shown in the
breakdown, and searches are shown beside profiles (§9).

**One view, counted once.** When Xsocial opens a LinkedIn page in Chrome, two records of that one
view arrive, and added up they would make two:

1. **Xsocial says it opened the page** (an **open**), recorded where it was opened: the panel
   (`extension/src/panel/host.ts`, `openBesidePanel`: review cards, a company's leads, viewers,
   notifications, "To connect"), an agent's link (`extension/src/panel/agent/source.ts`; the
   window's `open_link`), and the window (`open_linkedin`: leads, profiles, activities, companies,
   refs).
2. **The extension says the page loaded** (a **load**): it sees every LinkedIn page load in Chrome,
   whoever opened it (`chrome.tabs.onUpdated`, beside `src/visit.ts`), LinkedIn's in-page moves
   included; the same address reloaded in the same tab within 30 seconds (`RELOAD_MS`) is one load.

So when a load comes in, the API asks one question: **did Xsocial open this same page, for this
same member, in the last 2 minutes (`PAIRING_MS`), with no load counted for it yet?**

- **Yes**: it is the page Xsocial opened, now loaded. Nothing new is counted: the open, already
  Xsocial's visit, just notes when it loaded (`loaded_at`).
- **No**: no one in Xsocial opened it, so the member did. It is counted as their own (`own`).
- "No load counted for it yet" keeps a page opened twice as two views: each load matches its own
  open, never one open twice.
- An open no load ever matches (Xsocial opened it in Safari, or in a Chrome without the extension)
  still counts, as Xsocial's: the page was opened all the same.

For example: the window opens Sara's profile at 10:00:00, and Chrome loads it at 10:00:02 → the
load matches the open: one view, Xsocial's. At 10:00:40 the member clicks from Sara's profile to
Mo's → no open of Mo's page is waiting: one view, their own. At 10:05 they open Sara's profile
again themselves → the 10:00:00 open already has its load: one view, their own.

**Whose account.** Own browsing is counted only while Chrome is signed in to the member's own
LinkedIn account. The extension reads the signed-in profile from LinkedIn's navigation (the "Me"
menu's link to `/in/<vanity>/`) and sends it with each load; the API keeps the load only when it
is the member's `member_settings.linkedin_url` (new here, used by docs/warm.md too): their Publora
identity's `profile_url` at first, else asked once by the panel ("Is this you? Sara Ali"). Loads
of another account are dropped, and the member's own profile is never a visit.

**Privacy.** Own browsing is the member's: a toggle in Settings → LinkedIn health, "Count my own
LinkedIn browsing" (`count_browsing`, on by default), stops it being recorded. Addresses are kept
only for `profile`, `post` and `company` pages (the lead a profile is, when it is one); the rest
keep their kind alone, so a search's words or a conversation's address never leave Chrome. The
member sees their visits; an admin sees each member's counts, never their pages; Claude sees
counts. Apify's look-ups (runs, `research_profile`) never use a member's session: never visits.

## 3. Recommended limits

LinkedIn publishes no daily figure: its only documented one is the monthly commercial use limit
on searches and profile views, undisclosed, and its help notes the warning may not show at all
when views come too quickly. What it tolerates grows with the plan; tools viewing profiles for
their users publish rough figures (Snov.io's: about 150 profiles a day free, 500 Premium, 1,000
Sales Navigator). Our users have already been warned, so each plan starts at 40% of its figure
(`START_SHARE`), raised by the org as no warning comes back, e.g. by 20% every 2 weeks:

| Plan | Reference a day | Start: day | week | month |
| --- | --- | --- | --- | --- |
| `free` | about 150 | 60 | 300 | 1,000 |
| `premium` | about 500 | 200 | 1,000 | 3,400 |
| `sales-navigator` | about 1,000 | 400 | 2,000 | 6,800 |

The week is 5 working days of the day's limit, the month about 3.4 such weeks: 200 × 5 = 1,000,
1,000 × 3.4 = 3,400. A limit is any whole number from 1, or none (`null`) to stop warning in that
period: **no ceiling**, past the reference too. The defaults are core's (`DEFAULT_VISIT_LIMITS`,
by plan), shown beside the fields. A member with no plan picked is weighed against `free`'s, the
safest, and the panel asks once ("Which LinkedIn plan are you on?").

## 4. Data (API)

- **`visits`**: `id`, `org_id`, `member_id`, `source`, `origin` (null for `own`), `kind`, `url`
  (canonical, for `profile`, `post` and `company`; null otherwise), `lead_id` (null unless a
  lead's profile), `visited_at` (the open's time, or the load's for `own`), `loaded_at` (null for
  an open no load paired with), `created_at`. STRICT, no `CHECK` (AGENTS.md). Indexes on
  `(org_id, member_id, visited_at)` for the counts, and `(org_id, member_id, url, visited_at)` for
  pairing.
- **`visit_limits`**: `org_id`, `plan`, `day`, `week`, `month` (null for none), `updated_at`; one
  row per org and plan, a plan with no row taking core's defaults.
- **`member_settings`** gains `linkedin_plan` (null until picked), `linkedin_url` and
  `count_browsing`.
- **Core** (`packages/core/src/visits.rs`), pure and unit-tested in real values: the `text_enum!`s
  `VisitSource`, `VisitOrigin`, `VisitKind`, `LinkedinPlan`; `visit_kind(url)`
  (`https://www.linkedin.com/in/sara-ali/recent-activity/` → `profile`); `kept_url(kind, url)`;
  `pairs(open, load)` (same address, 0 to 120 s before → true); `level(count, limit)` (160 of 200
  → 80% → `near`); `limits_for(plan, &rows)`; the constants above.
- Kept 90 days (`VISIT_DAYS_KEPT`), deleted by the Org object's alarm (`src/object.rs`).

## 5. Routes and tools

| Route | Who | What |
| --- | --- | --- |
| `POST /v1/orgs/<org>/visits/opens` | the member | `{ opens: [{ url, origin, openedAt }] }`, many at once |
| `POST /v1/orgs/<org>/visits/loads` | the member | `{ account, loads: [{ url, loadedAt }] }`: pairs each, records the rest as `own` (unless `count_browsing` is off or `account` is not theirs) |
| `GET /v1/orgs/<org>/me/visits` | the member | `{ plan, profiles, limits, levels, byKind, days }`: each period's profiles as `{ xsocial, own }`, and 30 days in their zone |
| `GET /v1/orgs/<org>/members/<id>/visits` | an admin | the same counts for another member |
| `GET /v1/orgs/<org>/visit-limits` | a member | each plan's `{ day, week, month }`, defaults filled in |
| `PUT /v1/orgs/<org>/visit-limits/<plan>` | an admin | sets one plan's three limits |
| `PUT /v1/orgs/<org>/me/settings` | the member | `MemberChange` gains `linkedinPlan`, `linkedinUrl`, `countBrowsing` |

Each write says "changed" (topic `visits`), so every surface showing the count re-reads it. The
desktop wraps each route once, on `AppState`, over `remote/visits.rs`, with window commands and
MCP tools alike (AGENTS.md: every action once):

- **`record_opens`** and **`record_loads`**: the extension's.
- **`count_visits`**: a member's plan, counts split by source, limits and levels; `get_status`
  carries the same block (`visits`), so Claude sees it before suggesting twenty more profiles.
- **`set_visit_limits`**: an admin's, one plan at a time; its description gives §3's table and
  says to raise limits only when the user asks. **`set_linkedin_plan`**: the member's own.
  Counting one's browsing is turned on or off in the window only: Claude never changes it.

`open_linkedin` and `open_link` record their open as the page opens, on their own task: the page
never waits, and a failure is logged, never shown. The extension sends loads in batches (every 10
seconds or 20 loads), queued in `chrome.storage.session` so a sleeping service worker loses none,
and keeps at most 500 while the app is unreachable, the oldest dropped first.

## 6. Screens (DESIGN.md)

### The side panel: always in sight

A strip under the panel's header (`extension/src/panel/app.tsx`, the only part on every view), 28px
high, `@xsocial/ui`'s new `Meter`: the status ring of DESIGN.md §12 (14px), its arc in two parts,
Xsocial's in the accent and the member's own in tertiary, then the day's profiles against the
limit, and the week's and month's, quieter:

```
◔ 134 / 200 profiles today  ·  90 Xsocial · 44 yours        612 / 1,000 week · 2,140 / 3,400 month
```

- Its level is a `cva` variant: `calm` in tertiary text, `near` in the warning colour (`lch(80 90
  85)`), `over` in danger (`lch(58 73 29)`), the worst of the three periods deciding the ring.
- Hovering shows the breakdown by kind and source ("Xsocial: 62 profiles, 30 posts · You: 44
  profiles, 12 searches, 80 other") and, when `near` or `over`, "LinkedIn may warn you: view fewer
  profiles until tomorrow". With browsing not counted, it says so ("Your own browsing isn't
  counted"), so the number is never mistaken for the whole.
- An open from the panel adds itself at once (optimistic, `hooks/optimistic/`'s rule); the strip
  re-reads on `host.onChanged`; a skeleton in its shape shows until the first answer.
- `over` the day's limit, the panel's own open actions ask once an hour, in a small confirm
  ("Your account viewed 201 profiles today, over your org's 200 for Premium. Open anyway?").

### The window

- **Settings → LinkedIn health** (a new page, after Collection), for everyone: the plan (a
  `Select`), "Count my own LinkedIn browsing", the three counts with their rings, and a 30-day
  stacked bar chart (Recharts, DESIGN.md §10), Xsocial's and their own, the limit as a line. For
  an admin, below: a row per plan with its three limits (number inputs, saved optimistically)
  beside its reference and start, and each member's plan and counts, split by source.
- The sidebar's footer shows the same `Meter`, compact, so the window warns as the panel does.

## 7. Stages

Each one builds and passes on its own; one PR each, merged by rebase.

1. **Core and API**: `visits.rs` in core with its tests; the migration; `models/visits.rs`,
   `src/visits.rs`, the routes, pairing; the alarm's sweep; API tests (`tests/visits.rs`: opens
   and loads pairing once, a load 3 minutes late counted as own, an unpaired open counted, another
   account's loads dropped, browsing off, each plan's limits, an admin seeing counts but no URLs).
2. **Desktop**: `remote/visits.rs`, the `AppState` actions, commands and MCP tools, `get_status`'s
   block; `open_linkedin` and `open_link` recording; Settings → LinkedIn health; the sidebar meter.
3. **Extension**: the signed-in account; opens from `openBesidePanel` and the agent's links; loads
   from the service worker, batched and queued; the strip, its confirm, the plan and "Is this
   you?" questions; `Meter` in `@xsocial/ui`; bump the extension's version (and the app's).
4. **By hand**: open 10 profiles from the panel and 5 from the window and see 15 Xsocial's; click
   on to 3 more profiles and see 3 yours; reload one and see nothing added; set your plan's day
   limit to 15 and see `near` at 12 and `over` at 15 in the strip, the sidebar and `get_status`;
   sign Chrome in to another LinkedIn account and see nothing counted; turn browsing off and see
   only Xsocial's.

## 8. Later

- **A ramp**: limits rising on their own (+20% every 2 weeks) instead of an admin raising them.
- **Record a warning**: "LinkedIn warned me", resetting the member's plan to its start and
  keeping the day, so the history shows which volume drew it.
- **Detect the plan** from LinkedIn's navigation instead of asking.

## 9. Open questions

1. **Searches**: LinkedIn's commercial use limit covers people searches too. They are counted and
   shown; should they get limits of their own?
2. **Other browsers**: own browsing is seen only in Chrome with the extension. Worth saying in the
   strip when Xsocial's opens go unpaired for a day (a sign the member browses elsewhere)?
