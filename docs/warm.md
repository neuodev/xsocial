# Warm leads: from the first comment to the first message

Today Xsocial has a member engage with a lead forever: collect their posts, propose a comment,
again and again, with no point at which it says "enough, connect now", nor "enough, let them go".
This plan gives each lead a **stage** on one cycle, from new to converted, decided by what the
member did and what the lead did back; says when a lead is **warm**, ready for an invitation to
connect, and when it has gone **cold**; reads the real connection from the lead's LinkedIn page,
which is more authentic than what we stored; and steers collection toward the leads still at the
start of the cycle. Writing and capturing direct messages come later (§10).

## 1. Terms

| Term | What it is |
| --- | --- |
| **stage** | Where a lead stands in the cycle (§2), one per lead, for its owner. Not a **tier**. |
| **tier** | How often the lead posts (`fresh`, `active`, `quiet`, `dormant`; core's `priority.rs`): unchanged, and apart from the stage. A `dormant`-tier lead can be `warm`. |
| **signal** | Something the lead did toward the owner: a **reply** or a **reaction** to the owner's comment (`responses`, the lead's own, matched by `by_url` as the analytics does), or a **view** of the owner's profile (`profile_views`). |
| **effort** | What the owner did on the lead's activities: their comments (and reactions) in `engagements`. |
| **connection** | How the lead stands to one member's LinkedIn account, as a page last showed it: `connected` (1st degree), `invited` (an invitation pending) or `not-connected`. |
| **mark** | What only the member can say: `messaged` (they sent the first message) or `converted` (the lead became a customer). |

## 2. The stages

```
new ──► warming ──► warm ──► invited ──► connected ──► messaged ──► converted
            │         │         │
            └────►  cold  ◄─────┘          archived = abandoned, at any stage
```

| Stage | It is | Xsocial recommends |
| --- | --- | --- |
| `new` | the owner never engaged with the lead | engage with their next post |
| `warming` | the owner engaged; the lead is not warm yet | keep engaging |
| `warm` | the rule of §3 holds | **connect now**, if their page says not connected |
| `invited` | the owner's invitation is pending | keep engaging lightly; withdraw after 30 days |
| `connected` | the page says 1st degree with the owner | **send the first message** |
| `messaged` | marked so by the member | follow up in LinkedIn's messages |
| `converted` | marked so by the member | keep engaging now and then: a customer |
| `cold` | effort spent with no signal, or an invitation unanswered (§3) | keep engaging, last of all; it warms again on its own if they answer |
| `abandoned` | the lead is archived (`archived_at`, as today) | nothing; unarchive to start again |

Precedence, first match wins: archived → `abandoned`; marked converted → `converted`; the
owner's connection `connected` → `messaged` if marked so, else `connected`; `invited` →
`invited`, or `cold` past 30 days; else the signals decide `warm`, `warming`, `cold` or `new`.
"Abandoned" is the archive the app already has, so no second way to drop a lead exists.

## 3. What "warm" means

**Signals matter more than effort.** In the Xhire org's production data (1,648 leads, 288
engaged, 39 who answered), more comments barely raise the chance of an answer: 24% of the leads
commented on once answered, 15% at twice, 27% at three times. When a lead answers, they do it fast
(1.7 to 5 days after the first engagement), and a second answer almost always includes a reply
(15 of 17 leads with two). So a count of comments alone ("5 comments and they are warm") would
mostly call warm the people ignoring us; a reply, and coming back, is what says they know us.

Within the last **30 days** (`stage_lead_warm_window_days`: most leads post once or twice a
month, so a week holds too few chances), a lead is **`warm`** when either:

1. **they replied and came back**: at least 1 reply and 2 signals in all
   (`stage_lead_warm_signals`), e.g. a reply and a reaction, or a reply and a profile view; or
2. **they noticed sustained effort**: at least 1 signal and 3 comments by the owner
   (`stage_lead_warm_comments`), e.g. 3 comments and one reaction back.

