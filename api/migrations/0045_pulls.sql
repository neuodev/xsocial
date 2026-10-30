-- Pull requests (docs/pulls.md, §3.2): an issue's links to the pull requests that carry it out,
-- on the org's listed repositories (0035_github.sql). Only which PR: its repository and number.
-- GitHub is the source of truth on its title, state and the rest, read live with the org's token
-- (api/src/issues/pulls.rs). Many-to-many: an issue may need several PRs, a PR may close several
-- issues. Removing the issue or the repository takes its links with it.
--
-- | issue_id | repository_id   | number | created_by | created_at    |
-- | -------- | --------------- | ------ | ---------- | ------------- |
-- | `#42`'s  | `acme/app`'s    | 118    | jane       | 1792000000000 |
-- | `#42`'s  | `acme/www`'s    | 7      | omar       | 1792000360000 |

-- A link's repository is of its issue's own org: the composite key below needs `(org_id, id)`
-- unique on `repositories`, which an index gives, as 0035 made no such constraint.
CREATE UNIQUE INDEX repositories_org ON repositories (org_id, id);

CREATE TABLE issue_pulls (
    org_id TEXT NOT NULL,
    issue_id TEXT NOT NULL,
    repository_id TEXT NOT NULL,
    -- The PR's number on its repository: 118 for acme/app#118.
    number INTEGER NOT NULL CHECK (number > 0),
    -- The member who linked it; kept as they leave the org, as an issue's maker is.
    created_by TEXT NOT NULL REFERENCES users (id),
    created_at INTEGER NOT NULL,
    PRIMARY KEY (issue_id, repository_id, number),
    FOREIGN KEY (org_id, issue_id) REFERENCES issues (org_id, id) ON DELETE CASCADE,
    FOREIGN KEY (org_id, repository_id) REFERENCES repositories (org_id, id) ON DELETE CASCADE
) STRICT;

-- The issues a PR is linked to (a repository's links, removed with it).
CREATE INDEX issue_pulls_pull ON issue_pulls (repository_id, number);
