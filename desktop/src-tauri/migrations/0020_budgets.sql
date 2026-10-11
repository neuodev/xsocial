-- What a run may spend on Apify, and what it did spend (src/budget.rs).
--
-- Three new settings, so the table is rebuilt to allow their keys, keeping what is saved:
--
--   collect-comments  "true" to collect the leads' comments too; off until turned on, since
--                     comments cost more than posts and are rarely worth it for most leads
--   posts-budget      the most posts one run may collect across every lead, "100"
--   comments-budget   the same for comments
--
-- A budget is a number of items, as HarvestAPI bills them (about $2 per 1,000): a run collects
-- each source in one Apify actor run over every lead, capped at that many items by Apify itself.

CREATE TABLE settings_next (
	key TEXT PRIMARY KEY
		CHECK (key IN (
			'apify-token', 'launch-at-login', 'publora-key', 'publora-platform', 'instructions',
			'collect-comments', 'posts-budget', 'comments-budget'
		)),
	value TEXT NOT NULL
) STRICT;

INSERT INTO settings_next (key, value) SELECT key, value FROM settings;

DROP TABLE settings;

ALTER TABLE settings_next RENAME TO settings;

-- What one source of one run cost: one row per run and source collected, written when that
-- source is done. The usage chart reads it day by day.
CREATE TABLE usage (
	id TEXT PRIMARY KEY,
	run_id TEXT NOT NULL REFERENCES runs (id),
	source TEXT NOT NULL CHECK (source IN ('posts', 'comments', 'reactions')),
	-- How many leads the source was collected for.
	leads INTEGER NOT NULL CHECK (leads >= 0),
	-- How many of them had at least one item: the active ones.
	active INTEGER NOT NULL CHECK (active >= 0 AND active <= leads),
	-- The most items the run was allowed, and how many Apify returned, each one billed. When
	-- `returned` reaches `budget` the run was cut short, and it would have collected more.
	budget INTEGER NOT NULL CHECK (budget >= 0),
	returned INTEGER NOT NULL CHECK (returned >= 0),
	-- What Apify charged for it, in US dollars, as it reported (`usageTotalUsd`); null when it
	-- did not say.
	cost_usd REAL CHECK (cost_usd >= 0),
	created_at INTEGER NOT NULL,
	UNIQUE (run_id, source)
) STRICT;

CREATE INDEX usage_created ON usage (created_at);
