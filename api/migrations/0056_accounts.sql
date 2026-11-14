-- The org's accounts (docs/publora.md, §3): every social account its Publora keys reach, once
-- per org by Publora's id however many keys reach it (`publora_accounts`), and which keys reach
-- which (`key_accounts`), as each key's last sync saw it (src/socials.rs). Whose each account is
-- stays in `channel_owners` (0027), by the same Publora id: a member leaving takes their rows
-- with them there, which a member column here could not (SQLite would null the org with it).
--
-- No CHECK (AGENTS.md): what each value may be is the API's to enforce, as src/socials.rs reads
-- Publora's answers (`xsocial_core::channels::Platform`, `reconnect` 0 or 1).

-- How each key stood at its last sync, `working` or `refused` (Publora answered 401: its value
-- to be saved again), and when that was; null before its first.
ALTER TABLE publora_keys ADD COLUMN status TEXT NOT NULL DEFAULT 'working';
ALTER TABLE publora_keys ADD COLUMN synced_at INTEGER;

CREATE TABLE publora_accounts (
    id TEXT PRIMARY KEY,
    org_id TEXT NOT NULL REFERENCES orgs (id) ON DELETE CASCADE,
    -- Publora's id: "linkedin-Tz9W5i6ZYG", its platform before the first dash.
    platform_id TEXT NOT NULL,
    -- The platform, as core's `Platform` writes it: "linkedin", "twitter"…
    platform TEXT NOT NULL,
    -- As Publora last said: "Jane Doe", "jane-doe", its picture and profile; null when it
    -- said none.
    name TEXT,
    username TEXT,
    picture_url TEXT,
    profile_url TEXT,
    -- Publora's `connectionStatus` as it last said it: "active", "reconnect_required"…
    connection_status TEXT,
    -- When a key's sync last saw it.
    seen_at INTEGER NOT NULL,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    UNIQUE (org_id, platform_id)
) STRICT;

-- The org's accounts listed by name, as Settings shows them.
CREATE INDEX publora_accounts_org ON publora_accounts (org_id, name, id);

CREATE TABLE key_accounts (
    key_id TEXT NOT NULL REFERENCES publora_keys (id) ON DELETE CASCADE,
    account_id TEXT NOT NULL REFERENCES publora_accounts (id) ON DELETE CASCADE,
    PRIMARY KEY (key_id, account_id)
) STRICT;

-- The keys reaching an account, to send through one of them.
CREATE INDEX key_accounts_account ON key_accounts (account_id);

-- `channel_owners` is touched, so it is made anew without its CHECK (AGENTS.md; SQLite drops none
-- in place): a channel is a Publora id the API read from Publora, never blank. Its rows are
-- copied as they are; nothing references it.
CREATE TABLE channel_owners_next (
    org_id TEXT NOT NULL REFERENCES orgs (id) ON DELETE CASCADE,
    -- The account, as Publora names it: "linkedin-Tz9W5i6ZYG".
    channel TEXT NOT NULL,
    -- The member it is; null for the org's own.
    member_id TEXT,
    -- Who set it, and when.
    set_by TEXT NOT NULL,
    set_at INTEGER NOT NULL,
    PRIMARY KEY (org_id, channel),
    FOREIGN KEY (org_id, member_id) REFERENCES members (org_id, user_id) ON DELETE CASCADE
) STRICT;

INSERT INTO channel_owners_next (org_id, channel, member_id, set_by, set_at)
SELECT org_id, channel, member_id, set_by, set_at FROM channel_owners;

DROP TABLE channel_owners;
ALTER TABLE channel_owners_next RENAME TO channel_owners;

-- Each member's LinkedIn connection, chosen in the org's one key before keys came, is their own
-- account from now on: its owner, unless the org or another member owns it already.
INSERT INTO channel_owners (org_id, channel, member_id, set_by, set_at)
SELECT org_id, publora_platform, member_id, member_id, updated_at
FROM member_settings
WHERE publora_platform IS NOT NULL
ON CONFLICT (org_id, channel) DO NOTHING;
