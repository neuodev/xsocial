-- Chat's messages (docs/chat.md, §3, §5): what members write in a conversation, and the replies
-- in each message's thread; and how far each member has read each conversation.
--
-- This migration does two things:
--
-- 1. It creates `conversation_messages`, one row for each message or reply.
-- 2. It adds each member's read mark to `conversation_members`.
--
-- No table here has a CHECK (AGENTS.md): the code decides what each value may be. D1 runs the
-- whole file in one transaction, so if any step fails, none of it is applied.


-- --- 1. Messages --------------------------------------------------------------------------------
--
-- A message is written in a conversation; a reply, in the thread of one (its root, `thread_id`),
-- never of another reply. A root keeps its thread's line ("3 replies"): how many, when the last
-- came, and its first repliers, counted again as each reply lands or goes. For example:
--
-- | id | thread_id | text              | also_in_conversation | reply_count | repliers     |
-- | -- | --------- | ----------------- | -------------------- | ----------- | ------------ |
-- | m1 | null      | Shipping Friday?  | 0                    | 2           | ["u2","u3"]  |
-- | m2 | m1        | Yes               | 0                    | 0           | []           |
-- | m3 | m1        | Monday, @here     | 1                    | 0           | []           |
--
-- A message deleted goes, but a root with replies, which keeps its row, its text emptied and
-- `deleted_at` set ("This message was deleted"). The conversation deleted, its messages go too;
-- a root gone, its replies with it.
CREATE TABLE conversation_messages (
    id TEXT PRIMARY KEY,
    org_id TEXT NOT NULL,
    conversation_id TEXT NOT NULL,
    -- The member who wrote it, the only one who edits or deletes it; kept as they leave the org.
    author_id TEXT NOT NULL REFERENCES users (id),
    -- The root it replies to; null for a message in the conversation itself.
    thread_id TEXT REFERENCES conversation_messages (id) ON DELETE CASCADE,
    -- Markdown, trimmed, at most 40,000 characters; empty once deleted.
    text TEXT NOT NULL,
    -- On a reply, 1 when it shows in the conversation too ("Also send to #sales"); else 0.
    also_in_conversation INTEGER NOT NULL,
    -- On a root: how many replies its thread has, when the last was written (null for none),
    -- and the ids of its first 3 repliers as a JSON list, in the order they first replied.
    reply_count INTEGER NOT NULL,
    replied_at INTEGER,
    repliers TEXT NOT NULL,
    created_at INTEGER NOT NULL,
    edited_at INTEGER,
    deleted_at INTEGER,
    FOREIGN KEY (org_id, conversation_id) REFERENCES conversations (org_id, id) ON DELETE CASCADE
) STRICT;

-- A conversation's messages, newest first: its roots, and the replies sent to it too.
CREATE INDEX conversation_messages_conversation
    ON conversation_messages (conversation_id, created_at, id)
    WHERE thread_id IS NULL OR also_in_conversation = 1;

-- A thread's replies, oldest first.
CREATE INDEX conversation_messages_thread ON conversation_messages (thread_id, created_at, id)
    WHERE thread_id IS NOT NULL;


-- --- 2. Read marks ------------------------------------------------------------------------------
--
-- The last message a member read in a conversation, and when it was written: what came after it
-- is unread. Its time is kept beside its id, so the mark still holds once that message is
-- deleted. Both null for a member who has read nothing yet.
ALTER TABLE conversation_members ADD COLUMN read_up_to TEXT;
ALTER TABLE conversation_members ADD COLUMN read_up_to_at INTEGER;
