# Content

Xsocial follows the user's leads and helps them engage on what the leads post. Content is the
other half: what the user posts themselves. It is a top-level **Content** tab where the org keeps
its ideas, the refs it learns from and its asset library, writes posts for one or more of its
social accounts, has Publora schedule and publish them, and sees how they did.

It is agent-first. Every action the screens offer is an `AppState` action with its MCP tool
(AGENTS.md, Desktop), so the Xsocial agent, Claude Desktop, or any agent connected over MCP can do
anything the user can: "turn this ref into three LinkedIn drafts", "queue the Tuesday one",
"what did best last month, and why?". The screens show the same data as it changes.

This document is the plan: the terms, what Publora does and what we keep, each part of the tab,
how the agent works in it, how it compares with Buffer, and the stages we build it in.

## 1. Terms

The app's terms keep their meanings. An **activity** is a lead's post or comment, a **proposal**
is what Claude proposed for one, an **engagement** is what the user did on one (a reaction, a
repost, a comment), and a **schedule** is an engagement the app will send. Content adds its own,
and none of them reuses those four:

| Term | What it is |
| --- | --- |
| **idea** | Something to write about later: a few words or a full outline, with tags, and any refs and assets that go with it. |
| **ref** | Something saved to learn from: a LinkedIn post (as today), a web page, a quote typed in, or a lead's activity. |
| **asset** | A file in the org's library to post with: an image, a video, a document (PDF). |
| **channel** | One social account connected to the org's Publora: a LinkedIn profile or page, an X account, a Threads account, and so on. |
| **publication** | What the user writes to publish: a text and its assets, for one or more channels. A draft until it is scheduled. |
| **variant** | A publication as it goes to one channel: the shared text and assets, or the channel's own when customised. |
| **posting slot** | A time in a channel's posting schedule ("Tuesdays at 09:00"). Queuing a publication gives it the next free one. |
| **metrics** | How a published variant did, as the platform counts it: impressions, reach, reactions, comments, reposts, clicks, saves. |
| **interactions** | A variant's reactions, comments and reposts added up. Its **interaction rate** is its interactions divided by its impressions. |

It is a **publication**, not a "post", because a post is already a lead's activity in the models,
the tools and the agent's prompt. The screens can still say "post" where nothing is ambiguous,
since UI words stay in the UI (`desktop/src`) and the models keep the domain's.

What others do on the user's publications are their **metrics**, never "engagements": an
engagement is always the user's own action on a lead's activity.

## 2. Who does what

**The API owns all of it** (docs/cloud.md, §1): the rows in D1, the files in R2, the rules, and
every call to Publora. The org's Publora key never leaves the API, as today.

**Publora schedules and publishes.** A scheduled publication is in Publora, with its time, and
Publora sends it. Nothing of ours holds a due publication or wakes up to send it, unlike
engagements, which our publisher paces itself (`api/src/publisher.rs`). Our rows mirror
Publora's, and are kept up to date from its webhooks and by polling (§3).

**The desktop does what only a machine can:**

- reads files from disk for the asset library, from the file picker or a path the user gave;
- fetches a web page to save as a ref, as it fetches knowledge links today;
- runs the agent (Claude Code), which reads the org's content through the MCP tools.

**Whose it is.** Content is the **org's**: any member sees and edits the ideas, refs, assets
and drafts, and each row records who made it (`created_by`). Channels are the org's too, since
they are connections in the org's one Publora account (docs/cloud.md, §2). A channel can have
an **owner**, the member whose personal account it is. Who may schedule on which channel is §8,
question 3.

## 3. Publora

What we use, from docs.publora.com:

