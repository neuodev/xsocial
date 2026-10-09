-- MCP moved from HTTP to a socket only this user's account can open (src/mcp.rs), so the MCP
-- token 0002 made room for is no longer needed. The settings table is rebuilt without its key,
-- which also deletes the saved token.

CREATE TABLE settings_next (
	key TEXT PRIMARY KEY CHECK (key IN ('apify-token', 'launch-at-login')),
	value TEXT NOT NULL
) STRICT;

INSERT INTO settings_next (key, value)
SELECT key, value FROM settings WHERE key IN ('apify-token', 'launch-at-login');

DROP TABLE settings;

ALTER TABLE settings_next RENAME TO settings;
