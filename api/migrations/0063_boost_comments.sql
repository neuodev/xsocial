-- Each advocate's comment on one of a publication's LinkedIn posts (docs/advocacy.md, §5;
-- src/boosts/comments.rs): written on the draft, before it goes out, by the agent or by hand,
-- then approved by a member; scheduling makes each approved one a part of its boost. One per
-- advocate and post (`channel`, the post's account). A publication is Publora's or ours, so none
-- refers to one: deleting a publication removes its comments (src/publications.rs).
--
-- No CHECK (AGENTS.md): src/boosts/comments.rs keeps `text` within LinkedIn's 1,250 characters
-- (core's `MAX_COMMENT_CHARS`), and `approved_at` and `approved_by` set together.
CREATE TABLE boost_comments (
    id TEXT PRIMARY KEY,
    org_id TEXT NOT NULL REFERENCES orgs (id) ON DELETE CASCADE,
    -- The publication, and the channel whose post it goes on: "linkedin-Tz9W5i6ZYG".
    publication_id TEXT NOT NULL,
    channel TEXT NOT NULL,
    advocate_id TEXT NOT NULL REFERENCES advocates (id) ON DELETE CASCADE,
    text TEXT NOT NULL,
    -- The post's text it was written for: the post changed since, it shows "The post changed".
    post_text TEXT NOT NULL,
    -- When a member approved it, and who; null while it waits to be approved.
    approved_at INTEGER,
    approved_by TEXT,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    UNIQUE (org_id, publication_id, channel, advocate_id)
) STRICT;

CREATE INDEX boost_comments_advocate ON boost_comments (advocate_id);