| Endpoint | For |
| --- | --- |
| `GET /platform-connections` | The org's channels, of every platform (today we keep only the LinkedIn ones). |
| `POST /create-post` | A publication's post group: its text, its channels, and its time. With no time, Publora keeps it as a draft. |
| `POST /get-upload-url`, `PUT <url>`, `POST /complete-media/:id` | Sending an asset's file to Publora, straight from R2. |
| `PUT /update-post/:group` | Schedule or reschedule a post group, or move it back to draft. |
| `DELETE /delete-post/:group` | Unschedule a publication, or delete it. |
| `GET /get-post/:group` | A post group's status, per channel: `postedId`, error, first comment's result. |
| `GET /list-posts` | Everything in the Publora account, for reconciling (and §8, question 5). |
| `POST /linkedin-post-statistics`, `POST /post-statistics` | A published variant's metrics (up to 50 posts at once for the other platforms). |
| `POST /linkedin-account-statistics` | A LinkedIn channel's totals over time. |
| Webhooks `post.scheduled`, `post.published`, `post.failed`, `post.demoted` | Hearing at once when a publication's status changes. |

**One post group per publication.** Creating a publication's post group goes in four steps:
create it as a draft, upload each asset, attach each asset, then schedule it. This way a draft
is never published half-attached, and attaching media to a scheduled group would demote it to a
draft anyway (Publora's own rule). How the API sends an asset: it reads the R2 object, puts it
to Publora's pre-signed URL, and never makes our bucket public.

**Staying in step.** Publora's webhooks are best-effort: one attempt each, with no retries. So
there are two ways our rows learn of a change:

- **A webhook.** When an org's Publora key is set, the API registers a webhook at
  `POST /v1/publora/<org>/events`, with a secret of its own sealed in the org's secrets. It
  checks each event's `X-Publora-Signature` (HMAC-SHA256 of the raw body, compared in constant
  time) before reading it. Events are applied idempotently by `event` + `postId`, since a
  duplicate can arrive.
- **Polling.** The org's Durable Object, `Org`, also polls. Its alarm already runs the publisher;
  it now also asks `get-post` about every publication that is past its time and not settled yet.
  It asks every 5 minutes for the first hour, then hourly for a day, then marks the publication
  `failed` with "Publora never said whether it went out". Polling is what keeps `wrangler dev`
  working, since a local API can't receive webhooks.

**Refusals** read as they do for schedules (`xsocial_core::publora::refusal`), extended with
Publora's codes for posts: `MEDIA_REQUIRED`, `PLATFORM_AUTH_EXPIRED`, a time beyond the
scheduling horizon, and so on. Each says what to do about it.

## 4. The parts

Each part follows the cloud model:

- a migration, and one model module per table in `api/src/models/`;
- routes under `/v1/orgs/<org>/…`, entered through `orgs::enter`;
- pure rules in `packages/core`, with the clock and the time zone passed in;
- on the desktop, a `remote/` module, its `AppState` actions, its commands and MCP tools, and its
  section of the Content tab;
- every list that can grow paged by cursor.

### 4.1 Ideas

An idea is a few words or a whole outline (markdown), with tags. It sits in a group on the Ideas
board, Buffer-style: the org names its groups, which start as "New", "Drafting" and "Ready",
and reorders them. An idea can link the refs and assets that go with it.

- Tables: `ideas` (org, `created_by`, `body`, `group_id`, `position`, timestamps),
  `idea_groups` (org, `name`, `position`), and `idea_refs` and `idea_assets` (the links).
- Turning an idea into a publication copies its text and its assets into a draft that
  remembers the idea (`publications.idea_id`). The idea stays, to be written again from.
- **Content tags** are the org's own (`content_tags`), shared by ideas, refs, assets and
  publications. They are not the activity tags, which carry a priority for review that means
  nothing here.

### 4.2 Refs

Refs widen from LinkedIn posts to anything worth learning from:

| kind | made from | keeps |
| --- | --- | --- |
| `linkedin-post` | the extension's panel (as today), or a lead's activity | the post as today, and the activity it came from, if any |
| `link` | a URL, saved by the user or the agent | its title, site, description and picture, and the page as text in R2, which the desktop fetched |
| `text` | a quote or a thought, typed in or said to the agent | its words, and where it came from, if anyone says |

- **From a lead's activity.** "Save as ref" on an activity in the feed, or `ref_from_activity`,
  copies the activity's post into a `linkedin-post` ref, its author, text, media and counts,
  and links the activity. For a comment, the ref is the post it is on, with the lead's comment
  as the ref's note. Saving one twice brings it up to date, as saving from a page does today.
