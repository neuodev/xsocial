-- Replies (docs/issues.md, §6): a comment answering another on the same issue, in the thread that
-- one opens, one level deep, as Linear's. The route checks the comment replied to opens a thread
-- on the same issue (xsocial_core::issues::comment::reply_problem). Removing it removes its
-- replies (CASCADE): a thread goes whole. A single-column key, as a sub-issue's parent's is.
ALTER TABLE issue_comments ADD COLUMN parent_id TEXT
    REFERENCES issue_comments (id) ON DELETE CASCADE
    CHECK (parent_id <> id);

-- A page of threads reads the comments opening them, then their replies.
CREATE INDEX issue_comments_parent ON issue_comments (parent_id, created_at, id);
