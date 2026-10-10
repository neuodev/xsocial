-- What the AI engine knows about the user, whose LinkedIn account it writes for (src/knowledge.rs):
-- their instructions, followed in everything it writes, and their material, which it searches
-- and reads while writing. Two new settings, so the table is rebuilt to allow their keys,
-- keeping what is saved:
--
--   instructions      the user's instructions, as they wrote them
--   knowledge-folder  a folder on their disk the AI engine may read, "/Users/jane/Notes/About me"
--
-- Files they upload are copied into the app's own knowledge folder and listed from there. Links
-- are rows here, each saved once as a file beside the uploads (`file`, under links/), so it is
-- searched like them, until refreshed.

CREATE TABLE settings_next (
	key TEXT PRIMARY KEY
		CHECK (key IN (
			'apify-token', 'launch-at-login', 'publora-key', 'publora-platform',
			'instructions', 'knowledge-folder'
		)),
	value TEXT NOT NULL
) STRICT;

INSERT INTO settings_next (key, value) SELECT key, value FROM settings;

DROP TABLE settings;

ALTER TABLE settings_next RENAME TO settings;

CREATE TABLE links (
	id TEXT PRIMARY KEY,
	url TEXT NOT NULL UNIQUE,
	-- The page's own title, "About | Jane Doe"; null when it has none.
	title TEXT,
	-- The saved page's file name in the links folder, "<id>.md" or "<id>.pdf".
	file TEXT NOT NULL,
	fetched_at INTEGER NOT NULL,
	created_at INTEGER NOT NULL
) STRICT;
