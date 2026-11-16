-- Posts per lead: the most posts a run collects of one lead, its latest; 2 for every org until
-- an admin sets another.
--
-- D1 cannot drop a CHECK, so `org_settings` is made anew, every row kept. No CHECK (AGENTS.md),
-- each rule the code's now:
-- - a run budget of 10 to 5000 cents, 1 to 30 posts per lead: core's `check_run_budget` and
--   `check_posts_per_lead`, in the route and the import;
-- - a flag 0 or 1: the model's (models/settings.rs, `flag`);
-- - the automatic runs on since now or 0, never before: the route's (src/settings.rs, `set_org`);
-- - a level of importance never blank: core's `ImportanceLevels::trimmed`.

CREATE TABLE org_settings_next (
    org_id TEXT PRIMARY KEY REFERENCES orgs (id) ON DELETE CASCADE,
    -- What one run may spend on Apify, in US cents.
    run_budget_cents INTEGER NOT NULL,
    -- The most posts a run collects of one lead, its latest.
    posts_per_lead INTEGER NOT NULL,
    -- Whether runs collect the leads' comments as well as their posts.
    collect_comments INTEGER NOT NULL,
    -- When the automatic runs were last turned on; 0 for always; null while they are off.
    auto_run_since INTEGER,
    -- What each level of importance means; null for a level not described.
    importance_high TEXT,
    importance_medium TEXT,
    importance_low TEXT,
    -- The member new leads go to; null for whoever adds them.
    default_owner_id TEXT REFERENCES users (id) ON DELETE SET NULL,
    -- Whether the API answers for Publora itself, for developing (src/mock.rs).
    mock_publora INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
) STRICT;

INSERT INTO org_settings_next
    (org_id, run_budget_cents, posts_per_lead, collect_comments, auto_run_since,
     importance_high, importance_medium, importance_low, default_owner_id, mock_publora,
     updated_at)
SELECT org_id, run_budget_cents, 2, collect_comments, auto_run_since, importance_high,
       importance_medium, importance_low, default_owner_id, mock_publora, updated_at
FROM org_settings;

DROP TABLE org_settings;
ALTER TABLE org_settings_next RENAME TO org_settings;
