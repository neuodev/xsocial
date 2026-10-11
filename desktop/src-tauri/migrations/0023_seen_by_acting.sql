-- Acting on a proposal (approving, declining, reacting, reposting) now marks the activity it
-- answers as seen (AppState::seen_by_acting). The activities acted on before this still count as
-- new, so they are marked seen here, at the time their proposal last changed. A proposal still
-- being written or waiting for review leaves its activity as it is, and so does one that failed,
-- which may not have been acted on.
UPDATE activities
SET seen_at = (SELECT proposals.updated_at FROM proposals WHERE proposals.activity_id = activities.id)
WHERE seen_at IS NULL
	AND id IN (
		SELECT activity_id FROM proposals
		WHERE status IN ('declined', 'queued', 'published')
			OR reacted_at IS NOT NULL
			OR reposted_at IS NOT NULL
	);