- **By the agent.** `add_ref` takes a URL or a text. For a URL, the desktop fetches the page (as
  `add_link` does for knowledge) and the API keeps its text, so the agent can read it later
  (`read_ref`).
- **From the extension.** As today on LinkedIn's lists of posts, and, new, "Save this page"
  from the panel on any site, which the panel already reads for `@page` (`extension/src/page.ts`).
- Each ref keeps its note, and now tags. The list is paged and searchable, by kind, tag and
  words.
- The schema: `refs.urn` becomes nullable, with a `kind` and a `CHECK` that each kind has what
  it needs. The table is rebuilt in a migration under `PRAGMA defer_foreign_keys = on`, which
  D1 allows, and nothing references `refs` yet. Its rows become `linkedin-post`s.

### 4.3 Assets

The org's library of files to publish with.

- Table `assets`: org, `created_by`, `kind` (`image`, `video`, `document`), `name`, `mime`,
  `bytes`, `width`, `height`, `duration_ms`, `alt` (text for screen readers, which most platforms
  publish), `source` (`upload`, `url`, `ref`, `activity`), `source_url`, timestamps. With tags.
- The bytes are in R2 at `orgs/<org>/assets/<id>`, and a small preview of each image or video
  cover at `orgs/<org>/assets/<id>.preview.webp`, which the desktop makes, since a Worker has no
  image codecs to spare.
- **Adding one:** an upload from the window (the file picker, or dropped on the library); a file
  in an agent chat (chat images already reach the agent); a URL; or an image of a ref or of a
  lead's activity, copied while LinkedIn's signed link still works.
- **Uploading.** Files go up through the API, as knowledge files do. A Worker request is capped
  at 100 MB, so a larger video needs R2's multipart upload through pre-signed URLs (§8,
  question 8).
- **The agent sees them.** `view_asset` answers an image (or a video's cover, or a document's
  first page) as MCP image content, as `view_activity_media` does. So the agent can describe an
  asset, write its alt text, and choose which to attach.

### 4.4 Channels and posting schedules

- `channels` mirrors the org's Publora connections of every platform: `platform_id`
  ("linkedin-Tz9W5i6ZYG"), `platform`, name, picture, status (`reconnect_required` shows as
  such). It is refreshed from Publora when the list is opened and every hour by the `Org`
  alarm. Connecting an account stays on app.publora.com, as today.
