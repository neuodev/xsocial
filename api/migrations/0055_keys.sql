-- Publora keys (docs/publora.md, §2): the Publora API keys the org's admins brought, every one
-- the org's, in place of its one `publora-key` secret (0008). The same key may be brought twice,
-- under two names: nothing here keeps a key's value unique, and its accounts are still one each
-- (0056). Each is sealed as the org's secrets are (src/cipher.rs) and only its hint is shown.
--
-- No CHECK (AGENTS.md): what a value may be is the API's to enforce. A name of 1 to 100
-- characters is src/keys.rs's; `publishes` 0 or 1 is models/keys.rs' (`add`, `set_publishing`).
CREATE TABLE publora_keys (
    id TEXT PRIMARY KEY,
    org_id TEXT NOT NULL REFERENCES orgs (id) ON DELETE CASCADE,
    -- What the org calls it, "Agency": once per org, whatever its case.
    name TEXT NOT NULL COLLATE NOCASE,
    -- Base64 of its nonce, ciphertext and tag.
    sealed TEXT NOT NULL,
    -- Its first 12 and last 4 characters, the middle hidden (`xsocial_core::settings::hint`).
    hint TEXT NOT NULL,
    -- What it is sealed bound to: "<org>:publora-key:<id>"; "<org>:publora-key" for the org's
    -- one key from before, moved in below as it was sealed.
    place TEXT NOT NULL,
    -- Whether the org's publications live in its Publora (docs/content.md), 1 or 0: one key of
    -- the org's at most.
    publishes INTEGER NOT NULL,
    -- The admin who brought it, and when it was last renamed or replaced.
    created_by TEXT NOT NULL REFERENCES users (id),
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
) STRICT;

-- One publishing key per org, however many writes race for it.
CREATE UNIQUE INDEX publora_keys_publishing ON publora_keys (org_id) WHERE publishes = 1;
-- A name once per org, "Agency" and "agency" the same (the column's NOCASE); its keys listed in
-- the order they were brought.
CREATE UNIQUE INDEX publora_keys_name ON publora_keys (org_id, name);
CREATE INDEX publora_keys_org ON publora_keys (org_id, created_at, id);

-- The org's one key becomes its first, "Publora", the publishing one, sealed as it was, bound
-- where it was. The id, a version 4 UUID as random::id makes one: 8-4-4-4-12 hex digits, the
-- 13th "4", the 17th one of 8, 9, a, b.
INSERT INTO publora_keys
    (id, org_id, name, sealed, hint, place, publishes, created_by, created_at, updated_at)
SELECT
    lower(
        hex(randomblob(4)) || '-' || hex(randomblob(2)) || '-4' || substr(hex(randomblob(2)), 2)
        || '-' || substr('89ab', 1 + abs(random()) % 4, 1) || substr(hex(randomblob(2)), 2)
        || '-' || hex(randomblob(6))
    ),
    org_id,
    'Publora',
    sealed,
    hint,
    org_id || ':publora-key',
    1,
    updated_by,
    updated_at,
    updated_at
FROM org_secrets
WHERE name = 'publora-key';

-- `org_secrets` is touched, so it is made anew without its CHECKs (AGENTS.md; SQLite drops none
-- in place), and without the Publora key, moved above. Its names are the API's `Secret`
-- (models/settings.rs, `apify-token` and `github-token`), and each sealed value and hint
-- cipher.rs' and core's `hint`, never empty. Its other rows are copied as they are; nothing
-- references it.
CREATE TABLE org_secrets_next (
    org_id TEXT NOT NULL REFERENCES orgs (id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    -- Base64 of its nonce, ciphertext and tag.
    sealed TEXT NOT NULL,
    -- Its first 12 and last 4 characters, the middle hidden (`xsocial_core::settings::hint`).
    hint TEXT NOT NULL,
    -- The admin who set it last.
    updated_by TEXT NOT NULL REFERENCES users (id),
    updated_at INTEGER NOT NULL,
    PRIMARY KEY (org_id, name)
) STRICT;

INSERT INTO org_secrets_next (org_id, name, sealed, hint, updated_by, updated_at)
SELECT org_id, name, sealed, hint, updated_by, updated_at FROM org_secrets
WHERE name <> 'publora-key';

DROP TABLE org_secrets;
ALTER TABLE org_secrets_next RENAME TO org_secrets;
