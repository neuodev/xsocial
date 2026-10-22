-- Collection: an org's runs, each checking its leads on Apify from a member's desktop (scrapes),
-- and what they collected (activities), with the tags Claude put on them (docs/cloud.md, §4).
-- The desktop's tables of the same names, each with its org. What belongs to the org's rows
-- names the org too, and references them with it, so nothing can point into another org.

-- One pass over the org's leads, at a schedule slot or on demand, run by one member's desktop.
CREATE TABLE runs (
    id TEXT PRIMARY KEY,
    org_id TEXT NOT NULL REFERENCES orgs (id) ON DELETE CASCADE,
    -- The member whose desktop runs it.
    started_by TEXT NOT NULL REFERENCES users (id),
    trigger TEXT NOT NULL CHECK (trigger IN ('scheduled', 'manual')),
    -- The schedule slot, in the org's wall-clock time: "2026-10-22T08:00"; null for a manual run.
    -- Two short patterns, as D1 refuses a long one ("pattern too complex"): its shape, then
    -- nothing but digits in it.
    slot TEXT CHECK (
        slot GLOB '????-??-??T??:??' AND substr(slot, 1, 4) || substr(slot, 6, 2)
            || substr(slot, 9, 2) || substr(slot, 12, 2) || substr(slot, 15, 2) NOT GLOB '*[^0-9]*'
    ),
    status TEXT NOT NULL CHECK (status IN ('running', 'succeeded', 'partial', 'failed')),
    -- How many leads it set out to check, and those by tier.
    planned INTEGER CHECK (planned >= 0),
    planned_tiers TEXT CHECK (planned_tiers IS NULL OR json_valid(planned_tiers)),
    started_at INTEGER NOT NULL,
    -- Until when the desktop running it is taken to be at it: each scrape it reports pushes this
    -- back. A running run past it was cut short (the desktop quit or lost its connection), and
    -- the next run to start fails it, as the desktop failed interrupted runs at its start.
    lease_until INTEGER NOT NULL,
    finished_at INTEGER,
    CHECK ((trigger = 'scheduled') = (slot IS NOT NULL)),
    CHECK ((status = 'running') = (finished_at IS NULL)),
    UNIQUE (org_id, id)
) STRICT;

-- An org's runs, the latest first, a page at a time.
CREATE INDEX runs_org ON runs (org_id, started_at, id);
-- A slot's runs, to tell whether it is due.
CREATE INDEX runs_slot ON runs (org_id, slot) WHERE slot IS NOT NULL;
-- At most one run of an org at a time, whichever desktop starts it.
CREATE UNIQUE INDEX runs_running ON runs (org_id) WHERE status = 'running';

-- One Apify actor run within a run: one lead, one source of activity.
CREATE TABLE scrapes (
    id TEXT PRIMARY KEY,
    org_id TEXT NOT NULL,
    run_id TEXT NOT NULL,
    lead_id TEXT NOT NULL,
    source TEXT NOT NULL CHECK (source IN ('posts', 'comments', 'reactions')),
    status TEXT NOT NULL CHECK (status IN ('running', 'succeeded', 'failed')),
    apify_run_id TEXT,
    -- The items it found of the lead, and how many of those were new.
    found INTEGER CHECK (found >= 0),
    added INTEGER CHECK (added >= 0 AND added <= found),
    error TEXT CHECK (error IS NULL OR length(error) > 0),
    -- What Apify charged for it, in US dollars; null until known.
    cost_usd REAL CHECK (cost_usd >= 0),
    -- The lead's tier when the run checked it; null for scrapes from before tiers.
    tier TEXT CHECK (tier IN ('fresh', 'active', 'quiet', 'dormant')),
    started_at INTEGER NOT NULL,
    finished_at INTEGER,
    CHECK ((status = 'running') = (finished_at IS NULL)),
    CHECK ((status = 'failed') = (error IS NOT NULL)),
    CHECK ((status = 'succeeded') = (found IS NOT NULL AND added IS NOT NULL)),
    UNIQUE (run_id, lead_id, source),
    UNIQUE (org_id, id),
    FOREIGN KEY (org_id, run_id) REFERENCES runs (org_id, id) ON DELETE CASCADE,
    FOREIGN KEY (org_id, lead_id) REFERENCES leads (org_id, id) ON DELETE CASCADE
) STRICT;

-- A run's scrapes in the order they started; a lead's, for when it was last checked.
CREATE INDEX scrapes_run ON scrapes (run_id, started_at, id);
CREATE INDEX scrapes_lead ON scrapes (lead_id, source, status, started_at);

