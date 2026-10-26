-- Issues (docs/issues.md, §3): the org's pieces of work, Linear-style, each with where it stands,
-- how urgent it is, who has it and its labels. All of it the org's: any member reads and changes
-- any of it. Sub-issues, projects, comments and the ideas an issue carries out come in their own
-- migrations.

-- The last number an org gave an issue, so the next is one more: `#42` stays the 42nd issue's
-- even once it is removed, which taking the highest number left would not ensure. No row until
-- the org's first issue.
CREATE TABLE issue_numbers (
    org_id TEXT PRIMARY KEY REFERENCES orgs (id) ON DELETE CASCADE,
    last INTEGER NOT NULL CHECK (last > 0)
) STRICT;

-- The org's names for kinds of issues ("Bug", "Design"), apart from the leads' tags and the
-- content tags.
CREATE TABLE issue_labels (
    id TEXT PRIMARY KEY,
    org_id TEXT NOT NULL REFERENCES orgs (id) ON DELETE CASCADE,
    -- "Bug": trimmed, 1 to 40 characters, unique in the org whatever its case.
    name TEXT NOT NULL COLLATE NOCASE CHECK (name = trim(name) AND length(name) BETWEEN 1 AND 40),
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    UNIQUE (org_id, name),
    UNIQUE (org_id, id)
) STRICT;

CREATE TABLE issues (
    id TEXT PRIMARY KEY,
    org_id TEXT NOT NULL REFERENCES orgs (id) ON DELETE CASCADE,
    -- Its number in the org, from 1 (`issue_numbers`).
    number INTEGER NOT NULL CHECK (number > 0),
    -- One line, trimmed, 1 to 255 characters.
    title TEXT NOT NULL CHECK (
        title = trim(title) AND length(title) BETWEEN 1 AND 255
        AND instr(title, char(10)) = 0 AND instr(title, char(13)) = 0
    ),
    -- Markdown, trimmed, 1 to 20,000 characters; null for none.
    description TEXT CHECK (
        description = trim(description) AND length(description) BETWEEN 1 AND 20000
    ),
    -- xsocial_core::issues::status::Status, priority::Priority.
    status TEXT NOT NULL
        CHECK (status IN ('backlog', 'todo', 'in-progress', 'in-review', 'done', 'canceled')),
    priority TEXT NOT NULL CHECK (priority IN ('none', 'urgent', 'high', 'medium', 'low')),
    -- The member who has it; null while no one does, and once they leave the org (models/
    -- members.rs, `remove`, in the same batch).
    assignee_id TEXT REFERENCES users (id) ON DELETE SET NULL,
    -- When it is due, a day that exists: "2026-11-02"; never "2026-02-30" or "2 Nov".
    due_on TEXT CHECK (date(due_on) IS due_on),
    -- The member who made it.
    created_by TEXT NOT NULL REFERENCES users (id),
    -- The first time it was in progress or in review; when it closed, set exactly while it is
    -- done or canceled (xsocial_core::issues::status::stamped).
    started_at INTEGER,
    completed_at INTEGER,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    CHECK ((completed_at IS NOT NULL) = (status IN ('done', 'canceled'))),
    UNIQUE (org_id, number),
    UNIQUE (org_id, id)
) STRICT;

-- The lists, kept to statuses and to whom has them (My issues).
CREATE INDEX issues_status ON issues (org_id, status);
CREATE INDEX issues_assignee ON issues (org_id, assignee_id);

-- An issue's labels, each once, all of its own org.
CREATE TABLE issue_label_links (
    org_id TEXT NOT NULL,
    issue_id TEXT NOT NULL,
    label_id TEXT NOT NULL,
    PRIMARY KEY (issue_id, label_id),
    FOREIGN KEY (org_id, issue_id) REFERENCES issues (org_id, id) ON DELETE CASCADE,
    FOREIGN KEY (org_id, label_id) REFERENCES issue_labels (org_id, id) ON DELETE CASCADE
) STRICT;

CREATE INDEX issue_label_links_label ON issue_label_links (label_id);
