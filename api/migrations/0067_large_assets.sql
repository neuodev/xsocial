-- Assets up to 1 GB (packages/core's `MAX_BYTES`), sent in parts past the 100 MB one request
-- carries (src/assets/uploads.rs): 0019's `assets`, whose CHECK held an asset to 100 MB, rebuilt
-- without its CHECKs, which SQLite can't drop. What they said is the code's to keep, as it does
-- already (src/assets.rs, packages/core's `assets`):
--
-- | rule                                          | kept by                                  |
-- | --------------------------------------------- | ---------------------------------------- |
-- | its kind follows its type                     | `Kind::of`, read from its type           |
-- | a name trimmed, 1 to 200 characters           | `named`                                  |
-- | a type/subtype of at most 200 characters      | `mime`                                   |
-- | 1 byte to 1 GB                                | `add`, `uploads::start` and `end`        |
-- | content, design-system or reference           | `Purpose`; `Source` likewise             |
-- | a note up to 2,000, alt text up to 1,000      | `bounded`                                |
-- | a `url` source has its address                | `add`                                    |
-- | a reference never ships                       | `shipping_problem`                       |
--
-- Dropping the old table deletes its rows first, which takes with them (ON DELETE CASCADE) its
-- tags, the media of publications, and file refs, and with those refs, their ideas, tags and
-- publications: each kept aside here and put back once the new table has the old one's name.

CREATE TABLE assets_kept_tags AS SELECT * FROM asset_tags;
CREATE TABLE assets_kept_media AS SELECT * FROM publication_assets;
CREATE TABLE assets_kept_refs AS SELECT * FROM refs WHERE asset_id IS NOT NULL;
CREATE TABLE assets_kept_idea_refs AS
    SELECT * FROM idea_refs WHERE ref_id IN (SELECT id FROM assets_kept_refs);
CREATE TABLE assets_kept_ref_tags AS
    SELECT * FROM ref_tags WHERE ref_id IN (SELECT id FROM assets_kept_refs);
CREATE TABLE assets_kept_publication_refs AS
    SELECT * FROM publication_refs WHERE ref_id IN (SELECT id FROM assets_kept_refs);

CREATE TABLE assets_new (
    id TEXT PRIMARY KEY,
    org_id TEXT NOT NULL REFERENCES orgs (id) ON DELETE CASCADE,
    -- The member who added it.
    created_by TEXT NOT NULL REFERENCES users (id),
    -- `image`, `video` or `file`, by its type's top level.
    kind TEXT NOT NULL,
    -- Its file's name: "team.png".
    name TEXT NOT NULL,
    -- Its MIME type: "image/png".
    mime TEXT NOT NULL,
    -- How big it is: up to 1 GB.
    bytes INTEGER NOT NULL,
    -- `content`, `design-system` or `reference`.
    purpose TEXT NOT NULL,
    -- When it first went out in one of the org's published posts: when Publora said so, or by
    -- hand for one posted before. Never for someone else's (a reference).
    shipped_at INTEGER,
    -- What it is and when to use it.
    note TEXT,
    -- What it shows, for those who can't see it.
    alt TEXT,
    -- `upload`, `url`, `ref` or `activity`.
    source TEXT NOT NULL,
    -- The address it was fetched from, when it came from one.
    source_url TEXT,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    UNIQUE (org_id, id)
) STRICT;

INSERT INTO assets_new
    (id, org_id, created_by, kind, name, mime, bytes, purpose, shipped_at, note, alt, source,
     source_url, created_at, updated_at)
SELECT id, org_id, created_by, kind, name, mime, bytes, purpose, shipped_at, note, alt, source,
       source_url, created_at, updated_at
FROM assets;

DROP TABLE assets;
ALTER TABLE assets_new RENAME TO assets;

-- The org's assets, the latest added first; of one purpose, the same.
CREATE INDEX assets_created ON assets (org_id, created_at, id);
CREATE INDEX assets_purpose ON assets (org_id, purpose, created_at, id);

-- What the drop took, put back: what holds an asset first, then what holds those.
INSERT INTO asset_tags SELECT * FROM assets_kept_tags;
INSERT INTO publication_assets SELECT * FROM assets_kept_media;
INSERT INTO refs SELECT * FROM assets_kept_refs;
INSERT INTO idea_refs SELECT * FROM assets_kept_idea_refs;
INSERT INTO ref_tags SELECT * FROM assets_kept_ref_tags;
INSERT INTO publication_refs SELECT * FROM assets_kept_publication_refs;

DROP TABLE assets_kept_tags;
DROP TABLE assets_kept_media;
DROP TABLE assets_kept_refs;
DROP TABLE assets_kept_idea_refs;
DROP TABLE assets_kept_ref_tags;
DROP TABLE assets_kept_publication_refs;
