-- What was done on LinkedIn moves from the proposals to the engagements (0036_schedules.sql): the
-- reaction, repost and comment each proposal recorded become engagements on its activity, and the
-- columns that held them are dropped. A proposal reads them back through the view
-- `proposals_engaged_view`, below.
--
--   moved from proposals                      to an engagement
--   reaction, reacted_at, reacted_by          part 'reaction', made_at = reacted_at
--   reposted_at, repost_urn, reposted_by      part 'repost', made_at = reposted_at
--   text, published_at, linkedin_urn,         part 'comment', made_at = published_at
--     commented_by
--
--   made by     source
--   publora     schedule
--   user        extension: the user made it on LinkedIn, and the extension is what recorded
--               nearly all of those (Claude could too, which is not told apart)
--
-- db::migrate runs this with foreign keys off, so dropping the old tables leaves the rows that
-- point at them alone (choices, transcripts, messages and schedules point at proposals;
-- schedules at engagements), and checks them after.

-- The engagements table again, with one CHECK relaxed: Publora returns no URN for a reaction, so
-- only a repost or comment it made needs one. Nothing has written to it yet.
DROP TABLE engagements;

CREATE TABLE engagements (
	id TEXT PRIMARY KEY,
	activity_id TEXT NOT NULL REFERENCES activities (id),
	part TEXT NOT NULL CHECK (part IN ('reaction', 'repost', 'comment')),
	reaction TEXT CHECK (reaction IN ('like', 'celebrate', 'support', 'love', 'insightful', 'funny')),
	text TEXT CHECK (length(text) > 0),
	-- The post or comment it made on LinkedIn, when known: always for a repost or comment made
	-- through Publora, which returns it; by hand, when the extension saw it in LinkedIn's answer.
	linkedin_urn TEXT,
	source TEXT NOT NULL CHECK (source IN ('schedule', 'extension', 'claude', 'manual')),
	-- When it was done on LinkedIn.
	made_at INTEGER NOT NULL,
	-- When a reaction was taken back on LinkedIn; a later reaction is an engagement of its own.
	undone_at INTEGER CHECK (undone_at IS NULL OR part = 'reaction'),
	created_at INTEGER NOT NULL,
	CHECK ((part = 'reaction') = (reaction IS NOT NULL)),
	CHECK ((part = 'comment') = (text IS NOT NULL)),
	CHECK (source <> 'schedule' OR part = 'reaction' OR linkedin_urn IS NOT NULL)
) STRICT;

CREATE INDEX engagements_activity ON engagements (activity_id, part, made_at);

-- Every part the proposals recorded, as engagements. A random id each, as the app gives them
-- (db::new_id is a UUID v4; this one is 32 hex digits, which nothing parses).
INSERT INTO engagements (id, activity_id, part, reaction, source, made_at, created_at)
SELECT lower(hex(randomblob(16))), activity_id, 'reaction', reaction,
	CASE reacted_by WHEN 'publora' THEN 'schedule' ELSE 'extension' END, reacted_at, updated_at
FROM proposals WHERE reacted_at IS NOT NULL;

INSERT INTO engagements (id, activity_id, part, linkedin_urn, source, made_at, created_at)
SELECT lower(hex(randomblob(16))), activity_id, 'repost', repost_urn,
	CASE reposted_by WHEN 'publora' THEN 'schedule' ELSE 'extension' END, reposted_at, updated_at
FROM proposals WHERE reposted_at IS NOT NULL;

INSERT INTO engagements (id, activity_id, part, text, linkedin_urn, source, made_at, created_at)
SELECT lower(hex(randomblob(16))), activity_id, 'comment', text, linkedin_urn,
	CASE commented_by WHEN 'publora' THEN 'schedule' ELSE 'extension' END, published_at, updated_at
FROM proposals WHERE published_at IS NOT NULL;

