-- The budgets in items per run and source ('posts-budget', 'comments-budget') give way to the
-- daily budget in US dollars ('daily-budget', 0053_checks.sql): runs now check each lead on its
-- own until the day's budget is spent. Their saved values are deleted, and the settings table is
-- rebuilt without their keys, so nothing can save them again.
DELETE FROM settings WHERE key IN ('posts-budget', 'comments-budget');

CREATE TABLE settings_next (
	key TEXT PRIMARY KEY
		CHECK (key IN (
			'apify-token', 'launch-at-login', 'publora-key', 'publora-platform', 'instructions',
			'collect-comments', 'auto-react', 'auto-repost', 'advanced', 'auto-run', 'daily-limit',
			'scheduling', 'model', 'effort', 'importance-high', 'importance-medium',
			'importance-low', 'daily-budget'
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
