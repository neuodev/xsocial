-- A user's picture, shown on their disc wherever the org sees them; their initials when they have
-- none (accounts.rs, `set_picture`). Its bytes are in R2 at `users/<id>/picture` (pictures.rs);
-- this says when it was last set, null for none, so its address changes with it and may be kept
-- forever: /v1/orgs/acme/members/jane/picture?v=1767225600000.
--
-- | email            | picture_at    |
-- | ---------------- | ------------- |
-- | jane@example.com | 1767225600000 |
-- | omar@example.com | null          |
ALTER TABLE users ADD COLUMN picture_at INTEGER CHECK (picture_at > 0);
