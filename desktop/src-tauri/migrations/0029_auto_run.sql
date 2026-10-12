-- The switch for the automatic runs at 8am and 1pm, so the settings table is rebuilt to allow its
-- key, keeping what is saved:
--
--   auto-run  "off" while they are off, or when they were last turned on, in milliseconds, so a
--             slot that passed while they were off is skipped (src/schedule.rs, `covers`).
--             Unset means on, as the app always ran them.
CREATE TABLE settings_next (
	key TEXT PRIMARY KEY
		CHECK (key IN (
			'apify-token', 'launch-at-login', 'publora-key', 'publora-platform', 'instructions',
			'collect-comments', 'posts-budget', 'comments-budget', 'auto-react', 'auto-repost',
			'advanced', 'auto-run'
		)),
	value TEXT NOT NULL
) STRICT;

INSERT INTO settings_next (key, value) SELECT key, value FROM settings;

DROP TABLE settings;

ALTER TABLE settings_next RENAME TO settings;
