-- The MCP server's access token joins the settings (src/mcp.rs). SQLite cannot change a
-- CHECK constraint in place, so the table is rebuilt with the new key allowed and its rows
-- copied across.

CREATE TABLE settings_next (
	key TEXT PRIMARY KEY CHECK (key IN ('apify-token', 'launch-at-login', 'mcp-token')),
	value TEXT NOT NULL
) STRICT;

INSERT INTO settings_next (key, value) SELECT key, value FROM settings;

DROP TABLE settings;

ALTER TABLE settings_next RENAME TO settings;
