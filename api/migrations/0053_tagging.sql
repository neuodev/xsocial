-- The tags an org puts on its leads and on its companies (src/tagging.rs), apart from its
-- activities' (`tags`): two sets, each tag a name and what it means, which the agent can tag by,
-- and their links, as issue labels are linked (0036_issues.sql). Any member adds, changes and
-- puts them on; removing a tag takes it off all it was on, and removing a lead or company drops
-- its links.
--
-- | lead_tags: name   | description                                    |
-- | ----------------- | ---------------------------------------------- |
-- | Decision maker    | Signs off on what their team buys.             |
--
-- | company_tags: name | description                                   |
-- | ------------------ | --------------------------------------------- |
-- | Hiring             | Has open roles in engineering or product.     |
CREATE TABLE lead_tags (
    id TEXT PRIMARY KEY,
    org_id TEXT NOT NULL REFERENCES orgs (id) ON DELETE CASCADE,
    -- "Decision maker": trimmed, 1 to 40 characters, unique in the org whatever its case.
    name TEXT NOT NULL COLLATE NOCASE CHECK (name = trim(name) AND length(name) BETWEEN 1 AND 40),
    description TEXT NOT NULL CHECK (description = trim(description) AND length(description) > 0),
    created_by TEXT NOT NULL REFERENCES users (id),
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    UNIQUE (org_id, name),
    UNIQUE (org_id, id)
) STRICT;

CREATE TABLE company_tags (
    id TEXT PRIMARY KEY,
    org_id TEXT NOT NULL REFERENCES orgs (id) ON DELETE CASCADE,
    -- "Hiring": trimmed, 1 to 40 characters, unique in the org whatever its case.
    name TEXT NOT NULL COLLATE NOCASE CHECK (name = trim(name) AND length(name) BETWEEN 1 AND 40),
    description TEXT NOT NULL CHECK (description = trim(description) AND length(description) > 0),
    created_by TEXT NOT NULL REFERENCES users (id),
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    UNIQUE (org_id, name),
    UNIQUE (org_id, id)
) STRICT;

-- A lead's tags, each once, all of its own org.
CREATE TABLE lead_tag_links (
    org_id TEXT NOT NULL,
    lead_id TEXT NOT NULL,
    tag_id TEXT NOT NULL,
    PRIMARY KEY (lead_id, tag_id),
    FOREIGN KEY (org_id, lead_id) REFERENCES leads (org_id, id) ON DELETE CASCADE,
    FOREIGN KEY (org_id, tag_id) REFERENCES lead_tags (org_id, id) ON DELETE CASCADE
) STRICT;

CREATE INDEX lead_tag_links_tag ON lead_tag_links (tag_id);

-- A company's tags, each once, all of its own org.
CREATE TABLE company_tag_links (
    org_id TEXT NOT NULL,
    company_id TEXT NOT NULL,
    tag_id TEXT NOT NULL,
    PRIMARY KEY (company_id, tag_id),
    FOREIGN KEY (org_id, company_id) REFERENCES companies (org_id, id) ON DELETE CASCADE,
    FOREIGN KEY (org_id, tag_id) REFERENCES company_tags (org_id, id) ON DELETE CASCADE
) STRICT;

CREATE INDEX company_tag_links_tag ON company_tag_links (tag_id);
