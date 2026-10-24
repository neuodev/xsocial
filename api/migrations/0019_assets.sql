-- Assets (docs/content.md, §4.3): the org's library of images, videos and files, put in ideas
-- and later attached to posts; Publora keeps media only inside a publication, so the library is
-- ours. Each asset's bytes are in R2 (src/assets.rs, `file_key`), written before its row.
--
-- Each says what it is for, so people and the agent never guess (packages/core, `Purpose`):
--
-- | purpose         | whose          | e.g.                                    | in a post      |
-- | --------------- | -------------- | --------------------------------------- | -------------- |
-- | `content`       | the org's      | a team photo, a product video, a guide  | it is for that |
-- | `design-system` | the org's      | the logos, colours, fonts, templates    | followed       |
-- | `reference`     | someone else's | a competitor's post, a mood board       | never          |
--
-- and, apart from it, when it first landed in production: went out in a published post.

CREATE TABLE assets (
    id TEXT PRIMARY KEY,
    org_id TEXT NOT NULL REFERENCES orgs (id) ON DELETE CASCADE,
    -- The member who added it.
    created_by TEXT NOT NULL REFERENCES users (id),
    -- By its type's top level: image/…, video/…, anything else a file.
    kind TEXT NOT NULL CHECK (
        kind = CASE WHEN lower(mime) GLOB 'image/*' THEN 'image'
                    WHEN lower(mime) GLOB 'video/*' THEN 'video'
                    ELSE 'file' END
    ),
    -- Its file's name, "team.png": trimmed, 1 to 200 characters.
    name TEXT NOT NULL CHECK (name = trim(name) AND length(name) BETWEEN 1 AND 200),
    -- Its MIME type, "image/png".
    mime TEXT NOT NULL CHECK (length(mime) BETWEEN 3 AND 200 AND instr(mime, '/') > 1),
    -- How big it is: up to 100 MB.
    bytes INTEGER NOT NULL CHECK (bytes BETWEEN 1 AND 104857600),
    purpose TEXT NOT NULL CHECK (purpose IN ('content', 'design-system', 'reference')),
    -- When it first went out in one of the org's published posts: when Publora said so, or by
    -- hand for one posted before. Never for someone else's (a reference).
    shipped_at INTEGER CHECK (shipped_at > 0),
    -- What it is and when to use it: trimmed, 1 to 2,000 characters.
    note TEXT CHECK (note = trim(note) AND length(note) BETWEEN 1 AND 2000),
    -- What it shows, for those who can't see it: trimmed, 1 to 1,000 characters.
    alt TEXT CHECK (alt = trim(alt) AND length(alt) BETWEEN 1 AND 1000),
    source TEXT NOT NULL CHECK (source IN ('upload', 'url', 'ref', 'activity')),
    -- The address it was fetched from, when it came from one.
    source_url TEXT CHECK (length(source_url) > 0),
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    CHECK (source <> 'url' OR source_url IS NOT NULL),
    CHECK (purpose <> 'reference' OR shipped_at IS NULL),
    UNIQUE (org_id, id)
) STRICT;

-- The org's assets, the latest added first; of one purpose, the same.
CREATE INDEX assets_created ON assets (org_id, created_at, id);
CREATE INDEX assets_purpose ON assets (org_id, purpose, created_at, id);

-- An asset's content tags, each once, all of its own org.
CREATE TABLE asset_tags (
    org_id TEXT NOT NULL,
    asset_id TEXT NOT NULL,
    tag_id TEXT NOT NULL,
    PRIMARY KEY (asset_id, tag_id),
    FOREIGN KEY (org_id, asset_id) REFERENCES assets (org_id, id) ON DELETE CASCADE,
    FOREIGN KEY (org_id, tag_id) REFERENCES content_tags (org_id, id) ON DELETE CASCADE
) STRICT;

CREATE INDEX asset_tags_tag ON asset_tags (tag_id);
