-- When a run's desktop was last heard from: set as it starts, and again with each report that
-- pushes its lease back (models/runs.rs, `renew`). A run whose lease ran out ends at this moment,
-- not when it is found out, so a desktop that quit at 22:41 leaves a run that ended at 22:41,
-- however late the next read comes.
--
-- | started_at | last report | heard_at | lease_until | next read      | finished_at |
-- | ---------- | ----------- | -------- | ----------- | -------------- | ----------- |
-- | 22:26      | 22:41       | 22:41    | 22:56       | 08:00 next day | 22:41       |
--
-- Runs from before this were last heard a lease (15 minutes) before their lease ends.
ALTER TABLE runs ADD COLUMN heard_at INTEGER CHECK (heard_at >= started_at);
UPDATE runs SET heard_at = max(started_at, lease_until - 15 * 60 * 1000);
