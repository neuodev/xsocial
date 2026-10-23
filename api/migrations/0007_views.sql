-- Profile views and refs (docs/cloud.md): the leads who viewed a member's own LinkedIn profile,
-- each member's own; and the posts the org's members saved as references for their own, the
-- org's. The desktop's tables of the same names, each with its org and its member.

-- One view of a member's profile by one of the org's leads, as LinkedIn's "Who's viewed your
-- profile" page shows it: about when, and how precisely ("Viewed 3d ago" is precise to a day).
CREATE TABLE profile_views (
    id TEXT PRIMARY KEY,
    org_id TEXT NOT NULL,
    -- Whose profile was viewed.
    member_id TEXT NOT NULL REFERENCES users (id),
    lead_id TEXT NOT NULL,
    viewed_at INTEGER NOT NULL,
    -- The unit LinkedIn rounded `viewed_at` to, in milliseconds: 60000 for "48m".
    precision INTEGER NOT NULL CHECK (precision > 0),
    -- What the lead does, as the page showed it then.
    headline TEXT CHECK (length(headline) > 0),
    created_at INTEGER NOT NULL,
    FOREIGN KEY (org_id, lead_id) REFERENCES leads (org_id, id) ON DELETE CASCADE
) STRICT;

-- A member's views by a lead, and since a moment.
CREATE INDEX profile_views_lead ON profile_views (member_id, lead_id, viewed_at);
CREATE INDEX profile_views_member ON profile_views (org_id, member_id, viewed_at);

-- A post saved as a reference, once per org, by whoever saved it first; any member brings it up
-- to date when a page shows it again.
CREATE TABLE refs (
    id TEXT PRIMARY KEY,
    org_id TEXT NOT NULL REFERENCES orgs (id) ON DELETE CASCADE,
    -- Who saved it first.
    saved_by TEXT NOT NULL REFERENCES users (id),
    -- The post: "urn:li:activity:7517177661505503232".
    urn TEXT NOT NULL CHECK (
        (urn GLOB 'urn:li:activity:*' OR urn GLOB 'urn:li:ugcPost:*' OR urn GLOB 'urn:li:share:*')
        AND substr(urn, instr(substr(urn, 8), ':') + 8) NOT GLOB '*[^0-9]*'
        AND length(substr(urn, instr(substr(urn, 8), ':') + 8)) > 0
    ),
    -- Its own page on LinkedIn.
    url TEXT NOT NULL CHECK (length(url) > 0),
    -- Who wrote it, as the page names them; any of it unknown.
    author_name TEXT CHECK (length(author_name) > 0),
    author_url TEXT CHECK (length(author_url) > 0),
    author_picture_url TEXT CHECK (length(author_picture_url) > 0),
    author_headline TEXT CHECK (length(author_headline) > 0),
    -- Why the page showed it, as the line above it says: "Recruitera reposted this".
    context TEXT CHECK (length(context) > 0),
    -- Its words, lines kept; null for a post without any.
    text TEXT CHECK (length(text) > 0),
    media TEXT NOT NULL DEFAULT '[]' CHECK (json_valid(media) AND json_type(media) = 'array'),
    -- How many reacted, commented and reposted, as the page counted them; null when it showed
    -- no count (LinkedIn hides a zero).
    reactions INTEGER CHECK (reactions >= 0),
    comments INTEGER CHECK (comments >= 0),
    reposts INTEGER CHECK (reposts >= 0),
    -- About when it was posted and how precisely, both or neither.
    posted_at INTEGER,
    precision INTEGER CHECK (precision > 0),
    -- The page it was last saved from.
    page_url TEXT NOT NULL CHECK (length(page_url) > 0),
    -- Why it was saved, what to take from it: one note, the org's.
    note TEXT CHECK (length(note) > 0),
    -- When it was first saved, and when a page last showed it.
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    CHECK ((posted_at IS NULL) = (precision IS NULL)),
    UNIQUE (org_id, urn)
) STRICT;

CREATE INDEX refs_created ON refs (org_id, created_at, id);
