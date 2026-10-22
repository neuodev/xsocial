-- Settings, split as docs/cloud.md says: the org's (its runs and how activity is ranked), the
-- org's secrets (its Apify token and Publora key, sealed), and each member's in each of their
-- orgs (how Claude writes for them and how what they approve goes out). What only means something
-- on one machine (launch at login, the knowledge folders) stays on the desktop. A row is made on
-- the first change; until then, every setting is its default.

-- The org's settings.
CREATE TABLE org_settings (
    org_id TEXT PRIMARY KEY REFERENCES orgs (id) ON DELETE CASCADE,
    -- What one run may spend on Apify, in US cents ($0.10 to $50.00; $1.00 by default).
    run_budget_cents INTEGER NOT NULL CHECK (run_budget_cents BETWEEN 10 AND 5000),
    -- Whether runs collect the leads' comments as well as their posts.
    collect_comments INTEGER NOT NULL CHECK (collect_comments IN (0, 1)),
    -- When the automatic runs (8am and 1pm) were last turned on, so a slot that passed while they
    -- were off is not run; 0 for always; null while they are off.
    auto_run_since INTEGER CHECK (auto_run_since >= 0),
    -- What each level of importance means, which Claude ranks each activity by; null for a level
    -- not described.
    importance_high TEXT CHECK (length(importance_high) > 0),
    importance_medium TEXT CHECK (length(importance_medium) > 0),
    importance_low TEXT CHECK (length(importance_low) > 0),
    updated_at INTEGER NOT NULL
) STRICT;

-- The org's secrets, each sealed with AES-256-GCM under the API's key, bound to its org and
-- name (src/cipher.rs): only its hint is ever shown.
CREATE TABLE org_secrets (
    org_id TEXT NOT NULL REFERENCES orgs (id) ON DELETE CASCADE,
    name TEXT NOT NULL CHECK (name IN ('apify-token', 'publora-key')),
    -- Base64 of its nonce, ciphertext and tag.
    sealed TEXT NOT NULL CHECK (length(sealed) > 0),
    -- Its first 12 and last 4 characters, the middle hidden (`xsocial_core::settings::hint`).
    hint TEXT NOT NULL CHECK (length(hint) > 0),
    -- The admin who set it last.
    updated_by TEXT NOT NULL REFERENCES users (id),
    updated_at INTEGER NOT NULL,
    PRIMARY KEY (org_id, name)
) STRICT;

-- A member's settings in one of their orgs, gone with their membership.
CREATE TABLE member_settings (
    org_id TEXT NOT NULL,
    member_id TEXT NOT NULL,
    -- Followed in everything Claude writes for them.
    instructions TEXT CHECK (length(instructions) > 0),
    -- The Claude model and the thinking their desktop's Claude Code runs with; null for the
    -- defaults (Sonnet, high).
    model TEXT CHECK (
        model IN ('claude-sonnet-5-5', 'claude-opus-5-5', 'claude-fable-5-1', 'claude-haiku-5-5')
    ),
    effort TEXT CHECK (effort IN ('low', 'medium', 'high', 'xhigh', 'max')),
    -- The most proposals of one lead that go out a day; null for no limit.
    daily_limit INTEGER CHECK (daily_limit BETWEEN 1 AND 50),
    -- Whether the app reacts and reposts on its own what Claude suggests.
    auto_react INTEGER NOT NULL CHECK (auto_react IN (0, 1)),
    auto_repost INTEGER NOT NULL CHECK (auto_repost IN (0, 1)),
    -- Whether the app makes things on LinkedIn through Publora.
    scheduling INTEGER NOT NULL CHECK (scheduling IN (0, 1)),
    -- Whether the window shows its advanced views.
    advanced INTEGER NOT NULL CHECK (advanced IN (0, 1)),
    -- Which of the org's Publora connections is theirs: "linkedin-Tz9W5i6ZYG".
    publora_platform TEXT CHECK (length(publora_platform) > 0),
    updated_at INTEGER NOT NULL,
    PRIMARY KEY (org_id, member_id),
    FOREIGN KEY (org_id, member_id) REFERENCES members (org_id, user_id) ON DELETE CASCADE
) STRICT;
