# Content

Xsocial follows the user's leads and helps them engage on what the leads post. Content is the
other half: what the user posts themselves. A top-level **Content** tab keeps the org's ideas,
the refs it learns from and its asset library; there it writes posts for its social accounts,
has Publora schedule and publish them, and sees how they did.

It is agent-first: every action of the screens is an `AppState` action with its MCP tool
(AGENTS.md, Desktop), so the Xsocial agent, Claude Desktop or any MCP agent can do anything the
user can: "save Jane's post about hiring as a ref", "turn it into three LinkedIn drafts",
"schedule the Tuesday one", "what did best last month, and why?".

## 1. Terms

The app's four terms keep their meanings: an **activity** is a lead's post or comment, a
**proposal** what Claude proposed for one, an **engagement** what the user did on one, a
**schedule** an engagement the app will send. Content adds its own:

| Term | What it is |
| --- | --- |
| **idea** | Something to write about later, a few words or an outline, with tags, refs and assets. |
| **ref** | Something saved to learn from: a LinkedIn post, a lead's activity, a web page, a quote. |
| **asset** | A file in the org's library to post with: an image, a video, a document (PDF). |
| **channel** | One account connected to the org's Publora: a LinkedIn profile or page, an X account… |
| **publication** | A post of the org's in Publora (its post group): text, media, channels, time. |
| **metrics** | How a publication did, as Publora reports it: impressions, reactions, comments, … |
| **interactions** | Its reactions, comments and reposts; their share of its impressions is its **interaction rate**. |

"Publication", since a post is a lead's activity in the models (the screens may say "post"); what
others do on one is its metrics, never "engagements", which are the user's own on an activity.

## 2. One source of truth

- **Publora keeps the publications:** the channels, every publication (draft, scheduled,
  published, failed) with its text, media, channels and time, and their metrics. The API reads
  them from Publora when asked and changes them through it, never copying them into D1, so
  nothing needs keeping in step; one made in Publora's app or through its MCP shows like any other.
- **D1 keeps only what Publora has no place for:** ideas, refs, the asset library, and what we
  know of a post, by its Publora id (`publication_sources`): its maker, idea, refs and tags.
- **The API holds the Publora key** (docs/cloud.md, §1): all else reaches Publora through our
  routes. **The desktop** reads files for the library, fetches pages for refs (as for knowledge
  links) and runs the agent. **All of it is the org's:** any member sees and edits it.

## 3. Publora

| Endpoint (docs.publora.com) | For |
| --- | --- |
| `GET /platform-connections` | The channels, of every platform. |
| `POST /create-post` | A new publication: text, channels, time; with no time, a draft. |
| `POST /get-upload-url`, `PUT <url>`, `POST /complete-media/:id`; `DELETE /media/:id` | An asset's file, sent from R2; taken off. |
| `PUT /update-post/:group`, `DELETE /delete-post/:group` | Edit, (re)schedule, back to draft, delete. |
| `GET /get-post/:group`, `GET /list-posts` | One publication per channel; the lists, by status, platform, period. |
| `POST /linkedin-post-statistics` (a post a call), `POST /post-statistics` (50) | Metrics, on Pro: LinkedIn's; Mastodon's, Bluesky's. None for X and the rest. |
| `POST /linkedin-account-statistics`, `/linkedin-followers`, `/profile-statistics` | A channel's totals and followers. |
| Webhooks `post.published`, `post.failed`, `post.demoted` | Hearing at once that one changed. |

- **Assets** are attached to a draft, then the draft is scheduled: attaching media to a
  scheduled publication moves it back to draft (Publora's rule). The API puts the file from R2 to
  Publora's pre-signed URL itself, so our bucket stays private.
- **The webhook only tells the windows.** The API registers `POST /v1/publora/<org>/events` with
  a sealed secret of its own, checks each event's `X-Publora-Signature` (HMAC-SHA256 of the raw
  body, in constant time), and has the org's `Org` object tell the desktops "changed", so they
  re-read. Without one (and in `wrangler dev`), a window shows the news when it next reads.
