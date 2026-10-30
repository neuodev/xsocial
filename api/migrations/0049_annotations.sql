-- Annotations on a pull request's lines (docs/pulls.md, §6.5; xsocial_core::annotations): a member
-- selects lines of a changed file and highlights them, with a comment or without, as Zed and GitHub
-- let one; any member replies under it, in a thread one level deep (annotation_replies), and any
-- member resolves it. Each is kept by the pull request, the file's path, the side (`head`, the lines
-- after the change; `base`, those before it), its lines, and the commit that side was read at, so
-- one made before a push shows as outdated once its side moved. They stay in Xsocial, never posted
-- to GitHub. Removing the repository takes them with it; removing one takes its replies.
--
-- | number | path           | side | start_line | end_line | commit_sha | body       | resolved_by |
-- | ------ | -------------- | ---- | ---------- | -------- | ---------- | ---------- | ----------- |
-- | 118    | api/src/lib.rs | head | 40         | 42       | 9f3c1d2…   | Why twice? | null        |
-- | 118    | api/src/lib.rs | base | 7          | 7        | 1d5fe91…   | null       | omar        |
CREATE TABLE annotations (
    id TEXT PRIMARY KEY,
    org_id TEXT NOT NULL,
    repository_id TEXT NOT NULL,
    -- The pull request's number on its repository: 118 for acme/app#118.
    number INTEGER NOT NULL CHECK (number > 0),
    -- The file's path on the head, as GitHub lists it.
    path TEXT NOT NULL CHECK (length(path) BETWEEN 1 AND 1000),
    -- xsocial_core::annotations::Side.
    side TEXT NOT NULL CHECK (side IN ('head', 'base')),
    -- Its lines on that side, both counted, at most 1,000 (core's `MAX_LINES`): 40 to 42 is three.
    start_line INTEGER NOT NULL CHECK (start_line >= 1),
    end_line INTEGER NOT NULL CHECK (end_line >= start_line AND end_line - start_line < 1000),
    -- The commit that side was read at when it was made, as GitHub names it.
    commit_sha TEXT NOT NULL CHECK (length(commit_sha) BETWEEN 7 AND 64),
    -- Its comment, Markdown, trimmed, 1 to 10,000 characters; null for lines only highlighted.
    body TEXT CHECK (body = trim(body) AND length(body) BETWEEN 1 AND 10000),
    -- The member who made it; kept as they leave the org, as an issue comment's writer is.
    created_by TEXT NOT NULL REFERENCES users (id),
    created_at INTEGER NOT NULL,
    -- Past `created_at` once its comment was edited.
    updated_at INTEGER NOT NULL CHECK (updated_at >= created_at),
    -- Who resolved its thread, and when: both set, or neither while it is open.
    resolved_by TEXT REFERENCES users (id),
    resolved_at INTEGER,
    CHECK ((resolved_by IS NULL) = (resolved_at IS NULL)),
    FOREIGN KEY (org_id, repository_id) REFERENCES repositories (org_id, id) ON DELETE CASCADE,
    UNIQUE (org_id, id)
) STRICT;

-- A pull request's annotations, oldest first.
CREATE INDEX annotations_pull ON annotations (org_id, repository_id, number, created_at, id);

-- The replies under an annotation, in its thread: any member writes one; only its writer edits it;
-- its writer or an admin removes it (src/annotations.rs).
CREATE TABLE annotation_replies (
    id TEXT PRIMARY KEY,
    org_id TEXT NOT NULL,
    annotation_id TEXT NOT NULL,
    -- The member who wrote it; kept as they leave the org.
    created_by TEXT NOT NULL REFERENCES users (id),
    -- Markdown, trimmed, 1 to 10,000 characters.
    body TEXT NOT NULL CHECK (body = trim(body) AND length(body) BETWEEN 1 AND 10000),
    created_at INTEGER NOT NULL,
    -- Past `created_at` once it was edited.
    updated_at INTEGER NOT NULL CHECK (updated_at >= created_at),
    FOREIGN KEY (org_id, annotation_id) REFERENCES annotations (org_id, id) ON DELETE CASCADE,
    UNIQUE (org_id, id)
) STRICT;

-- An annotation's thread, oldest first.
CREATE INDEX annotation_replies_thread ON annotation_replies (annotation_id, created_at, id);
