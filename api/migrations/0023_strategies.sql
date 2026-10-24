-- Strategies (docs/strategy.md): the org's, and each member's on it, the one source of what is
-- written for the org and its members. Each is a JSON document whose shape is packages/core's
-- (`strategy::org::Strategy`, `strategy::member::MemberStrategy`), checked by the API on every
-- save, and kept whole: a strategy is read, saved and versioned whole, never queried by field.
-- Every save adds a version, numbered from 1; the latest is the strategy.
CREATE TABLE strategies (
    id TEXT PRIMARY KEY,
    org_id TEXT NOT NULL REFERENCES orgs (id) ON DELETE CASCADE,
    -- The member whose strategy it is; null for the org's own.
    member_id TEXT,
    number INTEGER NOT NULL CHECK (number >= 1),
    -- A JSON object: `{}` is an empty strategy.
    body TEXT NOT NULL CHECK (json_valid(body) AND json_type(body) = 'object'),
    -- Who saved it: an admin for the org's, the member for theirs.
    created_by TEXT NOT NULL REFERENCES users (id),
    created_at INTEGER NOT NULL,
    -- A member's goes with their membership; the org's (member null) is not checked here.
    FOREIGN KEY (org_id, member_id) REFERENCES members (org_id, user_id) ON DELETE CASCADE
) STRICT;

-- Each strategy's versions, each number once: the org's (member null) and each member's apart.
-- `coalesce`, as a UNIQUE index takes two nulls for different values.
CREATE UNIQUE INDEX strategies_number ON strategies (org_id, coalesce(member_id, ''), number);

-- What a member wrote as instructions becomes their strategy's first version, its
-- `instructions`: `{"instructions": "Write as me."}`, saved by them when they last changed their
-- settings. The id, a version 4 UUID as random::id makes one: 8-4-4-4-12 hex digits, the 13th
-- "4", the 17th one of 8, 9, a, b.
INSERT INTO strategies (id, org_id, member_id, number, body, created_by, created_at)
SELECT
    lower(
        hex(randomblob(4)) || '-' || hex(randomblob(2)) || '-4' || substr(hex(randomblob(2)), 2)
        || '-' || substr('89ab', 1 + abs(random()) % 4, 1) || substr(hex(randomblob(2)), 2)
        || '-' || hex(randomblob(6))
    ),
    org_id,
    member_id,
    1,
    json_object('instructions', instructions),
    member_id,
    updated_at
FROM member_settings
WHERE instructions IS NOT NULL;

-- Kept there alone from now on.
ALTER TABLE member_settings DROP COLUMN instructions;
