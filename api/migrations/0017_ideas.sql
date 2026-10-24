-- Ideas and content tags (docs/content.md, §4.1): what the org means to write about, on a board
-- of groups it names and orders, Buffer-style, each idea with the content tags and refs that go
-- with it. All of it the org's: any member reads and changes any of it.

-- The org's own tags for its content (ideas now; refs, assets and publications later), apart
-- from the activity tags, whose priority for review means nothing here.
CREATE TABLE content_tags (
    id TEXT PRIMARY KEY,
    org_id TEXT NOT NULL REFERENCES orgs (id) ON DELETE CASCADE,
    -- "Hiring": trimmed, 1 to 40 characters, unique in the org whatever its case.
    name TEXT NOT NULL COLLATE NOCASE CHECK (name = trim(name) AND length(name) BETWEEN 1 AND 40),
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    UNIQUE (org_id, name),
    UNIQUE (org_id, id)
) STRICT;

-- The board's groups, left to right by `position`. An org gets "New", "Drafting" and "Ready"
-- the first time its groups are read (models/ideas.rs), and always keeps one.
CREATE TABLE idea_groups (
    id TEXT PRIMARY KEY,
    org_id TEXT NOT NULL REFERENCES orgs (id) ON DELETE CASCADE,
    -- "Drafting": trimmed, 1 to 40 characters, unique in the org whatever its case.
    name TEXT NOT NULL COLLATE NOCASE CHECK (name = trim(name) AND length(name) BETWEEN 1 AND 40),
    position INTEGER NOT NULL,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    UNIQUE (org_id, name),
    UNIQUE (org_id, id)
) STRICT;

-- An idea: a few words or a whole outline, in markdown, in a group, top to bottom by `position`
-- (any integer: one added on top takes one less than the top's).
CREATE TABLE ideas (
    id TEXT PRIMARY KEY,
    org_id TEXT NOT NULL REFERENCES orgs (id) ON DELETE CASCADE,
    -- Its group. Not cascaded: a group's ideas move to another before it goes.
    group_id TEXT NOT NULL,
    position INTEGER NOT NULL,
    -- The member who wrote it.
    created_by TEXT NOT NULL REFERENCES users (id),
    -- Trimmed, 1 to 20,000 characters.
    body TEXT NOT NULL CHECK (body = trim(body) AND length(body) BETWEEN 1 AND 20000),
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    FOREIGN KEY (org_id, group_id) REFERENCES idea_groups (org_id, id),
    UNIQUE (org_id, id)
) STRICT;

CREATE INDEX ideas_board ON ideas (org_id, group_id, position, id);

-- An idea's content tags, each once, all of its own org.
CREATE TABLE idea_tags (
    org_id TEXT NOT NULL,
    idea_id TEXT NOT NULL,
    tag_id TEXT NOT NULL,
    PRIMARY KEY (idea_id, tag_id),
    FOREIGN KEY (org_id, idea_id) REFERENCES ideas (org_id, id) ON DELETE CASCADE,
    FOREIGN KEY (org_id, tag_id) REFERENCES content_tags (org_id, id) ON DELETE CASCADE
) STRICT;

CREATE INDEX idea_tags_tag ON idea_tags (tag_id);

-- The refs that go with an idea, each once, of its own org; a ref removed leaves the idea.
CREATE UNIQUE INDEX refs_org ON refs (org_id, id);

CREATE TABLE idea_refs (
    org_id TEXT NOT NULL,
    idea_id TEXT NOT NULL,
    ref_id TEXT NOT NULL,
    PRIMARY KEY (idea_id, ref_id),
    FOREIGN KEY (org_id, idea_id) REFERENCES ideas (org_id, id) ON DELETE CASCADE,
    FOREIGN KEY (org_id, ref_id) REFERENCES refs (org_id, id) ON DELETE CASCADE
) STRICT;

CREATE INDEX idea_refs_ref ON idea_refs (ref_id);
