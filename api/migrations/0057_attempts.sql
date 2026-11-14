-- Retries (docs/advocacy.md, stage 4): how many times each schedule was sent and failed in
-- passing (Publora unreachable, a timeout, its 5xx), which the publisher retries on its own, 5,
-- 15 then 45 minutes later, before failing it (src/publisher.rs, `retry_delay_ms`).
--
-- `schedules` is touched, so it is made anew without its CHECKs (AGENTS.md; SQLite drops none in
-- place), with `attempts`. What they held is the API's to enforce: `part`, `reaction` and
-- `status` are core's enums (`xsocial_core::proposals::Part`, `Reaction`,
-- `xsocial_core::schedules::Status`); a comment's text 1 to 1,250 characters is core's
-- `proposals::MAX_CHARS`, checked as it is scheduled (src/schedules.rs); a reaction's kind, a
-- comment's text, a done schedule's engagement and a failed one's error, each there exactly then,
-- are the model's (models/schedules.rs, `Content`, `fail`, `finish`). Its rows are copied as they
-- are, none sent yet; nothing references it.
CREATE TABLE schedules_next (
    id TEXT PRIMARY KEY,
    org_id TEXT NOT NULL,
    -- The member whose LinkedIn account sends it: the lead's owner who approved it, or whose
    -- settings planned it.
    member_id TEXT NOT NULL REFERENCES users (id),
    proposal_id TEXT NOT NULL,
    -- `reaction`, `repost` or `comment`.
    part TEXT NOT NULL,
    -- A reaction's kind: `like`, `celebrate`…; null for the other parts.
    reaction TEXT,
    -- A comment's text; null for the other parts.
    text TEXT,
    -- When it is to be sent, paced in the member's time zone.
    due_at INTEGER NOT NULL,
    -- `scheduled`, `sending`, `done`, `failed` or `cancelled` (0010).
    status TEXT NOT NULL,
    engagement_id TEXT,
    -- Why sending it failed, once failed.
    error TEXT,
    -- How many times sending it failed in passing and it went back in the queue.
    attempts INTEGER NOT NULL DEFAULT 0,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    UNIQUE (engagement_id),
    FOREIGN KEY (org_id, proposal_id) REFERENCES proposals (org_id, id) ON DELETE CASCADE,
    FOREIGN KEY (org_id, engagement_id) REFERENCES engagements (org_id, id)
) STRICT;

INSERT INTO schedules_next
    (id, org_id, member_id, proposal_id, part, reaction, text, due_at, status, engagement_id,
     error, created_at, updated_at)
SELECT id, org_id, member_id, proposal_id, part, reaction, text, due_at, status, engagement_id,
       error, created_at, updated_at
FROM schedules;

DROP TABLE schedules;
ALTER TABLE schedules_next RENAME TO schedules;

-- At most one part of each kind waiting to go out per proposal: approving again keeps it.
CREATE UNIQUE INDEX schedules_open ON schedules (proposal_id, part)
    WHERE status IN ('scheduled', 'sending');
-- A member's queue, paced by when each part is due, and their lists by status.
CREATE INDEX schedules_member ON schedules (org_id, member_id, status, due_at);
-- A proposal's schedules, the earliest made first.
CREATE INDEX schedules_proposal ON schedules (proposal_id, created_at);
