-- The companies looked up on HarvestAPI (the desktop's src-tauri/src/companies.rs), each time:
-- who asked, which page, and what Apify charged, for the usage chart beside the runs and the
-- research (0009_usage.sql). Kept once the company is no longer followed: what was spent was spent.
CREATE TABLE company_lookups (
    id TEXT PRIMARY KEY,
    org_id TEXT NOT NULL REFERENCES orgs (id) ON DELETE CASCADE,
    -- Who asked for it: who followed the company, or looked it up again.
    member_id TEXT NOT NULL REFERENCES users (id),
    -- The company's page, canonical: "https://www.linkedin.com/company/neuodev".
    linkedin_url TEXT NOT NULL CHECK (linkedin_url LIKE 'https://www.linkedin.com/company/_%'),
    -- What Apify charged for it, in US dollars, priced by the desktop from what it returned.
    cost_usd REAL NOT NULL CHECK (cost_usd >= 0),
    created_at INTEGER NOT NULL
) STRICT;

CREATE INDEX company_lookups_org ON company_lookups (org_id, created_at);