- What is ours on top of Publora's: the channel's `owner_id` (§2), its `time_zone` (the org's
  by default), whether its queue is `paused`, and its posting schedule, `channel_slots`
  (`weekday` 0–6 from Monday, `minute` 0–1439 in the channel's time zone).
- `core::content::limits` has each platform's rules: its text's length, its media's count and
  kinds, and what it requires. The composer shows the broken ones as you type, the tools return
  them, and the API refuses to schedule a variant that breaks one:

  | platform | text | media |
  | --- | --- | --- |
  | LinkedIn | 3,000 | up to 20 images, or 1 video, or 1 document |
  | X | 280 a part (longer becomes a thread) | up to 4 images, or 1 video |
  | Threads | 500 | up to 10 images or videos |
  | Bluesky | 300 | up to 4 images, or 1 video |
  | Mastodon | 500 | up to 4 |
  | Instagram, TikTok, YouTube, Pinterest | the platform's | required |

  The numbers are checked against Publora's docs when the stage is built, and kept in one table.

### 4.5 Publications

A publication is drafted, scheduled, published or failed:

| status | means |
| --- | --- |
| `draft` | being written; in Publora only once it has been scheduled and moved back |
| `scheduled` | in Publora with its time; Publora sends it |
| `published` | out on every channel |
| `partially-published` | out on some channels, failed on others (the failed ones say why) |
| `failed` | out on none |

- Tables: `publications` (org, `created_by`, `idea_id`, `text`, `first_comment`, `status`,
  `scheduled_for`, `queued` (whether its time came from a posting slot), `publora_group_id`,
  `published_at`, timestamps).
- `publication_variants` (publication, channel, `text` when customised (else the publication's),
  `settings` (the platform's own, as Publora takes them: a YouTube title, a Pinterest board),
  `status`, `posted_id`, `error`, `published_at`).
- `publication_assets` (publication, channel when only that variant has it, asset, `position`).
- `publication_refs`: the refs it was written from, which Insights can look back on.
- **Customising a variant.** "Customise for X" copies the shared text into X's variant, which
  then changes on its own. A variant whose text is its own differs from the others, and goes to
  Publora as its own post group at the same time, unless Publora's `create-post` takes a text
  per platform (§8, question 2).
- **The first comment.** LinkedIn's first comment, for the link that would cut a post's reach,
  goes through Publora's `firstComments`.
- **Editing a scheduled publication** updates its post group where Publora allows it. Otherwise
  the API creates the new group first, then deletes the old one, so a failure in between leaves
  the old one scheduled and says so, rather than leaving neither.

### 4.6 Scheduling, the queue and the calendar

Four ways to send a publication, Buffer's own:

- **Schedule** at a time the user picks.
- **Add to queue**: the next free posting slot, below.
- **Share next**: the queue's first slot, with what was there moved back one slot each.
- **Publish now**: scheduled for now, which Publora sends at once.

**Which posting slot is "next" for a publication.** The first slot after now, within four weeks,
that every one of its channels has in its posting schedule and none has a publication in. With
no slot in common, the user or the agent picks a time. A pure function in
`core::content::queue`, with the clock and the time zones passed in. For example, at Tuesday
10:00 in Cairo, with:

- LinkedIn's slots on weekdays at 09:00 and 13:00, and Tuesday 13:00 taken;
- X's slots every day at 09:00 and 17:00, none taken.

| for | next slot |
| --- | --- |
| LinkedIn | Wednesday 09:00 (Tuesday 13:00 is taken) |
| X | Tuesday 17:00 |
| LinkedIn and X | Wednesday 09:00 (the first slot both have, free on both) |
| either, with its queue paused | none: paused queues take nothing; pick a time |

- **Moving back to draft** deletes the post group from Publora and keeps everything else.
  Deleting a publication does the same, then deletes its rows.
- **The calendar** shows the scheduled and published publications by week or month, each on its
  channels' avatars. Dragging one reschedules it, and the queue's free slots show as empty
  places to drop on.

### 4.7 Published, and metrics

- **Published** lists the publications that went out, the latest first: each variant with its
  link (`posted_id` resolved to a URL, since Publora does not fill `permalink` yet), and its
  metrics as last measured.
- **Measuring.** The `Org` alarm measures each published variant 1 hour, 6 hours, 1 day, 3 days,
  7 days and 30 days after it went out, then stops. Each measure is a row of
  `publication_metrics` (variant, `measured_at`, and each metric, null when the platform does not
  count it), so a chart can show how a publication grew. Its latest is its lifetime figure. For
  example, one published Monday at 09:00 is measured Monday at 10:00 and 15:00, Tuesday at
  09:00, Thursday at 09:00, the next Monday at 09:00, and 30 days on. A pure function,
  `core::content::metrics::next_measure`, says when.
- **The channels' totals.** Once a day, the alarm takes each LinkedIn channel's totals
  (`linkedin-account-statistics`) into `channel_stats`, for growth over time.

### 4.8 Insights

Computed in pure code, as the leads' analytics are, from the metrics and the publications. Each
is a chart from Recharts, configured per DESIGN.md:

- **How the channels are doing:** impressions, interactions and interaction rate by week, per
  channel.
- **Best times to post:** for each channel, the weekday and hour (in its time zone) whose
  publications have the highest median interaction rate at 7 days, counting a time only with
  at least 3 publications in it. With fewer than 10 publications on the channel, it says there
  are not enough yet. For example, LinkedIn's Tuesdays at 09:00 with rates of 4.1%, 5.0% and
  3.2% (a median of 4.1%) beat Thursdays at 13:00 with 6.0%, 2.0% and 2.5% (2.5%).
- **What works:** the median interaction rate by media kind (text alone, image, video,
  document), by content tag, by length, and by whether the publication came from a ref.
- **Top publications**, by interactions or interaction rate, over a period.
- **The agent reads the same figures** (`get_content_insights`), and the raw metrics, to explain
  them and suggest what to write next. It never invents a number.

## 5. Agent-first

**Every action has its tool.** Each new `AppState` action is a window command and an MCP tool
in the same stage (AGENTS.md). The tools, by part:

| part | tools |
| --- | --- |
| ideas | `list_ideas`, `get_idea`, `add_idea`, `update_idea`, `move_idea`, `remove_idea`, `list_idea_groups`, `add_idea_group`, `rename_idea_group`, `reorder_idea_groups`, `remove_idea_group` |
| refs | `list_refs` (by kind, tag, words; paged), `get_ref`, `read_ref`, `add_ref`, `ref_from_activity`, `save_ref` (the extension's), `set_ref_note`, `tag_ref`, `remove_ref` |
| assets | `list_assets`, `view_asset`, `add_asset` (a URL, a chat image, a ref's or activity's image), `update_asset` (name, alt, tags), `remove_asset` |
| tags | `list_content_tags`, `add_content_tag`, `rename_content_tag`, `remove_content_tag` |
| channels | `list_channels`, `set_channel_owner`, `set_posting_schedule`, `pause_queue`, `resume_queue` |
| publications | `list_publications` (by status, channel, period; paged), `get_publication`, `draft_publication`, `update_publication`, `customise_variant`, `check_publication` (each channel's broken rules), `delete_publication` |
| sending | `schedule_publication`, `queue_publication`, `share_next`, `publish_now`, `unschedule_publication`, `get_queue` |
| results | `get_publication_metrics`, `get_channel_stats`, `get_content_insights` |

**What the agent may do without being asked.** As with engagements, the agent drafts freely,
but never schedules, queues, publishes, unschedules or deletes unless the user asks for it in
the chat. The rule is in its prompt and in each such tool's description, for Claude Desktop
too.

**What it knows.** A **Content** section in the agent's prompt (`assistant.rs`) tells it to:

- write in the user's voice from their knowledge, as the writer does;
- use refs as inspiration, never copy them, and never post someone else's image as the user's
  own;
- keep each platform's limits and norms (`check_publication` before suggesting to schedule);
- link what it made, so the panel shows it.

**What the window shows of it.**

- The agent's panel shows a publication card for any tool answer that holds one, as it shows
  proposals (`components/agent/proposal.tsx`), with "Open in Content".
- Every Content screen can ask the agent about what it shows (`useAsk`): "Draft from this idea",
  "Write a post from this ref", "Plan next week from my ideas", "Why did this one do well?".
- The composer's "Ask the agent" sends the draft and the user's request, and the agent changes
  the draft through `update_publication`, so the user sees it change.

**Other agents.** Claude Desktop, and any other agent the user connects over MCP (`xsocial
--mcp`), get the same tools. Publora's own MCP server (mcp.publora.com) stays apart: through
ours, an agent's publications are the org's, checked, mirrored and measured.

## 6. Compared with Buffer

| Buffer | Xsocial | stage |
| --- | --- | --- |
| Ideas board: groups, tags, media | Ideas, with refs and assets linked | 3 |
| AI Assistant in the composer | The Xsocial agent, with every tool, in the user's voice | each, and 10 |
| Composer: several channels, customise per channel, media, first comment, threads | Publications and variants, checked per platform | 6 |
| Queue: posting schedule, Add to queue, Share next, Share now, Schedule, pause | Posting slots and the four ways to send | 2, 7 |
| Calendar by week and month, drag to reschedule | The calendar | 7 |
| Drafts | Drafts | 6 |
| Approvals for contributors | Approvals | 11 |
| Tags | Content tags, across ideas, refs, assets and publications | 3 |
| Media from uploads, Canva, Unsplash, Google Drive | The asset library: uploads, URLs, refs, activities | 5 |
| Analyze: post performance, best time to post, reports | Metrics, insights, and the agent explaining them | 8, 9 |
| Exported reports | A report export | 11 |
| Community: reply to comments on your posts | Comments on publications, answered through Publora | 11 |
| Saved hashtags and captions | Snippets | 11 |
| Refs, and refs from leads' activities | Ours alone | 4 |
| Start Page, shop grid, Instagram reminders | Not planned | |

## 7. Stages

Each stage builds, passes its checks and is reviewed on its own, as in docs/cloud.md. Each
brings its migration, models, routes and their HTTP tests on the API, its pure rules in core
with tests, and on the desktop its `remote/` module, `AppState` actions, commands, MCP tools
and screen. A stage that grows too large splits in two: a, the API; b, the desktop.

1. **This plan.**
2. **The Content tab and channels.**
   - The tab, with its sections as pills (Ideas, Refs, Assets, Drafts, Scheduled, Published,
     Insights), each empty but Refs.
   - Refs move under it unchanged, and the top-level Refs tab goes.
   - Channels of every platform from Publora, their owners, time zones and posting schedules;
     the platforms' limits in core.
3. **Ideas and content tags.** The board, groups, linking refs (and, from stage 5, assets), and
   their tools.
4. **Refs, widened.** Links, texts and refs from activities; tags, search, paging; "Save as ref"
   in the feed; "Save this page" in the extension's panel (with its version bumped).
5. **Assets.** The library in R2, previews, adding from every source, `view_asset`.
6. **Publications.** Drafts, variants, assets attached, refs linked, the checks per platform, the
   composer, and drafting from an idea or a ref. Nothing goes to Publora yet.
7. **Sending through Publora.** Schedule, queue, share next, publish now, unschedule, edit; assets
   uploaded from R2; the webhook and the polling; the Scheduled section, as a list and a
   calendar.
8. **Published and metrics.** The Published section, measuring on the `Org` alarm, the channels'
   daily totals.
9. **Insights.** The charts, best times, what works, top publications, `get_content_insights`.
10. **The agent at work.** Its prompt's Content section, the panel's publication cards, the
    screens' asks, the composer's "Ask the agent".
11. **Beyond**, each only when asked for: approvals, comments on publications and the answers to
    them, snippets, exported reports, feeds of refs (RSS, a profile to follow for refs).

## 8. Open questions

1. **The name "publication".** Proposal: as above, since "post" is an activity in the models.
   The screens say "post" where it reads better.
2. **A text per platform in one post group.** Publora's `create-post` documents one `content`
   for all its platforms. Proposal: check in stage 7 whether it takes a text per platform. If it
   doesn't, a customised variant goes as its own post group at the same time (§4.5), which the
   user never sees.
3. **Who may publish on which channel.** Proposal: any member drafts for any channel. A member
   schedules on channels with no owner and on their own. On a channel another member owns, only
   that member or an admin schedules, until approvals (stage 11) let a member ask.
4. **One time per publication, or one per channel.** Buffer queues each channel on its own.
   Proposal: one time per publication, the next slot common to its channels (§4.6), which keeps
   one thing to publish. "Split per channel" can come later and makes one publication per
   channel.
5. **What was scheduled in Publora outside Xsocial.** Proposal: list it read-only in the calendar
   and Published, with its metrics, through `list-posts`, so the calendar is the whole truth.
6. **Comments on the user's publications.** Publora counts them but doesn't list them. Reading
   them would mean collecting the user's own posts through Apify, which is billed. Proposal:
   counts only, until stage 11.
7. **Making images.** Claude doesn't make images. Proposal: the agent chooses, describes and
   writes alt text for assets, and writes text; making images (an image model, or Canva) is a
   later question.
8. **Large videos.** A Worker request takes at most 100 MB. Proposal: up to 100 MB through the
   API; larger, an R2 multipart upload through pre-signed URLs, when someone needs it.
9. **The member's LinkedIn connection for engagements** (`publora-platform` in their settings)
   and the channel they own name the same account twice. Proposal: keep both through stage 11,
   then make the setting read the owned channel.
10. **Webhooks on the org's Publora plan.** If its plan has none, polling alone keeps the rows
    up to date, only more slowly. Proposal: register a webhook when allowed, and poll always.
11. **The existing Analytics tab.** It is about the leads: what became of their activities, and
    the costs. Proposal: keep it, and keep the content's figures in Content's Insights.
