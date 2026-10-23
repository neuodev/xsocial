-- Proposals: for each new post or comment of a lead, what Claude proposes doing with it, written
-- on the desktop of the lead's owner (docs/cloud.md). The desktop's tables of the same names,
-- each with its org. Its `transcripts` table is not here: a proposal's transcript, how Claude
-- wrote it, is one JSON file in R2 (`orgs/<org>/proposals/<proposal>/transcript.json`).

-- One per activity: `comment` on the lead's post, or `reply` to the lead's comment. A revision
-- rewrites its choices rather than adding another.
CREATE TABLE proposals (
    id TEXT PRIMARY KEY,
    org_id TEXT NOT NULL,
    activity_id TEXT NOT NULL UNIQUE,
    kind TEXT NOT NULL CHECK (kind IN ('comment', 'reply')),
    status TEXT NOT NULL CHECK (status IN ('writing', 'written', 'failed')),
    -- Why writing it failed, e.g. "Claude Code is not installed: see Settings".
    error TEXT CHECK (error IS NULL OR length(error) > 0),
    -- What Claude suggests doing with the post, with why in a line for the user: always a
    -- reaction, then `none` more, a `repost` or a `comment`. Null for a reply.
    suggested_reaction TEXT
        CHECK (suggested_reaction IN ('like', 'celebrate', 'support', 'love', 'insightful', 'funny')),
    suggested_action TEXT CHECK (suggested_action IN ('none', 'repost', 'comment')),
    suggestion_reason TEXT CHECK (suggestion_reason IS NULL OR length(suggestion_reason) > 0),
    -- The writer's lease: which desktop's writer is writing it (a token only that writer was
    -- given), and until when it is taken to be at it. Past it, the next writer to ask takes it
    -- over, so a desktop that quit mid-write holds nothing up. Only while it is being written.
    lease_id TEXT,
    lease_until INTEGER,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    CHECK ((status = 'failed') = (error IS NOT NULL)),
    CHECK ((suggested_action IS NULL) = (suggested_reaction IS NULL)),
    CHECK ((suggested_action IS NULL) = (suggestion_reason IS NULL)),
    CHECK (kind = 'comment' OR suggested_action IS NULL),
    CHECK ((lease_id IS NULL) = (lease_until IS NULL)),
    CHECK (status = 'writing' OR lease_id IS NULL),
    UNIQUE (org_id, id),
    FOREIGN KEY (org_id, activity_id) REFERENCES activities (org_id, id) ON DELETE CASCADE
) STRICT;

-- An org's proposals by status, the oldest first: the next one to write.
CREATE INDEX proposals_status ON proposals (org_id, status, created_at, id);

-- Up to three comments (or replies) Claude proposed, one its pick. None for a post Claude
-- suggests no comment on.
CREATE TABLE choices (
    id TEXT PRIMARY KEY,
    org_id TEXT NOT NULL,
    proposal_id TEXT NOT NULL,
    position INTEGER NOT NULL CHECK (position BETWEEN 1 AND 3),
    -- At most the 1,250 characters LinkedIn takes (`xsocial_core::proposals::MAX_CHARS`).
    text TEXT NOT NULL CHECK (length(text) BETWEEN 1 AND 1250),
    -- Claude's one-line reason for it, shown under it.
    reason TEXT NOT NULL,
    -- Claude's pick, shown as "MY PICK": exactly one per proposal, which the API checks when it
    -- stores them; the index below keeps it to at most one.
    pick INTEGER NOT NULL CHECK (pick IN (0, 1)),
    UNIQUE (proposal_id, position),
    FOREIGN KEY (org_id, proposal_id) REFERENCES proposals (org_id, id) ON DELETE CASCADE
) STRICT;

CREATE UNIQUE INDEX choices_one_pick ON choices (proposal_id) WHERE pick = 1;
