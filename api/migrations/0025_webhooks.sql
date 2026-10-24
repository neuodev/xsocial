-- The webhook each org's Publora sends its posts' news to (docs/content.md, §3: scheduled,
-- published, failed, back to draft), registered as an admin saves the org's Publora key
-- (src/events.rs): Publora's id for it, to delete it when the key is cleared or changed, and its
-- signing secret, sealed as the org's secrets are (src/cipher.rs, bound to
-- "<org>:publora-webhook"), with which each event's X-Publora-Signature is checked. None for an
-- org whose Publora took no webhook (a local address, in development): its windows hear when
-- they next read.
CREATE TABLE publora_webhooks (
    org_id TEXT PRIMARY KEY REFERENCES orgs (id) ON DELETE CASCADE,
    -- Publora's id for it: "65f8a1b2c3d4e5f6a7b8c9d0".
    webhook_id TEXT NOT NULL CHECK (length(webhook_id) BETWEEN 1 AND 200),
    -- Base64 of its signing secret's nonce, ciphertext and tag.
    sealed TEXT NOT NULL CHECK (length(sealed) > 0),
    created_at INTEGER NOT NULL
) STRICT;
