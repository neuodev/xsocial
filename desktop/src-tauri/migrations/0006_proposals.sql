-- Engagement proposals: for each new post or comment of a lead, Claude proposes three ways to
-- engage with it (a comment on the post, or a reply to the comment), marks the one it would
-- pick, and the user approves one, edited or not, or declines them all. An approved one is
-- queued and published through Publora at a random time later, so comments do not go out in a
-- burst.

-- One activity's proposal, from Claude writing it to its publication.
--
--   writing ──> proposed ──> queued ──> published
--      │            │           │
--      └─> failed   └─> declined └─> failed
--
-- A failed proposal is retried by going back a step: to `writing` when it failed while being
-- written (it has no choices), to `queued` when it failed to publish (it has its text).
CREATE TABLE proposals (
	id TEXT PRIMARY KEY,
	-- One proposal per activity: a revision rewrites its choices rather than adding another.
	activity_id TEXT NOT NULL UNIQUE REFERENCES activities (id),
	-- `comment` on the lead's post, or `reply` to the lead's comment.
	kind TEXT NOT NULL CHECK (kind IN ('comment', 'reply')),
	status TEXT NOT NULL DEFAULT 'writing'
		CHECK (status IN ('writing', 'proposed', 'declined', 'queued', 'published', 'failed')),
	-- What is published: the approved choice, as the user left it after editing.
	text TEXT CHECK (text IS NULL OR length(text) > 0),
	-- When it is due to be published; set when it is approved.
	scheduled_at INTEGER,
	published_at INTEGER,
	-- The comment's URN on LinkedIn, as Publora returned it, to find or delete it later.
	linkedin_urn TEXT,
	-- Why it failed, e.g. "Claude Code is not installed: see Settings".
	error TEXT,
	created_at INTEGER NOT NULL,
	updated_at INTEGER NOT NULL,
	-- Approved means it has its text and its time.
	CHECK (status NOT IN ('queued', 'published') OR (text IS NOT NULL AND scheduled_at IS NOT NULL)),
	CHECK ((status = 'published') = (published_at IS NOT NULL)),
	CHECK ((status = 'failed') = (error IS NOT NULL))
) STRICT;

-- The proposals waiting on the user, and the queue the publisher works through.
CREATE INDEX proposals_status ON proposals (status, scheduled_at);

-- The three ways to engage that Claude proposed, in its order. ("Choices" rather than
-- "options", which Rust's `Option` would make confusing.)
CREATE TABLE choices (
	id TEXT PRIMARY KEY,
	proposal_id TEXT NOT NULL REFERENCES proposals (id) ON DELETE CASCADE,
	position INTEGER NOT NULL CHECK (position BETWEEN 1 AND 3),
	text TEXT NOT NULL CHECK (length(text) > 0),
	-- Claude's one-line reason for it, shown under it.
	reason TEXT NOT NULL,
	-- Claude's pick, shown as "MY PICK": exactly one per proposal, which the app checks when it
	-- stores them; the index below keeps it to at most one.
	pick INTEGER NOT NULL CHECK (pick IN (0, 1)),
	UNIQUE (proposal_id, position)
) STRICT;

CREATE UNIQUE INDEX choices_one_pick ON choices (proposal_id) WHERE pick = 1;

-- What the user taught Claude about engaging with one lead, e.g. "Keep it short, she hates
-- long comments" or "Reply in Egyptian Arabic". Every proposal for the lead is written with
-- all of it.
CREATE TABLE feedback (
	id TEXT PRIMARY KEY,
	lead_id TEXT NOT NULL REFERENCES leads (id),
	text TEXT NOT NULL CHECK (length(text) > 0),
	-- The proposal it was given about, if any.
	proposal_id TEXT REFERENCES proposals (id),
	created_at INTEGER NOT NULL
) STRICT;

CREATE INDEX feedback_lead ON feedback (lead_id, created_at);
