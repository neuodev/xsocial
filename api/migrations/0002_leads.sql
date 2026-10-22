-- The org's leads and what it keeps about them by hand: the blacklist, the tags, and the notes
-- members write on a lead (docs/cloud.md, §2). The desktop's tables of the same names (its
-- `blocklist` is the blacklist), each with its org (and who made it), and unique per org rather
-- than per database.

-- A person the org monitors, one per LinkedIn profile. Never deleted: removing one sets
-- `removed_at`, so its history stays, and adding it again brings it back.
CREATE TABLE leads (
    id TEXT PRIMARY KEY,
    org_id TEXT NOT NULL REFERENCES orgs (id) ON DELETE CASCADE,
    -- The member whose lead it is: its activities go to their review, written in their voice
    -- (§2). Whoever added it; an admin can reassign it.
    owner_id TEXT NOT NULL REFERENCES users (id),
    -- Always canonical (packages/core, leads::canonical_url).
    linkedin_url TEXT NOT NULL CHECK (linkedin_url LIKE 'https://www.linkedin.com/in/_%'),
    -- Null until the page it was added from, or a scrape, names it.
    name TEXT CHECK (name IS NULL OR length(name) > 0),
    picture_url TEXT CHECK (picture_url IS NULL OR length(picture_url) > 0),
    headline TEXT CHECK (headline IS NULL OR length(headline) > 0),
    location TEXT CHECK (location IS NULL OR length(location) > 0),
    -- When a run last looked its profile up, so one with no post yet counts as dormant rather
    -- than new (the desktop's priority.rs).
    looked_up_at INTEGER,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    removed_at INTEGER,
    UNIQUE (org_id, linkedin_url),
    -- What belongs to a lead (a note) names its org too, so it can only belong to a lead of
    -- its own org.
    UNIQUE (org_id, id)
) STRICT;

-- An org's leads in the order they were added, a page at a time.
CREATE INDEX leads_org ON leads (org_id, created_at, id);

-- Profiles never to add as leads, whoever pastes them.
CREATE TABLE blacklist (
    id TEXT PRIMARY KEY,
    org_id TEXT NOT NULL REFERENCES orgs (id) ON DELETE CASCADE,
    linkedin_url TEXT NOT NULL CHECK (linkedin_url LIKE 'https://www.linkedin.com/in/_%'),
    -- The member who blacklisted it.
    created_by TEXT NOT NULL REFERENCES users (id),
    created_at INTEGER NOT NULL,
    UNIQUE (org_id, linkedin_url)
) STRICT;

-- A tag, which Claude attaches to the activities its description fits.
CREATE TABLE tags (
    id TEXT PRIMARY KEY,
    org_id TEXT NOT NULL REFERENCES orgs (id) ON DELETE CASCADE,
    -- "Job post": trimmed, 1 to 40 characters, unique in the org whatever its case.
    name TEXT NOT NULL COLLATE NOCASE CHECK (name = trim(name) AND length(name) BETWEEN 1 AND 40),
    description TEXT NOT NULL CHECK (description = trim(description) AND length(description) > 0),
    -- Its place among the tags ranked by interest, 0 the highest; null when not ranked.
    priority INTEGER CHECK (priority >= 0),
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    UNIQUE (org_id, name)
) STRICT;

-- No two tags of an org share a place.
CREATE UNIQUE INDEX tags_priority ON tags (org_id, priority) WHERE priority IS NOT NULL;

-- Something a member taught Claude about engaging with a lead.
CREATE TABLE notes (
    id TEXT PRIMARY KEY,
    org_id TEXT NOT NULL,
    lead_id TEXT NOT NULL,
    -- The member who wrote it, who alone may change it.
    member_id TEXT NOT NULL REFERENCES users (id),
    text TEXT NOT NULL CHECK (text = trim(text) AND length(text) > 0),
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    FOREIGN KEY (org_id, lead_id) REFERENCES leads (org_id, id) ON DELETE CASCADE
) STRICT;

-- A lead's notes, oldest first.
CREATE INDEX notes_lead ON notes (lead_id, created_at);
