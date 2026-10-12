-- A reaction or repost the app will make on its own, when the user turned on auto-liking or
-- auto-reposting in Settings: once a proposal is written suggesting it, it is planned for
-- `planned_at`, paced in the same queue as the approved comments (src/pacing.rs), and the
-- publisher makes it then (src/publisher.rs). Only a post's proposal still waiting for the
-- user is planned; reacting, reposting, approving or declining it first settles it, and the
-- plan with it, as the publisher only makes the plans of proposals still waiting.
--
-- Columns rather than a new status, as for reactions and reposts (0021_post_actions.sql): a
-- planned post is still in review, and can still be commented on.
ALTER TABLE proposals ADD COLUMN planned_action TEXT
	CHECK (planned_action IS NULL OR (planned_action IN ('react', 'repost') AND kind = 'comment'));
ALTER TABLE proposals ADD COLUMN planned_reaction TEXT
	CHECK (planned_reaction IS NULL OR (
		planned_reaction IN ('like', 'celebrate', 'support', 'love', 'insightful', 'funny')
		AND planned_action = 'react'
	));
ALTER TABLE proposals ADD COLUMN planned_at INTEGER
	CHECK ((planned_at IS NULL) = (planned_action IS NULL))
	CHECK (planned_action IS NOT 'react' OR planned_reaction IS NOT NULL);

-- The two switches, so the settings table is rebuilt to allow their keys, keeping what is saved:
--
--   auto-react   "true" to react on its own to the posts Xsocial suggests reacting to
--   auto-repost  "true" to repost on its own the posts it suggests reposting
--
-- Both off until turned on: they act on LinkedIn without the user looking first.
CREATE TABLE settings_next (
	key TEXT PRIMARY KEY
		CHECK (key IN (
			'apify-token', 'launch-at-login', 'publora-key', 'publora-platform', 'instructions',
			'collect-comments', 'posts-budget', 'comments-budget', 'auto-react', 'auto-repost'
		)),
	value TEXT NOT NULL
) STRICT;

INSERT INTO settings_next (key, value) SELECT key, value FROM settings;

DROP TABLE settings;

ALTER TABLE settings_next RENAME TO settings;
