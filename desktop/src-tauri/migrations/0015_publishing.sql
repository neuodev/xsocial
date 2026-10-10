-- When a queued proposal started being sent to Publora; null otherwise. Setting it is the claim
-- that only one sender holds: the background publisher and "Post now" both claim a comment
-- before sending it, so it cannot go out twice. A comment still claimed when the app starts was
-- cut short mid-send, and may or may not be on LinkedIn: it is marked failed rather than sent
-- again (models::proposals::fail_interrupted).
--
-- Added as a column rather than a new status: a new status needs the table rebuilt, and dropping
-- `proposals` would cascade to its choices.
ALTER TABLE proposals ADD COLUMN publishing_at INTEGER
	CHECK (publishing_at IS NULL OR status = 'queued');
