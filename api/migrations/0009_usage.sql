-- What the org spent on Apify besides its runs' scrapes: what the runs from before runs checked
-- leads one by one spent per source (`usage`, filled by the import from the desktop), and the
-- research its members ran on profiles (`researches`). The desktop's tables of the same names,
-- each with its org; a research with the member who ran it (docs/cloud.md).

-- A run's spending on one source, from before each scrape was charged on its own.
CREATE TABLE usage (
    id TEXT PRIMARY KEY,
    org_id TEXT NOT NULL,
    run_id TEXT NOT NULL,
    source TEXT NOT NULL CHECK (source IN ('posts', 'comments', 'reactions')),
    -- How many leads the source was collected for, and how many of them had an item.
    leads INTEGER NOT NULL CHECK (leads >= 0),
    active INTEGER NOT NULL CHECK (active >= 0 AND active <= leads),
    -- The most items the run was allowed, and how many Apify returned, each one billed.
    budget INTEGER NOT NULL CHECK (budget >= 0),
    returned INTEGER NOT NULL CHECK (returned >= 0),
    -- What Apify charged for it, in US dollars; null when it did not say.
    cost_usd REAL CHECK (cost_usd >= 0),
    created_at INTEGER NOT NULL,
    UNIQUE (run_id, source),
    FOREIGN KEY (org_id, run_id) REFERENCES runs (org_id, id) ON DELETE CASCADE
) STRICT;

CREATE INDEX usage_org ON usage (org_id, created_at);

-- A profile a member researched on Apify, a lead or anyone: what it asked for and cost.
CREATE TABLE researches (
    id TEXT PRIMARY KEY,
    org_id TEXT NOT NULL REFERENCES orgs (id) ON DELETE CASCADE,
    -- Who asked for it.
    member_id TEXT NOT NULL REFERENCES users (id),
    -- The profile researched, canonical: "https://www.linkedin.com/in/jane-doe".
    profile_url TEXT NOT NULL CHECK (profile_url LIKE 'https://www.linkedin.com/in/_%'),
    -- What it asked for: the profile's details or not, and at most how many posts and comments.
    details INTEGER NOT NULL CHECK (details IN (0, 1)),
    posts INTEGER NOT NULL CHECK (posts >= 0),
    comments INTEGER NOT NULL CHECK (comments >= 0),
    -- The items Apify returned (and billed) across its actor runs.
    returned INTEGER NOT NULL CHECK (returned >= 0),
    -- What Apify charged across them, in US dollars; null when it said nothing for any.
    cost_usd REAL CHECK (cost_usd >= 0),
    created_at INTEGER NOT NULL
) STRICT;

CREATE INDEX researches_org ON researches (org_id, created_at);
