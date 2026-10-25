-- Compactions: a chat with the agent compacted at the member's asking
-- (`/compact`), so it goes on with room to spare. Claude Code sums up the chat so far and goes on
-- from that summary alone; the chat keeps it as a message of its own, `compaction`, its text the
-- summary, with how many tokens the chat held before and the summary after, shown as a divider:
-- "Chat compacted · 26.7k → 6.8k tokens".
--
-- | role         | text                    | tokens_before | tokens_after |
-- | ------------ | ----------------------- | ------------- | ------------ |
-- | `compaction` | "1. Primary request: …" | 26666         | 6760         |
-- | any other    | as before               | null          | null         |
--
-- `messages` is rebuilt, as `refs` was in 0020, for its roles' CHECK: dropping the old table
-- deletes its rows first, which takes `message_images` and `message_files` with them (ON DELETE
-- CASCADE), so they are kept aside and put back once the new table has the old one's name.

CREATE TABLE messages_kept_images AS
SELECT id, org_id, message_id, position, media_type FROM message_images;
CREATE TABLE messages_kept_files AS
SELECT id, org_id, message_id, position, name, media_type, bytes FROM message_files;

CREATE TABLE messages_new (
    id TEXT PRIMARY KEY,
    org_id TEXT NOT NULL,
    chat_id TEXT NOT NULL REFERENCES chats (id) ON DELETE CASCADE,
    role TEXT NOT NULL CHECK (role IN ('user', 'claude', 'error', 'tool', 'compaction')),
    -- The text; for a tool, its name, e.g. "list_proposals"; for a compaction, its summary.
    text TEXT NOT NULL CHECK (length(text) > 0),
    -- What the agent gave the tool, as JSON; only for a tool.
    tool_input TEXT CHECK (tool_input IS NULL OR json_valid(tool_input)),
    -- Where the tool call stands: `running` until it returns, then `done` or `failed`.
    tool_status TEXT CHECK (tool_status IN ('running', 'done', 'failed')),
    -- What the tool returned, as text; only for a tool once it returned.
    tool_output TEXT,
    -- The proposal it carries, shown as its card.
    proposal_id TEXT,
    -- The page open in Chrome the member sent with it; both or neither.
    page_title TEXT,
    page_url TEXT,
    -- What it references, as snapshots (0028).
    attachments TEXT NOT NULL DEFAULT '[]'
        CHECK (json_valid(attachments) AND json_type(attachments) = 'array'),
    -- How many tokens the chat held before a compaction, and its summary after; only for one.
    tokens_before INTEGER CHECK (tokens_before >= 0),
    tokens_after INTEGER CHECK (tokens_after >= 0),
    created_at INTEGER NOT NULL,
    CHECK ((role = 'tool') = (tool_status IS NOT NULL)),
    CHECK ((role = 'tool') = (tool_input IS NOT NULL)),
    CHECK (tool_output IS NULL OR role = 'tool'),
    CHECK ((page_title IS NULL) = (page_url IS NULL)),
    CHECK ((role = 'compaction') = (tokens_before IS NOT NULL)),
    CHECK ((role = 'compaction') = (tokens_after IS NOT NULL))
) STRICT;

INSERT INTO messages_new
    (id, org_id, chat_id, role, text, tool_input, tool_status, tool_output, proposal_id,
     page_title, page_url, attachments, created_at)
SELECT id, org_id, chat_id, role, text, tool_input, tool_status, tool_output, proposal_id,
       page_title, page_url, attachments, created_at
FROM messages;

DROP TABLE messages;
ALTER TABLE messages_new RENAME TO messages;

-- A chat's messages, in order.
CREATE INDEX messages_chat ON messages (chat_id, created_at);

INSERT INTO message_images (id, org_id, message_id, position, media_type)
SELECT id, org_id, message_id, position, media_type FROM messages_kept_images;
INSERT INTO message_files (id, org_id, message_id, position, name, media_type, bytes)
SELECT id, org_id, message_id, position, name, media_type, bytes FROM messages_kept_files;
DROP TABLE messages_kept_images;
DROP TABLE messages_kept_files;
