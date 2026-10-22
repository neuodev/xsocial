-- Schedules: what the app is to send through Publora for a member, and when (docs/cloud.md: each
-- member owns their schedules, sent on their own LinkedIn account). The desktop's table of the
-- same name (its migrations/0036_schedules.sql), with its org and its member. One row per part
-- of an approved proposal, its reaction, repost or comment, with what it sends:
--
--   scheduled ──> sending ──> done
--       │            │
--       └─> cancelled └─> failed
--
--   scheduled  waiting for `due_at`
--   sending    claimed by a sender, which only one holds, so it cannot go out twice
--   done       sent, as `engagement_id`
--   failed     sending failed; `error` says why, e.g. "Publora refused the key"
--   cancelled  no longer to be sent: the member took it back, or made it by hand first
CREATE TABLE schedules (
    id TEXT PRIMARY KEY,
    org_id TEXT NOT NULL,
    -- The member whose LinkedIn account sends it: the lead's owner who approved it, or whose
    -- settings planned it.
    member_id TEXT NOT NULL REFERENCES users (id),
    proposal_id TEXT NOT NULL,
    part TEXT NOT NULL CHECK (part IN ('reaction', 'repost', 'comment')),
    reaction TEXT CHECK (reaction IN ('like', 'celebrate', 'support', 'love', 'insightful', 'funny')),
    -- At most the 1,250 characters LinkedIn takes (`xsocial_core::proposals::MAX_CHARS`).
    text TEXT CHECK (length(text) BETWEEN 1 AND 1250),
    -- When it is to be sent, paced (`xsocial_core::pacing`) in the member's time zone, so a
    -- lead's posts are not engaged with in a burst.
    due_at INTEGER NOT NULL,
    status TEXT NOT NULL
        CHECK (status IN ('scheduled', 'sending', 'done', 'failed', 'cancelled')),
    engagement_id TEXT,
    error TEXT CHECK (length(error) > 0),
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    CHECK ((part = 'reaction') = (reaction IS NOT NULL)),
    CHECK ((part = 'comment') = (text IS NOT NULL)),
    CHECK ((status = 'done') = (engagement_id IS NOT NULL)),
    CHECK ((status = 'failed') = (error IS NOT NULL)),
    UNIQUE (engagement_id),
    FOREIGN KEY (org_id, proposal_id) REFERENCES proposals (org_id, id) ON DELETE CASCADE,
    FOREIGN KEY (org_id, engagement_id) REFERENCES engagements (org_id, id)
) STRICT;

-- At most one part of each kind waiting to go out per proposal: approving again keeps it.
CREATE UNIQUE INDEX schedules_open ON schedules (proposal_id, part)
    WHERE status IN ('scheduled', 'sending');
-- A member's queue, paced by when each part is due, and their lists by status.
CREATE INDEX schedules_member ON schedules (org_id, member_id, status, due_at);
-- A proposal's schedules, the earliest made first.
CREATE INDEX schedules_proposal ON schedules (proposal_id, created_at);

-- The time zone a member's working hours and days are counted in, by its IANA name
-- ("Africa/Cairo"), which the API checks; null until their desktop sets it, counted as UTC.
ALTER TABLE member_settings ADD COLUMN time_zone TEXT CHECK (length(time_zone) > 0);
