-- Invitations made out to one person: each names the email its account is created with (or,
-- for someone who already has an account, signs in with), so whoever holds the code only adds
-- a password. And their codes are 5 digits, "48213", short enough to read out.
--
-- A 5-digit code is one of 100,000, so it can't be unique for good, as 0001's was: once used,
-- revoked or expired, a code may be drawn again. It is unique among the open invitations
-- instead, which `invitations().add` keeps (an open invitation's code is never drawn twice), and
-- a lookup finds the open one first (`by_code`). Guessing is held back per IP (`code:` throttles,
-- src/throttle.rs), and a code works once, for 7 days, for its email only.
--
-- SQLite can't change a table's columns or CHECKs in place, so the table is made anew and the
-- accepted invitations copied over, with the email of whoever accepted them. The open ones,
-- with 22-character codes and no email, aren't: no released app made any, and their holders
-- ask for a new one. Nothing references invitations, so dropping it is safe with foreign keys
-- on, as D1 always has them.
CREATE TABLE invitations_next (
    id TEXT PRIMARY KEY,
    -- The code's SHA-256, as 64 lower-case hex digits.
    code_hash TEXT NOT NULL CHECK (
        length(code_hash) = 64 AND code_hash NOT GLOB '*[^0-9a-f]*'
    ),
    -- Who it is for: the account it creates, or the account that may accept it. Trimmed and
    -- lower-cased, as users.email is.
    email TEXT NOT NULL CHECK (
        email = lower(trim(email)) AND email LIKE '_%@_%' AND length(email) <= 254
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

INSERT INTO invitations_next (id, code_hash, email, org_id, role, created_by, created_at,
                              expires_at, accepted_by, accepted_at, revoked_at)
SELECT invitations.id, invitations.code_hash, users.email, invitations.org_id, invitations.role,
       invitations.created_by, invitations.created_at, invitations.expires_at,
       invitations.accepted_by, invitations.accepted_at, invitations.revoked_at
FROM invitations JOIN users ON users.id = invitations.accepted_by;

DROP TABLE invitations;
ALTER TABLE invitations_next RENAME TO invitations;

-- An org's invitations, newest first, for its admins' list.
CREATE INDEX invitations_org ON invitations (org_id, created_at) WHERE org_id IS NOT NULL;
-- A code's invitations, for looking one up and for drawing a code no open one has.
CREATE INDEX invitations_code ON invitations (code_hash, created_at);

-- Throttles count failed code attempts too, per IP: "code:203.0.113.7". Made anew for the CHECK,
-- as above; its rows only say who must wait, so they are copied as they are.
CREATE TABLE throttles_next (
    -- "email:jane@example.com", "ip:203.0.113.7" or "code:203.0.113.7".
    key TEXT PRIMARY KEY CHECK (key GLOB 'email:?*' OR key GLOB 'ip:?*' OR key GLOB 'code:?*'),
    failures INTEGER NOT NULL CHECK (failures > 0),
    failed_at INTEGER NOT NULL
) STRICT;

INSERT INTO throttles_next (key, failures, failed_at) SELECT key, failures, failed_at FROM throttles;
DROP TABLE throttles;
ALTER TABLE throttles_next RENAME TO throttles;
