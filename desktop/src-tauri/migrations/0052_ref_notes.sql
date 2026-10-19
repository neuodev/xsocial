-- The user's own note on a ref: why they saved it, what to take from it for their posts. Null
-- until they write one; saving the post again from a page leaves it as it is
-- (src/models/refs.rs).
ALTER TABLE refs ADD COLUMN note TEXT CHECK (length(note) > 0);
