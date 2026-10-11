-- Beyond a comment, a lead's post can be reacted to or reposted, and some posts only deserve that.
--
-- What Claude suggests doing with the post, with `suggestion_reason` in a line for the user: react
-- to it (with one of LinkedIn's reactions), repost it, or comment on it (its three choices are
-- written either way, so the user can still comment). All three null for a reply to a comment,
-- which is only ever answered, and for proposals written before this. A reaction is named only
-- with `react`, and a reason goes with every suggestion.
ALTER TABLE proposals ADD COLUMN suggested_action TEXT
	CHECK (suggested_action IS NULL OR suggested_action IN ('react', 'repost', 'comment'));
ALTER TABLE proposals ADD COLUMN suggested_reaction TEXT
	CHECK (suggested_reaction IS NULL OR (
		suggested_reaction IN ('like', 'celebrate', 'support', 'love', 'insightful', 'funny')
		AND suggested_action = 'react'
	));
ALTER TABLE proposals ADD COLUMN suggestion_reason TEXT
	CHECK ((suggestion_reason IS NULL) = (suggested_action IS NULL))
	CHECK (suggested_action IS NOT 'react' OR suggested_reaction IS NOT NULL);

-- The user's own reaction to the post and when they gave it, and when they reposted it (as the
-- post `repost_urn` on LinkedIn). Set at once through Publora rather than queued, and apart from
-- the comment's `status`: a post can be reacted to and commented on alike. Reacting to or
-- reposting a post still in review settles it without a comment (it is declined), so a post that
-- only deserves a reaction takes one click. A reaction can be changed or taken back.
--
-- Columns rather than a new status: a new status needs the table rebuilt (see
-- 0015_publishing.sql).
ALTER TABLE proposals ADD COLUMN reaction TEXT
	CHECK (reaction IS NULL OR reaction IN ('like', 'celebrate', 'support', 'love', 'insightful', 'funny'));
ALTER TABLE proposals ADD COLUMN reacted_at INTEGER
	CHECK ((reacted_at IS NULL) = (reaction IS NULL));
ALTER TABLE proposals ADD COLUMN reposted_at INTEGER;
ALTER TABLE proposals ADD COLUMN repost_urn TEXT
	CHECK ((repost_urn IS NULL) = (reposted_at IS NULL));
