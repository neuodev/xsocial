-- Reposts were stored as the lead's own posts, showing the original's text as theirs. Now a
-- repost is stored like a comment: the lead's post with no text of its own, the original as its
-- target (src/sources.rs, `repost`).
--
-- A post could not have a target ((kind = 'post') = (target_url IS NULL)), so the table is
-- rebuilt with that relaxed: a comment or a reaction still needs the post it was on, and a post
-- may now have one, when it is a repost. db::migrate runs this with foreign keys off, so
-- dropping the old table leaves the proposals pointing at its rows alone, and checks them after.

CREATE TABLE activities_next (
	id TEXT PRIMARY KEY,
	lead_id TEXT NOT NULL REFERENCES leads (id),
	scrape_id TEXT NOT NULL REFERENCES scrapes (id),
	kind TEXT NOT NULL CHECK (kind IN ('post', 'comment', 'reaction')),
	-- LinkedIn's own ID for the post, comment or reaction (for a repost, the repost's).
	external_id TEXT NOT NULL,
	url TEXT NOT NULL,
	-- The post's or the comment's text; null for a reaction, a repost, and a post with no text
	-- (an image alone).
	text TEXT,
	-- When the lead did it. Null for a reaction: LinkedIn does not say when one was made.
	occurred_at INTEGER,
	-- The post a comment or reaction was made on, or the original of a repost; null for the
	-- lead's own posts.
	target_url TEXT,
	target_text TEXT,
	target_author TEXT,
	target_author_picture TEXT,
	target_author_url TEXT,
	-- The Apify item as received, as JSON, so fields we do not map yet are not lost.
	raw TEXT NOT NULL CHECK (json_valid(raw)),
	-- When we first saw it.
	created_at INTEGER NOT NULL,
	-- When the user first saw it in the feed.
	seen_at INTEGER,
	UNIQUE (lead_id, kind, external_id),
	CHECK (kind = 'post' OR target_url IS NOT NULL),
	CHECK (kind <> 'reaction' OR (text IS NULL AND occurred_at IS NULL))
) STRICT;

INSERT INTO activities_next (id, lead_id, scrape_id, kind, external_id, url, text, occurred_at,
	target_url, target_text, target_author, target_author_picture, target_author_url, raw,
	created_at, seen_at)
SELECT id, lead_id, scrape_id, kind, external_id, url, text, occurred_at,
	target_url, target_text, target_author, target_author_picture, target_author_url, raw,
	created_at, seen_at
FROM activities;

DROP TABLE activities;

ALTER TABLE activities_next RENAME TO activities;

CREATE INDEX activities_feed ON activities (created_at);
CREATE INDEX activities_lead ON activities (lead_id, created_at);
CREATE INDEX activities_unseen ON activities (lead_id) WHERE seen_at IS NULL;

-- The reposts already stored, moved to their new shape from the Apify item each kept in `raw`,
-- where `repostedBy` marks a repost. Every expression reads the row as it was, so
-- `target_text = text` takes the text before `text = NULL` clears it. The author's link drops
-- its query ("?miniProfileUrn=…"), as sources::page_link does.
UPDATE activities
SET url = 'https://www.linkedin.com/feed/update/urn:li:activity:' || external_id,
	text = NULL,
	target_url = json_extract(raw, '$.linkedinUrl'),
	target_text = text,
	target_author = json_extract(raw, '$.author.name'),
	target_author_picture = json_extract(raw, '$.author.avatar.url'),
	target_author_url = CASE
		WHEN instr(json_extract(raw, '$.author.linkedinUrl'), '?') > 0
			THEN substr(json_extract(raw, '$.author.linkedinUrl'), 1,
				instr(json_extract(raw, '$.author.linkedinUrl'), '?') - 1)
		ELSE json_extract(raw, '$.author.linkedinUrl')
	END
WHERE kind = 'post' AND json_extract(raw, '$.repostedBy') IS NOT NULL;
