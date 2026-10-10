-- The Xsocial agent: Claude, reachable from anywhere in the window, with every action and all the
-- data the app has (its MCP tools). Each conversation with it is a chat about whatever the user
-- wants; it reaches leads, activity and proposals through its tools.

-- One conversation with the agent, in one Claude Code session, which keeps its memory.
CREATE TABLE chats (
	id TEXT PRIMARY KEY,
	-- A few words naming it in the list of chats: the start of its first message. Null until
	-- the user writes in it.
	title TEXT CHECK (title IS NULL OR length(title) > 0),
	-- Its Claude Code session, once the user has written in it; each message continues it.
	session_id TEXT,
	created_at INTEGER NOT NULL,
	-- When its last message was written, to list the latest chats first.
	updated_at INTEGER NOT NULL
) STRICT;

CREATE INDEX chats_latest ON chats (updated_at);

-- One message of a chat, in order.
CREATE TABLE messages (
	id TEXT PRIMARY KEY,
	chat_id TEXT NOT NULL REFERENCES chats (id) ON DELETE CASCADE,
	-- `user` wrote it, `claude` answered it, or `error`: why Claude could not answer, e.g.
	-- "Claude Code is not installed: see Settings".
	role TEXT NOT NULL CHECK (role IN ('user', 'claude', 'error')),
	text TEXT NOT NULL CHECK (length(text) > 0),
	created_at INTEGER NOT NULL
) STRICT;

CREATE INDEX messages_chat ON messages (chat_id, created_at);
