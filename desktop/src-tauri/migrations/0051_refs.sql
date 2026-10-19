-- The posts the user saved as references for their own, from any author (a lead, a company, a
-- stranger), as the Chrome extension's panel showed them beside a LinkedIn page that lists posts
-- (extension/src/posts.ts) when the user saved them. Unlike an activity, a ref is not a lead's
-- and no run collects it: it is kept as the page showed it, and saving it again from a later
-- page brings it up to date (src/models/refs.rs).
--
-- One row per post, by its URN. Its text, author and counts are as the page showed them; its
-- media is JSON (`Media` in src/models/refs.rs), as the page showed it too:
--
--   [{ "kind": "image", "url": "https://media.licdn.com/…", "alt": "graphical user interface" },
--    { "kind": "video", "coverUrl": "https://media.licdn.com/…" },
--    { "kind": "document", "title": "Swipe" }]
--
-- The page says about when it was posted ("2d", "1w"), so a ref keeps the time that gives,
-- reckoned back from when the page was read, and the unit LinkedIn rounded to, as
-- profile_views does: "2d" read at 10:00 → posted_at two days before, precision 86400000.
CREATE TABLE refs (
	id TEXT PRIMARY KEY,
	-- The post: "urn:li:activity:7517177661505503232".
	urn TEXT NOT NULL UNIQUE CHECK (urn GLOB 'urn:li:*:[0-9]*'),
	-- Its own page on LinkedIn.
	url TEXT NOT NULL CHECK (length(url) > 0),
	-- Who wrote it, as the page names them; null when it names no one.
	author_name TEXT CHECK (length(author_name) > 0),
	-- Their profile or company page, picture, and the line under their name: a person's
	-- headline, a company's followers ("5,818 followers").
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
	-- The page it was last saved from: "https://www.linkedin.com/company/recruitera-ai/posts/".
	page_url TEXT NOT NULL CHECK (length(page_url) > 0),
	-- When the user first saved it, and when the page last showed it to them.
	created_at INTEGER NOT NULL,
	updated_at INTEGER NOT NULL,
	CHECK ((posted_at IS NULL) = (precision IS NULL))
) STRICT;

-- The Refs screen and list_refs read the latest saved first.
CREATE INDEX refs_created ON refs (created_at);
