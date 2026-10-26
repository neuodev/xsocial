# Strategy

Everything Xsocial writes, for the org or for one of its members, comes from one source: the
org's **strategy**, and on it each member's own. Today a member has one free-text field
(`member_settings.instructions`) and their knowledge (files, links, folders); the org has
nothing, and the proposals' rules (`engagement::RULES`) are fixed in code. This plan replaces the
free text with clean data that every writer reads the same way, with the org's above all.

## 1. What a strategy is made of

Dunford's positioning, the messaging house, Mailchimp's voice guide, NN/g's tone dimensions,
content pillars and employee advocacy agree: keep *what we say* apart from *how we say it*, and
back each with examples, not adjectives.

| part | answers | from |
| --- | --- | --- |
| **Positioning** | Who it's for, what they'd use instead, what only we do, why it matters | Dunford |
| **Audiences** | Who reads us: their role, goals, pains, objections | personas |
| **Messages** | The value proposition and 3–5 key messages, each with its proof | messaging house |
| **Pillars** | The 3–5 themes we post about, each for an audience and a goal, with a share | content pillars |
| **Voice** | 2–4 traits as "this, not that", tone on four scales, point of view | Mailchimp, NN/g |
| **Style** | Words to use and avoid, emoji, hashtags, links, length, per language | style guides |
| **Examples** | Posts that get it right, and wrong, each saying why | every guide |
| **Goals** | What posting is for, how it's measured, how often per channel | content plans |

Claude follows a trait shown on a real sentence: "plain-spoken, not blunt" with an example
changes what it writes, while "professional" on its own changes nothing. *What we never say*
(guardrails) and how far members may stray (latitude) come later (§12).

## 2. Terms

The app's terms and content's (content.md, §1) keep their meanings. Strategy adds:

| Term | What it is |
| --- | --- |
| **strategy** | The org's: all of §1. Its admins edit it and every member reads it. |
| **member strategy** | A member's own, on top of the org's: who they are and their pillars, voice, words and examples. |
| **brief** | What one writing task reads: the strategy and the member's, merged and cut to the task (§6). |

## 3. Precedence

When two rules conflict, the higher one wins:

1. **The app's hard rules:** ready to post, no invented facts, the platform's limits.
2. **The org's strategy:** positioning, messages, pillars, voice and style.
3. **The member's strategy**, which adds to the org's and fills what it leaves open (§6).
4. **The lead's notes**, for engagements on that lead.
5. **The request in the chat**, for that one piece.

Example: the org avoids "game-changer". Asked "make it punchier, call it a game-changer", the
agent writes the draft without the word and says that the org's strategy rules it out.

Today a member's instructions win over every rule (`knowledge::Instructions`); they become the
member strategy's "anything else" (§5), at rank 3. The style rules of `RULES` (`isShort`,
`emojiOnlyIfTheyUseThem`, `noHashtagsLinksOrMentions`) become the strategy's defaults, for the
org to change (`brief::defaults`); the rest stay the app's.

## 4. The org's strategy

Each field is one kind of value with a limit, for a form to edit, Claude to read and a rule to
check. Examples: Ledgerly, a payroll app for teams in Egypt and the Gulf.

### 4.1 Positioning and audiences

| field | example | at most |
| --- | --- | --- |
| `oneLiner` | "Payroll for teams of 5–200 in Egypt and the Gulf, run in an afternoon." | 160 chars |
| `category` | "payroll software" | 120 chars, as every name or list item; ids 60 |
| `alternatives`: `name`, `why` | spreadsheets: "free, until the first fine" | 8 |
| `differentiators`: `attribute`, `value` | "files social insurance itself" → "no month-end trip to the office" | 6 |
| `audiences`: `name`, `roles`, `goals`, `pains`, `objections`, `primary` | founder-CEO of a 20-person startup; fears fines | 4 |

### 4.2 Messages and proof

A one-sentence `valueProposition`, and up to 5 `messages`, each with its **proof points**: a
claim, its evidence (a number, a customer, a URL or asset) and its date (`asOf`): "1,200
companies run payroll on Ledgerly" (Oct 2026). They are the only facts about the org a writer
may state: the org's side of `noInventedFacts`.

### 4.3 Pillars

3 to 5, each a `name` and `about` ("Payroll without fear": the rules, deadlines and fines, made
plain), its `audiences` and `goal` (`awareness`, `trust`, `demand`, `hiring`, `community`), a
target `share` of posts (%, summing to 100), `topics` and `formats`. Each publication records
its pillar (§8), so Insights can compare the real mix with the shares.

### 4.4 Voice

- `traits` (up to 4): each what it `is`, `isNot`, and an `example`. "Plain-spoken, not blunt":
  "The fine is EGP 10,000. Here's how to avoid it." rather than "You're doing payroll wrong."
