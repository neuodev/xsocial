-- Everything about writing a proposal, for the user to see what Claude was given and did: the
-- system prompt, the question, the schema of its answer, the tools and folders it could read,
-- and each attempt with every message Claude Code streamed (its text, each tool call and what
-- the tool returned, the result). One per proposal, the latest writing's: retrying a proposal
-- replaces it. Kept for a proposal that failed too, which is when it is read. As JSON, its
-- shape in src/engagement.rs (`transcript`). Its own table, apart from `proposals`: a transcript
-- can be large (the files Claude read are in it), and nothing else reads it.
CREATE TABLE transcripts (
	proposal_id TEXT PRIMARY KEY REFERENCES proposals (id) ON DELETE CASCADE,
	body TEXT NOT NULL CHECK (json_valid(body)),
	created_at INTEGER NOT NULL
) STRICT;

-- The "advanced" switch in Settings, which shows the transcripts, so the settings table is
-- rebuilt to allow its key, keeping what is saved:
--
--   advanced  "true" to show advanced views, such as a proposal's transcript
CREATE TABLE settings_next (
	key TEXT PRIMARY KEY
		CHECK (key IN (
			'apify-token', 'launch-at-login', 'publora-key', 'publora-platform', 'instructions',
			'collect-comments', 'posts-budget', 'comments-budget', 'auto-react', 'auto-repost',
			'advanced'
		)),
	value TEXT NOT NULL
) STRICT;

INSERT INTO settings_next (key, value) SELECT key, value FROM settings;

DROP TABLE settings;

ALTER TABLE settings_next RENAME TO settings;
