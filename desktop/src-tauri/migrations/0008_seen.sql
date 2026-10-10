-- When the user first saw an activity in the feed; null while it is new to them. The Activity
-- tab counts the unseen ones, and the feed marks them "New".
ALTER TABLE activities ADD COLUMN seen_at INTEGER;

-- Everything collected before this counts as seen: it was all in the feed already, and marking
-- it new would bury what really is.
UPDATE activities SET seen_at = created_at;

-- The tab's count reads only the unseen ones.
CREATE INDEX activities_unseen ON activities (lead_id) WHERE seen_at IS NULL;
