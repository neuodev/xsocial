# Publishing through any key

A member drafts and publishes from Xsocial on **their own accounts**, whichever of the org's
Publora keys reaches them: the CEO posts on his personal LinkedIn, reached through his own key,
as the org posts on its page through the org's. There is no single "publishing key" any more.
This plan replaces docs/content.md's "Publora keeps the publications" (§2, §4.5–4.6) and
docs/publora.md's `publishes` (§2, §4).

## 1. Terms

| Term | What it is |
| --- | --- |
| **publication** | A post of the org's, **ours**: its text, first comment, media, accounts and time, by our id. What the composer writes and the lists show. |
| **post group** | What Publora keeps of a publication on one key: its text, media and time on the accounts that key reaches. A publication has one per key its accounts need, made as it is sent. |
| **post** | A post group's post on one account, once Publora made it (LinkedIn's `urn:li:share:…`). |

A publication on the org's page (key "Acme") and the CEO's profile (key "Omar") has two post
groups, sent together; its boost, metrics and status read each.

## 2. Who sees which accounts

- **The composer's accounts are the member's own:** those assigned to them (`channel_owners`,
  docs/publora.md, §3), on a platform we publish to, through any key that reaches them. An admin
  sees the same, theirs alone. The org's page is picked by whoever it is assigned to.
- **Publications are the org's:** every member lists, opens and edits each, as today; a member
  editing another's draft keeps its accounts, and adds only their own.
- Publishing on an account checks it is the publisher's own or already on the publication (the
  API refuses another member's: 403, "Only Sara posts as Sara").

## 3. Ours: the publication

- **`publications`** (org, id, `content`, `first_comment`, `scheduled_at`, `created_by`,
  `idea_id`, times) replaces `publication_sources`; **`publication_accounts`** (publication,
  account, position) and **`publication_assets`** (publication, asset, position) what it goes out
  on and with. Refs and tags stay (`publication_refs`, `publication_tags`), re-pointed.
- **Drafts are ours alone:** nothing is in Publora until it is scheduled or published, so a
  draft's accounts may span keys, and editing it costs no call. Live editing (docs/live.md) is
  unchanged: its room is the publication's id.
- **`publication_groups`** (publication, `key_id`, `group_id`, `channels`): each post group sent,
  with the accounts it went out on, Publora's own status read from it when shown.
- **Status** is ours from its groups: `draft` (none sent), `scheduled` (all waiting), `pending`,
  `processing`, `published` (all out), `partially-published` (some failed: each says why),
  `failed` (all failed).

## 4. Sending through each key

- **Which key:** for each account, a `working` key reaching it, the oldest first (as an
  engagement's sender, docs/publora.md §4, now with no publishing key first). Accounts sharing
  a key go in one post group; an account no working key reaches refuses the send (409,
  "Reconnect Sara's LinkedIn on Publora, or add a key reaching it").
- **Schedule / publish now:** one `create-post` per key, each with its accounts, the text, the
  first comment and the media, uploaded to that key's Publora from R2 (`get-upload-url`, `PUT`,
  `complete-media`), all at the same time. If one key refuses, the groups made are deleted and
  the publication stays a draft, saying which account failed and why.
- **Reschedule:** `update-post` on every group. **Edit while scheduled:** the text or first
  comment, `update-post` on each; media or accounts changed, its groups are deleted and made
  again. **Back to a draft / delete:** every group deleted (`delete-post`); deleted, ours too.
- **The webhook** is registered on every key (as it is added); an event names a group, which
  names its publication: the windows are told "changed".
- **The mock** keeps its post groups per key (`mock_publications.key_id`), so tests post on two
  keys at once.

## 5. Reading

- **Lists and the calendar** are ours (`publications`, paged by cursor, by `scheduled_at` for a
  period): no Publora call to list. A publication's channels' statuses and posts come from its
  groups' `get-post` when it is opened, and from the webhook's events between.
- **Made in Publora's app:** each key's `list-posts` is read as the keys sync (docs/publora.md,
  §3); a group none of ours names becomes a publication of ours, its id the group's, its text and
  accounts copied: Xsocial's from then on.
- **Metrics and insights** read each group through its key (`linkedin-post-statistics` per post),
  merged by account; insights compute over ours as before.
- **Boosts** (docs/advocacy.md): a part's post is found through the group holding its channel,
  by that group's key; nothing else changes (its `publication_id` is ours).

## 6. Moving across

1. Each `publication_sources` row becomes a `publications` row, **its id kept** (the Publora
   group id), with one `publication_groups` row on today's publishing key; its refs, tags,
   assets, boost, schedules and live room keep pointing at the same id.
2. Its text, first comment, accounts and time are read from that group the first time it is
   opened (a draft's included), then kept ours; Publora-only groups are adopted at the next sync.
3. `publora_keys.publishes` goes (the table rebuilt without it and its index); the legacy
   `/secrets/publora-key` routes act on the oldest key; Settings → Publora loses "Publishes".

## 7. Routes and tools

Every `/v1/orgs/<org>/publications…` route keeps its path and answer (ids stay strings): what
changes is behind them. New and changed:

```
GET  /v1/orgs/<org>/channels         the signed-in member's own accounts, any key (was: the publishing key's)
GET  /v1/orgs/<org>/publications/<id>   + `groups`: [{ key, channels, status }] for each post group
PUT  /v1/orgs/<org>/publora/keys/<id>   no `publishes`
```

MCP: `list_channels` answers the member's own accounts; `get_publication` its groups. The tools'
descriptions drop "the publishing key".

## 8. Screens

- **The composer's Channels** lists your accounts, each with its key on hover; picking two on
  different keys needs nothing more.
- **A sent publication** shows each channel's status and link, as now, from its groups.
- **Settings → Publora** drops "Publishes" and its 📣 action; a key's row says how many
  accounts it reaches.

## 9. Stages

Each builds, passes its checks and is reviewed alone; a, the API; b, the desktop.

**Where it stands (2026-11-16):** stage 1 (this plan) done; 2–6 not started. Today the single
publishing key still publishes, and "Publishes" still shows in Settings → Publora.

1. **This plan**, with docs/content.md and docs/publora.md updated.
2. **Ours:** `publications`, `publication_accounts`, `publication_assets`, `publication_groups`;
   the migration (§6.1); drafting and editing in D1; the lists and calendar from ours.
3. **Sending per key:** schedule, publish, reschedule, edit, unschedule, delete through each key's
   group; status from groups; media uploaded at sending; the mock per key.
4. **Reading per key:** opening (groups' `get-post`, the first-open fill), metrics, insights, the
   webhook on every key, adoption of Publora-made groups; boosts' post lookup by group.
5. **No publishing key:** `publishes` dropped, the senders' order, `/channels` as the member's
   own accounts, the legacy routes on the oldest key.
6. **The desktop:** the composer's own accounts, a publication's groups, Settings → Publora.

Then docs/advocacy.md's stage 7 continues (the Schedules screen, `boost-by-default`).

## 10. Open questions

1. **Edits in Publora's app** to a group we sent are not read back into ours (Xsocial's copy is
   the truth once sent from it); its status and posts are. Enough?
2. **A member leaving:** their scheduled publications on their own accounts still go out
   (Publora holds them); should leaving cancel them?
3. **One text for every platform** stays (Publora has none per platform); a text per account is
   a later change, now possible since the publication is ours.