-- One post, comment or reaction of a lead. Its Apify item, as collected, is in R2, in the
-- bundle of the scrape that first found it (`orgs/<org>/scrapes/<scrape>.json`).
CREATE TABLE activities (
    id TEXT PRIMARY KEY,
    org_id TEXT NOT NULL,
    lead_id TEXT NOT NULL,
    -- The scrape that first found it.
    scrape_id TEXT NOT NULL,
    kind TEXT NOT NULL CHECK (kind IN ('post', 'comment', 'reaction')),
    -- LinkedIn's own id for it: with the lead and the kind, what makes it the same activity
    -- however many scrapes find it.
    external_id TEXT NOT NULL CHECK (length(external_id) > 0),
    url TEXT NOT NULL CHECK (length(url) > 0),
    text TEXT,
    occurred_at INTEGER,
    -- The post a comment or reaction was made on.
    target_url TEXT,
    target_text TEXT,
    target_author TEXT,
    target_author_picture TEXT,
    target_author_url TEXT,
    -- A post's other ids on LinkedIn, from its item: the number of its `shareUrn`, and the
    -- post its reactions and comments go to (`engagement.id`, the original's for a repost).
    share_id TEXT,
    thread_id TEXT,
    -- How a post is doing, as last counted: every count is null until it is.
    counted_at INTEGER CHECK (counted_at IS NULL OR kind = 'post'),
    reaction_count INTEGER CHECK (reaction_count >= 0),
    comment_count INTEGER CHECK (comment_count >= 0),
    share_count INTEGER CHECK (share_count >= 0),
    like_count INTEGER CHECK (like_count >= 0),
    celebrate_count INTEGER CHECK (celebrate_count >= 0),
    support_count INTEGER CHECK (support_count >= 0),
    love_count INTEGER CHECK (love_count >= 0),
    insightful_count INTEGER CHECK (insightful_count >= 0),
    funny_count INTEGER CHECK (funny_count >= 0),
    -- What Claude made of it with its proposal: a line on what it says, and how much it matters.
    summary TEXT CHECK (summary IS NULL OR length(summary) > 0),
    importance TEXT CHECK (importance IN ('high', 'medium', 'low')),
    -- When the lead's owner was done with it in the review, and until when it is out of it.
    settled_at INTEGER,
    snoozed_until INTEGER CHECK (snoozed_until > 0),
    created_at INTEGER NOT NULL,
    CHECK (kind = 'post' OR target_url IS NOT NULL),
    CHECK (kind <> 'reaction' OR (text IS NULL AND occurred_at IS NULL)),
    CHECK (
        (counted_at IS NULL) = (reaction_count IS NULL)
        AND (counted_at IS NULL) = (comment_count IS NULL)
        AND (counted_at IS NULL) = (share_count IS NULL)
        AND (counted_at IS NULL) = (like_count IS NULL)
        AND (counted_at IS NULL) = (celebrate_count IS NULL)
        AND (counted_at IS NULL) = (support_count IS NULL)
        AND (counted_at IS NULL) = (love_count IS NULL)
        AND (counted_at IS NULL) = (insightful_count IS NULL)
        AND (counted_at IS NULL) = (funny_count IS NULL)
    ),
    UNIQUE (lead_id, kind, external_id),
    UNIQUE (org_id, id),
    FOREIGN KEY (org_id, lead_id) REFERENCES leads (org_id, id) ON DELETE CASCADE,
    FOREIGN KEY (org_id, scrape_id) REFERENCES scrapes (org_id, id) ON DELETE CASCADE
) STRICT;

-- A lead's activities, the latest first; the org's, for the feed.
CREATE INDEX activities_lead ON activities (lead_id, created_at, id);
CREATE INDEX activities_org ON activities (org_id, created_at, id);
-- What a scrape found first, to open proposals for.
CREATE INDEX activities_scrape ON activities (scrape_id);
-- LinkedIn's other names for a post, for what the extension records.
CREATE INDEX activities_share ON activities (share_id) WHERE share_id IS NOT NULL;
CREATE INDEX activities_thread ON activities (thread_id) WHERE thread_id IS NOT NULL;

-- A tag named with its org, for what references it to name the org too.
CREATE UNIQUE INDEX tags_org ON tags (org_id, id);

-- The tags Claude put on an activity, of its org's.
CREATE TABLE activity_tags (
    org_id TEXT NOT NULL,
    activity_id TEXT NOT NULL,
    tag_id TEXT NOT NULL,
    PRIMARY KEY (activity_id, tag_id),
    FOREIGN KEY (org_id, activity_id) REFERENCES activities (org_id, id) ON DELETE CASCADE,
    FOREIGN KEY (org_id, tag_id) REFERENCES tags (org_id, id) ON DELETE CASCADE
) STRICT;

CREATE INDEX activity_tags_tag ON activity_tags (tag_id);
