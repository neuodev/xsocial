-- A repository's layers (docs/pulls.md, §3.2): its admins' names for where a file sits, in the
-- order a pull request's changed files are read, each saying which files it holds, for Claude to
-- place them (xsocial_core::layers). At most 12, kept whole: an admin saves the list at once,
-- its rows replaced in one batch (models/layers.rs), so `position` is always 0, 1, 2, …
-- Removing the repository takes its layers with it.
--
-- | repository | position | name     | description                          |
-- | ---------- | -------- | -------- | ------------------------------------ |
-- | acme/app   | 0        | Schema   | SQL migrations under api/migrations  |
-- | acme/app   | 1        | Models   | Queries under api/src/models         |
-- | acme/app   | 2        | UI       | React under desktop/src              |
CREATE TABLE repository_layers (
    org_id TEXT NOT NULL,
    repository_id TEXT NOT NULL,
    -- Its place in the order, from 0; at most 12 layers (core's `MAX_LAYERS`).
    position INTEGER NOT NULL CHECK (position BETWEEN 0 AND 11),
    -- "Schema": trimmed, one line, 1 to 40 characters, unique in the repository whatever its
    -- case, and never "Other", kept for what fits no layer (core's `OTHER`; NOCASE: nor "other").
    name TEXT NOT NULL COLLATE NOCASE CHECK (
        name = trim(name) AND length(name) BETWEEN 1 AND 40
        AND instr(name, char(10)) = 0 AND instr(name, char(13)) = 0
        AND name <> 'Other'
    ),
    -- Which files it holds: trimmed, 1 to 300 characters.
    description TEXT NOT NULL
        CHECK (description = trim(description) AND length(description) BETWEEN 1 AND 300),
    PRIMARY KEY (repository_id, position),
    UNIQUE (repository_id, name),
    -- Of its repository's own org (the index 0045_pulls.sql made, `repositories_org`).
    FOREIGN KEY (org_id, repository_id) REFERENCES repositories (org_id, id) ON DELETE CASCADE
) STRICT;
