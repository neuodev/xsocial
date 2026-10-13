-- The most proposals of one lead that go out a day, so the settings table is rebuilt to allow its
-- key, keeping what is saved:
--
--   daily-limit  the most a day, "3"; unset for no limit (src/pacing.rs, `slot`).
CREATE TABLE settings_next (
	key TEXT PRIMARY KEY
		CHECK (key IN (
			'apify-token', 'launch-at-login', 'publora-key', 'publora-platform', 'instructions',
			'collect-comments', 'posts-budget', 'comments-budget', 'auto-react', 'auto-repost',
			'advanced', 'auto-run', 'daily-limit'
		)),
	value TEXT NOT NULL
) STRICT;

INSERT INTO settings_next (key, value) SELECT key, value FROM settings;

DROP TABLE settings;

ALTER TABLE settings_next RENAME TO settings;
