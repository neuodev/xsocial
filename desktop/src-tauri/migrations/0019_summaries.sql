-- What a lead's post is about, in one or two Arabic sentences, shown on its card in the feed so
-- the user grasps it before reading it. Claude writes it in the same answer as the post's
-- proposal (src/engagement.rs), a few dozen tokens more rather than a call of its own, so it is
-- null until that proposal is written. A comment has none, and neither has a post whose
-- proposal was written before this.
ALTER TABLE activities ADD COLUMN summary TEXT CHECK (summary IS NULL OR length(summary) > 0);
