-- Publications (docs/content.md, §4.5): the org's posts live in Publora, each a post group, and
-- nothing of them is copied here. What is kept is only what Publora has no place for, keyed by
-- Publora's group id: who drafted it and the idea it came from (`publication_sources`), the refs
-- it learned from (`publication_refs`), its content tags (`publication_tags`), and which file of
-- the library each medium attached to it is (`publication_assets`, by Publora's media id).
-- Made with the group and deleted with it; one Publora no longer has is ignored.
--
-- And, for an org developing with the pretend Publora (0016, src/mock.rs), the pretend posts
-- themselves (`mock_publications`), so its drafts stay as a real Publora would keep them.

CREATE TABLE publication_sources (
    org_id TEXT NOT NULL REFERENCES orgs (id) ON DELETE CASCADE,
    -- Publora's post group id: "507f1f77bcf86cd799439011".
    publication_id TEXT NOT NULL CHECK (length(publication_id) BETWEEN 1 AND 200),
    -- The member who drafted it.
    created_by TEXT NOT NULL REFERENCES users (id),
    -- The idea it was drafted from; none once that idea is gone.
    idea_id TEXT REFERENCES ideas (id) ON DELETE SET NULL,
    created_at INTEGER NOT NULL,
    PRIMARY KEY (org_id, publication_id)
) STRICT;

CREATE INDEX publication_sources_idea ON publication_sources (idea_id)
    WHERE idea_id IS NOT NULL;

-- The refs it learned from, each once, of its own org; a ref removed leaves the publication.
CREATE TABLE publication_refs (
    org_id TEXT NOT NULL,
    publication_id TEXT NOT NULL,
    ref_id TEXT NOT NULL,
    PRIMARY KEY (org_id, publication_id, ref_id),
    FOREIGN KEY (org_id, publication_id) REFERENCES publication_sources (org_id, publication_id)
        ON DELETE CASCADE,
    FOREIGN KEY (org_id, ref_id) REFERENCES refs (org_id, id) ON DELETE CASCADE
) STRICT;

CREATE INDEX publication_refs_ref ON publication_refs (ref_id);

-- Its content tags, each once, of its own org.
CREATE TABLE publication_tags (
    org_id TEXT NOT NULL,
    publication_id TEXT NOT NULL,
    tag_id TEXT NOT NULL,
    PRIMARY KEY (org_id, publication_id, tag_id),
    FOREIGN KEY (org_id, publication_id) REFERENCES publication_sources (org_id, publication_id)
        ON DELETE CASCADE,
    FOREIGN KEY (org_id, tag_id) REFERENCES content_tags (org_id, id) ON DELETE CASCADE
) STRICT;

CREATE INDEX publication_tags_tag ON publication_tags (tag_id);

-- Which file of the library each medium attached is, by Publora's media id; the link goes with
-- the file, should it leave the library (Publora keeps its own copy).
CREATE TABLE publication_assets (
    org_id TEXT NOT NULL,
    publication_id TEXT NOT NULL,
    -- Publora's media id: "65f8a1b2c3d4e5f6a7b8c9d0".
    media_id TEXT NOT NULL CHECK (length(media_id) BETWEEN 1 AND 200),
    asset_id TEXT NOT NULL,
    PRIMARY KEY (org_id, publication_id, media_id),
    FOREIGN KEY (org_id, publication_id) REFERENCES publication_sources (org_id, publication_id)
        ON DELETE CASCADE,
    FOREIGN KEY (org_id, asset_id) REFERENCES assets (org_id, id) ON DELETE CASCADE
) STRICT;

CREATE INDEX publication_assets_asset ON publication_assets (asset_id);

-- The pretend Publora's post groups, for an org developing with it: what Publora would keep of
-- each, as its get-post answers it (src/mock.rs reads them back in Publora's words).
CREATE TABLE mock_publications (
    org_id TEXT NOT NULL REFERENCES orgs (id) ON DELETE CASCADE,
    id TEXT NOT NULL,
    content TEXT NOT NULL,
    -- Its channels: ["linkedin-mock-jane"].
    platforms TEXT NOT NULL DEFAULT '[]'
        CHECK (json_valid(platforms) AND json_type(platforms) = 'array'),
    -- Publora's own word: "draft", "scheduled"…
    status TEXT NOT NULL CHECK (length(status) > 0),
    -- When it goes out, as Publora writes it; null for a draft.
    scheduled_time TEXT,
    first_comment TEXT,
    -- Its media: [{ "mediaId", "sourceFileName", "type", "mimeType", "status" }].
    media TEXT NOT NULL DEFAULT '[]' CHECK (json_valid(media) AND json_type(media) = 'array'),
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    PRIMARY KEY (org_id, id)
) STRICT;

CREATE INDEX mock_publications_created ON mock_publications (org_id, created_at, id);
