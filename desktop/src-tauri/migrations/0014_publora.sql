-- Approved comments are published on LinkedIn through Publora (src/publora.rs), which needs the
-- user's Publora API key and which of their connected LinkedIn accounts to comment as. Both are
-- settings; the table is rebuilt to allow their keys, keeping what is saved.
--
--   publora-key       the API key, from app.publora.com, Settings, API
--   publora-platform  the LinkedIn connection's id in Publora, "linkedin-Tz9W5i6ZYG"

CREATE TABLE settings_next (
	key TEXT PRIMARY KEY
		CHECK (key IN ('apify-token', 'launch-at-login', 'publora-key', 'publora-platform')),
	value TEXT NOT NULL
) STRICT;

INSERT INTO settings_next (key, value) SELECT key, value FROM settings;

DROP TABLE settings;

ALTER TABLE settings_next RENAME TO settings;
