-- How much an activity matters to the user, and what it is about, as Claude judges them with its
-- proposal (src/engagement.rs) from what the user described in Settings, so a feed full of job
-- posts can rank them low and tag them.
--
-- Importance is one of three levels, each described by the user in its own setting:
--
--   importance-high    "A lead announcing a new role, funding or a launch."
--   importance-medium  optional; a post that fits neither high nor low is medium anyway
--   importance-low     "Job posts, hiring announcements and event promotions."
--
-- so the settings table is rebuilt to allow their keys, keeping what is saved.
CREATE TABLE settings_next (
	key TEXT PRIMARY KEY
		CHECK (key IN (
			'apify-token', 'launch-at-login', 'publora-key', 'publora-platform', 'instructions',
			'collect-comments', 'posts-budget', 'comments-budget', 'auto-react', 'auto-repost',
			'advanced', 'auto-run', 'daily-limit', 'scheduling', 'model', 'effort',
			'importance-high', 'importance-medium', 'importance-low'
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

-- The level Claude gave an activity; null until its proposal is written, and for the activities
-- written for before importance existed.
ALTER TABLE activities ADD COLUMN importance TEXT CHECK (importance IN ('high', 'medium', 'low'));

-- The tags the user defined, each with what it means, which Claude reads to decide whether an
-- activity gets it: e.g. "Job post", "A lead's company hiring, or a job they share". A name is
-- unique whatever its case, so "job post" cannot sit beside "Job post".
CREATE TABLE tags (
	id TEXT PRIMARY KEY,
	name TEXT NOT NULL UNIQUE COLLATE NOCASE CHECK (length(name) > 0),
	description TEXT NOT NULL CHECK (length(description) > 0),
	created_at INTEGER NOT NULL,
	updated_at INTEGER NOT NULL
) STRICT;

-- Which tags Claude attached to an activity, none or several. Removing a tag takes it off every
-- activity; renaming it or rewriting its description leaves it where it is.
CREATE TABLE activity_tags (
	activity_id TEXT NOT NULL REFERENCES activities (id) ON DELETE CASCADE,
	tag_id TEXT NOT NULL REFERENCES tags (id) ON DELETE CASCADE,
	PRIMARY KEY (activity_id, tag_id)
) STRICT;

-- Found by tag, to filter by one later and to take a removed one off.
CREATE INDEX activity_tags_tag ON activity_tags (tag_id);
