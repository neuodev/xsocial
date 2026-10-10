-- The agent's work shows in its chat as it happens: every tool it calls (reading the leads,
-- rewriting a suggestion, approving a comment) is a message of its own, `tool`, with what it was
-- given and whether it worked, so the user sees what was done and not only what was said.
-- SQLite cannot change a CHECK in place, so the table is rebuilt and its messages copied; nothing
-- points at messages, so rebuilding it touches no other table.

CREATE TABLE messages_next (
	id TEXT PRIMARY KEY,
	chat_id TEXT NOT NULL REFERENCES chats (id) ON DELETE CASCADE,
	-- `user` wrote it, `claude` answered it, `error`: why the agent could not answer, or `tool`:
	-- a tool the agent called while answering.
	role TEXT NOT NULL CHECK (role IN ('user', 'claude', 'error', 'tool')),
	-- The text; for a tool, its name, e.g. "list_proposals".
	text TEXT NOT NULL CHECK (length(text) > 0),
	-- What the agent gave the tool, as JSON; only for a tool.
	tool_input TEXT CHECK (tool_input IS NULL OR json_valid(tool_input)),
	-- Where the tool call stands: `running` until it returns, then `done` or `failed`.
	tool_status TEXT CHECK (tool_status IN ('running', 'done', 'failed')),
	created_at INTEGER NOT NULL,
	CHECK ((role = 'tool') = (tool_status IS NOT NULL)),
	CHECK ((role = 'tool') = (tool_input IS NOT NULL))
) STRICT;

INSERT INTO messages_next (id, chat_id, role, text, created_at)
SELECT id, chat_id, role, text, created_at FROM messages;

DROP TABLE messages;

ALTER TABLE messages_next RENAME TO messages;

CREATE INDEX messages_chat ON messages (chat_id, created_at);