- `tone`: four scales from −2 to +2 (NN/g): `serious` (− funny), `formal` (− casual),
  `respectful` (− irreverent), `matterOfFact` (− enthusiastic). Ledgerly: +1, 0, +1, +1.
- `situations`: how the tone shifts. "On an outage: own it first; no jokes."

### 4.5 Style

- `languages`: each a code (`en`, `ar`) with its notes. "Arabic: Modern Standard, with the
  Egyptian names of payroll items." Comments still answer in the post's language.
- `prefer` (a term, and what it replaces: "customers", not "users"); `avoid` (words and
  phrases: "game-changer", "revolutionize", "delve").
- `emoji` (`never`, `mirror`: only where what it answers has some, `sparing`: 2 at most,
  `free`); `mentions` (allowed or not); a post's `hashtags` (how many at most, `ownHashtags`
  first) and `links` (`in-post`, `first-comment`, `never`): a comment never has either.
- `length` (a `comment`, 400 characters by default, today's `isShort`; a `post`); `spelling`
  (`us`, `uk`); `formatting` (short paragraphs, lists, no Unicode bold).

### 4.6 Examples, goals, channels

- `examples`: a ref (content.md, §4.2) or a text, `good` or `bad`, for a pillar or the voice,
  with `why`.
- `goals`: what posting is for and its measure ("40 demo requests a quarter from LinkedIn"),
  read by Insights (content.md, §4.7); `channels`: cadence and notes per channel ("3 a week").
- `designSystem`: the `design-system` assets (content.md, §4.3) that visuals follow.

## 5. A member's strategy

| field | example |
| --- | --- |
| `role`, `expertise` (up to 5) | "Head of Payroll Compliance"; "Egyptian labour law", "social insurance" |
| `facts` | What may be said about them, with its source in their knowledge: "12 years at PwC Cairo" |
| `goals` | Why they post: `thought-leadership`, `hiring`, `sales`, `community` |
| `orgPillars`, `pillars` | The org's pillars they speak to, and their own ("Running payroll with twins at home"), with their shares |
| `voice` | Their own traits (up to 3, as in §4.4), their tone |
| `style` | Words they prefer and avoid, added to the org's; their emoji, hashtags and links where the org's leave them open; their dialect |
| `examples` | Their best posts and comments, as refs, each saying why |
| `instructions` | Anything else, in free text, like today's field (10,000 characters) |

Their knowledge (files, links, folders) stays material that facts come from, never instructions.

## 6. The brief: one merge for every writer

`xsocial_core::strategy::brief(org, member, task)` is pure. It returns the strategy that holds
for one task: `org-post` (an org channel, as `we`), `member-post` (a member's channel, as `i`),
or `comment` and `reply` (engagements on a lead's activity, without the pillars' mix). The org's
is the base; the member's adds to it and fills what it leaves open, never overriding what it
set. Its merge rules, each tested:

- **Lists add up:** words to avoid and prefer, examples, facts (the org's proof points and the
  member's). Org avoids "game-changer", member avoids "ninja" → both are avoided.
- **A value both set is the org's;** one only the member set is theirs. Org `emoji: never`,
  member `free` → `never`. Org hashtags unset, member at most 2 → 2.
- **Voice is that of whose name it goes out under:** the org's on `org-post`; the member's
  traits, tone and `i` on the rest, each part they left empty taken from the org's (no tone of
  their own → Ledgerly's +1, 0, +1, +1).
- **Pillars,** on `member-post`: the member's (the org's they chose, and their own); none chosen
  → the org's.
- **Anything empty on both sides** is left out, and the task's defaults hold (`defaults`:
  today's rules for comments).

The desktop's `strategy.rs` renders it as prompt sections (`section!`) in precedence order, in
place of `knowledge::Instructions` in `engagement.rs`, `assistant.rs` and the composer (content
stage 10): under about 2,000 words, with at most 3 examples, chosen by pillar.

## 7. Every writer, bound

| writer | gets the brief | is checked |
| --- | --- | --- |
| Proposals (`engagement.rs`) | In its system prompt (`comment`, `reply`) | A `selfCheck` per trait, as notes have; `lint` on each choice, a finding treated as a failed self-check |
| The Xsocial agent (`assistant.rs`) | In its system prompt; `get_brief` for another channel's task | `check_text` before it calls a draft done |
| Claude Desktop, Cowork, the extension, any MCP agent | The MCP server's `instructions` (sent at `initialize`) say to call `get_brief` first; every writing tool's description repeats it | The API's `lint`, as below |
| The API | — | Answers each draft and engagement with its `lint` findings, which the screens show |

What needs judgement (traits, tone) is self-checked; what a program can check is linted, in the
API too, so a draft from any agent shows what it misses. Refusing to send one is later (§12).

## 8. Checks and provenance

`xsocial_core::strategy::lint(text, brief)` is pure and runs the same in the API, on the
desktop and in the composer as you type; the platforms' limits stay `publications::problems`'.
Each finding has a kind (`avoided-word`, `preferred-term`, `too-long`, `too-many-hashtags`,
`emoji`, `link`, `mention`) and where it is in the text, in characters.
Checked against Ledgerly's, "Ledgerly is a game-changer 🚀 #payroll #hr #egypt #startups"
gives `avoided-word` "game-changer" at characters 14–26 and `too-many-hashtags`, 4 > 3; its one
emoji passes under `sparing`. Matching ignores case and works on whole words. Arabic is
normalized first (alef forms, tatweel, diacritics), so "تحوّل" matches "تحول".

**Provenance:** each proposal and publication records the strategy versions it was written
with, so the agent can find and rewrite what an older strategy produced.

## 9. Storage and routes

`strategies` (0023): `id`, `org_id`, `member_id` (null for the org's), `number` (from 1), `body`
(a JSON object), `created_by`, `created_at`; each publish adds a version, an unchanged one none,
and members' instructions moved in as their first. JSON, not a table per list: read, saved and
versioned whole, never queried by field. Its schema is core's strict serde types (`text_enum!`
enums, limits as rules), checked by the API on every publish. What is edited autosaves as its
one draft (`strategy_drafts`, 0026), never checked, until published (which drops it) or discarded.

```text
GET|PUT /v1/orgs/<org>/strategy                  the org's (admins publish)
GET     /v1/orgs/<org>/strategy/versions         paged by cursor
GET|PUT|DELETE /v1/orgs/<org>/strategy/draft     what its admins are editing
GET|PUT /v1/orgs/<org>/me/strategy               the member's own (+ /versions, /draft)
GET     /v1/orgs/<org>/members/<id>/strategy     another member's, to read
```

Every member reads every member's strategy (coaching, openness); each writes only theirs, into
which their `member_settings.instructions` moved (and `imports.rs` with it).

## 10. Screens and tools

- **Content → Strategy**, in two views: **Org** (admins edit, members read) and **Mine**. One
  card per part, each a form: list editors, tone sliders, words as chips, examples picked from
  refs. Mine shows what comes from the org's, as the brief merges it. Each card says what it
  lacks; the "Instructions" field leaves Settings for Mine.
- **"See the brief"** shows exactly what Claude reads for a task; **History** lists every
  version with who saved it, a restore and a delete (any but the current; numbers stay).
- **Tools** (MCP and the agent), alike for `org` (admins) and `member` (the user's own), when
  asked: `get_<whose>_strategy` (+ `_versions`, `_draft`), `delete_<whose>_strategy_version`; in
  the one draft, `set_<whose>_strategy_item` / `remove_…_item` (one item), `update_…_draft` (a part), `discard_…_draft`;
  `publish_<whose>_strategy` (a step apart, only when asked); `get_brief`, `check_text`.
- **Guided setup:** "set up our strategy" has the agent read the website, published posts, refs
  and knowledge, then interview the admin a part at a time, saving each once confirmed.

## 11. Learning, never silently

Insights (content.md, §4.7) groups publications by pillar: real mix against shares, and each
one's interaction rate. What a member edits before sending is evidence (as `Truth` treats it):
the agent proposes a change ("you always cut the closing question: drop it from your voice?"),
saved only once accepted.

## 12. Later

- **Guardrails:** rules only the org sets and nothing below it lifts ("never name a competitor",
  "no prices", "a comment never pitches", today's `noPitch`; a member posting about the org says
  they work there), each `block` or `review`, with words `lint` finds. They go on top of §3, and
  the API refuses to schedule or publish a `block`.
- **Latitude:** how far a member may move from the org's tone (0 to 2 per scale: org formal 0,
  latitude 1 → a member picks −1 to +1), the share of their posts off the org's pillars, at
  most how much of them promote the org, and which proof points members may state. The brief
  then clamps the member's voice instead of taking it whole.

## 13. Stages (each building, checked and reviewed on its own)

1. **This plan.**
2. **Core:** the types, their limits, `brief` and `lint`, tested on Ledgerly.
3. **API:** `strategies` (migration numbered when it lands), routes, versions, `instructions`.
4. **Desktop:** `remote/strategy.rs`, `AppState`, commands, tools, the MCP `instructions`.
5. **Writers:** proposals and the agent read the brief; `RULES` split; self-checks and `lint`.
6. **Screens:** Strategy with Org and Mine, the brief's preview, history.
7. **Findings on send:** `lint` on drafts and engagements (after content stage 7); provenance.
8. **Guided setup** by the agent.
9. **Learning:** pillars in Insights (after content stage 9), and suggested changes.

## 14. Open questions

1. **Who drafts for the org's channels?** Any member, until approvals (content.md, §8, q. 2).
2. **Publora's own app and MCP** go around our `lint`; we can only flag one afterwards.
3. **Several brands in one org?** One strategy per org until asked; per-channel overrides later.
4. **Should the audiences rank the leads' activities?** They could write the importance levels.
