-- A proposal is only what Claude proposed for an activity: its suggestion and its choices, and
-- where writing them stands. What the user does with it lives elsewhere: what they chose to send
-- is a schedule, what was done on LinkedIn an engagement, and being done with the activity its
-- `done_at`. So a proposal no longer goes through review, the queue and publication, and keeps
-- nothing of the user's.
--
--   writing  Claude is writing it, or will
--   written  Claude wrote it
--   failed   writing it failed; `error` says why, and retrying writes it again
--
--   status before                                   after
--   writing                                         writing
--   failed, with no schedule (writing failed)       failed
--   failed, with a schedule (sending failed)        written: its schedule failed, not its writing
--   proposed, queued, published, declined           written
--
-- `planned_reaction` and `planned_repost` (the user's changes in review) are dropped: what they
-- chose to send is in its schedules. The view `proposals_engaged_view` is dropped too: a proposal
-- no longer reads what was scheduled or done as its own.
--
-- db::migrate runs this with foreign keys off, so dropping the old table leaves the rows that
-- point at it alone (choices, transcripts, messages, schedules), and checks them after.

DROP VIEW proposals_engaged_view;

CREATE TABLE proposals_next (
	id TEXT PRIMARY KEY,
	-- One proposal per activity: a revision rewrites its choices rather than adding another.
	activity_id TEXT NOT NULL UNIQUE REFERENCES activities (id),
	-- `comment` on the lead's post, or `reply` to the lead's comment.
	kind TEXT NOT NULL CHECK (kind IN ('comment', 'reply')),
	status TEXT NOT NULL DEFAULT 'writing' CHECK (status IN ('writing', 'written', 'failed')),
	-- Why writing it failed, e.g. "Claude Code is not installed: see Settings".
	error TEXT,
	-- What Claude suggests doing with the post, with `suggestion_reason` in a line for the
	-- user: always a reaction, then `none` more, a `repost` or a `comment`. Null for a reply, and
	-- for a post written before Claude suggested anything.
	suggested_reaction TEXT
		CHECK (suggested_reaction IN ('like', 'celebrate', 'support', 'love', 'insightful', 'funny')),
	suggested_action TEXT CHECK (suggested_action IN ('none', 'repost', 'comment')),
	suggestion_reason TEXT,
	created_at INTEGER NOT NULL,
	updated_at INTEGER NOT NULL,
	CHECK ((status = 'failed') = (error IS NOT NULL)),
	CHECK ((suggested_action IS NULL) = (suggested_reaction IS NULL)),
	CHECK ((suggested_action IS NULL) = (suggestion_reason IS NULL)),
	CHECK (kind = 'comment' OR suggested_action IS NULL)
) STRICT;

INSERT INTO proposals_next (id, activity_id, kind, status, error, suggested_reaction,
	suggested_action, suggestion_reason, created_at, updated_at)
SELECT id, activity_id, kind,
	CASE
		WHEN status = 'writing' THEN 'writing'
		WHEN status = 'failed'
			AND NOT EXISTS (SELECT 1 FROM schedules WHERE schedules.proposal_id = proposals.id)
			THEN 'failed'
		ELSE 'written'
	END,
	CASE
		WHEN status = 'failed'
			AND NOT EXISTS (SELECT 1 FROM schedules WHERE schedules.proposal_id = proposals.id)
			THEN error
	END,
	suggested_reaction, suggested_action, suggestion_reason, created_at, updated_at
FROM proposals;

DROP TABLE proposals;

ALTER TABLE proposals_next RENAME TO proposals;

-- The writer's queue, and the proposals being written or failed.
CREATE INDEX proposals_status ON proposals (status, created_at);
