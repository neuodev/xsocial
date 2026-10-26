-- Comments on ideas (docs/issues.md, §6): a member's message on an idea, in markdown, in a table
-- of its own, as an issue's are (0038_issue_comments.sql, 0041_comment_replies.sql), the two
-- sharing their rules (xsocial_core::comments) and their UI, not their table. Threads, Linear's:
-- a comment answers one opening a thread on the same idea, one level deep (the route checks it);
-- removing it removes its replies. Any member writes one; only its writer edits it; its writer
-- or an admin removes it (the routes). The idea removed, its comments go with it.
CREATE TABLE idea_comments (
    id TEXT PRIMARY KEY,
    org_id TEXT NOT NULL,
    idea_id TEXT NOT NULL,
    parent_id TEXT REFERENCES idea_comments (id) ON DELETE CASCADE CHECK (parent_id <> id),
    -- The member who wrote it; kept as they leave the org, as an issue's comment's writer is.
    created_by TEXT NOT NULL REFERENCES users (id),
    -- Markdown, trimmed, 1 to 10,000 characters.
    body TEXT NOT NULL CHECK (body = trim(body) AND length(body) BETWEEN 1 AND 10000),
    created_at INTEGER NOT NULL,
    -- Past `created_at` once it was edited.
    updated_at INTEGER NOT NULL CHECK (updated_at >= created_at),
    FOREIGN KEY (org_id, idea_id) REFERENCES ideas (org_id, id) ON DELETE CASCADE,
    UNIQUE (org_id, id)
) STRICT;

-- An idea's threads, oldest first; and their replies.
CREATE INDEX idea_comments_thread ON idea_comments (idea_id, created_at, id);
CREATE INDEX idea_comments_parent ON idea_comments (parent_id, created_at, id);
