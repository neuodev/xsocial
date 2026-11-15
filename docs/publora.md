# Publora keys and accounts

Everything the app makes on social networks goes through Publora: the org's posts, each
member's engagements on their leads' activities, and the advocates' engagements on the org's
posts (docs/advocacy.md). Today an org has one Publora key, and each member picks their LinkedIn
connection in it. This plan lets the org hold many keys, and reads them as **one list of
accounts**: each social account once, however many keys reach it. A member picks one of them as
their **identity**, the account they engage as.

## 1. Terms

| Term | What it is |
| --- | --- |
| **key** | A Publora API key of the org's, brought by an admin. Every key is the org's; the same key may be brought twice. |
| **account** | One social account connected in Publora (a LinkedIn profile or page, an X account…), by Publora's id, `linkedin-Tz9W5i6ZYG`: **once per org**, reached through one key or several. |
| **owner** | Whose an account is: the **org's** (its page), a **member's** (their own profile), or nobody's yet. It decides whose voice is written in on it (docs/strategy.md, §6). |
| **identity** | The LinkedIn account a member's engagements on their leads' activities go out as: any of the org's LinkedIn profiles, through any key, at most one member's. |

```
org Acme
├─ key "Acme" (publishes) ──┬─ Acme (page)   owner: org
│                           └─ Sara Ali      owner: Sara ← Sara's identity
├─ key "Agency" ────────────┬─ Sara Ali      (the same account, reached twice)
│                           ├─ Mo Kamal      owner: Mo   ← Mo's identity
│                           └─ Tom Reed      owner: nobody (an advocate, not a member)
└─ key "Agency" (again) ───── (the same key brought twice: its accounts are still one each)
```

Accounts are unique by Publora's id, so the same person connected through two keys is one
account. Publora's docs say only "Unique ID in format `platform-id`"; that its suffix is the
network's own id (`Tz9W5i6ZYG` reads as LinkedIn's member id), the same in every workspace, is
unverified: to be checked by connecting one profile in two Publora workspaces. The mock reaches
one account through two keys to test it.

## 2. Keys

- **`publora_keys`**: `id`, `org_id`, `name` ("Agency", unique per org whatever its case),
  `sealed`, `hint` and `place` as every secret (src/cipher.rs, bound to
  `<org>:publora-key:<id>`), `publishes`, `created_by`, times; `status` (`working`, `refused`)
  and `synced_at` come with accounts. No `CHECK` (AGENTS.md): the API enforces every value.
- **The org's, all of them:** admins bring, rename, replace and remove them; every member sees
  each one's name, hint, status and accounts; no one ever sees a key again once saved.
- **Not unique:** a key brought twice is two rows; its accounts are still one each. Bringing it
  answers which of the org's keys it is the same as (each opened to compare), and keeps it.
- **Publishing:** one key `publishes` (a partial unique index): the publications live in its
  Publora (docs/content.md), its webhook registered as today. The org's first key publishes;
  admins move it to another.
- **Refused:** a 401 from Publora marks the key `refused`, shown in red; its accounts stay
  reached through any other key. Saving it again (a new value) sets it `working`.
- **Removed:** its rows in `key_accounts` go; an account no key reaches anymore stays, `unreached`.

## 3. Accounts

- **`publora_accounts`** (0056): `id`, `org_id`, `platform_id` (unique per org), `platform`
  (`linkedin`, `twitter`…), `name`, `username`, `picture_url`, `profile_url`,
  `connection_status` (Publora's: `active`, `reconnect_required`), `seen_at`, times. Publora
  doesn't tell a page from a profile, so no `kind` until it does. **Owners stay in
  `channel_owners`** (0027), by the same Publora id: its member foreign key takes a leaving
  member's rows with them, which a member column on accounts could not.
- **`key_accounts`** (`key_id`, `account_id`): which keys reach which account, as each key's
  last sync saw it.
- **Synced from Publora:** each key's `GET /platform-connections`, as it is added, when
  "Refresh" is pressed, and when the accounts are listed if its `synced_at` is past
  `SYNC_EVERY_MINUTES` (10), every key in parallel. A sync adds the accounts it finds, updates
  their names and pictures, and replaces the key's `key_accounts`. A key that fails to sync
  keeps its last list. An account seen by no key is shown `unreached`, never deleted: its owner,
  its advocate and its pace stay for when a key reaches it again.
- **Owners:** an account is at most one member's. A member takes a free one as theirs (picking
  it as their identity takes it) or lets theirs go; admins set any account's owner, the org's
  pages included, and clear a member's (someone leaving).

## 4. The regular workflow

Leads → activities → proposals → schedules, as today, with the sender read from accounts:

- **The identity is `member_settings.publora_platform`**, the account's Publora id, unique per
  org, so desktops from before keys keep reading and choosing it. A member, an admin acting as a
  member too, picks it among **every LinkedIn profile of the org's accounts, through any key**,
  that is free or theirs; picking it makes the account theirs, and one the org or another member
  owns is refused (409, "This account is another member's"). No key's change forgets it.
- **A lead's engagements go out as its owner's identity.** Until they have one that a working
  key reaches, their schedules wait, as today without a connection.
