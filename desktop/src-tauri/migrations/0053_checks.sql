-- Runs check each lead on its own, in an order (src/priority.rs), until a daily budget in US
-- dollars is spent, rather than every lead at once within a budget in items per run, which Apify
-- turned into a cap in dollars that its charge for each profile without posts used up before
-- most leads were reached.

-- The settings table again, allowing the daily budget: what all runs together may spend on Apify
-- a day, in whole US cents, "200" for $2.00, so no rounding of fractions of a cent is involved.
-- Its value is digits only.
CREATE TABLE settings_next (
	key TEXT PRIMARY KEY
		CHECK (key IN (
			'apify-token', 'launch-at-login', 'publora-key', 'publora-platform', 'instructions',
			'collect-comments', 'posts-budget', 'comments-budget', 'auto-react', 'auto-repost',
			'advanced', 'auto-run', 'daily-limit', 'scheduling', 'model', 'effort',
			'importance-high', 'importance-medium', 'importance-low', 'daily-budget'
		)),
	value TEXT NOT NULL,
	CHECK (key <> 'model' OR value IN (
		'claude-sonnet-5-5', 'claude-opus-5-5', 'claude-fable-5-1', 'claude-haiku-5-5'
	)),
	CHECK (key <> 'effort' OR value IN ('low', 'medium', 'high', 'xhigh', 'max')),
	CHECK (key <> 'daily-budget' OR (length(value) > 0 AND value NOT GLOB '*[^0-9]*'))
) STRICT;

INSERT INTO settings_next (key, value) SELECT key, value FROM settings;

DROP TABLE settings;

ALTER TABLE settings_next RENAME TO settings;

-- How much the user cares about a tag's posts, to check first the leads who post them: 0 for the
-- tag ranked highest, 1 for the next, and so on; null for a tag not ranked. Two tags cannot share
-- a place.
--
--   Funding  0
--   Hiring   1
--   Event    null
ALTER TABLE tags ADD COLUMN priority INTEGER CHECK (priority >= 0);

CREATE UNIQUE INDEX tags_priority ON tags (priority) WHERE priority IS NOT NULL;

-- When the lead's latest post was looked up, however old: a fresh lead's first check asks for it,
-- so a lead with no post after it is known never to have posted. Null until then.
ALTER TABLE leads ADD COLUMN looked_up_at INTEGER;

-- What Apify charged for the scrape, in US dollars, now that each lead has an actor run of its
-- own; null for the scrapes of a run shared by every lead, whose cost is on its usage row, and
-- until Apify says.
ALTER TABLE scrapes ADD COLUMN cost_usd REAL CHECK (cost_usd >= 0);
