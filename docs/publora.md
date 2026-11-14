# Publora keys and accounts

Everything the app makes on social networks goes through Publora: the org's posts, each
member's engagements on their leads' activities, and the advocates' engagements on the org's
posts (docs/advocacy.md). Today an org has one Publora key, and each member picks their LinkedIn
connection in it. This plan lets the org hold many keys, its own and its members', and reads
them as **one list of accounts**: each social account once, however many keys reach it.

## 1. Terms

| Term | What it is |
| --- | --- |
| **key** | A Publora API key brought into the org: the **org's** (an admin's to manage) or a **member's** (theirs). The same key may be brought twice. |
| **account** | One social account connected in Publora (a LinkedIn profile or page, an X account…), by Publora's id, `linkedin-Tz9W5i6ZYG`: **once per org**, reached through one key or several. |
| **owner** | Whose an account is: the **org's** (its page), a **member's** (their own profile), or nobody's yet. It decides whose voice is written in on it (docs/strategy.md, §6). |
| **engaging account** | The LinkedIn account a member's engagements on their leads' activities go out as: one that **their own key** reaches, sent through it. |

```
org Acme
├─ key "Acme" (org's, publishes) ─┬─ Acme (page)   owner: org
│                                 └─ Sara Ali      (the same account, reached three times)
├─ key "Agency" (org's) ──────────┬─ Sara Ali
│                                 └─ Tom Reed      owner: nobody (an advocate, not a member)
├─ key "Sara" (Sara's) ───────────── Sara Ali      owner: Sara ← her engaging account, sent
│                                                  through this key only
└─ key "Mo" (Mo's) ───────────────── Mo Kamal      owner: Mo   ← Mo's engaging account
```

Accounts are unique by Publora's id, which carries the network's own id for the profile, so the
same person connected through two keys is one account. (Checked against Publora's docs in stage
2; the mock reaches one account through two keys to test it.)

## 2. Keys

- **`publora_keys`**: `id`, `org_id`, `member_id` (null for the org's), `name` ("Agency",
  unique per owner), `sealed` and `hint` as every secret (src/cipher.rs, bound to
  `<org>:publora-key:<id>`), `fingerprint` (an HMAC of the key under the API's secret, never
  the key), `publishes`, `status` (`working`, `refused`), `synced_at`, `created_by`, times.
- **Not unique:** a key brought twice is two rows; its accounts are still one each. The second
  is told "the same key as Mo's *Agency*" by the fingerprint, and may go on.
- **Who manages them:** admins add, rename and remove the org's, and remove a member's (someone
  leaving). A member adds, renames and removes their own. Every member sees each key's name,
  owner, hint, status and accounts; no one ever sees a key again once saved.
- **Publishing:** exactly one of the org's keys `publishes` (a partial unique index): the
  publications live in its Publora (docs/content.md), its webhook registered as today. Admins
  move it; a member's key never publishes.
- **Refused:** a 401 from Publora marks the key `refused`, shown in red; its accounts stay
  reached through any other key. Saving it again (a new key value) sets it `working`.
- **Removed:** its rows in `key_accounts` go; an account no key reaches anymore stays, `unreached`.

## 3. Accounts

- **`publora_accounts`**: `id`, `org_id`, `platform_id` (unique per org), `platform`
  (`linkedin`, `x`…), `kind` (`profile`, `page`), `name`, `username`, `picture_url`,
  `reconnect` (Publora's `reconnect_required`), `owner` (`org`, `member`, null) and
  `member_id`, `seen_at`, times. They replace `channel_owners` (0027).
- **`key_accounts`** (`key_id`, `account_id`): which keys reach which account, as each key's
  last sync saw it.
- **Synced from Publora:** each key's `GET /platform-connections`, as it is added, when
  "Refresh" is pressed, and when the accounts are listed if its `synced_at` is past
  `SYNC_EVERY_MINUTES` (10), every key in parallel. A sync adds the accounts it finds, updates
  their names and pictures, and replaces the key's `key_accounts`. A key that fails to sync
  keeps its last list. An account seen by no key is shown `unreached`, never deleted: its owner,
  its advocate and its pace stay for when a key reaches it again.
- **Owners:** an account is at most one member's. A member's are the ones they choose among
  what their own keys reach; admins set the org's (its pages, the profiles on the org's keys)
  and clear a member's (someone leaving). No one makes another key's account theirs.

## 4. The regular workflow

Leads → activities → proposals → schedules, as today, with the sender read from accounts:

- **`member_settings.account_id`** (the engaging account) replaces `publora_platform`. A
  member, an admin acting as a member too, chooses it **only among the LinkedIn profiles their
  own keys reach**: never through the org's keys or another member's. Choosing it makes the
  account theirs; one another member owns is not offered.
- **A lead's engagements go out as its owner's engaging account**, through **the owner's own
  key** that reaches it (the oldest `working` one, when two do). Until they have one, their
  schedules wait, as today without a connection.
