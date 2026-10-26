-- The ideas an issue carries out (docs/issues.md, §5.2): an idea linked to an issue means someone
-- is on it. Each issue any number of the org's ideas, each idea any number of its issues, each pair
-- once; removing either takes the link with it, the other staying.
CREATE TABLE issue_ideas (
    org_id TEXT NOT NULL,
    issue_id TEXT NOT NULL,
    idea_id TEXT NOT NULL,
    -- When it was linked, to list an issue's ideas oldest linked first.
    created_at INTEGER NOT NULL,
    PRIMARY KEY (issue_id, idea_id),
    FOREIGN KEY (org_id, issue_id) REFERENCES issues (org_id, id) ON DELETE CASCADE,
    FOREIGN KEY (org_id, idea_id) REFERENCES ideas (org_id, id) ON DELETE CASCADE
) STRICT;

-- An idea's issues.
CREATE INDEX issue_ideas_idea ON issue_ideas (idea_id);
