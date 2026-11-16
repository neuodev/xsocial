-- Cancelled proposals: the user may stop one waiting to be written, or being written, which is
-- then `cancelled` (src/proposals.rs, `cancel_many`), and retrying writes it.
--
-- `proposals` refused the new status, so it is made anew without its CHECKs (AGENTS.md), and
-- `choices` with it. Two tables reference it and would lose their rows to the drop's cascade, so
-- no key points at it while it goes:
-- - `choices` waits in a table with no key (`choices_kept`), then is made anew itself;
-- - each schedule's proposal (`schedules.proposal_id`) waits in `schedule_proposals_kept`,
--   cleared, and is put back on the new table.
--
-- No CHECK, each rule the code's now:
-- - a kind, a status, a suggested reaction and action: core's enums
--   (`xsocial_core::proposals::Kind`, `Status`, `Action`, `engagements::Reaction`);
-- - an error only for a failed one, never blank: the model sets it only as it fails, the route
--   trims it and refuses a blank one (src/proposals.rs, `fail`), the import fills one in;
-- - a suggestion whole or none, none for a reply, its reason never blank: core's
--   `proposals::suggestion`, as it is answered or changed, and the import's `Proposal`;
-- - a lease whole, and only while being written: the model's `lease` sets both, and each change
--   from writing clears both (models/proposals.rs);
-- - a choice in position 1 to 3, with 1 to 1,250 characters: core's `proposals::choices`, and the
--   import's `Choice`; its pick a `bool`.

CREATE TABLE proposals_next (
    id TEXT PRIMARY KEY,
    org_id TEXT NOT NULL,
    activity_id TEXT NOT NULL UNIQUE,
    -- `comment` or `reply`.
    kind TEXT NOT NULL,
    -- `writing`, `written`, `failed` or `cancelled`.
    status TEXT NOT NULL,
    -- Why writing it failed, e.g. "Claude Code is not installed: see Settings".
    error TEXT,
    -- What Claude suggests doing with the post, with why in a line for the user: always a
    -- reaction, then `none` more, a `repost` or a `comment`. Null for a reply.
    suggested_reaction TEXT,
    suggested_action TEXT,
    suggestion_reason TEXT,
    -- The writer's lease: which desktop's writer is writing it, and until when (0004).
    lease_id TEXT,
    lease_until INTEGER,
    -- The versions of the strategies it was written to (0024).
    strategy_id TEXT REFERENCES strategies (id) ON DELETE SET NULL,
    member_strategy_id TEXT REFERENCES strategies (id) ON DELETE SET NULL,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    UNIQUE (org_id, id),
    FOREIGN KEY (org_id, activity_id) REFERENCES activities (org_id, id) ON DELETE CASCADE
) STRICT;

INSERT INTO proposals_next
    (id, org_id, activity_id, kind, status, error, suggested_reaction, suggested_action,
     suggestion_reason, lease_id, lease_until, strategy_id, member_strategy_id, created_at,
     updated_at)
SELECT id, org_id, activity_id, kind, status, error, suggested_reaction, suggested_action,
       suggestion_reason, lease_id, lease_until, strategy_id, member_strategy_id, created_at,
       updated_at
FROM proposals;

-- The choices, kept aside with no key, then dropped.
CREATE TABLE choices_kept AS SELECT * FROM choices;
DROP TABLE choices;

-- Each schedule's proposal, kept aside, then cleared: no schedule names one as it goes.
CREATE TABLE schedule_proposals_kept AS
SELECT id, proposal_id FROM schedules WHERE proposal_id IS NOT NULL;
UPDATE schedules SET proposal_id = NULL WHERE proposal_id IS NOT NULL;

DROP TABLE proposals;
ALTER TABLE proposals_next RENAME TO proposals;

-- Each schedule names its proposal again, on the table made anew, its key checked.
UPDATE schedules
SET proposal_id = (
    SELECT schedule_proposals_kept.proposal_id FROM schedule_proposals_kept
    WHERE schedule_proposals_kept.id = schedules.id)
WHERE id IN (SELECT id FROM schedule_proposals_kept);
DROP TABLE schedule_proposals_kept;

-- Up to three comments (or replies) Claude proposed, one its pick (0004); its key on the
-- proposals made anew.
CREATE TABLE choices (
    id TEXT PRIMARY KEY,
    org_id TEXT NOT NULL,
    proposal_id TEXT NOT NULL,
    position INTEGER NOT NULL,
    text TEXT NOT NULL,
    -- Claude's one-line reason for it, shown under it.
    reason TEXT NOT NULL,
    -- Claude's pick, shown as "MY PICK": 1 for it, else 0.
    pick INTEGER NOT NULL,
    UNIQUE (proposal_id, position),
    FOREIGN KEY (org_id, proposal_id) REFERENCES proposals (org_id, id) ON DELETE CASCADE
) STRICT;

INSERT INTO choices (id, org_id, proposal_id, position, text, reason, pick)
SELECT id, org_id, proposal_id, position, text, reason, pick FROM choices_kept;

DROP TABLE choices_kept;

-- An org's proposals by status, the oldest first: the next one to write.
CREATE INDEX proposals_status ON proposals (org_id, status, created_at, id);
-- At most one pick per proposal.
CREATE UNIQUE INDEX choices_one_pick ON choices (proposal_id) WHERE pick = 1;
