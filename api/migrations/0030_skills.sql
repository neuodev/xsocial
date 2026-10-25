-- Skills (packages/core, `skills`): what the org teaches its agent to do, as Anthropic's Agent
-- Skills are, a folder with a SKILL.md and the files it points to. Each folder is one zip
-- archive in R2, under its version (src/skills.rs, `archive_key`), written before its row; the
-- row keeps what its SKILL.md says of it, which every prompt lists, and who may change it.
--
-- | source    | e.g.                                                       |
-- | --------- | ---------------------------------------------------------- |
-- | `upload`  | a .zip, a .skill or a lone SKILL.md the user picked        |
-- | `github`  | https://github.com/anthropics/skills/tree/main/skills/pptx |
-- | `written` | written in the app, by the user or the agent               |

CREATE TABLE skills (
    id TEXT PRIMARY KEY,
    org_id TEXT NOT NULL REFERENCES orgs (id) ON DELETE CASCADE,
    -- The member who added it, who may change and remove it, as the org's admins may.
    created_by TEXT NOT NULL REFERENCES users (id),
    -- The member who saved its latest version.
    updated_by TEXT NOT NULL REFERENCES users (id),
    -- "brand-carousel": 1 to 64 lower-case letters, digits and single hyphens, neither first nor
    -- last, as the spec asks (core's `name_problem`). Unique in the org: the agent asks for a
    -- skill by its name.
    name TEXT NOT NULL CHECK (
        length(name) BETWEEN 1 AND 64
        AND name NOT GLOB '*[^a-z0-9-]*'
        AND name NOT GLOB '-*'
        AND name NOT GLOB '*-'
        AND instr(name, '--') = 0
    ),
    -- What it does and when to use it: trimmed, 1 to 1,024 characters.
    description TEXT NOT NULL
        CHECK (description = trim(description) AND length(description) BETWEEN 1 AND 1024),
    -- The license it is under, when it says: trimmed, 1 to 200 characters.
    license TEXT CHECK (license = trim(license) AND length(license) BETWEEN 1 AND 200),
    -- What it needs to run, when it says: trimmed, 1 to 500 characters.
    compatibility TEXT
        CHECK (compatibility = trim(compatibility) AND length(compatibility) BETWEEN 1 AND 500),
    source TEXT NOT NULL CHECK (source IN ('upload', 'github', 'written')),
    -- The GitHub address it was fetched from, when it came from one.
    source_url TEXT CHECK (length(source_url) > 0),
    -- Whether the agent and the writer use it: 1, or 0 for one kept but turned off.
    enabled INTEGER NOT NULL CHECK (enabled IN (0, 1)),
    -- Whether it holds scripts, which each member's agent may run in a sandbox: 1, saved only
    -- by an admin (src/skills.rs); 0 for one of instructions and references alone.
    scripts INTEGER NOT NULL CHECK (scripts IN (0, 1)),
    -- Its archive's id in R2, new with every version saved, so a desktop knows whether it has
    -- unpacked this one.
    version TEXT NOT NULL CHECK (length(version) > 0),
    -- Its archive's size, zipped: up to 20 MB.
    bytes INTEGER NOT NULL CHECK (bytes BETWEEN 1 AND 20971520),
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    CHECK (source <> 'github' OR source_url IS NOT NULL),
    UNIQUE (org_id, name)
) STRICT;
