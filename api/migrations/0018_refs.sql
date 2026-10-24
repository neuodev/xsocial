-- Refs, widened (docs/content.md, §4.2): what the org saves to learn from, of three kinds, each
-- with its content tags:
--
-- | kind            | made from                                       | keeps                         |
-- | --------------- | ----------------------------------------------- | ----------------------------- |
-- | `linkedin-post` | a page the extension's panel lists, an activity | the post, its activity        |
-- | `link`          | a URL                                           | title, site, picture; the page as text in R2 |
-- | `text`          | a quote or a thought                            | its words, its source if any  |
--
-- `refs` is rebuilt to loosen what was a post's alone (its URN, link and page become optional)
-- and check each kind; every ref until now is a `linkedin-post`. Dropping the old table deletes
-- its rows first, which takes `idea_refs` with them (ON DELETE CASCADE): they are kept aside and
-- put back once the new table has the old one's name.

CREATE TABLE refs_kept_ideas AS SELECT org_id, idea_id, ref_id FROM idea_refs;

CREATE TABLE refs_new (
    id TEXT PRIMARY KEY,
    org_id TEXT NOT NULL REFERENCES orgs (id) ON DELETE CASCADE,
    -- Who saved it first.
    saved_by TEXT NOT NULL REFERENCES users (id),
    kind TEXT NOT NULL CHECK (kind IN ('linkedin-post', 'link', 'text')),
    -- A post's URN: "urn:li:activity:7517177661505503232"; none for a link or a text.
    urn TEXT CHECK (
        (urn GLOB 'urn:li:activity:*' OR urn GLOB 'urn:li:ugcPost:*' OR urn GLOB 'urn:li:share:*')
        AND substr(urn, instr(substr(urn, 8), ':') + 8) NOT GLOB '*[^0-9]*'
        AND length(substr(urn, instr(substr(urn, 8), ':') + 8)) > 0
    ),
    -- A post's own page on LinkedIn, a link's page, or where a text comes from (if said).
    url TEXT CHECK (length(url) > 0),
    -- A post's author, as the page names them; any of it unknown.
    author_name TEXT CHECK (length(author_name) > 0),
    author_url TEXT CHECK (length(author_url) > 0),
    author_picture_url TEXT CHECK (length(author_picture_url) > 0),
    author_headline TEXT CHECK (length(author_headline) > 0),
    -- Why the page showed a post, as the line above it says: "Recruitera reposted this".
    context TEXT CHECK (length(context) > 0),
    -- A post's words, lines kept (null for a post without any); a link's description; a text's
    -- words.
    text TEXT CHECK (length(text) > 0),
    media TEXT NOT NULL DEFAULT '[]' CHECK (json_valid(media) AND json_type(media) = 'array'),
    -- How many reacted, commented and reposted, as the page counted them; null when it showed
    -- no count (LinkedIn hides a zero).
    reactions INTEGER CHECK (reactions >= 0),
    comments INTEGER CHECK (comments >= 0),
    reposts INTEGER CHECK (reposts >= 0),
    -- About when a post was posted and how precisely, both or neither.
    posted_at INTEGER,
    precision INTEGER CHECK (precision > 0),
    -- A link's page as it names itself: its title, its site, its picture.
    title TEXT CHECK (length(title) > 0),
    site TEXT CHECK (length(site) > 0),
    image_url TEXT CHECK (length(image_url) > 0),
    -- How many characters of a link's page were kept as text, in R2 (src/refs.rs, `page_key`);
    -- null when none could be read.
    page_length INTEGER CHECK (page_length > 0),
    -- The page a post was last saved from, by the extension; null for one saved otherwise.
    page_url TEXT CHECK (length(page_url) > 0),
    -- The lead's activity a post was saved from; null for one saved otherwise, or once the
    -- activity is gone (its lead removed): the ref keeps what it saved.
    activity_id TEXT REFERENCES activities (id) ON DELETE SET NULL,
    -- Why it was saved, what to take from it: one note, the org's.
    note TEXT CHECK (length(note) > 0),
    -- When it was first saved, and when it was last brought up to date.
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    CHECK ((posted_at IS NULL) = (precision IS NULL)),
    -- A post has its URN and its link; a link, its link; a text, its words.
    CHECK ((kind = 'linkedin-post') = (urn IS NOT NULL)),
    CHECK (kind = 'text' OR url IS NOT NULL),
    CHECK (kind <> 'text' OR text IS NOT NULL),
    -- What only a post has.
    CHECK (
        kind = 'linkedin-post' OR (
            author_name IS NULL AND author_url IS NULL AND author_picture_url IS NULL
            AND author_headline IS NULL AND context IS NULL AND media = '[]'
            AND reactions IS NULL AND comments IS NULL AND reposts IS NULL
            AND posted_at IS NULL AND page_url IS NULL AND activity_id IS NULL
        )
    ),
    -- What only a link has.
    CHECK (
        kind = 'link'
        OR (title IS NULL AND site IS NULL AND image_url IS NULL AND page_length IS NULL)
    ),
    UNIQUE (org_id, urn),
    UNIQUE (org_id, id)
) STRICT;

INSERT INTO refs_new
    (id, org_id, saved_by, kind, urn, url, author_name, author_url, author_picture_url,
     author_headline, context, text, media, reactions, comments, reposts, posted_at, precision,
     page_url, note, created_at, updated_at)
SELECT id, org_id, saved_by, 'linkedin-post', urn, url, author_name, author_url,
       author_picture_url, author_headline, context, text, media, reactions, comments, reposts,
       posted_at, precision, page_url, note, created_at, updated_at
FROM refs;

DROP TABLE refs;
ALTER TABLE refs_new RENAME TO refs;

-- The org's refs, the latest saved first; a link saved once per org, by its address; the refs
-- of an activity, for its removal to reach them.
CREATE INDEX refs_created ON refs (org_id, created_at, id);
CREATE UNIQUE INDEX refs_link ON refs (org_id, url) WHERE kind = 'link';
CREATE INDEX refs_activity ON refs (activity_id) WHERE activity_id IS NOT NULL;

INSERT INTO idea_refs (org_id, idea_id, ref_id) SELECT org_id, idea_id, ref_id FROM refs_kept_ideas;
DROP TABLE refs_kept_ideas;

-- A ref's content tags, each once, all of its own org.
CREATE TABLE ref_tags (
    org_id TEXT NOT NULL,
    ref_id TEXT NOT NULL,
    tag_id TEXT NOT NULL,
    PRIMARY KEY (ref_id, tag_id),
    FOREIGN KEY (org_id, ref_id) REFERENCES refs (org_id, id) ON DELETE CASCADE,
    FOREIGN KEY (org_id, tag_id) REFERENCES content_tags (org_id, id) ON DELETE CASCADE
) STRICT;

CREATE INDEX ref_tags_tag ON ref_tags (tag_id);
