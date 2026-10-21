-- The budget is a run's rather than a day's: each run, scheduled or manual, may spend up to it on
-- Apify, whatever the day's runs before it spent. Simpler to reason about: a run's report says
-- how far its own budget went. The setting 'daily-budget' (0053_checks.sql) becomes 'run-budget',
-- still whole US cents ("100" for $1.00), its saved value kept as it was.
CREATE TABLE settings_next (
	key TEXT PRIMARY KEY
		CHECK (key IN (
			'apify-token', 'launch-at-login', 'publora-key', 'publora-platform', 'instructions',
			'collect-comments', 'auto-react', 'auto-repost', 'advanced', 'auto-run', 'daily-limit',
			'scheduling', 'model', 'effort', 'importance-high', 'importance-medium',
			'importance-low', 'run-budget'
		)),
	value TEXT NOT NULL,
	CHECK (key <> 'model' OR value IN (
		'claude-sonnet-5-5', 'claude-opus-5-5', 'claude-fable-5-1', 'claude-haiku-5-5'
	)),
	CHECK (key <> 'effort' OR value IN ('low', 'medium', 'high', 'xhigh', 'max')),
	CHECK (key <> 'run-budget' OR (length(value) > 0 AND value NOT GLOB '*[^0-9]*'))
) STRICT;

INSERT INTO settings_next (key, value)
SELECT CASE key WHEN 'daily-budget' THEN 'run-budget' ELSE key END, value FROM settings;

DROP TABLE settings;

ALTER TABLE settings_next RENAME TO settings;
