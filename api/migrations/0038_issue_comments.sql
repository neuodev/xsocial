-- Comments on issues (docs/issues.md, §6): a member's message on an issue, in markdown, in a table
-- of their own rather than one shared with the ideas' comments, so each goes with what it is on.
-- Any member writes one; only its writer edits it; its writer or an admin removes it (the routes).
CREATE TABLE issue_comments (
    id TEXT PRIMARY KEY,
    org_id TEXT NOT NULL,
    issue_id TEXT NOT NULL,
    -- The member who wrote it; kept as they leave the org, as an issue's maker is.
    created_by TEXT NOT NULL REFERENCES users (id),
    -- Markdown, trimmed, 1 to 10,000 characters.
    body TEXT NOT NULL CHECK (body = trim(body) AND length(body) BETWEEN 1 AND 10000),
    created_at INTEGER NOT NULL,
    -- Past `created_at` once it was edited.
    updated_at INTEGER NOT NULL CHECK (updated_at >= created_at),
    FOREIGN KEY (org_id, issue_id) REFERENCES issues (org_id, id) ON DELETE CASCADE,
    UNIQUE (org_id, id)
) STRICT;

-- An issue's thread, oldest first.
CREATE INDEX issue_comments_thread ON issue_comments (issue_id, created_at, id);
