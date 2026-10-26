-- GitHub (packages/core, `github`): the repositories the org's agent reads as the source of truth
-- on its product (what shipped last week, what is planned), with the org's GitHub token, a secret
-- of its own, `github-token`, sealed as the others are and used only by the API, which queries
-- GitHub for the agent (src/github.rs): the token never leaves it.
--
-- `org_secrets` is made anew for its names' CHECK, as 0012 made `invitations`: SQLite can't change
-- a CHECK in place. Its rows are copied as they are; nothing references it.
CREATE TABLE org_secrets_next (
    org_id TEXT NOT NULL REFERENCES orgs (id) ON DELETE CASCADE,
    name TEXT NOT NULL CHECK (name IN ('apify-token', 'publora-key', 'github-token')),
    -- Base64 of its nonce, ciphertext and tag.
    sealed TEXT NOT NULL CHECK (length(sealed) > 0),
    -- Its first 12 and last 4 characters, the middle hidden (`xsocial_core::settings::hint`).
    hint TEXT NOT NULL CHECK (length(hint) > 0),
    -- The admin who set it last.
    updated_by TEXT NOT NULL REFERENCES users (id),
    updated_at INTEGER NOT NULL,
    PRIMARY KEY (org_id, name)
) STRICT;

INSERT INTO org_secrets_next (org_id, name, sealed, hint, updated_by, updated_at)
SELECT org_id, name, sealed, hint, updated_by, updated_at FROM org_secrets;

DROP TABLE org_secrets;
ALTER TABLE org_secrets_next RENAME TO org_secrets;

-- The org's repositories, which its admins list, at most 20 (core's `MAX_REPOSITORIES`): each
-- named as GitHub names it, unique in the org whatever its case, as GitHub's names are.
--
-- | owner  | name | description               | context                                    |
-- | ------ | ---- | ------------------------- | ------------------------------------------ |
-- | `acme` | `app`| "The desktop app and API" | "Features ship as PRs merged into main…"   |
-- | `acme` | `www`| "The marketing site"      | null                                       |
CREATE TABLE repositories (
    id TEXT PRIMARY KEY,
    org_id TEXT NOT NULL REFERENCES orgs (id) ON DELETE CASCADE,
    -- "acme": 1 to 39 letters, digits and hyphens, neither first nor last.
    owner TEXT NOT NULL COLLATE NOCASE CHECK (
        length(owner) BETWEEN 1 AND 39
        AND owner NOT GLOB '*[^A-Za-z0-9-]*'
        AND owner NOT GLOB '-*'
        AND owner NOT GLOB '*-'
    ),
    -- "app": 1 to 100 letters, digits, dots, hyphens and underscores, but neither "." nor "..".
    name TEXT NOT NULL COLLATE NOCASE CHECK (
        length(name) BETWEEN 1 AND 100
        AND name NOT GLOB '*[^A-Za-z0-9._-]*'
        AND name NOT IN ('.', '..')
    ),
    -- What it is, for the agent to know when to read it: trimmed, 1 to 300 characters.
    description TEXT NOT NULL
        CHECK (description = trim(description) AND length(description) BETWEEN 1 AND 300),
    -- What to know when reading it (where features land, what to skip): trimmed, up to 4,000
    -- characters; null for nothing.
    context TEXT CHECK (context = trim(context) AND length(context) BETWEEN 1 AND 4000),
    -- The admin who added it.
    created_by TEXT NOT NULL REFERENCES users (id),
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    UNIQUE (org_id, owner, name)
) STRICT;
