-- The companies an org follows, one per LinkedIn company page, as its leads are one per profile
-- (src/companies.rs): what HarvestAPI's company actor told of each (packages/core,
-- companies::Details), filled in by the desktop as soon as one is added, and the member assigned
-- it. The item the actor returned is kept whole in R2, as a scrape's are, at
-- `orgs/<org>/companies/<id>.json`, the latest look-up's (src/companies.rs, `raw_key`). Removing
-- one deletes it, its item and its links to its leads with it.
--
-- | linkedin_url                              | linkedin_id | name      | assignee_id | looked_up_at  |
-- | ----------------------------------------- | ----------- | --------- | ----------- | ------------- |
-- | https://www.linkedin.com/company/neuodev  | 76543210    | Neuodev   | jane        | 1767225600000 |
-- | https://www.linkedin.com/company/1035     | null        | null      | null        | null          |
CREATE TABLE companies (
    id TEXT PRIMARY KEY,
    org_id TEXT NOT NULL REFERENCES orgs (id) ON DELETE CASCADE,
    -- Always canonical (packages/core, companies::canonical_url).
    linkedin_url TEXT NOT NULL CHECK (linkedin_url LIKE 'https://www.linkedin.com/company/_%'),
    -- LinkedIn's numeric id of it, once HarvestAPI gave it: a page added by its id
    -- (…/company/1035) and one by its slug are found as one.
    linkedin_id TEXT CHECK (linkedin_id IS NULL OR (length(linkedin_id) > 0 AND linkedin_id NOT GLOB '*[^0-9]*')),
    -- Each null until the page it was added from, or HarvestAPI, names it; never blank.
    name TEXT CHECK (name = trim(name) AND length(name) > 0),
    tagline TEXT CHECK (length(tagline) > 0),
    description TEXT CHECK (length(description) > 0),
    website TEXT CHECK (length(website) > 0),
    logo_url TEXT CHECK (length(logo_url) > 0),
    -- JSON lists of texts, in LinkedIn's order: ["Software Development"].
    industries TEXT NOT NULL DEFAULT '[]' CHECK (json_valid(industries) AND json_type(industries) = 'array'),
    specialities TEXT NOT NULL DEFAULT '[]' CHECK (json_valid(specialities) AND json_type(specialities) = 'array'),
    employee_count INTEGER CHECK (employee_count >= 0),
    -- The size it declares: "51-200", "10001+".
    employee_range TEXT CHECK (length(employee_range) > 0),
    follower_count INTEGER CHECK (follower_count >= 0),
    founded_year INTEGER CHECK (founded_year >= 0),
    headquarters TEXT CHECK (length(headquarters) > 0),
    company_type TEXT CHECK (length(company_type) > 0),
    phone TEXT CHECK (length(phone) > 0),
    -- The member it is assigned to: whoever added it at first; null while no one is, and once
    -- they leave the org (models/members.rs, `remove`, in the same batch).
    assignee_id TEXT REFERENCES users (id) ON DELETE SET NULL,
    created_by TEXT NOT NULL REFERENCES users (id),
    -- When HarvestAPI last told of it; null until it has.
    looked_up_at INTEGER CHECK (looked_up_at > 0),
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    UNIQUE (org_id, linkedin_url),
    -- What links to a company (its leads) names its org too, so it can only link one of its own.
    UNIQUE (org_id, id)
) STRICT;

-- An org's companies, the latest added first, a page at a time; and found by LinkedIn's id.
CREATE INDEX companies_org ON companies (org_id, created_at, id);
CREATE INDEX companies_linkedin_id ON companies (org_id, linkedin_id) WHERE linkedin_id IS NOT NULL;
CREATE INDEX companies_assignee ON companies (assignee_id);

-- The leads who work at each company: many to many, as a lead may advise one company and work
-- at another. Removing either end removes the link.
--
-- | company_id | lead_id | created_by | created_at    |
-- | ---------- | ------- | ---------- | ------------- |
-- | neuodev    | jane    | omar       | 1767225600000 |
CREATE TABLE employees (
    org_id TEXT NOT NULL,
    company_id TEXT NOT NULL,
    lead_id TEXT NOT NULL,
    -- The member who linked them.
    created_by TEXT NOT NULL REFERENCES users (id),
    created_at INTEGER NOT NULL,
    PRIMARY KEY (company_id, lead_id),
    FOREIGN KEY (org_id, company_id) REFERENCES companies (org_id, id) ON DELETE CASCADE,
    FOREIGN KEY (org_id, lead_id) REFERENCES leads (org_id, id) ON DELETE CASCADE
) STRICT;

-- A lead's companies; a company's leads in the order they were linked.
CREATE INDEX employees_lead ON employees (lead_id);
CREATE INDEX employees_company ON employees (company_id, created_at, lead_id);
