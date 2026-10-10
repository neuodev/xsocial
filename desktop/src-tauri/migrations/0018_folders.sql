-- The AI engine may read several folders of the user's, not one: each is a row here, read where
-- it is and never written to (src/knowledge.rs). The one folder setting 0017 added moves here,
-- and the settings table is rebuilt without its key.

CREATE TABLE folders (
	id TEXT PRIMARY KEY,
	-- Where it is, "/Users/jane/Notes/About me".
	path TEXT NOT NULL UNIQUE,
	created_at INTEGER NOT NULL
) STRICT;

INSERT INTO folders (id, path, created_at)
SELECT lower(hex(randomblob(16))), value, CAST(unixepoch('subsec') * 1000 AS INTEGER)
FROM settings
WHERE key = 'knowledge-folder';

CREATE TABLE settings_next (
	key TEXT PRIMARY KEY
		CHECK (key IN (
			'apify-token', 'launch-at-login', 'publora-key', 'publora-platform', 'instructions'
		)),
	value TEXT NOT NULL
) STRICT;

INSERT INTO settings_next (key, value)
SELECT key, value FROM settings WHERE key <> 'knowledge-folder';

DROP TABLE settings;

ALTER TABLE settings_next RENAME TO settings;
