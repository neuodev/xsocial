-- Reactions are no longer collected (models::scrapes::Source::ALL): the user does not follow them.
-- The ones collected before are deleted rather than hidden, so the feed, its counts and Claude's
-- view of a lead stay about posts and comments. No proposal answers a reaction, so none is lost.
-- The scrapes that collected them stay, as the history of the runs they belong to.
DELETE FROM activities WHERE kind = 'reaction';
