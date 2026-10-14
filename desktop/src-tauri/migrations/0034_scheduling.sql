-- The switch for making things on LinkedIn through Publora, so the settings table is rebuilt to
-- allow its key, keeping what is saved:
--
--   scheduling  "false" while it is off: nothing goes out through Publora, neither the paced
--               queue nor "Post now", and the user engages by hand on LinkedIn instead.
--               Unset means on, as the app always scheduled (src/models/settings.rs).
CREATE TABLE settings_next (
	key TEXT PRIMARY KEY
		CHECK (key IN (
			'apify-token', 'launch-at-login', 'publora-key', 'publora-platform', 'instructions',
			'collect-comments', 'posts-budget', 'comments-budget', 'auto-react', 'auto-repost',
			'advanced', 'auto-run', 'daily-limit', 'scheduling'
		)),
	value TEXT NOT NULL
) STRICT;

INSERT INTO settings_next (key, value) SELECT key, value FROM settings;

DROP TABLE settings;

ALTER TABLE settings_next RENAME TO settings;