- **Paging:** our routes answer `next` as every list does (AGENTS.md), holding Publora's page.
- **Refusals** read as for schedules (`xsocial_core::publora::refusal`), with Publora's codes for
  posts (`MEDIA_REQUIRED`, `PLATFORM_AUTH_EXPIRED`, …), each saying what to do.

## 4. The parts

What is ours follows the cloud model: a migration and a model per table (`api/src/models/`),
routes under `/v1/orgs/<org>/…` through `orgs::enter`, pure rules in core, and on the desktop a
`remote/` module, `AppState` actions, commands, MCP tools and a Content section; long lists are
paged by cursor. What is Publora's has routes and tools too, but no tables.

### 4.1 Ideas

- An idea is markdown with tags, in a group of the Ideas board, Buffer-style: the org names and
  orders its groups ("New", "Drafting", "Ready" to start). It links the refs and assets for it.
- Tables: `ideas` (org, `created_by`, `body`, `group_id`, `position`), `idea_groups`,
  `idea_refs`, `idea_assets`. **Content tags** (`content_tags`) are shared by ideas, refs,
  assets and publications, apart from the activity tags, whose priority means nothing here.
- Drafting from an idea makes a Publora draft of its text and assets, remembering the idea.

### 4.2 Refs

| kind | made from | keeps |
| --- | --- | --- |
| `linkedin-post` | a page the user sent the agent, or a lead's activity | the post, its pictures' copies, its activity |
| `link` | a URL | title, site, picture, and the page as text in R2, fetched by the desktop |
| `text` | a quote or thought, typed or said to the agent | its words, and its source if given |
| `file` | any file dropped on Refs, or an image sent the agent | its asset; a title, `url`, `source` |

- **From the leads' activities**, in the window ("Save as ref" in the feed and on a lead's page)
  or by the agent, which finds them (`get_activity`, by words: "Jane's post about hiring";
  `list_lead_activities`, `review`) and saves many at once with `add_refs`. A post becomes a
  `linkedin-post` ref linked to its activity; a comment, a ref of its post, the comment its note.
- **From a page the user sent** (`@page`): the agent reads it and saves the post whole (`add_refs`'
  `posts`), each picture copied into the library (a `reference` asset), the author's never.
