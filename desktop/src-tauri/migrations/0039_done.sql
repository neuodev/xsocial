-- The user reviews a lead's activity, not a proposal: the post or comment, what Claude proposes
-- for it, what is scheduled and what was done on LinkedIn, together. Once they have done with it
-- (engaged with it, or chose not to), they mark it done, and it leaves their review. A proposal
-- is only what Claude proposed, so nothing about the user's review is kept on it.
ALTER TABLE activities ADD COLUMN done_at INTEGER;

-- What the user already finished with: an activity whose proposal they declined, or whose
-- proposal went out in full, is done since then. One still queued is not: what it schedules is
-- still to come.
UPDATE activities
SET done_at = (SELECT proposals.updated_at FROM proposals WHERE proposals.activity_id = activities.id)
WHERE id IN (SELECT activity_id FROM proposals WHERE status IN ('declined', 'published'));

-- The activities left to review, newest first.
CREATE INDEX activities_to_review ON activities (occurred_at) WHERE done_at IS NULL;
