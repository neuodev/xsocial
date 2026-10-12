-- A lead's LinkedIn headline ("Chief AI Officer @ URCA"), which says what they do, is now kept up
-- to date from what each run collects: the latest one found replaces the one known when it
-- differs (models::leads::remember_headline). Bring the leads already collected up to date the
-- same way, from the newest item stored that is theirs:
--
--   their own post (no target: a repost's author is someone else)  `author.info`
--   their comment (the actor is always the lead)                    `actor.position`
--
-- A lead with no such item keeps the headline they have; a blank one counts as none.
WITH latest AS (
	SELECT leads.id AS lead_id, (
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
		ORDER BY coalesce(activities.occurred_at, 0) DESC, activities.created_at DESC
		LIMIT 1
	) AS headline
	FROM leads
)
UPDATE leads
SET headline = (SELECT headline FROM latest WHERE latest.lead_id = leads.id)
WHERE (SELECT headline FROM latest WHERE latest.lead_id = leads.id) IS NOT NULL
	AND headline IS NOT (SELECT headline FROM latest WHERE latest.lead_id = leads.id);
