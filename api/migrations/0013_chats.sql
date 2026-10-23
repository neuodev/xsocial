-- Chats with the Xsocial agent and what the agent knows of a member (docs/cloud.md, §2): each
-- member's own, in the org they work in. The desktop's tables of the same names, each with its
-- org and its member; the bytes of an image, an uploaded file and a saved page are in R2
-- (`orgs/<org>/members/<member>/…`), only their rows here.

-- A chat with the agent: one Claude Code session that keeps its memory, on the desktop that
-- started it. Another of the member's desktops continues the chat in a session of its own.
CREATE TABLE chats (
    id TEXT PRIMARY KEY,
    org_id TEXT NOT NULL,
    member_id TEXT NOT NULL,
    -- A few words naming it in the list of chats: the start of its first message. Null until the
    -- member writes in it.
    title TEXT CHECK (title IS NULL OR length(title) > 0),
    -- Its Claude Code session, and the desktop it is on (as the desktop names itself); both null
    -- until the agent first answered in it.
    session_id TEXT,
    session_device TEXT,
    created_at INTEGER NOT NULL,
    -- When its last message was written, to list the latest chats first.
    updated_at INTEGER NOT NULL,
    CHECK ((session_id IS NULL) = (session_device IS NULL)),
    FOREIGN KEY (org_id, member_id) REFERENCES members (org_id, user_id) ON DELETE CASCADE
) STRICT;

CREATE INDEX chats_latest ON chats (org_id, member_id, updated_at);

-- One message of a chat, in order: what the member wrote, what the agent answered, why it could
-- not, and each tool it called while answering.
CREATE TABLE messages (
    id TEXT PRIMARY KEY,
    org_id TEXT NOT NULL,
    chat_id TEXT NOT NULL REFERENCES chats (id) ON DELETE CASCADE,
    role TEXT NOT NULL CHECK (role IN ('user', 'claude', 'error', 'tool')),
    -- The text; for a tool, its name, e.g. "list_proposals".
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
    created_at INTEGER NOT NULL,
    CHECK ((role = 'tool') = (tool_status IS NOT NULL)),
    CHECK ((role = 'tool') = (tool_input IS NOT NULL)),
    CHECK (tool_output IS NULL OR role = 'tool'),
    CHECK ((page_title IS NULL) = (page_url IS NULL))
) STRICT;

CREATE INDEX messages_chat ON messages (chat_id, created_at);

-- An image the member sent with a message, its bytes in R2 under its id.
CREATE TABLE message_images (
    id TEXT PRIMARY KEY,
    org_id TEXT NOT NULL,
    message_id TEXT NOT NULL REFERENCES messages (id) ON DELETE CASCADE,
    -- Its place among the message's images, from 0.
    position INTEGER NOT NULL CHECK (position >= 0),
    -- The types Claude reads.
    media_type TEXT NOT NULL
        CHECK (media_type IN ('image/jpeg', 'image/png', 'image/gif', 'image/webp')),
    UNIQUE (message_id, position)
) STRICT;

-- A page a member gave the agent to know them by, saved once as a file (Markdown, or the PDF as
-- it was), its bytes in R2 under its file's name; once per member and address.
CREATE TABLE links (
    id TEXT PRIMARY KEY,
    org_id TEXT NOT NULL,
    member_id TEXT NOT NULL,
    url TEXT NOT NULL CHECK (url GLOB 'http*://*'),
    -- The page's own title, "About | Jane Doe"; null when it has none.
    title TEXT,
    -- The saved page's file name: "<id>.md", or "<id>.pdf" for a PDF.
    file TEXT NOT NULL CHECK (file = id || '.md' OR file = id || '.pdf'),
    fetched_at INTEGER NOT NULL,
    created_at INTEGER NOT NULL,
    UNIQUE (org_id, member_id, url),
    FOREIGN KEY (org_id, member_id) REFERENCES members (org_id, user_id) ON DELETE CASCADE
) STRICT;

-- A file a member uploaded for the agent to read, under the name it had, its bytes in R2.
CREATE TABLE knowledge_files (
    org_id TEXT NOT NULL,
    member_id TEXT NOT NULL,
    -- A plain file name, "cv.pdf": no folder, nothing hidden.
    name TEXT NOT NULL CHECK (
        length(name) BETWEEN 1 AND 255 AND name NOT GLOB '*/*' AND name NOT GLOB '*\*'
        AND name NOT GLOB '.*'
    ),
    bytes INTEGER NOT NULL CHECK (bytes > 0),
    updated_at INTEGER NOT NULL,
    PRIMARY KEY (org_id, member_id, name),
    FOREIGN KEY (org_id, member_id) REFERENCES members (org_id, user_id) ON DELETE CASCADE
) STRICT;
