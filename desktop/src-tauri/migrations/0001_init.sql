-- Schema v0. Conventions (types, timestamps, enums, IDs) are at the top of src/db.rs.

-- The people we monitor on LinkedIn, one row per profile.
CREATE TABLE leads (
	id TEXT PRIMARY KEY,
	-- The profile in its canonical form, `https://www.linkedin.com/in/<slug>`
	-- (models::leads::canonical_url), so the same person pasted twice, with different
	-- tracking parameters or a trailing slash, is still one lead.
	linkedin_url TEXT NOT NULL UNIQUE CHECK (linkedin_url LIKE 'https://www.linkedin.com/in/_%'),
	-- Their name as LinkedIn shows it; null until a scrape names them.
	name TEXT,
	created_at INTEGER NOT NULL,
	-- When they were taken off the list. A removed lead keeps its row and its activities, so
	-- adding it back restores its history instead of collecting it again as new.
	removed_at INTEGER
) STRICT;

-- One pass of the monitor over every lead, at a schedule slot or on demand.
CREATE TABLE runs (
	id TEXT PRIMARY KEY,
	trigger TEXT NOT NULL CHECK (trigger IN ('scheduled', 'manual')),
	-- The schedule slot a scheduled run covers, as local wall-clock time ('2026-10-10T08:00');
	-- null for a manual run. The scheduler reads it to know whether a slot has been handled.
	slot TEXT CHECK (slot GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]T[0-9][0-9]:[0-9][0-9]'),
	-- `partial`: some of its scrapes failed and the rest succeeded.
	status TEXT NOT NULL DEFAULT 'running'
		CHECK (status IN ('running', 'succeeded', 'partial', 'failed')),
	started_at INTEGER NOT NULL,
	finished_at INTEGER,
	CHECK ((trigger = 'scheduled') = (slot IS NOT NULL)),
	CHECK ((status = 'running') = (finished_at IS NULL))
) STRICT;

-- The scheduler looks up the runs of one slot.
CREATE INDEX runs_slot ON runs (slot) WHERE slot IS NOT NULL;

-- One Apify actor run within a monitor run: one source of activity for one lead. A run over
-- three leads has nine scrapes (posts, comments and reactions for each).
CREATE TABLE scrapes (
	id TEXT PRIMARY KEY,
	run_id TEXT NOT NULL REFERENCES runs (id),
	lead_id TEXT NOT NULL REFERENCES leads (id),
	source TEXT NOT NULL CHECK (source IN ('posts', 'comments', 'reactions')),
	status TEXT NOT NULL DEFAULT 'running' CHECK (status IN ('running', 'succeeded', 'failed')),
	-- The actor run on Apify, to look it up in the Apify console; null until it has started.
	apify_run_id TEXT,
	-- Items the actor returned inside the 72-hour window, and how many of those were new.
	found INTEGER CHECK (found >= 0),
	added INTEGER CHECK (added >= 0 AND added <= found),
	-- Why it failed, e.g. "Apify answered 402 Payment Required".
	error TEXT,
	started_at INTEGER NOT NULL,
	finished_at INTEGER,
	UNIQUE (run_id, lead_id, source),
	CHECK ((status = 'running') = (finished_at IS NULL)),
	CHECK ((status = 'failed') = (error IS NOT NULL)),
	CHECK ((status = 'succeeded') = (found IS NOT NULL AND added IS NOT NULL))
) STRICT;

-- Everything a lead did on LinkedIn that a scrape collected. The unique key is the dedup: an
-- activity found again by a later run (it is still inside the 72-hour window) is skipped on
-- insert, and `scrape_id` keeps the scrape that found it first.
CREATE TABLE activities (
	id TEXT PRIMARY KEY,
	lead_id TEXT NOT NULL REFERENCES leads (id),
	scrape_id TEXT NOT NULL REFERENCES scrapes (id),
	kind TEXT NOT NULL CHECK (kind IN ('post', 'comment', 'reaction')),
	-- LinkedIn's own ID for the post, comment or reaction.
	external_id TEXT NOT NULL,
	url TEXT NOT NULL,
	-- The post's or the comment's text; null for a reaction, and for a post with no text
	-- (an image alone, or a plain repost).
	text TEXT,
	-- When the lead did it. Null for a reaction: LinkedIn does not say when one was made.
	occurred_at INTEGER,
	-- The post a comment or reaction was made on; null for the lead's own posts.
	target_url TEXT,
	target_text TEXT,
	target_author TEXT,
	-- The Apify item as received, as JSON, so fields we do not map yet are not lost.
	raw TEXT NOT NULL CHECK (json_valid(raw)),
	-- When we first saw it.
	created_at INTEGER NOT NULL,
	UNIQUE (lead_id, kind, external_id),
	CHECK ((kind = 'post') = (target_url IS NULL)),
	CHECK (kind <> 'reaction' OR (text IS NULL AND occurred_at IS NULL))
) STRICT;

-- The feed, newest finds first, across every lead or for one.
CREATE INDEX activities_feed ON activities (created_at);
CREATE INDEX activities_lead ON activities (lead_id, created_at);

-- App settings, one row per key.
CREATE TABLE settings (
	key TEXT PRIMARY KEY CHECK (key IN ('apify-token', 'launch-at-login')),
	value TEXT NOT NULL
) STRICT;
