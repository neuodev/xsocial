-- Which model the AI engine (Claude Code) answers with, and how hard it thinks, so the settings
-- table is rebuilt to allow their keys, keeping what is saved:
--
--   model   the Claude model: "claude-sonnet-5-5", "claude-opus-5-5", "claude-fable-5-1" or
--           "claude-haiku-5-5"
--   effort  how much it thinks: "low", "medium", "high", "xhigh" or "max"
--
-- Unset means Sonnet 5.5 and "high" (src/models/settings.rs).
CREATE TABLE settings_next (
	key TEXT PRIMARY KEY
		CHECK (key IN (
			'apify-token', 'launch-at-login', 'publora-key', 'publora-platform', 'instructions',
			'collect-comments', 'posts-budget', 'comments-budget', 'auto-react', 'auto-repost',
			'advanced', 'auto-run', 'daily-limit', 'scheduling', 'model', 'effort'
		)),
	value TEXT NOT NULL,
	CHECK (key <> 'model' OR value IN (
		'claude-sonnet-5-5', 'claude-opus-5-5', 'claude-fable-5-1', 'claude-haiku-5-5'
	)),
	CHECK (key <> 'effort' OR value IN ('low', 'medium', 'high', 'xhigh', 'max'))
) STRICT;

INSERT INTO settings_next (key, value) SELECT key, value FROM settings;

DROP TABLE settings;

ALTER TABLE settings_next RENAME TO settings;
