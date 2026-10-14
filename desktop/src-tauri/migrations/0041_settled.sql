-- The user settles an activity once they have engaged with it, or chosen not to: "settled", the
-- word the app uses for it everywhere, rather than "done", which a schedule's status already
-- means. The index on it follows the column.
ALTER TABLE activities RENAME COLUMN done_at TO settled_at;

-- An activity is no longer "new" until the user has seen it: the review is what waits for them,
-- so the feed no longer tracks what they have seen. The index on it goes first, as SQLite keeps
-- an indexed column.
DROP INDEX activities_unseen;
ALTER TABLE activities DROP COLUMN seen_at;