- **Which key sends:** any `working` key reaching the account, the publishing key first, then
  the oldest. When Publora refuses the key (401), it is marked `refused` and the part is tried
  at once on the next key reaching the account; when it refuses the account (to reconnect), the
  part fails, saying so. No key reaching it, or every one refused: the part waits.
- **Paced by account,** not member (0059: `paces` keyed by the account's Publora id, each part
  claimed recording the account it goes out as): LinkedIn limits an account, so a member and an
  advocate sending as it share its pause, gaps and ceiling, and a pace stays with its account as
  its owner changes. A member's daily limit per lead stays theirs.

## 5. Advocates

docs/advocacy.md, §3: the candidates are **every LinkedIn profile among the org's accounts**,
across every key; an advocate is one account (`advocates.account_id`, unique). One owned by a
member is that member, in their voice; one owned by nobody is written for by its `about`. Pages
are never advocates.

## 6. Moving across

One migration a stage, then a first sync:

1. The org's `publora-key` secret becomes its first key, "Publora", `publishes`; its sealed
   value moves as it is, its binding kept in its `place` (`<org>:publora-key`). (Stage 2a.)
2. Each member's `publora_platform` becomes an account they own, reached by that key; each
   `channel_owners` row becomes its account's owner. (Stage 2b.)
3. That account is their identity as it was, `publora_platform`; an account no synced key
   reaches yet sends through the publishing key, as it always did. (Stage 4.)
4. The first listing syncs: names and pictures fill in, other accounts appear, nobody's.

Nothing a member set is lost, and nothing goes out differently until a second key is added.

## 7. Routes and tools

```
GET    /v1/orgs/<org>/publora/keys                 every key: name, hint, status, accounts
POST   /v1/orgs/<org>/publora/keys                 { name, key }                       (admins)
PUT    /v1/orgs/<org>/publora/keys/<id>            { name?, key?, publishes? }         (admins)
DELETE /v1/orgs/<org>/publora/keys/<id>                                                (admins)
POST   /v1/orgs/<org>/publora/keys/<id>/sync       read its accounts now
GET    /v1/orgs/<org>/publora/accounts             the accounts, synced as §3; ?platform=&key=
PUT    /v1/orgs/<org>/publora/accounts/<id>/owner  { owner: { kind: "org" } | { kind: "member", memberId } | null }
PUT    /v1/orgs/<org>/me/settings                  { publoraPlatform: "linkedin-…" }: the identity
```

`/channels` stays for the composer, still read live from the publishing key's Publora (and the
mock with no key) until the desktop moves to accounts in stage 3. `PUT` and `DELETE
/secrets/publora-key` stay for desktops from before keys: the publishing key's value, replaced
or brought as the first, and removed. MCP (mcp/publora.rs): `list_publora_keys`,
`add_publora_key`, `update_publora_key`, `remove_publora_key`, `sync_publora_key`,
`list_publora_accounts`, `set_publora_account_owner`; `set_publora_platform` sets the identity
among them (its name kept for the agents using it). A key's value goes in, never out: tools
answer hints.

## 8. Screens (DESIGN.md)

**Settings → Publora**, two lists, every change in place and optimistic:

```
Keys                                                         (+)
(◆) Acme       sk_pub_4b…5m   3 accounts   ● Working   [Publishes]
(◆) Agency     sk_pub_9q…2c   3 accounts   ● Working
(◆) Agency 2   sk_pub_9q…2c   3 accounts   ● Refused  ↻

Accounts                          [Platform ▾] [Owner ▾] [Key ▾]
(AC) Acme          LinkedIn page   Org            Acme
(SA) Sara Ali      LinkedIn        Sara Ali  ✓    Acme, Agency
(MK) Mo Kamal      LinkedIn        Mo Kamal  ✓    Agency        ⚠ Reconnect on Publora
(TR) Tom Reed      LinkedIn        —              Agency
```

- `+` (admins) opens a popover: name and key, saying which key it is the same as. A row's menu:
  Rename, Replace key, Refresh, Publishes, Remove; `⌘↵` saves, `Esc` closes.
- An account's owner is a picker in its row (admins: anyone; a member: Me or nobody); ✓ marks
  an identity; its keys show on hover. `unreached` rows sit greyed at the end.
- **Settings → Publishing → Your LinkedIn account** is a picker over the org's LinkedIn
  profiles, free or yours, from every key; the key field it had moved to Settings → Publora.

## 9. Stages

1. **This plan**, with docs/advocacy.md.
2. **Keys and accounts on the API:** 2a, the keys (table, migration, routes, the old secret
   routes on the publishing key, the publisher reading it); 2b, the accounts (tables, sync, the
   mock with two keys reaching one account, owners, `/channels` read from them).
3. **The desktop:** `remote/`, `AppState`, commands and tools, Settings → Publora.
4. **Sending by account:** 4a, the API (identities claimed as chosen, the key chosen as §4, a
   refused key falling through to the next, no key's change forgetting them); 4b, the desktop's
   identity picker over the org's accounts.
5. docs/advocacy.md's stages, on top.

## 10. Open questions

1. **Publications on more than one key:** one publishing key keeps a post group in one Publora;
   publishing on another key's accounts would need a key per publication. Later.
2. **A key reaching accounts no one in the org should send as** (an agency's other clients):
   they show as nobody's and are never used unless someone owns them or makes them advocates.
   Should a key instead list only accounts chosen at adding it?
