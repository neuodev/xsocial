-- A lead's profile picture, shown beside their name. LinkedIn signs its picture links and they
-- expire after a few weeks, so unlike the name, every scrape that finds one replaces it
-- (models::leads::remember_picture), and the window falls back to initials if it has expired.
ALTER TABLE leads ADD COLUMN picture_url TEXT;

-- Fill it in for the leads already collected, from the newest comment or reaction stored for
-- them: both actors are asked for one profile, so their `actor` is always the lead. Posts are
-- left out, as a repost's author is someone else; the next run reads them properly.
UPDATE leads
SET picture_url = (
	SELECT json_extract(activities.raw, '$.actor.picture.url')
	FROM activities
	WHERE activities.lead_id = leads.id
		AND activities.kind IN ('comment', 'reaction')
		AND json_extract(activities.raw, '$.actor.picture.url') IS NOT NULL
	ORDER BY activities.created_at DESC
	LIMIT 1
);
