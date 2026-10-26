-- Projects (docs/issues.md, §3): a larger outcome some of the org's issues belong to, Linear's,
-- with a lead, a status and dates. An issue need not belong to one; removing a project leaves its
-- issues, with none (SET NULL), as removing a parent leaves its sub-issues.
CREATE TABLE projects (
    id TEXT PRIMARY KEY,
    org_id TEXT NOT NULL REFERENCES orgs (id) ON DELETE CASCADE,
    -- "Hiring series": trimmed, 1 to 80 characters, unique in the org whatever its case.
    name TEXT NOT NULL COLLATE NOCASE CHECK (name = trim(name) AND length(name) BETWEEN 1 AND 80),
    -- One line on what it is for, trimmed, 1 to 255 characters; null for none.
    summary TEXT CHECK (
        summary = trim(summary) AND length(summary) BETWEEN 1 AND 255
        AND instr(summary, char(10)) = 0
    ),
    -- Its brief, markdown, trimmed, 1 to 20,000 characters; null for none.
    description TEXT CHECK (
        description = trim(description) AND length(description) BETWEEN 1 AND 20000
    ),
    -- xsocial_core::issues::project::ProjectStatus, priority::Priority.
    status TEXT NOT NULL
        CHECK (status IN ('backlog', 'planned', 'in-progress', 'completed', 'canceled')),
    priority TEXT NOT NULL CHECK (priority IN ('none', 'urgent', 'high', 'medium', 'low')),
    -- The member who leads it; null while no one does, and once they leave the org (models/
    -- members.rs, `remove`, in the same batch).
    lead_id TEXT REFERENCES users (id) ON DELETE SET NULL,
    -- When it starts and is meant to end, days that exist; the start never after the end.
    start_on TEXT CHECK (date(start_on) IS start_on),
    target_on TEXT CHECK (date(target_on) IS target_on),
    created_by TEXT NOT NULL REFERENCES users (id),
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    CHECK (start_on IS NULL OR target_on IS NULL OR start_on <= target_on),
    UNIQUE (org_id, name),
    UNIQUE (org_id, id)
) STRICT;

-- The issues each belongs to. The route checks the project is the issue's org's.
ALTER TABLE issues ADD COLUMN project_id TEXT REFERENCES projects (id) ON DELETE SET NULL;

CREATE INDEX issues_project ON issues (project_id);
