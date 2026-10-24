-- Strategy drafts (docs/strategy.md, §9): what is being edited of a strategy (0023), saved as it
-- is typed, before it is published as its next version. One a strategy: the org's (member null),
-- which its admins edit together, the last save winning, and each member's own. A JSON document
-- of the strategy's shape, never checked against its limits until it is published, which drops it.
CREATE TABLE strategy_drafts (
    org_id TEXT NOT NULL REFERENCES orgs (id) ON DELETE CASCADE,
    -- The member whose strategy it drafts; null for the org's own.
    member_id TEXT,
    -- A JSON object, the whole strategy as edited.
    body TEXT NOT NULL CHECK (json_valid(body) AND json_type(body) = 'object'),
    -- The version it was started from; null for a strategy never published, or once it is gone.
    based_on TEXT REFERENCES strategies (id) ON DELETE SET NULL,
    -- Who saved it last, and when.
    updated_by TEXT NOT NULL REFERENCES users (id),
    updated_at INTEGER NOT NULL,
    -- A member's goes with their membership; the org's (member null) is not checked here.
    FOREIGN KEY (org_id, member_id) REFERENCES members (org_id, user_id) ON DELETE CASCADE
) STRICT;

-- One draft a strategy: the org's (member null) and each member's apart. `coalesce`, as a UNIQUE
-- index takes two nulls for different values.
CREATE UNIQUE INDEX strategy_drafts_whose ON strategy_drafts (org_id, coalesce(member_id, ''));
