-- Engagements: what a member did on LinkedIn on a lead's post or comment, and what people did in
-- answer (docs/cloud.md: each member owns their engagements and the responses to them, made on
-- their own LinkedIn account). The desktop's tables of the same names, each with its org and its
-- member. Schedules, what the app is to send, come with the publisher.

-- A reaction, a repost or a comment (a reply is a comment too), whoever made it known.
CREATE TABLE engagements (
    id TEXT PRIMARY KEY,
    org_id TEXT NOT NULL,
    -- The member whose LinkedIn account made it.
    member_id TEXT NOT NULL REFERENCES users (id),
    activity_id TEXT NOT NULL,
    part TEXT NOT NULL CHECK (part IN ('reaction', 'repost', 'comment')),
    reaction TEXT CHECK (reaction IN ('like', 'celebrate', 'support', 'love', 'insightful', 'funny')),
    text TEXT CHECK (length(text) > 0),
    -- The post or comment it made on LinkedIn, when known: always for a repost or comment made
    -- through Publora, which returns it; by hand, when the extension saw it in LinkedIn's answer.
    linkedin_urn TEXT CHECK (length(linkedin_urn) > 0),
    source TEXT NOT NULL CHECK (source IN ('schedule', 'extension', 'claude', 'manual')),
    -- When it was done on LinkedIn.
    made_at INTEGER NOT NULL,
    -- When a reaction was taken back on LinkedIn; a later reaction is an engagement of its own.
    undone_at INTEGER CHECK (undone_at IS NULL OR part = 'reaction'),
    created_at INTEGER NOT NULL,
    CHECK ((part = 'reaction') = (reaction IS NOT NULL)),
    CHECK ((part = 'comment') = (text IS NOT NULL)),
    CHECK (source <> 'schedule' OR part = 'reaction' OR linkedin_urn IS NOT NULL),
    UNIQUE (org_id, id),
    FOREIGN KEY (org_id, activity_id) REFERENCES activities (org_id, id) ON DELETE CASCADE
) STRICT;

-- A member's engagements on an activity, in the order they were made.
CREATE INDEX engagements_activity ON engagements (activity_id, member_id, made_at);
-- A member's comments, to find one by its URN.
CREATE INDEX engagements_member ON engagements (org_id, member_id, part);
-- LinkedIn keeps one reaction per person on a post, and a post is reposted once: so does this,
-- per member, however many requests record them at once.
CREATE UNIQUE INDEX engagements_reaction ON engagements (activity_id, member_id)
    WHERE part = 'reaction' AND undone_at IS NULL;
CREATE UNIQUE INDEX engagements_repost ON engagements (activity_id, member_id)
    WHERE part = 'repost';

-- What someone did in answer to a member's comment: reacted to it, or replied to it, as a
-- LinkedIn notification told it.
CREATE TABLE responses (
    id TEXT PRIMARY KEY,
    org_id TEXT NOT NULL,
    engagement_id TEXT NOT NULL,
    part TEXT NOT NULL CHECK (part IN ('reaction', 'reply')),
    -- How they reacted; null when the notification does not say.
    reaction TEXT CHECK (reaction IN ('like', 'celebrate', 'support', 'love', 'insightful', 'funny')),
    text TEXT CHECK (length(text) > 0),
    linkedin_urn TEXT CHECK (length(linkedin_urn) > 0),
    by_name TEXT NOT NULL CHECK (length(by_name) > 0),
    -- Their profile, as a lead's is written (`canonical_url`); null when none is linked.
    by_url TEXT CHECK (length(by_url) > 0),
    -- About when it was made, as the notification tells it ("12m", "1d"), in milliseconds.
    made_at INTEGER NOT NULL,
    created_at INTEGER NOT NULL,
    CHECK (part = 'reaction' OR reaction IS NULL),
    CHECK ((part = 'reply') = (text IS NOT NULL)),
    CHECK ((part = 'reply') = (linkedin_urn IS NOT NULL)),
    FOREIGN KEY (org_id, engagement_id) REFERENCES engagements (org_id, id) ON DELETE CASCADE
) STRICT;

-- A reply once per comment it is on LinkedIn; a reaction once per person.
CREATE UNIQUE INDEX responses_reply ON responses (engagement_id, linkedin_urn)
    WHERE part = 'reply';
CREATE UNIQUE INDEX responses_reaction ON responses (engagement_id, coalesce(by_url, by_name))
    WHERE part = 'reaction';
