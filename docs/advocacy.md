# Advocacy

When the org posts, its people should be seen engaging with it: a like, a comment, a repost from
each of them, within the post's first hours. Advocacy makes it so. An admin chooses the
**advocates**, LinkedIn accounts of the org's people, from any of its Publora keys, each with
what they commit to; scheduling a publication plans their engagements on it; the agent writes
one distinct comment for each, which a member approves, edits or has the agent revise; and the
publisher sends them all. It is the same paced, retried, cancellable engine as the leads'
engagements (`api/src/publisher.rs`), not a copy of it.

## 1. Terms

| Term | What it is |
| --- | --- |
| **key**, **account** | A Publora key of the org's or a member's; a social account, once per org however many keys reach it (docs/publora.md). |
| **advocate** | A LinkedIn profile among the org's accounts, chosen to engage on the org's publications: a member's or anyone's, with what they commit to (reaction, comment, repost). |
| **boost** | A publication's plan of advocates' engagements: who, which parts, and each comment. |

**Engagement** and **schedule** widen, keeping their meanings: an engagement is a reaction,
repost or comment on LinkedIn **on a lead's activity or on one of the org's publications**, made
by a member **or an advocate**; a schedule is one the app will send. A proposal stays Claude's
for an activity; a boost's comments are the boost's own.

## 2. Keys and accounts

docs/publora.md: the org's keys (the same key may be brought twice), read as one list of
accounts, each once however many keys reach it, each with its owner (the org, a member,
nobody); each member's identity, the account they engage as on their leads; the key that sends
chosen by the account; paces by account. Advocacy builds on it, adding nothing to it.

## 3. Advocates

- **`advocates`** (org, `account_id`, unique; `reacts`, `comments`, `reposts`, at least one
  on, kept by the API; `about`; `paused_at`; `created_by`, `updated_by`, times: who set the
  commitments, and when). A member advocate is an account a member owns; an account no key
  reaches anymore keeps its advocate, whose parts wait (docs/publora.md, §3).
- **Choosing:** from the full list of the org's LinkedIn profiles, across every key: a subset
  or all at once (`POST …/advocates` with `accountIds`; one chosen again is kept as it was),
  filterable by key and owner. An account a later sync finds shows unchosen until chosen.
