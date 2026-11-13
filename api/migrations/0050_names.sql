-- What a user is called wherever the org sees them (its members, an issue's assignee, a comment's
-- writer), instead of their email: trimmed, 1 to 100 characters, changed in the app's Account
-- (accounts.rs, `rename`). A new account starts with its email's local part (names.rs,
-- `from_email`), and so does each account made before this:
--
-- | email            | name                                                   |
-- | ---------------- | ------------------------------------------------------ |
-- | jane@example.com | jane                                                   |
-- | omar.k@acme.io   | omar.k                                                 |
-- | @odd@example.com | @odd@example.com (nothing before the first @: it all)  |
--
-- SQLite adds a NOT NULL column only with a default, which must pass the CHECK on the rows there
-- already: 'Member' is that default, replaced at once below, and never used after, as every
-- insert names the user (models/users.rs, `add_by_invitation`).
ALTER TABLE users ADD COLUMN name TEXT NOT NULL DEFAULT 'Member'
    CHECK (name = trim(name) AND length(name) BETWEEN 1 AND 100);

-- The local part, up to its 100th character, trimmed; the whole email (up to 100) when the first
-- @ starts it. An email is stored trimmed, so neither is ever blank:
--   'jane@example.com'  → instr = 5 → substr(email, 1, min(4, 100)) = 'jane'
--   '@odd@example.com'  → instr = 1 → substr(email, 1, 100)          = '@odd@example.com'
UPDATE users SET name = trim(CASE
    WHEN instr(email, '@') > 1 THEN substr(email, 1, min(instr(email, '@') - 1, 100))
    ELSE substr(email, 1, 100)
END);
