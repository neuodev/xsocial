-- Boosts (docs/advocacy.md, §4 and §6): a schedule is no longer only a member's part of a
-- proposal. Its target is a proposal (a lead's activity) or one channel's post of a publication
-- (the org's, or a member's own: a CEO's); its sender a member (their identity) or an advocate
-- (their account). One table, one engine: the publisher paces, retries, recovers and cancels
-- both alike.
--
-- D1 cannot alter a `NOT NULL`, so `schedules` is made anew, its rows copied as they are. No
-- CHECK (AGENTS.md): exactly one target and one sender is the model's (models/schedules.rs):
--
-- | target      | columns set                  | sender   | columns set   |
-- | ----------- | ---------------------------- | -------- | ------------- |
-- | a proposal  | proposal_id                  | a member | member_id     |
-- | a post      | publication_id, channel      | advocate | advocate_id   |
CREATE TABLE schedules_next (
    id TEXT PRIMARY KEY,
    org_id TEXT NOT NULL,
    -- The member whose identity sends it, for a lead's part; null for an advocate's.
    member_id TEXT REFERENCES users (id),
    -- The advocate whose account sends it, for a boost's part; null for a member's. Going with
    -- the advocate: what they would have sent is no one's to send.
    advocate_id TEXT REFERENCES advocates (id) ON DELETE CASCADE,
    -- The proposal it carries out, for a lead's part; null for a boost's.
    proposal_id TEXT,
    -- The publication (Publora's post group id) and its channel ("linkedin-Tz9W5i6ZYG") whose
    -- post it engages on, for a boost's part; both null for a lead's.
    publication_id TEXT,
    channel TEXT,
    -- `reaction`, `repost` or `comment`.
    part TEXT NOT NULL,
    -- A reaction's kind: `like`, `celebrate`…; null for the other parts.
    reaction TEXT,
    -- A comment's text; null for the other parts.
    text TEXT,
    -- When it is to be sent, paced by its account.
    due_at INTEGER NOT NULL,
    -- `scheduled`, `sending`, `done`, `failed` or `cancelled` (0010).
    status TEXT NOT NULL,
    engagement_id TEXT,
    -- Why sending it failed, once failed.
    error TEXT,
    -- How many times sending it failed in passing and it went back in the queue (0057).
    attempts INTEGER NOT NULL DEFAULT 0,
    -- The account it went out as, set as it is claimed (0059).
    account TEXT,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    UNIQUE (engagement_id),
    -- A boost's part has no proposal: SQLite checks no key with a null column.
    FOREIGN KEY (org_id, proposal_id) REFERENCES proposals (org_id, id) ON DELETE CASCADE,
    FOREIGN KEY (org_id, engagement_id) REFERENCES engagements (org_id, id)
) STRICT;

INSERT INTO schedules_next
    (id, org_id, member_id, proposal_id, part, reaction, text, due_at, status, engagement_id,
     error, attempts, account, created_at, updated_at)
SELECT id, org_id, member_id, proposal_id, part, reaction, text, due_at, status, engagement_id,
       error, attempts, account, created_at, updated_at
FROM schedules;

DROP TABLE schedules;
ALTER TABLE schedules_next RENAME TO schedules;

-- At most one part of each kind waiting to go out per proposal: approving again keeps it.
CREATE UNIQUE INDEX schedules_open ON schedules (proposal_id, part)
    WHERE status IN ('scheduled', 'sending') AND proposal_id IS NOT NULL;
-- At most one of each part per advocate on a channel's post: planning again keeps it.
CREATE UNIQUE INDEX schedules_boost_open ON schedules (publication_id, channel, advocate_id, part)
    WHERE status IN ('scheduled', 'sending') AND publication_id IS NOT NULL;
-- A member's queue, paced by when each part is due, and their lists by status.
CREATE INDEX schedules_member ON schedules (org_id, member_id, status, due_at);
-- An advocate's queue, the same.
CREATE INDEX schedules_advocate ON schedules (org_id, advocate_id, status, due_at);
-- A proposal's schedules, the earliest made first.
CREATE INDEX schedules_proposal ON schedules (proposal_id, created_at);
-- A publication's boost, by channel.
CREATE INDEX schedules_publication ON schedules (org_id, publication_id, channel);
-- What the publisher sent as an account, by when it was made: its ceiling's count (0059).
CREATE INDEX schedules_account ON schedules (org_id, account, status);
