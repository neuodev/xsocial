-- Every lead's post now gets a reaction, and at most one thing more: a repost or a comment. What
-- Claude suggests becomes what the proposal will do, which the user can change before approving
-- (another reaction, a repost or not, the comment removed), and approving schedules all of it in
-- the paced queue, comment, reaction and repost alike. "Post now" sends all of it at once.
--
-- Rebuilt rather than altered: a reaction was allowed only with a `react` suggestion, and a
-- planned action was one reaction or one repost, both in CHECKs SQLite cannot change in place.
-- db::migrate runs this with foreign keys off, so dropping the old table leaves the choices,
-- transcripts and messages pointing at its rows alone, and checks them after.
--
-- A proposal for a post (`kind` = 'comment') now carries three parts, each with what it will do,
-- when it is due, and when it was done:
--
--   part      will do                  due              done
--   reaction  planned_reaction         reaction_due_at  reaction, reacted_at
--   repost    planned_repost           repost_due_at    reposted_at, repost_urn
--   comment   its choices, then text   scheduled_at     published_at, linkedin_urn
--
-- A reply (`kind` = 'reply') has only the comment part. A part is due once approved, or before
-- that when the user turned on auto-reacting or auto-reposting in Settings; making it clears its
-- due time. The proposal's life:
--
--   writing ──> proposed ──> queued ──> published
--      │            │           │
--      └─> failed   └─> declined └─> failed
--
-- `published` once every part it will do is done; a proposal with no comment gets there too,
-- when its reaction and repost are made, even on their own while in review. A failed one is
-- retried by going back a step: to `writing` when nothing of it was approved, to `queued` when
-- it was.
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
	-- them. Null and 0 for a reply. Kept apart from the suggestion, so what Claude proposed and
	-- what the user ended up sending can be told apart, e.g. to teach Claude from the difference.
	planned_reaction TEXT
		CHECK (planned_reaction IN ('like', 'celebrate', 'support', 'love', 'insightful', 'funny')),
	planned_repost INTEGER NOT NULL DEFAULT 0 CHECK (planned_repost IN (0, 1)),
	reaction_due_at INTEGER CHECK (reaction_due_at IS NULL OR planned_reaction IS NOT NULL),
	repost_due_at INTEGER CHECK (repost_due_at IS NULL OR planned_repost = 1),
	-- The comment: the approved choice as the user left it, when it is due, and when it went out
	-- as which comment on LinkedIn (its URN, as Publora returned it).
	text TEXT CHECK (text IS NULL OR length(text) > 0),
	scheduled_at INTEGER,
	published_at INTEGER,
	linkedin_urn TEXT,
	-- The reaction given to the post and when, and when the post was reposted, as which post.
	reaction TEXT
		CHECK (reaction IN ('like', 'celebrate', 'support', 'love', 'insightful', 'funny')),
	reacted_at INTEGER,
	reposted_at INTEGER,
	repost_urn TEXT,
	-- When a part started being sent to Publora; null otherwise. Setting it is the claim only one
	-- sender holds (the background publisher, or "Post now"), so nothing goes out twice.
	publishing_at INTEGER CHECK (publishing_at IS NULL OR status IN ('proposed', 'queued')),
	created_at INTEGER NOT NULL,
	updated_at INTEGER NOT NULL,
	CHECK ((status = 'failed') = (error IS NOT NULL)),
	CHECK ((suggested_action IS NULL) = (suggested_reaction IS NULL)),
	CHECK ((suggested_action IS NULL) = (suggestion_reason IS NULL)),
	CHECK (kind = 'comment' OR (suggested_action IS NULL AND planned_reaction IS NULL AND planned_repost = 0)),
	CHECK ((text IS NULL) = (scheduled_at IS NULL)),
	CHECK ((published_at IS NULL) = (linkedin_urn IS NULL)),
	CHECK ((reaction IS NULL) = (reacted_at IS NULL)),
	CHECK ((reposted_at IS NULL) = (repost_urn IS NULL))
) STRICT;

-- The old suggestions, as the new ones read them: a reaction alone stays one (`react` becomes
-- `none` more); a repost or a comment gets the plain `like` every post now comes with.
--
--   old                         new
--   react celebrate             celebrate, none
--   repost                      like, repost
--   comment                     like, comment
--
-- Only a proposal still in review takes them as what it will do, with the reaction or repost
-- auto-planned for it, if any; the others are settled, and keep what was done.
INSERT INTO proposals_next (id, activity_id, kind, status, error, suggested_reaction,
	suggested_action, suggestion_reason, planned_reaction, planned_repost, reaction_due_at,
	repost_due_at, text, scheduled_at, published_at, linkedin_urn, reaction, reacted_at,
	reposted_at, repost_urn, publishing_at, created_at, updated_at)
SELECT id, activity_id, kind, status, error,
	CASE WHEN suggested_action = 'react' THEN suggested_reaction
		WHEN suggested_action IS NOT NULL THEN 'like' END,
	CASE WHEN suggested_action = 'react' THEN 'none' ELSE suggested_action END,
	suggestion_reason,
	CASE WHEN status <> 'proposed' THEN NULL
		WHEN suggested_action = 'react' THEN suggested_reaction
		WHEN suggested_action IS NOT NULL THEN 'like' END,
	status = 'proposed' AND suggested_action IS 'repost',
	CASE WHEN status = 'proposed' AND suggested_action IS NOT NULL AND planned_action = 'react'
		THEN planned_at END,
	CASE WHEN status = 'proposed' AND suggested_action IS 'repost' AND planned_action = 'repost'
		THEN planned_at END,
	text, scheduled_at, published_at, linkedin_urn, reaction, reacted_at, reposted_at,
	repost_urn, publishing_at, created_at, updated_at
FROM proposals;

DROP TABLE proposals;

ALTER TABLE proposals_next RENAME TO proposals;

-- The proposals waiting on the user, and the queue the publisher works through.
CREATE INDEX proposals_status ON proposals (status, scheduled_at);

-- A post in review that Claude suggests only reacting to or reposting no longer carries comments:
-- approving it would have sent one with them.
DELETE FROM choices
WHERE proposal_id IN (
	SELECT id FROM proposals WHERE status = 'proposed' AND suggested_action IN ('none', 'repost')
);
