-- What the app will send through Publora moves from the proposals to the schedules
-- (0036_schedules.sql): each part a proposal had due, and each comment it approved, becomes a
-- schedule, and the columns that held them are dropped. A proposal reads them back through the
-- view `proposals_engaged_view`, rebuilt below, under the names those columns had.
--
--   moved from proposals                  to a schedule
--   reaction_due_at, planned_reaction     part 'reaction', 'scheduled', due then
--   repost_due_at                         part 'repost', 'scheduled', due then
--   text, scheduled_at                    part 'comment', with that text, due then:
--                                           'done' when Publora published it, as its engagement
--                                           'cancelled' when the user commented by hand instead
--                                           'scheduled' otherwise, failed proposals included,
--                                           which retrying sends
--   publishing_at                         nothing: the app is closed while this runs, so nothing
--                                         is being sent (the last start failed what was)
--
-- db::migrate runs this with foreign keys off, so dropping the old table leaves the rows that
-- point at it alone (choices, transcripts, messages, schedules), and checks them after.

-- A random id each, as 0037_engagements.sql gives them.
INSERT INTO schedules (id, proposal_id, part, reaction, due_at, created_at, updated_at)
SELECT lower(hex(randomblob(16))), id, 'reaction', planned_reaction, reaction_due_at, updated_at,
	updated_at
FROM proposals WHERE reaction_due_at IS NOT NULL;

INSERT INTO schedules (id, proposal_id, part, due_at, created_at, updated_at)
SELECT lower(hex(randomblob(16))), id, 'repost', repost_due_at, updated_at, updated_at
FROM proposals WHERE repost_due_at IS NOT NULL;

INSERT INTO schedules (id, proposal_id, part, text, due_at, status, engagement_id, created_at,
	updated_at)
SELECT lower(hex(randomblob(16))), proposals.id, 'comment', proposals.text, proposals.scheduled_at,
	CASE
		WHEN commented.source = 'schedule' THEN 'done'
		WHEN commented.id IS NOT NULL THEN 'cancelled'
		ELSE 'scheduled'
	END,
	CASE WHEN commented.source = 'schedule' THEN commented.id END,
	proposals.updated_at, proposals.updated_at
FROM proposals
LEFT JOIN engagements AS commented ON commented.id = (
	SELECT id FROM engagements
	WHERE activity_id = proposals.activity_id AND part = 'comment'
	ORDER BY made_at, rowid LIMIT 1)
WHERE proposals.text IS NOT NULL AND proposals.scheduled_at IS NOT NULL;

DROP VIEW proposals_engaged_view;

-- The proposals table with only what was proposed and how the user reviewed it.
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
	created_at INTEGER NOT NULL,
	updated_at INTEGER NOT NULL,
	CHECK ((status = 'failed') = (error IS NOT NULL)),
	CHECK ((suggested_action IS NULL) = (suggested_reaction IS NULL)),
	CHECK ((suggested_action IS NULL) = (suggestion_reason IS NULL)),
	CHECK (kind = 'comment' OR (suggested_action IS NULL AND planned_reaction IS NULL AND planned_repost = 0))
) STRICT;

INSERT INTO proposals_next (id, activity_id, kind, status, error, suggested_reaction,
	suggested_action, suggestion_reason, planned_reaction, planned_repost, created_at, updated_at)
SELECT id, activity_id, kind, status, error, suggested_reaction, suggested_action,
	suggestion_reason, planned_reaction, planned_repost, created_at, updated_at
FROM proposals;

DROP TABLE proposals;

ALTER TABLE proposals_next RENAME TO proposals;

-- The proposals waiting on the user, and the writer's queue.
CREATE INDEX proposals_status ON proposals (status, created_at);

-- A proposal with what is scheduled for it and what was done on its activity, under the names
-- its columns had, so a proposal still reads as one row (models::proposals, `Proposal::from_row`):
--
--   reaction_due_at, repost_due_at   when its reaction, its repost is due: a schedule of that
--                                    part still waiting or being sent
--   text, scheduled_at               its comment: the one made on LinkedIn (its engagement's
--                                    text) if any, else the one approved (the latest schedule of
--                                    its comment not cancelled) and when that is due
--   publishing_at                    when a part of it started being sent, while one is
--   reaction, reacted_at, reacted_by the reaction standing (the latest not taken back)
--   reposted_at, reposted_by         the first repost
--   published_at, linkedin_urn,      the first comment
--     commented_by
--
--   source      by
--   schedule    publora
--   any other   user
--
-- `rowid` is the proposal's own, which a view has none of, so reads can break a tie in
-- `created_at` by the order proposals were stored in, as they did on the table.
CREATE VIEW proposals_engaged_view AS
SELECT proposals.rowid AS rowid, proposals.id, proposals.activity_id, proposals.kind,
	proposals.status, proposals.error, proposals.suggested_reaction, proposals.suggested_action,
	proposals.suggestion_reason, proposals.planned_reaction, proposals.planned_repost,
	proposals.created_at, proposals.updated_at,
	reacting.due_at AS reaction_due_at,
	reposting.due_at AS repost_due_at,
	coalesce(commented.text, approved.text) AS text,
	approved.due_at AS scheduled_at,
	sending.updated_at AS publishing_at,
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
LEFT JOIN schedules AS reacting ON reacting.proposal_id = proposals.id
	AND reacting.part = 'reaction' AND reacting.status IN ('scheduled', 'sending')
LEFT JOIN schedules AS reposting ON reposting.proposal_id = proposals.id
	AND reposting.part = 'repost' AND reposting.status IN ('scheduled', 'sending')
LEFT JOIN schedules AS approved ON approved.id = (
	SELECT id FROM schedules
	WHERE proposal_id = proposals.id AND part = 'comment' AND status <> 'cancelled'
	ORDER BY created_at DESC, rowid DESC LIMIT 1)
LEFT JOIN schedules AS sending ON sending.id = (
	SELECT id FROM schedules WHERE proposal_id = proposals.id AND status = 'sending' LIMIT 1)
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
