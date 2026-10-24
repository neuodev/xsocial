-- Whose each of the org's channels is (docs/content.md, §4.4): the org's own (its page), or one
-- member's (their own account, which they post on for the org: employee advocacy). Publora keeps
-- the channels and knows no owner, so the API keeps it here, by the channel's Publora id; a
-- channel with no row is nobody's yet. Its owner decides whose voice is written in on it: the
-- org's strategy, or that member's on top of it (docs/strategy.md, §6). A member leaving the org
-- takes their rows with them; a channel removed from Publora leaves its row behind, unread.
CREATE TABLE channel_owners (
    org_id TEXT NOT NULL REFERENCES orgs (id) ON DELETE CASCADE,
    -- The channel, as Publora names it: "linkedin-Tz9W5i6ZYG".
    channel TEXT NOT NULL CHECK (length(channel) BETWEEN 1 AND 200),
    -- The member it is; null for the org's own.
    member_id TEXT,
    -- Who set it, and when.
    set_by TEXT NOT NULL,
    set_at INTEGER NOT NULL,
    PRIMARY KEY (org_id, channel),
    FOREIGN KEY (org_id, member_id) REFERENCES members (org_id, user_id) ON DELETE CASCADE
) STRICT;
