-- A lead's LinkedIn headline ("Chief AI Officer @ URCA"), which says what they do, is now taken
-- from what each run collects, when none is known yet (models::leads::remember_headline). Fill
-- it in for the leads already collected, from the newest item stored that is theirs:
--
--   their own post (no target: a repost's author is someone else)  `author.info`
--   their comment (the actor is always the lead)                    `actor.position`
--
-- A headline the page they were added from gave is kept, and a blank one is none.
UPDATE leads
SET headline = (
	SELECT trim(coalesce(
		json_extract(activities.raw, '$.author.info'),
		json_extract(activities.raw, '$.actor.position')
	))
	FROM activities
	WHERE activities.lead_id = leads.id
		AND (
			(activities.kind = 'post' AND activities.target_url IS NULL)
			OR activities.kind = 'comment'
		)
		AND length(trim(coalesce(
			json_extract(activities.raw, '$.author.info'),
			json_extract(activities.raw, '$.actor.position'),
			''
		))) > 0
	ORDER BY activities.created_at DESC
	LIMIT 1
)
WHERE headline IS NULL;
