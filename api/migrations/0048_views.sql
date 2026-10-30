-- The changed files of a pull request each member marked viewed (docs/pulls.md, §6.3), as Zed
-- and GitHub let one: kept by the pull request and the file's path, not by one diff, so a file
-- stays viewed across starting over; with the SHA-256 of what its change was when marked
-- (src/diffs/views.rs, `fingerprint`), so once its change changes (a push), it reads unviewed
-- again. Removing the repository, or the member's account, takes them with it.
--
-- | number | user | path                          | change   | viewed_at     |
-- | ------ | ---- | ----------------------------- | -------- | ------------- |
-- | 118    | jane | api/migrations/0047_diffs.sql | 3f9a…    | 1793379600000 |
-- | 118    | omar | desktop/src/page.tsx          | 8c21…    | 1793379700000 |
CREATE TABLE pull_views (
    org_id TEXT NOT NULL,
    repository_id TEXT NOT NULL,
    -- The pull request's number on its repository: 118 for acme/app#118.
    number INTEGER NOT NULL CHECK (number > 0),
    user_id TEXT NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    -- The file's path, as GitHub lists it.
    path TEXT NOT NULL CHECK (length(path) BETWEEN 1 AND 1000),
    -- The SHA-256, in hex, of its change when marked.
    change TEXT NOT NULL CHECK (length(change) = 64),
    viewed_at INTEGER NOT NULL,
    PRIMARY KEY (org_id, repository_id, number, user_id, path),
    FOREIGN KEY (org_id, repository_id) REFERENCES repositories (org_id, id) ON DELETE CASCADE
) STRICT;
