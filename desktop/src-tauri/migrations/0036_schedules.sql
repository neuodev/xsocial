-- A proposal is only what Claude proposes and the user approves. What happens after is kept apart,
-- in two tables of its own:
--
--   proposals    what to do with a lead's post or comment: Claude's suggestion and choices, as
--                the user reviewed them
--   schedules    what the app will send through Publora, and when: one row per part of an
--                approved proposal (its reaction, repost or comment)
--   engagements  what was done on LinkedIn: one row per reaction, repost or comment on a lead's
--                post or comment, whoever made it
--
-- A schedule sent without error becomes an engagement (`source` 'schedule'), and points at it.
-- The Chrome extension records the rest, as it sees the user engage on LinkedIn (`source`
-- 'extension'). So whether a lead's post has been liked is read from its engagements, wherever
-- the like came from:
--
--   approve ──> schedules ──(sent)──> engagements <──(seen)── extension
--
-- Nothing reads or writes them yet: the proposals table keeps its own columns for both until the
-- app moves to these (its later migrations copy those columns here, then drop them).

-- One thing done on LinkedIn, on a lead's post or comment (its activity): a reaction, a repost,
-- or a comment (a reply to the lead's comment is a comment too).
--
--   part      reaction  text          e.g.
--   reaction  'like'    null          liked the post
--   repost    null      null          reposted it
--   comment   null      'Well said!'  commented on it, or replied to the comment
--
--   source     made
--   schedule   by the app through Publora, from the schedule pointing at it
--   extension  by the user on LinkedIn, as the Chrome extension saw it
--   claude     by the user on LinkedIn, as Claude recorded it through MCP (record_by_hand)
--   manual     by the user on LinkedIn, as they marked it done themselves in the window or panel
--
-- Tied to the activity rather than to a proposal: the extension only knows which post or
-- comment was engaged with, and an activity has at most one proposal, found through it.
CREATE TABLE engagements (
	id TEXT PRIMARY KEY,
	activity_id TEXT NOT NULL REFERENCES activities (id),
	part TEXT NOT NULL CHECK (part IN ('reaction', 'repost', 'comment')),
	reaction TEXT CHECK (reaction IN ('like', 'celebrate', 'support', 'love', 'insightful', 'funny')),
	text TEXT CHECK (length(text) > 0),
	-- The post or comment it made on LinkedIn, when known: always through Publora, which returns
	-- it; by hand, when the extension saw it in LinkedIn's answer.
	linkedin_urn TEXT,
	source TEXT NOT NULL CHECK (source IN ('schedule', 'extension', 'claude', 'manual')),
	-- When it was done on LinkedIn.
	made_at INTEGER NOT NULL,
	-- When a reaction was taken back on LinkedIn; a later reaction is an engagement of its own.
	undone_at INTEGER CHECK (undone_at IS NULL OR part = 'reaction'),
	created_at INTEGER NOT NULL,
	CHECK ((part = 'reaction') = (reaction IS NOT NULL)),
	CHECK ((part = 'comment') = (text IS NOT NULL)),
	CHECK (source <> 'schedule' OR linkedin_urn IS NOT NULL)
) STRICT;

-- What was done on an activity, read with every proposal.
CREATE INDEX engagements_activity ON engagements (activity_id, part, made_at);

-- One part of an approved proposal, for the app to send through Publora at `due_at`, with what
-- it sends: the reaction, the repost, or the comment's text (as the user left it).
--
--   scheduled ──> sending ──> done
--       │            │
--       └─> cancelled └─> failed
--
--   scheduled  waiting for `due_at`
--   sending    claimed by a sender (the background publisher, or "Post now"), which only one
--              holds, so it cannot go out twice; one still sending when the app starts was cut
--              short, and may or may not be on LinkedIn, so it is failed rather than sent again
--   done       sent, as `engagement_id`
--   failed     sending failed; `error` says why, e.g. "Publora refused the key"
--   cancelled  no longer to be sent: the user took it back, or made it by hand first
CREATE TABLE schedules (
	id TEXT PRIMARY KEY,
	proposal_id TEXT NOT NULL REFERENCES proposals (id),
	part TEXT NOT NULL CHECK (part IN ('reaction', 'repost', 'comment')),
	reaction TEXT CHECK (reaction IN ('like', 'celebrate', 'support', 'love', 'insightful', 'funny')),
	text TEXT CHECK (length(text) > 0),
	-- When it is to be sent, paced (src/pacing.rs) so a lead's posts are not engaged with in a
	-- burst.
	due_at INTEGER NOT NULL,
	status TEXT NOT NULL DEFAULT 'scheduled'
		CHECK (status IN ('scheduled', 'sending', 'done', 'failed', 'cancelled')),
	engagement_id TEXT UNIQUE REFERENCES engagements (id),
	error TEXT,
	created_at INTEGER NOT NULL,
	updated_at INTEGER NOT NULL,
	CHECK ((part = 'reaction') = (reaction IS NOT NULL)),
	CHECK ((part = 'comment') = (text IS NOT NULL)),
	CHECK ((status = 'done') = (engagement_id IS NOT NULL)),
	CHECK ((status = 'failed') = (error IS NOT NULL))
) STRICT;

-- At most one part of each kind waiting to go out per proposal: approving again replaces it.
CREATE UNIQUE INDEX schedules_open ON schedules (proposal_id, part)
	WHERE status IN ('scheduled', 'sending');

-- The queue the publisher works through, and a proposal's schedules.
CREATE INDEX schedules_due ON schedules (status, due_at);
CREATE INDEX schedules_proposal ON schedules (proposal_id, created_at);
