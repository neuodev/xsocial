-- The profiles the user never wants as leads: adding one, from the window, Claude or the Chrome
-- extension, is refused (src/state.rs, `insert_leads`). Each profile in the one form leads keep
-- it in (models::leads::canonical_url), so it is recognised however it is pasted.
CREATE TABLE blocklist (
	id TEXT PRIMARY KEY,
	linkedin_url TEXT NOT NULL UNIQUE,
	created_at INTEGER NOT NULL
) STRICT;
