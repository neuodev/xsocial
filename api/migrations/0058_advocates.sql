-- The org's advocates (docs/advocacy.md, §3): LinkedIn accounts of the org's people, chosen
-- from every account its Publora keys reach (`publora_accounts`), once each, to engage on the
-- org's publications, each with what they commit to. A member advocate is an account a member
-- owns (`channel_owners`); anyone else is written for by `about`. An account no key reaches
-- anymore keeps its advocate.
--
-- No CHECK (AGENTS.md): src/advocates.rs keeps each part 0 or 1, at least one on, and `about`
-- within its length.
CREATE TABLE advocates (
    id TEXT PRIMARY KEY,
    org_id TEXT NOT NULL REFERENCES orgs (id) ON DELETE CASCADE,
    account_id TEXT NOT NULL REFERENCES publora_accounts (id) ON DELETE CASCADE,
    -- What they commit to on each of the org's posts, 1 or 0: a reaction, a comment, a repost.
    reacts INTEGER NOT NULL DEFAULT 1,
    comments INTEGER NOT NULL DEFAULT 1,
    reposts INTEGER NOT NULL DEFAULT 1,
    -- Who they are and how they write, for their comments ("Head of Sales; short, warm, no
    -- emoji"); null when nobody said.
    about TEXT,
    -- When they were paused (on leave: out of new boosts); null while active.
    paused_at INTEGER,
    -- Who chose them, and when; who last changed what they commit to, and when.
    created_by TEXT NOT NULL,
    updated_by TEXT NOT NULL,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    UNIQUE (org_id, account_id)
) STRICT;
