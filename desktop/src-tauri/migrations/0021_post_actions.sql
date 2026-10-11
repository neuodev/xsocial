-- Beyond a comment, a lead's post can be liked or reposted, and some posts only deserve that.
--
-- `action` is what Claude suggests doing with the post, with `action_reason` in a line for the
-- user: like it, repost it, or comment on it (its three choices are written either way, so the
-- user can still comment). Null for a reply to a comment, which is only ever answered, and for
-- proposals written before this.
--
-- `liked_at` and `reposted_at` record that the user liked or reposted the post through Publora,
-- and `repost_urn` the repost's own URN on LinkedIn. They are set at once rather than queued, and
-- apart from the comment's `status`: a post can be liked and commented on alike. Liking or
-- reposting a post still in review settles it without a comment (it is declined), so a post that
-- only deserves a like takes one click.
--
-- Columns rather than a new status: a new status needs the table rebuilt (see
-- 0015_publishing.sql).
ALTER TABLE proposals ADD COLUMN action TEXT
	CHECK (action IS NULL OR action IN ('like', 'repost', 'comment'));
ALTER TABLE proposals ADD COLUMN action_reason TEXT;
ALTER TABLE proposals ADD COLUMN liked_at INTEGER;
ALTER TABLE proposals ADD COLUMN reposted_at INTEGER;
ALTER TABLE proposals ADD COLUMN repost_urn TEXT
	CHECK (repost_urn IS NULL OR reposted_at IS NOT NULL);
