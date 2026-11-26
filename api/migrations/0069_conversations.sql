-- Chat's conversations (docs/chat.md, §3): an org's channels and DMs, and who is in each. The
-- messages come with their own migration.
--
-- This migration does three things:
--
-- 1. It creates `conversations`, one row for each channel or DM.
-- 2. It creates `conversation_members`, one row for each member in one.
-- 3. It makes `#general` for every org there is, with every member of each in it, as a new org
--    gets it as it is made, and a new member as they join (src/orgs.rs, src/accounts.rs).
--
-- No table here has a CHECK (AGENTS.md): the code decides what each value may be (core's
-- `conversations`). D1 runs the whole file in one transaction, so if any step fails, none of it
-- is applied.


-- --- 1. Conversations ---------------------------------------------------------------------------
--
-- A channel has a name, maybe a topic, and an access; a DM has none of them, and is found by its
-- members instead (`direct_key`). For example:
--
-- | kind    | name    | topic              | access  | direct_key | archived_at   |
-- | ------- | ------- | ------------------ | ------- | ---------- | ------------- |
-- | channel | general | null               | public  | null       | null          |
-- | channel | sales   | Deals this quarter | private | null       | null          |
-- | direct  | null    | null               | null    | u1,u3      | null          |
--
-- The org deleted, its conversations go with it.
CREATE TABLE conversations (
    id TEXT PRIMARY KEY,
    org_id TEXT NOT NULL REFERENCES orgs (id) ON DELETE CASCADE,
    -- `channel` or `direct` (core's `ConversationKind`).
    kind TEXT NOT NULL,
    -- A channel's name, without its `#` (core's `make_channel_name`), unique in its org; null for
    -- a DM. `general` is the org's own, never renamed, left or archived.
    name TEXT,
    -- What a channel is for, at most 250 characters; null for a DM, or a channel with none.
    topic TEXT,
    -- `public` or `private` (core's `ChannelAccess`); null for a DM.
    access TEXT,
    -- A DM's members' ids, sorted and joined by `,` (core's `make_direct_key`), unique in its
    -- org: the one place the same people's DM is found. Null for a channel.
    direct_key TEXT,
    -- The member who made the channel, or first opened the DM; kept as they leave the org.
    created_by TEXT NOT NULL REFERENCES users (id),
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    -- When it was archived: read still, written no more. Null while it is open.
    archived_at INTEGER,
    UNIQUE (org_id, id)
) STRICT;

-- An org's channels by name, each name once.
CREATE UNIQUE INDEX conversations_name ON conversations (org_id, name) WHERE name IS NOT NULL;

-- An org's DMs by their members, each set of members once.
CREATE UNIQUE INDEX conversations_direct_key ON conversations (org_id, direct_key)
    WHERE direct_key IS NOT NULL;


-- --- 2. Members ---------------------------------------------------------------------------------
--
-- Who is in each conversation: a channel's who joined it or were added, a DM's who it is between.
-- A member leaving the org (their `members` row deleted) leaves every conversation with it; the
-- conversation deleted, its members go with it.
CREATE TABLE conversation_members (
    org_id TEXT NOT NULL,
    conversation_id TEXT NOT NULL,
    member_id TEXT NOT NULL,
    joined_at INTEGER NOT NULL,
    PRIMARY KEY (conversation_id, member_id),
    FOREIGN KEY (org_id, conversation_id) REFERENCES conversations (org_id, id) ON DELETE CASCADE,
    FOREIGN KEY (org_id, member_id) REFERENCES members (org_id, user_id) ON DELETE CASCADE
) STRICT;

-- The conversations a member is in, for their sidebar.
CREATE INDEX conversation_members_member ON conversation_members (org_id, member_id);


-- --- 3. #general for every org ------------------------------------------------------------------
--
-- Each org's `#general`, public, made as the org was (its `created_at`) by its earliest admin,
-- with a new version 4 UUID: 32 random hex digits laid out 8-4-4-4-12, its version digit `4` and
-- its variant digit one of `8`, `9`, `a`, `b`, as src/random.rs makes them.
INSERT INTO conversations (id, org_id, kind, name, topic, access, direct_key, created_by,
                           created_at, updated_at, archived_at)
SELECT lower(hex(randomblob(4))) || '-' || lower(hex(randomblob(2))) || '-4'
           || substr(lower(hex(randomblob(2))), 2) || '-'
           || substr('89ab', 1 + abs(random() % 4), 1) || substr(lower(hex(randomblob(2))), 2)
           || '-' || lower(hex(randomblob(6))),
       orgs.id, 'channel', 'general', NULL, 'public', NULL,
       (SELECT members.user_id FROM members
        WHERE members.org_id = orgs.id AND members.role = 'admin'
        ORDER BY members.created_at, members.user_id LIMIT 1),
       orgs.created_at, orgs.created_at, NULL
FROM orgs
WHERE EXISTS (SELECT 1 FROM members WHERE members.org_id = orgs.id AND members.role = 'admin');

-- Every member in their org's `#general`, joined as they joined the org.
INSERT INTO conversation_members (org_id, conversation_id, member_id, joined_at)
SELECT conversations.org_id, conversations.id, members.user_id, members.created_at
FROM conversations JOIN members ON members.org_id = conversations.org_id
WHERE conversations.kind = 'channel' AND conversations.name = 'general';