- **Keys never stand in for each other.** When Publora refuses the member's key, it is marked
  `refused` and their parts wait for them to save it again, or move to another key of theirs
  reaching the account; they never go out through the org's or anyone else's. When Publora
  refuses the account (to reconnect), the part fails, saying so.
- **Removing their key** (or it no longer reaching the account) leaves them without an engaging
  account: chosen again once a key of theirs reaches one.
- **Paced by account,** not member (`paces` re-keyed to `account_id`): one LinkedIn account,
  one pace, however many keys or roles reach it.

## 5. Advocates

docs/advocacy.md, §3: the candidates are **every LinkedIn profile among the org's accounts**,
across every key, the org's and the members'; an advocate is one account (`advocates.account_id`,
unique). One owned by a member is that member, in their voice; one owned by nobody is written
for by its `about`. Pages are never advocates.

## 6. Moving across

One migration, then a first sync:

1. The org's `publora-key` secret becomes its first key, "Publora", the org's, `publishes`; its
   sealed value moves as it is, its binding kept in a `place` column (`<org>:publora-key`).
2. Each member's `publora_platform` becomes an account they own, reached by that key, and their
   engaging account, **kept from before**: the one exception to §4, it goes on sending through
   the org's key (`member_settings.inherited`) until they choose an account through a key of
   their own, which ends it for good. Each `channel_owners` row becomes its account's owner.
3. `paces` move from each member to their engaging account; `publora_webhooks` to the key.
4. The first listing syncs: names and pictures fill in, other accounts appear, nobody's.

Nothing a member set is lost, and nothing goes out differently until a second key is added.

## 7. Routes and tools

```
GET    /v1/orgs/<org>/publora/keys                 every key: name, owner, hint, status, accounts
POST   /v1/orgs/<org>/publora/keys                 { name, key, owner: "org" | "me" }
PATCH  /v1/orgs/<org>/publora/keys/<id>            { name?, key?, publishes? }
DELETE /v1/orgs/<org>/publora/keys/<id>
POST   /v1/orgs/<org>/publora/keys/<id>/sync       read its accounts now
GET    /v1/orgs/<org>/publora/accounts             the accounts, synced as §3; ?platform=&owner=&key=
PUT    /v1/orgs/<org>/publora/accounts/<id>/owner  { owner: { kind: "org" } | { kind: "member", memberId } | null }
PUT    /v1/orgs/<org>/settings/engaging-account    { accountId }
```

`/channels` stays for the composer: the accounts the publishing key reaches. MCP:
`list_publora_keys`, `add_publora_key`, `remove_publora_key`, `sync_publora_key`,
`list_publora_accounts`, `set_account_owner`, `set_engaging_account` (replacing
`set_publora_key`, `list_publora_connections`, `set_publora_platform`, `set_channel_owner`).
A key's value goes in, never out: tools answer hints.

## 8. Screens (DESIGN.md)

**Settings → Publora**, two lists, every change in place and optimistic:

```
Keys                                                                    (+)
(◆) Acme          Org       sk_pub_4b…5m   3 accounts   ● Working   [Publishes]
(◆) Agency        Org       sk_pub_9q…2c   2 accounts   ● Working
(MK) Mo           Mo Kamal  sk_pub_7t…8a   1 account    ● Refused  ↻

Accounts                                 [Platform ▾] [Owner ▾] [Key ▾]
(AC) Acme          LinkedIn page   Org            Acme
(SA) Sara Ali      LinkedIn        Sara Ali  ✓    Acme, Agency
(TR) Tom Reed      LinkedIn        —              Agency
(MK) Mo Kamal      LinkedIn        Mo Kamal  ✓    Mo            ⚠ Reconnect on Publora
```

- `+` opens a popover: name, key, and for an admin, whose (Org or Me). A row's menu: Rename,
  Replace key, Refresh, Publishes (org's), Remove; `⌘↵` saves, `Esc` closes.
- An account's owner is a picker in its row (admins: anyone; a member: Me or nobody); ✓ marks
  an engaging account; its keys show on hover. `unreached` rows sit greyed at the end.
- **Settings → Publishing → Engaging account** is a picker over the LinkedIn profiles your own
  keys reach, and only those; with no key of yours, it says "Add your Publora key" and the `+`.

## 9. Stages

1. **This plan**, with docs/advocacy.md.
2. **Keys and accounts on the API:** the tables, the migration, sync, the routes, the mock with
   two keys reaching one account; the publisher reading the publishing key from them.
3. **The desktop:** `remote/`, `AppState`, commands and tools, Settings → Publora, the
   engaging-account picker.
4. **Sending by account:** `member_settings.account_id`, paces by account, each member's parts
   sent through their own key only (§4).
5. docs/advocacy.md's stages, on top.

## 10. Open questions

1. **Publications on more than one key:** one publishing key keeps a post group in one Publora;
   publishing on a member's key's accounts would need a key per publication. Later.
2. **A key reaching accounts no one in the org should send as** (an agency's other clients):
   they show as nobody's and are never used unless someone owns them or makes them advocates.
   Should a key instead list only accounts chosen at adding it?