-- The proposals table without the parts made. `text` stays: the comment the user approved, as
-- they left it, which a schedule sends.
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
	-- them. Null and 0 for a reply.
	planned_reaction TEXT
		CHECK (planned_reaction IN ('like', 'celebrate', 'support', 'love', 'insightful', 'funny')),
	planned_repost INTEGER NOT NULL DEFAULT 0 CHECK (planned_repost IN (0, 1)),
	reaction_due_at INTEGER CHECK (reaction_due_at IS NULL OR planned_reaction IS NOT NULL),
	repost_due_at INTEGER CHECK (repost_due_at IS NULL OR planned_repost = 1),
	-- The comment: the approved choice as the user left it, and when it is due.
	text TEXT CHECK (text IS NULL OR length(text) > 0),
	scheduled_at INTEGER CHECK (scheduled_at IS NULL OR text IS NOT NULL),
	-- When a part started being sent to Publora; null otherwise. Setting it is the claim only one
	-- sender holds (the background publisher, or "Post now"), so nothing goes out twice.
	publishing_at INTEGER CHECK (publishing_at IS NULL OR status IN ('proposed', 'queued')),
	created_at INTEGER NOT NULL,
	updated_at INTEGER NOT NULL,
	CHECK ((status = 'failed') = (error IS NOT NULL)),
	CHECK ((suggested_action IS NULL) = (suggested_reaction IS NULL)),
	CHECK ((suggested_action IS NULL) = (suggestion_reason IS NULL)),
	CHECK (kind = 'comment' OR (suggested_action IS NULL AND planned_reaction IS NULL AND planned_repost = 0))
) STRICT;

-- A comment made by hand while in review has no approved text: its text is now its engagement's.
INSERT INTO proposals_next (id, activity_id, kind, status, error, suggested_reaction,
	suggested_action, suggestion_reason, planned_reaction, planned_repost, reaction_due_at,
	repost_due_at, text, scheduled_at, publishing_at, created_at, updated_at)
SELECT id, activity_id, kind, status, error, suggested_reaction, suggested_action,
	suggestion_reason, planned_reaction, planned_repost, reaction_due_at, repost_due_at,
	CASE WHEN scheduled_at IS NULL AND commented_by = 'user' THEN NULL ELSE text END,
	scheduled_at, publishing_at, created_at, updated_at
FROM proposals;

DROP TABLE proposals;

ALTER TABLE proposals_next RENAME TO proposals;

-- The proposals waiting on the user, and the queue the publisher works through.
CREATE INDEX proposals_status ON proposals (status, scheduled_at);

-- A proposal with what was done on its activity, under the names its columns had, so a proposal
-- still reads as one row (models::proposals, `Proposal::from_row`):
--
--   reaction, reacted_at, reacted_by    the reaction standing (the latest not taken back)
--   reposted_at, reposted_by            the first repost
--   published_at, linkedin_urn,         the first comment; `text` is that comment's when there
--     commented_by                      is one, else the one approved
--
--   source      by
--   schedule    publora
--   any other   user
--
-- `rowid` is the proposal's own, which a view has none of, so reads can break a tie in
-- `created_at` by the order proposals were stored in, as they did on the table.
CREATE VIEW proposals_engaged_view AS
SELECT proposals.rowid AS rowid, proposals.id, proposals.activity_id, proposals.kind, proposals.status, proposals.error,
	proposals.suggested_reaction, proposals.suggested_action, proposals.suggestion_reason,
	proposals.planned_reaction, proposals.planned_repost, proposals.reaction_due_at,
	proposals.repost_due_at, proposals.scheduled_at, proposals.publishing_at,
	proposals.created_at, proposals.updated_at,
	coalesce(commented.text, proposals.text) AS text,
	commented.made_at AS published_at,
	commented.linkedin_urn AS linkedin_urn,
	CASE WHEN commented.source = 'schedule' THEN 'publora' WHEN commented.id IS NOT NULL THEN 'user'
		END AS commented_by,
	reacted.reaction AS reaction,
	reacted.made_at AS reacted_at,
	CASE WHEN reacted.source = 'schedule' THEN 'publora' WHEN reacted.id IS NOT NULL THEN 'user'
		END AS reacted_by,
	reposted.made_at AS reposted_at,
	CASE WHEN reposted.source = 'schedule' THEN 'publora' WHEN reposted.id IS NOT NULL THEN 'user'
		END AS reposted_by
FROM proposals
LEFT JOIN engagements AS reacted ON reacted.id = (
	SELECT id FROM engagements
	WHERE activity_id = proposals.activity_id AND part = 'reaction' AND undone_at IS NULL
	ORDER BY made_at DESC, rowid DESC LIMIT 1)
LEFT JOIN engagements AS reposted ON reposted.id = (
	SELECT id FROM engagements
	WHERE activity_id = proposals.activity_id AND part = 'repost'
	ORDER BY made_at, rowid LIMIT 1)
LEFT JOIN engagements AS commented ON commented.id = (
	SELECT id FROM engagements
	WHERE activity_id = proposals.activity_id AND part = 'comment'
	ORDER BY made_at, rowid LIMIT 1);