- **Commitments:** all three parts on by default; turning one off is the opt-out ("likes and
  comments, never reposts"). Admins choose, change and remove anyone, on that person's word; a
  member only the advocate of their own account. **Paused** (on leave) keeps the advocate out
  of new boosts, from the moment first paused.
- **Voice:** a member advocate is written for by their own strategy on the org's
  (docs/strategy.md, §5). Anyone else by `about`: who they are and how they write ("Head of
  Sales, 12 years in logistics; short, warm, no emoji"), read by the brief's new task.

## 4. Boosts

- **When:** scheduling or publishing now a publication with a LinkedIn channel, the org's or a
  member's own (a CEO's), makes its boost (src/boosts.rs): on each such channel, every advocate
  not paused but the channel's own account, each with the parts they commit to, due at random
  in its window (§6). An org setting, `boost-by-default` (on), lets it start empty instead.
- **Per publication:** the composer's properties gain **Boost** ("14 advocates · 14 likes ·
  11 comments · 9 reposts"); its picker removes an advocate or one part for this post only, or
  turns the boost off. One advocate is never on twice: their account's key and platform are
  unique. Kept by 0062 (`boosts`: boosted or not; `boost_skips`: the parts left out), written
  whole by `PUT …/publications/<id>/boost`, before scheduling or after: once scheduled, a part
  left out is cancelled, one taken back planned, and off cancels them all; out already, it only
  cancels. A part taken off its post (✕) is left out from then on, rescheduled or not.
- **Its parts are schedules** (0060: `publication_id` and `channel` for a target, `advocate_id`
  for a sender), one waiting per advocate, part and post; a reaction is a like. A comment is
  written and approved before it is one (§5), in a table of its own then. A part's life:

  ```
  reaction, repost ─────────────────── (scheduling) ──> scheduled ──> (the schedule's own)
  comment, on the draft: written ──> approved ──> (scheduling) ──> scheduled
                            │  ▲
                            └──┘ edited, revised (back to approve if the agent wrote it)
  ```

- **Following the publication:** rescheduled, its parts' schedules are re-timed; back to
  draft, deleted or failed, they are cancelled (our routes at once; Publora's own app by the
  webhook, or at send time when the post is found gone, §6).

## 5. The comments: written, approved, revised

- **Written on the draft, before it goes out,** when a member presses "Write comments" (the
  Boost comments, §8): one Claude Code run on their desktop writes a comment for each advocate
  committing to one, on each LinkedIn channel but their own, so no two say the same thing, each
  in its advocate's voice, from the brief's new task `advocate-comment` (the org's strategy, the
  advocate's voice; never a pitch, never praising "our" post as a stranger would). Each is
  checked as proposals' are (`lint`, the self-checks) and must differ from the others (core: no
  shared opening, no sentence alike).
- **`boost_comments`** (0063: publication, channel, advocate, unique together; `text`,
  `post_text` it was written for, `approved_at`, `approved_by`, times): the post's text changed
  since, a comment shows "The post changed" with "Rewrite". Kept with the draft's skips (0062).
- **Approved by a member** on the draft: one, or all. Reactions and reposts need no approval:
  the advocate committed to them. **Edited by hand** in place, approved as it is; or **revised
  by the agent**: "Ask the agent" on a comment opens the chat on it ("shorter, mention the Q3
  numbers"), the agent rewriting it by `revise_boost_comment`, back to approve. "Rewrite" runs
  the writer again on those not approved.
- **Sending waits for them:** Schedule and Publish now are refused (409, the window's disabled
  with why) while a comment the boost plans is missing or not approved; leaving it out (§4)
  settles it too. Scheduled, each approved comment is a part, due 15–120 minutes after the post.

## 6. Sending: the publisher widened

- **Senders are accounts** (docs/publora.md, §4): paced by account, so a member who is also an
  advocate is one LinkedIn account: one pace, one queue, one gap. A lead's engagements always go
  out as its owner's identity, an advocate's as its account, each through a key reaching it.
  Daily limits stay per lead, and do not apply to publications.
- **`schedules` is rebuilt** (0060; D1 cannot alter a `NOT NULL`): its target a `proposal_id`
  or a `publication_id` with its `channel`; its sender a `member_id` or an `advocate_id`,
  exactly one of each the model's (no `CHECK`); one open per target, sender and part.
  `engagements` widens the same way (0061), rebuilt with `responses`, which cascade from it.
- **Where it goes:** a publication's post is found by `get-post` on the post group holding its
  channel, through that group's key (docs/publishing.md, §5): the channel's `postedId`. Not out yet, the part waits, re-checked every 5 minutes up to 2 hours past the
  publication's time, then fails "the post did not go out"; failed or gone, it is cancelled.
- **When (core's `boosting`, pure):** each part's moment is drawn at random in its window from
  the moment the post goes out, then the account's pace moves it on as for any part
  (`allowed_from`). Reactions in 5–60 minutes, comments 15–120, reposts 2–8 hours: 14
  advocates react about one every 4 minutes in the first hour, not in a burst. A post scheduled
  for 09:00 has Sara's like due at 09:00 + 0.4 × 55 + 5 = 09:27.
- **Retries, for every schedule** (leads' too): today a failure other than LinkedIn's 429 is
  final. Now a passing one (network, a timeout, Publora's 5xx) is retried 5, 15 then 45
  minutes later (`attempts`), then failed; a refusal (the account to reconnect, a key refused)
  fails at once, saying what to do. A 429 stays the pace's (paused, gaps stretched, re-timed).
  A send cut short is retried for a reaction (giving it twice is harmless) and failed, as today,
  for a comment or a repost (it may be on LinkedIn already). "Retry" and "Retry all" remain.

## 7. Agent-first

| part | tools |
| --- | --- |
| advocates | `list_advocates`, `add_advocates`, `update_advocate` (parts, about, paused), `remove_advocate` |
| boosts | `get_boost`, `set_boost` (advocates and parts of one publication), `revise_boost_comment`, `approve_boost_comments` |
| sending | `list_schedules`, `retry_schedule(s)`, `cancel_schedule(s)`, widened to publications |

**Unasked, it only writes.** It never approves a comment, boosts or unboosts unless asked in the
chat: in its prompt and in those tools' descriptions, as for scheduling (docs/content.md, §5).

## 8. Screens (DESIGN.md: Linear's)

Lists of rows, edited in place, every change optimistic, the keyboard first; no dialog where a
row or a popover will do.

- **Settings → Advocates** (after Org): one list of the org's LinkedIn profiles, across every
  key, a row each: a checkbox (ticked: an advocate), avatar, name, owner, three part toggles
  (♡ 💬 ↻, the last one on locked), a pause (greyed while paused), a pencil opening `about`
  under the row. Linear's filters (advocate or not, key, owner); its primary action chooses
  every account shown that is none yet. Shift-click, ⌘A and a part filter: later.
- **The composer:** the Boost property and its picker (search, checkbox rows, part chips).
  Built (drafts/advocates.tsx), last in its properties once saved with a LinkedIn channel: a
  switch, the summary, and a row per advocate not paused (a checkbox, a toggle per part). Search:
  later.
- **The draft's Boost comments** (a section under the post's text, while it is a draft or
  scheduled): "Write comments", then a card per advocate and LinkedIn post, its comment editable
  in place; the Schedule button disabled, saying "2 comments to approve", until none is left.

  ```
  Boost comments · 2 of 3 approved          [↻ Rewrite]  [✓ Approve all]
  (SA) Sara Ali  on Acme       "Proud of what the team shipped…"     ✓ Approved
  (MK) Mo Kamal  on Acme       "The routing change cut…"             [✓] [Ask the agent]
  (TR) Tom Reed  on Omar       ⚠ The post changed                    [↻ Rewrite]
  ```

  `j`/`k` move, `a` approves, `e` edits, `r` asks the agent.
- **The publication's Boost**, once scheduled or out: built (drafts/boost.tsx), a row
  per part, on the scheduled post's writer and the sent post's page; a waiting part taken off
  this post (✕), a failed one tried again (↻), both through `boost-parts/<id>/cancel|retry`.
- **Schedules:** the publication's parts beside the leads', "on Acme's post · as Sara (advocate)",
  filterable by target. **Content → Scheduled** rows show "5 to approve".

## 9. Stages

Each builds, passes its checks and is reviewed alone; one too large splits: a, the API; b, the
desktop.

**Where it stands (2026-11-16):** 1–6 done; 7 done but the Schedules screen widened and
`boost-by-default`; 8a done (comments' table, routes, planning, sending refused while one
waits). **Left:** 8b, the writer behind "Write comments" (Claude Code with the brief's
`advocate-comment`, distinct comments, lint; tools `write_boost_comments`, `revise_boost_comment`,
`approve_boost_comments`); 8c, the window's Boost comments section under the post, Schedule held
with "N comments to approve", and the Boost property's summary counting only posts an advocate
engages on (never their own: Jane on her own post shows "Own post"); pausing an advocate
cancelling their waiting parts, unpausing replanning them; 9. **Until 8b–8c ship**, a LinkedIn
draft whose advocates comment can't be scheduled: leave its comments out (💬 in the property).

1. **This plan**, with docs/publora.md.
2. **Keys and accounts:** docs/publora.md's stages 2–4, first.
3. **Lead reassignment:** a lead given to another member takes its waiting engagements off
   the previous owner's account (cancelled), and its unsettled proposals back to be written.
4. **Retries:** `attempts`, passing failures retried, for the leads' schedules first.
5. **Advocates:** table, routes, tools, Settings → Advocates.
6. **Paces by account** (docs/publora.md, §4): `paces` keyed by the account, each part
   recording the account it went out as, so whoever sends as an account shares its pace.
7. **Boosts**, split as it goes: `schedules` and `engagements` rebuilt for publication targets
   and advocate senders, with their first user; core's `boosting`; planned on scheduling,
   reactions and reposts scheduled and sent; the composer's property, the publication's Boost
   section, the Schedules screen widened; following reschedules and cancels.
8. **Comments, on the draft:** 8a, the API (0063, routes, planning approved comments, sending
   refused while one waits); 8b, the desktop (the brief's `advocate-comment`, the writer run on
   "Write comments", `revise_boost_comment`, `approve_boost_comments`, the tools); 8c, the
   window (the Boost comments section, Schedule held until approved).
9. **Results:** what each advocate did on the publication, and what boosted posts gained
   against the others in Insights (docs/content.md, §4.7).

## 10. Open questions

1. **Widening "engagement" and "schedule"** to publications (§1), or a word of their own; this
   plan widens them, to keep one engine and one Schedules screen.
2. **Publishing through any key:** settled, docs/publishing.md (one post group per key).
3. **Members' own posts** (a CEO's, a CTO's) are boosted as the org's are: settled.
4. **Consent:** a comment goes out in a real person's name. An advocate's commitments record
   who set them and when; should a non-member also approve their own comments (a link)?
5. **LinkedIn's eye:** colleagues engaging on cue may read as coordinated; the spread windows,
   each account's pace and distinct comments are the mitigation. Tune the windows after a month.
