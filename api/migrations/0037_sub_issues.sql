-- Sub-issues (docs/issues.md, §3): an issue under another of its org, a step of the larger one.
-- Removing the parent leaves its sub-issues as top-level issues (SET NULL), as Linear does: a
-- single-column key, since a composite one would null `org_id` too. The route checks the parent is
-- the org's, and that the tree has no loop and at most 5 levels (xsocial_core::issues::tree).
ALTER TABLE issues ADD COLUMN parent_id TEXT
    REFERENCES issues (id) ON DELETE SET NULL
    CHECK (parent_id <> id);

-- An issue's sub-issues, and the chain above one.
CREATE INDEX issues_parent ON issues (parent_id);
