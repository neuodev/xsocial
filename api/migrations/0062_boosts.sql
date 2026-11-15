-- What a member chose of one publication's boost before or after scheduling it (docs/advocacy.md,
-- §4; src/boosts.rs): whether it is boosted at all, and which advocates' parts it leaves out.
-- Scheduling plans the boost by them; a publication nobody chose for keeps the org's default
-- (boosted). A publication is Publora's (one made in its app has no `publication_sources`), so
-- neither table refers to one: deleting a publication removes its rows (src/publications.rs).
--
-- No CHECK (AGENTS.md): src/boosts.rs keeps `boosted` 0 or 1 and each skip's part one of core's
-- `Part`s.

-- Whether the publication is boosted, 1 or 0, and who chose it, when.
CREATE TABLE boosts (
    org_id TEXT NOT NULL REFERENCES orgs (id) ON DELETE CASCADE,
    -- Publora's post group id: "507f1f77bcf86cd799439011".
    publication_id TEXT NOT NULL,
    boosted INTEGER NOT NULL,
    updated_by TEXT NOT NULL,
    updated_at INTEGER NOT NULL,
    PRIMARY KEY (org_id, publication_id)
) STRICT;

-- An advocate's part this publication leaves out ("Sara: no repost on this one"), once each; an
-- advocate removed takes theirs.
CREATE TABLE boost_skips (
    org_id TEXT NOT NULL REFERENCES orgs (id) ON DELETE CASCADE,
    publication_id TEXT NOT NULL,
    advocate_id TEXT NOT NULL REFERENCES advocates (id) ON DELETE CASCADE,
    -- "reaction", "comment" or "repost".
    part TEXT NOT NULL,
    created_by TEXT NOT NULL,
    created_at INTEGER NOT NULL,
    PRIMARY KEY (org_id, publication_id, advocate_id, part)
) STRICT;

CREATE INDEX boost_skips_advocate ON boost_skips (advocate_id);
