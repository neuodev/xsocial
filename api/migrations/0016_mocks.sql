-- A mocked Publora, for developing (src/mock.rs): with it on, the API answers what it would ask
-- the org's Publora (its channels and LinkedIn connections, the reactions, reposts and comments
-- the publisher sends) from a pretend Publora of its own, with no key and no network. Only a
-- local API lets an org turn it on (`mock::allowed_at`, by the request's host), so the deployed
-- database never holds it on.
ALTER TABLE org_settings ADD COLUMN mock_publora INTEGER NOT NULL DEFAULT 0
    CHECK (mock_publora IN (0, 1));
