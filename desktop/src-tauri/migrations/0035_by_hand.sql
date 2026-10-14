-- The user now engages with their leads' posts by hand, on LinkedIn, rather than through
-- Publora: the Chrome extension sees them react, repost or comment, and the app records it on the
-- proposal it answers (src/models/proposals/hand.rs). So each part says who made it:
--
--   part      done                                   by
--   reaction  reaction, reacted_at                   reacted_by
--   repost    reposted_at, repost_urn                reposted_by
--   comment   text, published_at, linkedin_urn       commented_by
--
--   by        made
--   publora   by the app, through Publora: approved in the queue, posted now, or on its own
--   user      by the user themselves on LinkedIn, which the app only recorded
--
-- Rebuilt rather than altered, as two CHECKs assumed Publora made everything, which SQLite cannot
-- change in place:
--
--   (text IS NULL) = (scheduled_at IS NULL)
--       a comment written by hand has its text, but was never scheduled; now a scheduled
--       comment has its text, and so does a published one.
--   (published_at IS NULL) = (linkedin_urn IS NULL), and the same for the repost
--       Publora always returns the URN; by hand it is known when the extension saw LinkedIn's
--       answer, not when the user marked it done themselves. Now a URN needs the part made, and
--       one made through Publora needs its URN.
--
-- db::migrate runs this with foreign keys off, so dropping the old table leaves the choices,
-- transcripts and messages pointing at its rows alone, and checks them after. Everything made
-- before this went through Publora.
CREATE TABLE proposals_next (
	id TEXT PRIMARY KEY,
	-- One proposal per activity: a revision rewrites its choices rather than adding another.
	activity_id TEXT NOT NULL UNIQUE REFERENCES activities (id),
	-- `comment` on the lead's post, or `reply` to the lead's comment.
	kind TEXT NOT NULL CHECK (kind IN ('comment', 'reply')),
	status TEXT NOT NULL DEFAULT 'writing'
		CHECK (status IN ('writing', 'proposed', 'declined', 'queued', 'published', 'failed')),
	-- Why it failed, e.g. "Claude Code is not installed: see Settings".
	error TEXT,
	-- What Claude suggests doing with the post, with `suggestion_reason` in a line for the
	-- user: always a reaction, then `none` more, a `repost` or a `comment`. Null for a reply, and
	-- for a post written before Claude suggested anything.
	suggested_reaction TEXT
		CHECK (suggested_reaction IN ('like', 'celebrate', 'support', 'love', 'insightful', 'funny')),
	suggested_action TEXT CHECK (suggested_action IN ('none', 'repost', 'comment')),
	suggestion_reason TEXT,
	-- The reaction it will give and whether it will repost: the suggestion's, as the user left
	-- them, or as they made them by hand. Null and 0 for a reply.
	planned_reaction TEXT
		CHECK (planned_reaction IN ('like', 'celebrate', 'support', 'love', 'insightful', 'funny')),
	planned_repost INTEGER NOT NULL DEFAULT 0 CHECK (planned_repost IN (0, 1)),
	reaction_due_at INTEGER CHECK (reaction_due_at IS NULL OR planned_reaction IS NOT NULL),
	repost_due_at INTEGER CHECK (repost_due_at IS NULL OR planned_repost = 1),
	-- The comment: the approved choice as the user left it, or what they wrote by hand; when it
	-- is due, when it went out as which comment on LinkedIn, and who made it.
	text TEXT CHECK (text IS NULL OR length(text) > 0),
	scheduled_at INTEGER,
	published_at INTEGER,
	linkedin_urn TEXT,
	commented_by TEXT CHECK (commented_by IN ('publora', 'user')),
	-- The reaction given to the post, when and by whom, and when the post was reposted, as which
	-- post, by whom.
	reaction TEXT
		CHECK (reaction IN ('like', 'celebrate', 'support', 'love', 'insightful', 'funny')),
	reacted_at INTEGER,
	reacted_by TEXT CHECK (reacted_by IN ('publora', 'user')),
	reposted_at INTEGER,
	repost_urn TEXT,
	reposted_by TEXT CHECK (reposted_by IN ('publora', 'user')),
	-- When a part started being sent to Publora; null otherwise. Setting it is the claim only one
	-- sender holds (the background publisher, or "Post now"), so nothing goes out twice.
	publishing_at INTEGER CHECK (publishing_at IS NULL OR status IN ('proposed', 'queued')),
	created_at INTEGER NOT NULL,
	updated_at INTEGER NOT NULL,
	CHECK ((status = 'failed') = (error IS NOT NULL)),
	CHECK ((suggested_action IS NULL) = (suggested_reaction IS NULL)),
	CHECK ((suggested_action IS NULL) = (suggestion_reason IS NULL)),
	CHECK (kind = 'comment' OR (suggested_action IS NULL AND planned_reaction IS NULL AND planned_repost = 0)),
	CHECK (scheduled_at IS NULL OR text IS NOT NULL),
	CHECK (published_at IS NULL OR text IS NOT NULL),
	CHECK ((published_at IS NULL) = (commented_by IS NULL)),
	CHECK (linkedin_urn IS NULL OR published_at IS NOT NULL),
	CHECK (commented_by IS NOT 'publora' OR linkedin_urn IS NOT NULL),
	CHECK ((reaction IS NULL) = (reacted_at IS NULL)),
	CHECK ((reacted_at IS NULL) = (reacted_by IS NULL)),
	CHECK ((reposted_at IS NULL) = (reposted_by IS NULL)),
	CHECK (repost_urn IS NULL OR reposted_at IS NOT NULL),
	CHECK (reposted_by IS NOT 'publora' OR repost_urn IS NOT NULL)
) STRICT;

INSERT INTO proposals_next (id, activity_id, kind, status, error, suggested_reaction,
	suggested_action, suggestion_reason, planned_reaction, planned_repost, reaction_due_at,
	repost_due_at, text, scheduled_at, published_at, linkedin_urn, commented_by, reaction,
	reacted_at, reacted_by, reposted_at, repost_urn, reposted_by, publishing_at, created_at,
	updated_at)
SELECT id, activity_id, kind, status, error, suggested_reaction, suggested_action,
	suggestion_reason, planned_reaction, planned_repost, reaction_due_at, repost_due_at, text,
	scheduled_at, published_at, linkedin_urn,
	CASE WHEN published_at IS NOT NULL THEN 'publora' END,
	reaction, reacted_at,
	CASE WHEN reacted_at IS NOT NULL THEN 'publora' END,
	reposted_at, repost_urn,
	CASE WHEN reposted_at IS NOT NULL THEN 'publora' END,
	publishing_at, created_at, updated_at
FROM proposals;

DROP TABLE proposals;

ALTER TABLE proposals_next RENAME TO proposals;

-- The proposals waiting on the user, and the queue the publisher works through.
CREATE INDEX proposals_status ON proposals (status, scheduled_at);
