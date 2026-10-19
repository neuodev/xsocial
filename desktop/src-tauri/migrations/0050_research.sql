-- The research the Xsocial agent ran on a LinkedIn profile at the user's request (src/research.rs):
-- the profile's details, its recent posts and its recent comments, fetched through Apify and
-- handed to the agent, never stored. One row per research keeps what it asked and what Apify
-- charged, so the usage chart counts research beside the runs.
CREATE TABLE researches (
	id TEXT PRIMARY KEY,
	-- The profile researched, canonical: "https://www.linkedin.com/in/jane-doe".
	profile_url TEXT NOT NULL CHECK (length(profile_url) > 0),
	-- What it asked for: the profile's details or not (1 or 0), and at most how many posts and
	-- comments (0 for none).
	details INTEGER NOT NULL CHECK (details IN (0, 1)),
	posts INTEGER NOT NULL CHECK (posts >= 0),
	comments INTEGER NOT NULL CHECK (comments >= 0),
	-- The items Apify returned (and billed) across its actor runs.
	returned INTEGER NOT NULL CHECK (returned >= 0),
	-- What Apify charged across them, in US dollars; null when it said nothing for any.
	cost_usd REAL CHECK (cost_usd >= 0),
	created_at INTEGER NOT NULL
) STRICT;

-- The usage chart reads the last days.
CREATE INDEX researches_created ON researches (created_at);