A lead is **`cold`** when the owner commented 5 times or more since its last signal
(`stage_lead_cold_comments`) and 45 days passed since that signal, or since the first of those
comments when none ever came (`stage_lead_cold_silence_days`); or when an invitation stayed
pending 30 days (`stage_lead_invite_days`). A new signal moves a cold lead back to `warming` or
`warm`, with no one acting.

Warm lasts while its signals are inside the window: one with no new signal for 30 days and no
invitation sent drops back to `warming`, so "connect now" never points at an old warmth.

Against today's data, all time (no window), the rule makes 25 leads warm (20 by rule 1, 5 by
rule 2), 255 warming, 3 cold and 1,345 new: about 1 in 11 engaged leads, which is the shortlist a
member can act on. With the window, none is warm today, because no engagement was recorded after
2026-10-27, while the in-app browser was in use; the count fills again as the extension records.

**Every number above is an org setting**, so each org tunes its own cycle: an admin sets them in
Settings → Org → Stages, and the defaults are the ones above (core's `StageRule::DEFAULT`):

| Stage setting (`org_settings` column) | Default | Means |
| --- | --- | --- |
| `stage_lead_warm_window_days` | 30 | how far back signals and comments count |
| `stage_lead_warm_signals` | 2 | signals, with at least one reply, that make a lead warm (rule 1) |
| `stage_lead_warm_comments` | 3 | the owner's comments that, with one signal, make it warm (rule 2) |
| `stage_lead_cold_comments` | 5 | comments with no signal after which a lead can go cold |
| `stage_lead_cold_silence_days` | 45 | days with no signal, after those comments, before it is cold |
| `stage_lead_invite_days` | 30 | days an invitation may stay pending before the lead is cold |

The rule is one pure function in core (`packages/core/src/stages/`), `decide_stage(&Relationship,
&StageRule, now) -> Staged { stage, reason }`, unit-tested with each case above in real values;
`check_stage_rule` keeps each number sensible (1 to 365 days, 1 to 20 signals or comments). The
rule goes in JSON nested by shared word (`{ warm: { windowDays, signals, comments }, cold: {
comments, silenceDays }, inviteDays }`), its columns flat as above. `reason` names the part of the
rule that decided, with its counts and times (the window's counted for the lead and the owner,
the owner's reactions included, though only comments move the stage), and `describe_reason(now)`
says it in one line: `{ rule: "replied-and-returned", lead: { replies: 1, reactions: 1, views: 0
}, owner: { comments: 2, reactions: 3 }, since }` → "Replied once and reacted once after 2
comments and 3 reactions in 30 days"; `{ rule: "invitation-pending", since }` → "Invited 12 days
ago". Changing a setting recomputes every lead's stage at once (§6), and the screen previews it
before saving (§8).

## 4. Whose stage, whose connection

A lead's stage is its **owner's** (`leads.owner_id`): their effort, the lead's signals toward
them, their connection. Every member's connection is still kept and shown ("Connected to Galal"),
so an owner sees a colleague is already a 1st-degree contact before inviting.

The connection is read for **the LinkedIn account Chrome is signed in to**, which is always the
member's own: their Publora identity (docs/visits.md, §2, "Whose account"). So every reading is
recorded as the session member's, and no account is checked.

## 5. Reading the connection from the page (extension)

The page is the truth: when the profile says `not-connected` and we stored `connected`, the page
wins, and the stage follows. `extension/src/header.ts` already reads the profile's top card; it
learns to read, in the same `main section`:

- the **degree** beside the name (`· 1st`, `· 2nd`, `· 3rd+`): 1st → `connected`;
- the **actions**: `Pending` (withdraw an invitation) → `invited`; `Connect`, shown or in `More`,
  or a 2nd/3rd degree with neither → `not-connected`;
- nothing it can tell (a page still loading, a layout it does not know) → **no reading**: an
  unknown never overwrites a known one. The member's own profile is skipped.

LinkedIn's labels change with its language (our users read it in English and Arabic), so the
parser prefers structure (the degree badge, the actions' links and `aria-*` roles) to words, and
is tested in vitest on saved pages (`extension/src/fixtures/header/`: 1st, 2nd with Connect or
Follow first, pending, 3rd+, one's own; English and Arabic; `connection.ts`). A profile's tab is
read once quiet after it loads and after each request it makes (`connected.ts`), so clicking
Connect is read as `invited` within seconds; the invitation's request (`network.ts`) can confirm
it later (§10).

Each reading that differs from the last one told goes to the app through a new MCP tool,
`record_connections` (`[{ leadUrl, state, source, seenAt }]`, many at once), which counts only the
profiles that are leads; a reading equal to the stored one only moves its `seen_at`. Opening a profile to check it is a visit (docs/visits.md), so the
panel never opens one by itself to read it.

## 6. Data (API)

Migration 0072 (after the chat's 0069 to 0071):

- **`connections`**: `org_id`, `lead_id`, `member_id`, `state`, `source` (`page`, `manual`,
  `claude`), `since` (when it came to this state), `seen_at` (the newest reading), `updated_at`;
  one row per lead and member, the newest reading winning, going with the lead or the membership.
- **`marks`**: `org_id`, `lead_id`, `mark` (`messaged`, `converted`), `member_id` (who said so),
  `created_at`; one row per lead and mark, removed to take it back.
- **`stages`**: `org_id`, `lead_id` (one row per lead), `stage`, `reason` (JSON), `since` (when it
  entered this stage), `computed_at`. And **`stage_changes`**: `id`, `org_id`, `lead_id`,
  `from_stage` (null for the first), `to_stage`, `changed_at`, the history the funnel reads (§8).
- **`org_settings`** gains the six stage settings of §3 (`stage_lead_…`), each a column with its
  default (the table has no `CHECK`s left since 0064, so they are added in place).
- `Stage`, `ConnectionState` and `Mark` are `text_enum!`s in core. Every table STRICT, no `CHECK`;
  `leads` itself is not touched (its `CHECK`s stay until a change needs it rebuilt).

**When a stage is computed**: the stage is stored, so lists filter and sort by it in SQL, and its
changes are kept. The API recomputes (`refresh_stages`, src/stages/refresh.rs: two queries for
any number of leads' relationships, core's `decide_stage`, two statements per 200 leads):

- the leads written, at once, after a connection or a mark, and every lead after new stage
  settings (1,648 leads read in two queries and saved in 9 batches);
- the org's **stale** leads (never decided, or decided before the lead changed or before a newer
  engagement, response, profile view or connection: `find_stale_lead_ids`), after the answer of
  any write telling `leads`, `activities`, `engagements` or `schedules` (lib.rs, `wait_until`);
- on the cron every 10 minutes (lib.rs, `scheduled`), each org's stale leads, which catches the
  publisher's engagements, and every lead once its oldest stage is a day old, which catches what
  time alone moves (a window running out, an invitation turning 30 days old) and a deleted
  engagement, and fills every lead's first stage after the release.

Each change that moves a stage writes a `stage_changes` row and says "changed" (`leads`).

## 7. Collection: the start of the cycle first

Every lead but the abandoned ones (archived, already left out) is still checked: a connected lead
may not have answered the first message, a converted one is kept warm, and a cold one may accept
the invitation or answer one day. But the budget (Xhire's: $1 a run for 1,627 leads) never
reaches everyone, so it goes first where an engagement moves a lead most: before the connection.
One pure rule joins core's `stages/collection.rs`, read by the desktop's `priority::order`
(`desktop/src-tauri/src/priority.rs`), with `stage` added to `LeadToCheck`
(`api/src/models/runs.rs`) and `Candidate`:

- **Band** (`assign_collection_band`), ahead of today's keys: `fresh` tier first as now (a new lead's
  first look), then the pre-connection stages (`warm`, `warming`, `new`, `invited`) together, then
  `connected` and `messaged`, then `converted`, then `cold`; inside a band, today's order (tier,
  last checked, importance, tags) is unchanged. `get_coverage` gains `stages`: each stage's leads
  and how many the runs checked (`/analytics/coverage`).

The proposals writer is unchanged, except its question's "The lead" says where they stand, from
the activity's `leadStage` (`brief.rs`, `write_stage_guidance`), so a comment to a `warm` lead can
be more personal, and one to an `invited` lead never pitches the invitation.

## 8. Screens (DESIGN.md)

- **The side panel, a lead's page** (`Standing`, extension/src/panel/views/standing.tsx): the
  stage as a `Pill`, its reason on one line, and the one recommendation of §2 ("Warm: replied
  twice this month. Connect with them"); the connection per member; "I sent the first message" and "Converted" as
  `IconButton`s, optimistic. Xsocial never clicks Connect or sends a message: the member does.
- **The panel's header** gains a "To connect" chip beside "To review", its count the member's warm
  leads not connected, opening their list; each row opens the profile (a visit).
- **The review card** shows the lead's stage pill; a warm lead's card adds "Connect" as a link to
  their profile.
- **The window**: Leads gains a Stage column and filter (`warm` first in its menu); the lead's
  profile shows the stage, its reason, the connections and the history; Analytics gains the
  stages' `Flow` (its Sankey, AGENTS.md → Design): each of the member's leads from its stage when
  the period began (from `stage_changes`) to its stage now, as a Sankey can't loop back
  (`/analytics/engagement`'s `stageMoves`, in `get_analytics` too).
- **Settings → Org → Stages**, beside who new leads go to: the six numbers of §3 as fields, each
  with its default and one line on what it means, for everyone to read and an admin to change.
  Once typing pauses, a preview counts the leads each change moves ("◑ Warm 25 → 41"), so an
  admin sees what it does before saving; saving is optimistic and recomputes every lead.

## 9. Routes, tools and stages of the work

- Routes: `POST …/leads/connections` (the member's readings of many leads, by profile),
  `PUT/DELETE …/leads/<id>/marks/<mark>`, `GET …/leads/<id>/stage` (the stage, reason, its line,
  `since`, connections, marks and history), `GET …/leads?stages=warm,warming` (the list's
  filter), the lists' leads carrying `stage`; `POST …/stages/refresh` (an admin's, a recompute);
  `PUT …/settings` (`OrgChange` gains `stageRule`, an admin's) and `POST …/stages/preview` (a
  rule's counts by stage, changing nothing).
- MCP tools, beside their window commands: `list_leads` and `count_leads` take `stages`;
  `get_lead_profile` carries the stage, reason, connections and history; `record_connections`
  (the extension's, and Claude's when the user says "I connected with Sara"); `set_lead_mark` and
  `clear_lead_mark`; `get_stage_rule`, `preview_stage_rule` and `set_stage_rule` (an admin's,
  only when the user asks). Every tool's description says Claude recommends and never connects or
  sends.

Each stage builds and passes alone; one PR each, merged by rebase.

1. **Core**: `stages/` (enums, the rule and its settings, the band) with its unit tests in
   real values, each setting's edges included.
2. **API**: the migration, models, routes, the settings, preview and recompute, the refresh on
   each write and the daily sweep; tests (`tests/stages.rs`: each precedence case, the window's
   edges, the page overruling the store, a changed setting moving stages).
3. **Desktop**: remote, `AppState`, commands and tools; collection's band (tested in
   `priority.rs`); Leads, profile, Analytics and Settings → Org → Stages.
4. **Extension**: the parser and its fixtures, `record_connections`, the panel's
   stage, recommendation, marks and "To connect"; bump the extension's and app's versions.
5. **By hand**: a lead you reply-and-react with turns warm; open its profile to see Connect, click
   it and see `invited`; accept from another account and see `connected`; remove the connection on
   LinkedIn, reopen the profile and see it fall back.

## 10. Later, and open questions

- **Later**: capture LinkedIn messages (the extension, on the messaging pages) to set `messaged`
  and add a `replied` signal on its own; the agent writes the first message (a brief task); read
  the invitation's request (`network.ts`) and accepted invitations.
- **Open**: should another member's 1st-degree connection count for the owner's stage? (Today: no,
  shown only.) Is a profile view a signal as strong as a reaction, or should signals get weights
  (a setting each) once a month of data shows how warm leads accept invitations?
