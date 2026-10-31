-- A pull request's changed files in the order to read them (docs/pulls.md, §3.2): each row one
-- build, a diff, of one PR at one head commit (xsocial_core::diffs). Its files, as GitHub listed
-- them when it started, are kept in R2 (`orgs/<org>/diffs/<id>.json`), too big for a row; here,
-- the repository's layers it copied (so editing them later leaves it as it was), who builds it
-- and under which lease, and once built, its groups: each layer's files in order, with why each
-- changed. Removing the repository takes its diffs with it.
--
-- | number | head    | status     | started_by | lease_until | attempts | groups        |
-- | ------ | ------- | ---------- | ---------- | ----------- | -------- | ------------- |
-- | 118    | 9f3c…   | superseded | jane       | null        | 1        | null          |
-- | 118    | 9f3c…   | building   | omar       | 1793379600000 | 1      | null          |
-- | 117    | 1d5f…   | built      | jane       | null        | 1        | [{"layer"…}]  |
CREATE TABLE diffs (
    id TEXT PRIMARY KEY,
    org_id TEXT NOT NULL,
    repository_id TEXT NOT NULL,
    -- The pull request's number on its repository: 118 for acme/app#118.
    number INTEGER NOT NULL CHECK (number > 0),
    -- The commits it read, as GitHub names them: the branch's head, and what it merges into.
    head_sha TEXT NOT NULL CHECK (length(head_sha) BETWEEN 7 AND 64),
    base_sha TEXT NOT NULL CHECK (length(base_sha) BETWEEN 7 AND 64),
    -- xsocial_core::diffs::Status.
    status TEXT NOT NULL
        CHECK (status IN ('waiting', 'building', 'built', 'failed', 'superseded')),
    -- The member whose desktops build it; kept as they leave the org, as an issue's maker is.
    started_by TEXT NOT NULL REFERENCES users (id),
    -- The lease it is built under, its fencing token: set exactly while it is building, so a
    -- desktop's write guarded by it lands only while that very lease holds (models/diffs.rs).
    lease_id TEXT,
    -- Until when it is held, when its desktop was last heard from, and the device's name ("Ahmed's
    -- MacBook"): set by the first lease, kept after for who built it.
    lease_until INTEGER,
    heard_at INTEGER,
    leased_on TEXT CHECK (length(leased_on) BETWEEN 1 AND 100),
    -- How many leases it was built under, at most 3 (core's `MAX_ATTEMPTS`).
    attempts INTEGER NOT NULL DEFAULT 0 CHECK (attempts BETWEEN 0 AND 3),
    -- The repository's layers when it started, in order: `[{"id", "name", "description"}]`.
    layers TEXT NOT NULL CHECK (json_valid(layers) AND json_type(layers) = 'array'),
    -- Once built, its groups, each layer's files in order then Other's:
    -- `[{"layer": "<id>" or null, "files": [{"path", "why"}]}]`.
    groups TEXT CHECK (json_valid(groups) AND json_type(groups) = 'array'),
    -- How many files its snapshot holds, and whether GitHub listed only its first 3,000.
    files INTEGER NOT NULL CHECK (files BETWEEN 0 AND 3000),
    truncated INTEGER NOT NULL DEFAULT 0 CHECK (truncated IN (0, 1)),
    -- Why it couldn't be built, set exactly while it is failed.
    error TEXT CHECK (length(error) BETWEEN 1 AND 2000),
    -- The diff that took its place when a member started over, set exactly while it is
    -- superseded. No foreign key: both go together, with their repository.
    superseded_by TEXT,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL CHECK (updated_at >= created_at),
    CHECK ((lease_id IS NOT NULL) = (status = 'building')),
    CHECK ((groups IS NOT NULL) = (status = 'built')),
    CHECK ((error IS NOT NULL) = (status = 'failed')),
    CHECK ((superseded_by IS NOT NULL) = (status = 'superseded')),
    FOREIGN KEY (org_id, repository_id) REFERENCES repositories (org_id, id) ON DELETE CASCADE,
    UNIQUE (org_id, id)
) STRICT;

-- One diff being built, or waiting to be, per pull request: starting over supersedes it first,
-- in the same batch (models/diffs.rs, `start`).
CREATE UNIQUE INDEX diffs_active ON diffs (org_id, repository_id, number)
    WHERE status IN ('waiting', 'building');

-- A pull request's diffs, newest first.
CREATE INDEX diffs_pull ON diffs (org_id, repository_id, number, created_at);

-- The diffs a member's desktops lease, oldest first.
CREATE INDEX diffs_starter ON diffs (org_id, started_by, status, created_at);
