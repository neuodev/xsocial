-- Chat's reactions, files, mentions and thread followers (docs/chat.md, §3, §5): what members add
-- to messages, whom a message mentions, and who follows each thread and how far they read it.
--
-- This migration creates four tables, each keyed on the messages (0070), so a message deleted
-- takes its reactions, files, mentions and followers with it (its files' bytes in R2 are left;
-- a file is never read without its row). No table here has a CHECK (AGENTS.md): the code decides
-- what each value may be. D1 runs the whole file in one transaction, so if any step fails, none
-- of it is applied.


-- --- Reactions ----------------------------------------------------------------------------------
--
-- One emoji a member gave a message, each once: clicking it again takes it back.
CREATE TABLE conversation_reactions (
    org_id TEXT NOT NULL,
    message_id TEXT NOT NULL REFERENCES conversation_messages (id) ON DELETE CASCADE,
    -- Kept as they leave the org, as their messages are.
    member_id TEXT NOT NULL REFERENCES users (id),
    -- The emoji itself, as picked: "👍".
    emoji TEXT NOT NULL,
    created_at INTEGER NOT NULL,
    PRIMARY KEY (message_id, member_id, emoji)
) STRICT;


-- --- Files --------------------------------------------------------------------------------------
--
-- A file sent in a conversation, its bytes in R2 at `orgs/<org>/conversations/<conversation>/<id>`.
-- It is uploaded first, with no message (`message_id` null), then attached to the message its
-- uploader writes with it.
CREATE TABLE conversation_files (
    id TEXT PRIMARY KEY,
    org_id TEXT NOT NULL,
    conversation_id TEXT NOT NULL,
    message_id TEXT REFERENCES conversation_messages (id) ON DELETE CASCADE,
    uploaded_by TEXT NOT NULL REFERENCES users (id),
    -- Its name as it was sent, at most 200 characters: "plan.pdf".
    name TEXT NOT NULL,
    -- What it holds, as a media type: "application/pdf".
    media_type TEXT NOT NULL,
    -- Its size in bytes, at most 10 MB.
    size INTEGER NOT NULL,
    created_at INTEGER NOT NULL,
    FOREIGN KEY (org_id, conversation_id) REFERENCES conversations (org_id, id) ON DELETE CASCADE
) STRICT;

-- A message's files, in the order attached.
CREATE INDEX conversation_files_message ON conversation_files (message_id, created_at, id)
    WHERE message_id IS NOT NULL;


-- --- Mentions -----------------------------------------------------------------------------------
--
-- A member a message mentions: by name (core's `find_mentions`), or every member of its
-- conversation for `@channel` and `@here`. Written again as the message is edited.
CREATE TABLE conversation_mentions (
    org_id TEXT NOT NULL,
    message_id TEXT NOT NULL REFERENCES conversation_messages (id) ON DELETE CASCADE,
    member_id TEXT NOT NULL,
    PRIMARY KEY (message_id, member_id)
) STRICT;

-- A member's mentions, for their "Mentions" list and badges.
CREATE INDEX conversation_mentions_member ON conversation_mentions (org_id, member_id);


-- --- Thread followers ---------------------------------------------------------------------------
--
-- A member following a thread: its root's author, whoever replied or was mentioned in it, and
-- anyone who followed it; unfollowing deletes the row, which a later reply or mention writes
-- again. Each keeps their read mark in the thread, as a conversation's members do (0070).
CREATE TABLE thread_followers (
    org_id TEXT NOT NULL,
    root_id TEXT NOT NULL REFERENCES conversation_messages (id) ON DELETE CASCADE,
    member_id TEXT NOT NULL,
    read_up_to TEXT,
    read_up_to_at INTEGER,
    PRIMARY KEY (root_id, member_id),
    FOREIGN KEY (org_id, member_id) REFERENCES members (org_id, user_id) ON DELETE CASCADE
) STRICT;

-- The threads a member follows, for their "Threads" list.
CREATE INDEX thread_followers_member ON thread_followers (org_id, member_id);