- **From a URL or a text**, by `add_refs` (a page's text kept for `read_ref`).
- **From a file** (an image, a video, a PDF): kept in the library (a `reference` asset), once per
  file; its title (what it is), a related `url`, its `source` ("Stripe's blog") the user's to write.
- Each has a note and tags, is updated when saved twice, and is listed by kind, tag and words.
- `refs` is rebuilt (0018; 0020, 0021 for files; `idea_refs`, `ref_tags` kept aside): a `kind`, a
  `CHECK` per kind, an `activity_id` (null once it is gone), an `asset_id` (dropped with it).

### 4.3 Assets

Publora keeps media only inside a publication, so the library is ours.

- `assets` (0019): `kind` (image, video, file, by type), name, mime, bytes, note, alt, source,
  tags; bytes in R2, served in ranges, up to 100 MB; ideas embed them as `![name](asset:<id>)`.
- Each says its **purpose**, never guessed: `content` (ours, to post), `design-system` (our
  brand, to follow) or `reference` (someone else's, never posted); and `shippedAt`, when it first
  went out in a published post (Publora's word from stage 7; by hand for older ones).
- `view_asset` answers an image as MCP image content, so the agent can describe it, write its
  alt text and choose what to attach.

### 4.4 Channels

- Read from Publora each time (`GET /v1/orgs/<org>/channels`): Publora id, platform, name,
  picture, `reconnect_required`; connecting stays on app.publora.com, one on a platform we don't
  publish to is left out. Only its **owner** is stored (`channel_owners`): the org (its page,
  "we") or a member (their account, "I": employee advocacy), whose strategy is written in on it.
  Admins set any; a member takes a free one as theirs or lets theirs go.
- `core::publications` holds each platform's rules, checked against Publora's docs then; the
  composer shows each one's room left and the broken ones as you type (`room`, `problems`), the
  tools return them, and the API refuses to schedule past them:

  | platform | text | media |
  | --- | --- | --- |
  | LinkedIn | 3,000 | up to 20 images, or 1 video, or 1 document |
  | X | 280 a part (longer: a thread) | up to 4 images, or 1 video |
  | Threads, Mastodon / Bluesky | 500 / 300 | up to 10 / 4 |
  | Instagram, TikTok, YouTube, Pinterest | the platform's | required |

### 4.5 Publications

- A publication is a Publora post group, its status Publora's, in our kebab-case: `draft`,
  `scheduled`, `published`, `partially-published` (failed ones say why), `failed`.
- Drafting creates it in Publora with no time, so Publora holds it from the first word; editing
  is `update-post`. LinkedIn's first comment goes in `firstComments`, a platform's own settings
  (a YouTube title) in `platformSettings`.
- One text for its channels (Publora has no text per platform): to word X apart from
  LinkedIn, draft one publication per channel.
- Ours (0022): `publication_sources` (org, Publora id, `created_by`, `idea_id`), its `_refs`,
  `_tags`, `_assets` (each medium's library file), dropped with it; the mock's: `mock_publications`.

### 4.6 Scheduling, publishing and metrics

- **Sending:** schedule at a time the user picks or the agent suggests from the best times
  (§4.7), publish now, reschedule, back to draft, delete. Publora sends; nothing of ours holds a
  publication waiting, unlike engagements, which our publisher paces (`api/src/publisher.rs`).
- **The calendar** reads Publora for the week or month shown (`list-posts`, `fromDate`–`toDate`)
  in the member's time zone, each publication on its channels' avatars; dragging reschedules.
- **Published** lists what went out, latest first, with its link per channel (from platform and
  post id: Publora leaves `permalink` empty) and its metrics, read when shown: lifetime figures,
  nothing stored (§8, question 7). LinkedIn channels show their totals too.

### 4.7 Insights

Computed on request in pure code from a period's publications and metrics, as Recharts charts:

- **The channels:** impressions, interactions and interaction rate, by week of publishing.
- **Best times:** per channel, the weekday and hour (member's time zone) with the highest median
  interaction rate, counting publications at least 7 days old (younger ones are still gathering)
  and times with 3 or more; under 10 on a channel, "not enough yet". Tuesdays 09:00 at 4.1%,
  5.0%, 3.2% (median 4.1%) beat Thursdays 13:00 at 6.0%, 2.0%, 2.5% (2.5%).
- **What works:** median interaction rate by media kind, content tag, length, and from a ref.
- **Top publications** by interactions or rate. The agent reads the same (`get_content_insights`)
  to explain them and suggest what and when to post, never inventing a number.

## 5. Agent-first

| part | tools |
| --- | --- |
| activities | `get_activity` gains a filter by words; with `list_lead_activities` and `review` they find what to save |
| ideas | `list_ideas`, `get_idea`, `add_idea`, `update_idea`, `edit_idea` (its text, by pieces), `move_idea`, `remove_idea`, and the groups' |
| refs | `list_refs`, `get_ref`, `read_ref`, `add_refs` (posts captured from a page, activities, URLs, texts, files), `update_ref`, `set_ref_note`, `tag_ref`, `remove_ref` |
| assets | `list_assets`, `view_asset`, `add_asset`, `update_asset` (name, alt, tags), `remove_asset` |
| tags, channels | `list_content_tags`, `add_content_tag`, `rename_content_tag`, `remove_content_tag`; `list_channels` |
| publications | `list_publications`, `get_publication`, `draft_publication`, `update_publication`, `edit_publication` (its text or first comment, by pieces: core's `edits`), `check_publication`, `delete_publication` |
| sending, results | `schedule_publication`, `publish_now`, `unschedule_publication`; `get_publication_metrics`, `get_channel_stats`, `get_content_insights` |

- **Unasked, it only drafts.** It never schedules, publishes, unschedules or deletes unless asked
  in the chat, as with engagements: in its prompt and in those tools' descriptions.
- **Its prompt's Content section** (`assistant.rs`): write in the user's voice; look among the
  leads' activities as well as the refs, saving what is worth keeping; learn from refs, never copy
  them or post another's image; keep each platform's limits (`check_publication`).
- **In the window:** the panel shows a publication card for a tool answer holding one ("Open in
  Content"); each screen asks the agent about what it shows (`useAsk`: "Draft from this idea");
  the composer's "Ask the agent" edits the draft (`edit_publication`, a diff in the panel) as you watch.
- **Other agents** get the same tools over `xsocial --mcp`; one on Publora's own MCP changes the
  same publications, which Xsocial shows.

## 6. Compared with Buffer

| Buffer | Xsocial | stage |
| --- | --- | --- |
| Ideas board: groups, tags, media | Ideas, with refs and assets | 3 |
| AI Assistant | The Xsocial agent, with every tool, in the user's voice | each, 10 |
| Composer: channels, media, first comment, threads | Publications in Publora, checked per platform | 6 |
| Customise per channel | One publication per channel, or Publora's text per platform | 6 |
| Schedule, Share now, drafts | Schedule at a time, publish now, drafts in Publora | 6, 7 |
| Queue of posting times | Not planned: each gets its own time, best times suggested | |
| Calendar, drag to reschedule | The calendar, read from Publora | 7 |
| Tags; media from uploads, Canva, Unsplash | Content tags; the asset library | 3, 5 |
| Analyze: performance, best time, reports | Metrics, insights, the agent explaining them | 8, 9 |
| Approvals, community replies, saved captions, reports | Approvals, comment answers, snippets, report export | 11 |
| — | Refs, from leads' activities: ours alone | 4 |

Not planned: Buffer's Start Page and shop grid.

## 7. Stages

Each stage builds, passes its checks and is reviewed on its own: the API's HTTP tests (against the
Publora stand-in, `packages/testing/src/publora.rs`), core's rules, the desktop's `remote/`,
`AppState`, commands, tools and screen. One too large splits: a, the API; b, the desktop.

1. **This plan.**
2. **The Content tab and channels.** 2a: the tab, its sections as pills added stage by stage,
   Refs moved under it. 2b: channels read from Publora (`Platform` in core), their route,
   `list_channels`, and a Channels section showing what is connected and what to reconnect.
3. **Ideas and content tags:** the board, groups, links to refs (and assets from stage 5).
4. **Refs, widened:** from the leads' activities (window and `add_refs`), the feed's filter by
   words, links and texts, tags, search, paging, "Save this page" in the extension (bumped).
5. **Assets:** the library in R2, previews, every source, `view_asset`.
6. **Publications:** drafts in Publora, assets attached, `publication_sources`, the platforms'
   limits, the composer, drafting from an idea or a ref.
7. **Sending:** schedule, publish now, reschedule, back to draft, delete; the webhook; the
   Scheduled section as a list and a calendar.
8. **Published and metrics:** the Published section, metrics, channel totals.
9. **Insights:** the charts, best times, what works, `get_content_insights`.
10. **The agent at work:** its prompt's section, the panel's cards, the screens' asks, the
    composer's "Ask the agent".
11. **Beyond**, when asked for: approvals, comments and their answers, snippets, report export,
    feeds of refs (RSS, a profile to follow).

## 8. Open questions

1. **A text per platform:** none (checked in stage 6): one publication per channel to word apart.
2. **Who publishes where:** a channel has an owner (§4.4), but any member may post on any, until approvals.
3. **Comments on publications:** Publora only counts them; listing them is a billed Apify
   collection of the user's posts. Counts only, until stage 11.
4. **Making images:** Claude makes none; it picks, describes and writes alt text for assets.
5. **Large videos:** a Worker request is at most 100 MB; past it, R2 multipart upload by
   pre-signed URLs, once someone needs it.
6. **Webhooks on the org's Publora plan:** one is registered when allowed.
7. **Metrics over time:** a growth curve means storing copies of Publora's numbers. Lifetime only.
8. **Reading Publora live** makes its speed and limits ours; if slow, a short Worker cache, not D1.
9. **The Analytics tab** stays about the leads; content's figures go in Insights.
