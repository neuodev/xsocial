-- What a message to the agent is about, beside its text (docs/content.md, §5): snapshots, as a
-- JSON array, of ideas of the org's and its publications as they stood then (core's
-- `messages::Attachment`). On a member's message, what they attached as context, shown as chips
-- over it and given to the agent in full; on a tool call, what the tool made or read (a post the
-- agent drafted), shown as its card. Snapshots, not links: both change after, and may be deleted,
-- while the message keeps what it was about. Each keeps its original's id only for the agent to
-- act on it; nothing is read through it. "[]" for none.
ALTER TABLE messages ADD COLUMN attachments TEXT NOT NULL DEFAULT '[]'
    CHECK (json_valid(attachments) AND json_type(attachments) = 'array');
