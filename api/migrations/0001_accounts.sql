-- Accounts: who can sign in, their sessions, the orgs they belong to and the invitations that
-- bring people in (docs/cloud.md, §3). The API is its own identity provider; no third party
-- holds any of it.
--
-- The desktop's conventions (its migrations/): STRICT tables, millisecond timestamps (INTEGER),
-- UUIDs for ids (TEXT), kebab-case enums with CHECKs. Applied by `wrangler d1 migrations apply`;
-- a migration, once applied anywhere, is never edited: a change is the next one.

-- An account: an email address and a password. Addresses are not verified (no email is ever
-- sent), so an email is only what its owner signs in with; accounts are created only by
-- accepting an invitation.
CREATE TABLE users (
    id TEXT PRIMARY KEY,
    -- Stored as typed but trimmed and lower-cased, so "Jane@Example.com " signs in as
    -- "jane@example.com"; something@something, no more is checked.
    email TEXT NOT NULL UNIQUE CHECK (
        email = lower(trim(email)) AND email LIKE '_%@_%' AND length(email) <= 254
    ),
    -- The Argon2id hash in the PHC string format, which records its own salt and parameters
    -- (src/password.rs): "$argon2id$v=19$m=<memory>,t=<passes>,p=<lanes>$<salt>$<hash>". Never
    -- the password.
    password TEXT NOT NULL CHECK (password LIKE '$argon2id$%'),
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
) STRICT;

-- A signed-in device. Its token goes to the desktop once, at sign-in; only the token's SHA-256
-- is kept, so a leaked database holds no token that works. Ends after 90 days unused
-- (`expires_at`, pushed back on each use), at sign-out, or when the user changes their
-- password or ends it.
CREATE TABLE sessions (
    id TEXT PRIMARY KEY,
    user_id TEXT NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    -- The token's SHA-256, as 64 lower-case hex digits.
    token_hash TEXT NOT NULL UNIQUE CHECK (
        length(token_hash) = 64 AND token_hash NOT GLOB '*[^0-9a-f]*'
    ),
    -- What the device calls itself, for the user's list of sessions: "Jane's MacBook Pro".
    device TEXT NOT NULL CHECK (length(device) BETWEEN 1 AND 100),
    created_at INTEGER NOT NULL,
    used_at INTEGER NOT NULL,
    expires_at INTEGER NOT NULL,
    CHECK (created_at <= used_at AND used_at < expires_at)
) STRICT;

CREATE INDEX sessions_user ON sessions (user_id, used_at);

-- An org: the leads, their activities and everything collected about them belong to one, and
-- its members work them together.
CREATE TABLE orgs (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL CHECK (name = trim(name) AND length(name) BETWEEN 1 AND 100),
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
) STRICT;

-- A user's membership of an org, with their role in it: an admin sets the org's secrets and
-- budget, invites and removes members and reassigns leads; a member works their own leads. Keyed
-- by the pair, so what a member owns (a lead) can reference (org_id, user_id) and so can only be
-- owned by a member of its own org. That an org keeps at least one admin is the API's rule: a
-- CHECK sees only one row.
CREATE TABLE members (
    org_id TEXT NOT NULL REFERENCES orgs (id) ON DELETE CASCADE,
    user_id TEXT NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    role TEXT NOT NULL CHECK (role IN ('admin', 'member')),
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    PRIMARY KEY (org_id, user_id)
) STRICT;

-- The orgs a user belongs to, for their org switcher.
CREATE INDEX members_user ON members (user_id);

-- A one-time code that brings someone in:
--
-- - an org's invitation (`org_id` and `role` set), made by one of its admins: whoever accepts
--   it joins that org with that role;
-- - an account invitation (both null), made by us with scripts/invite.sh: whoever accepts it
--   creates an account, then their first org.
--
-- Only the code's SHA-256 is kept. It works once (`accepted_at`), until `expires_at` (7 days
-- after it was made), unless revoked first (`revoked_at`).
CREATE TABLE invitations (
    id TEXT PRIMARY KEY,
    -- The code's SHA-256, as 64 lower-case hex digits.
    code_hash TEXT NOT NULL UNIQUE CHECK (
        length(code_hash) = 64 AND code_hash NOT GLOB '*[^0-9a-f]*'
    ),
    org_id TEXT REFERENCES orgs (id) ON DELETE CASCADE,
    role TEXT CHECK (role IN ('admin', 'member')),
    -- The admin who made it; null for an account invitation, which we make.
    created_by TEXT REFERENCES users (id),
    created_at INTEGER NOT NULL,
    expires_at INTEGER NOT NULL,
    accepted_by TEXT REFERENCES users (id),
    accepted_at INTEGER,
    revoked_at INTEGER,
    CHECK ((org_id IS NULL) = (role IS NULL)),
    CHECK ((org_id IS NULL) = (created_by IS NULL)),
    CHECK ((accepted_by IS NULL) = (accepted_at IS NULL)),
    CHECK (accepted_at IS NULL OR revoked_at IS NULL),
    CHECK (created_at < expires_at)
) STRICT;

-- An org's invitations, newest first, for its admins' list.
CREATE INDEX invitations_org ON invitations (org_id, created_at) WHERE org_id IS NOT NULL;

-- Failed sign-ins in a row, per email address and per IP, so a password can't be guessed
-- online: after a few, further attempts wait (src/throttle.rs). A successful sign-in clears its
-- address's row; rows with no failure for a day are as good as none.
CREATE TABLE throttles (
    -- "email:jane@example.com" or "ip:203.0.113.7".
    key TEXT PRIMARY KEY CHECK (key GLOB 'email:?*' OR key GLOB 'ip:?*'),
    failures INTEGER NOT NULL CHECK (failures > 0),
    failed_at INTEGER NOT NULL
) STRICT;
