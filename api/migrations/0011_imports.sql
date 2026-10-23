-- Imports: each member's local database (the desktop's SQLite) moving into an org, once, from
-- their desktop (docs/cloud.md, §5), safe to stop and start again at any point. Rows keep their
-- local ids, so sending one again changes nothing; these tables hold only what the rows alone
-- can't tell: how far each table got, and the rows that did not land under their own id.

-- One per member, org and device: started once, resumed after any stop, done once verified.
CREATE TABLE imports (
    id TEXT PRIMARY KEY,
    org_id TEXT NOT NULL,
    member_id TEXT NOT NULL,
    -- The device it comes from, as its sessions name it: "Jane's MacBook Pro".
    device TEXT NOT NULL CHECK (length(device) BETWEEN 1 AND 100),
    status TEXT NOT NULL CHECK (status IN ('importing', 'done')),
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    finished_at INTEGER,
    CHECK ((status = 'done') = (finished_at IS NOT NULL)),
    UNIQUE (org_id, member_id, device),
    FOREIGN KEY (org_id, member_id) REFERENCES members (org_id, user_id) ON DELETE CASCADE
) STRICT;

-- How far an import got with each local table: the desktop's own cursor in it (the last row it
-- sent, in its order), and how many rows it sent, for it to resume after.
CREATE TABLE import_tables (
    import_id TEXT NOT NULL REFERENCES imports (id) ON DELETE CASCADE,
    name TEXT NOT NULL CHECK (name IN (
        'leads', 'blocklist', 'tags', 'notes', 'runs', 'scrapes', 'usage', 'researches',
        'activities', 'activity-tags', 'proposals', 'choices', 'transcripts', 'engagements',
        'schedules', 'responses', 'profile-views', 'refs'
    )),
    last TEXT NOT NULL CHECK (length(last) > 0),
    sent INTEGER NOT NULL CHECK (sent >= 0),
    updated_at INTEGER NOT NULL,
    PRIMARY KEY (import_id, name)
) STRICT;

-- A local row that did not land under its own id, by its table and local id:
--
--   remote_id  reason  the row
--   its own    null    is the org's already, under another id: a lead the org has (by its
--                      profile), a tag (by its name), a ref (by its post), … Rows sent after it
--                      that point at it are pointed at the org's.
--   null       why     was not imported, e.g. "not a LinkedIn profile: …"
--
-- Recorded before, or with, the rows that rely on it, so a retry maps the same way.
CREATE TABLE import_ids (
    import_id TEXT NOT NULL REFERENCES imports (id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    local_id TEXT NOT NULL CHECK (length(local_id) > 0),
    remote_id TEXT CHECK (length(remote_id) > 0),
    reason TEXT CHECK (length(reason) > 0),
    CHECK ((remote_id IS NULL) = (reason IS NOT NULL)),
    PRIMARY KEY (import_id, name, local_id)
) STRICT;
