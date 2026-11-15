-- Boosted engagements (docs/advocacy.md, §6): an engagement is no longer only a member's on a
-- lead's activity. As its schedule (0060), it is made on a lead's activity or on one channel's
-- post of a publication, by a member or by an advocate, as the publisher records each part it
-- made (src/publisher.rs).
--
-- | on              | columns set              | by        | columns set |
-- | --------------- | ------------------------ | --------- | ----------- |
-- | a lead's activity | activity_id            | a member  | member_id   |
-- | a post          | publication_id, channel  | advocate  | advocate_id |
--
-- D1 cannot alter a `NOT NULL`, so `engagements` is made anew. Two tables reference it, and
-- dropping the old one would break both, so no key points at it while it goes:
-- - `responses` cascades from it, which would delete every response: they wait in a table with
--   no key (`responses_kept`) while `engagements` is made anew, then are made anew themselves;
-- - a done schedule names its engagement (`schedules.engagement_id`), which would refuse the
--   drop: each link waits in `schedule_links_kept`, cleared, and is put back on the new table.
--
-- No CHECK (AGENTS.md), each rule the code's now:
-- - a part, a reaction, a source: core's enums (`xsocial_core::engagements::Part`, `Reaction`,
--   `Source`); a reaction's kind and a comment's text there exactly then: its `Content`;
-- - a comment's text, a URN, a responder's name or profile never blank: the routes and the
--   import trim them, a blank one none or refused (src/engagements.rs, core's `imports`);
-- - a schedule's repost or comment keeps the URN Publora answered (src/publisher.rs);
-- - a reaction alone taken back (`undone_at`): the model's `undo_reaction`;
-- - one target and one maker: the model's, as for schedules (models/engagements.rs).

CREATE TABLE engagements_next (
    id TEXT PRIMARY KEY,
    org_id TEXT NOT NULL,
    -- The member whose LinkedIn account made it, on a lead's activity; null for an advocate's.
    member_id TEXT REFERENCES users (id),
    -- The advocate whose account made it, on a post; null for a member's. Going with them, as
    -- their schedules do.
    advocate_id TEXT REFERENCES advocates (id) ON DELETE CASCADE,
    -- The lead's activity it was made on; null for one on a post.
    activity_id TEXT,
    -- The publication (Publora's post group id) and the channel whose post it was made on;
    -- both null for one on a lead's activity.
    publication_id TEXT,
    channel TEXT,
    -- `reaction`, `repost` or `comment`.
    part TEXT NOT NULL,
    reaction TEXT,
    text TEXT,
    -- The post or comment it made on LinkedIn, when known: always for a repost or comment made
    -- through Publora, which returns it; by hand, when the extension saw it in LinkedIn's answer.
    linkedin_urn TEXT,
    -- `schedule`, `extension`, `claude` or `manual`.
    source TEXT NOT NULL,
    -- When it was done on LinkedIn.
    made_at INTEGER NOT NULL,
    -- When a reaction was taken back on LinkedIn; a later reaction is an engagement of its own.
    undone_at INTEGER,
    created_at INTEGER NOT NULL,
    UNIQUE (org_id, id),
    -- One on a post has no activity: SQLite checks no key with a null column.
    FOREIGN KEY (org_id, activity_id) REFERENCES activities (org_id, id) ON DELETE CASCADE
) STRICT;

INSERT INTO engagements_next
    (id, org_id, member_id, activity_id, part, reaction, text, linkedin_urn, source, made_at,
     undone_at, created_at)
SELECT id, org_id, member_id, activity_id, part, reaction, text, linkedin_urn, source, made_at,
       undone_at, created_at
FROM engagements;

-- The responses, kept aside with no key, then dropped: nothing cascades from them.
CREATE TABLE responses_kept AS SELECT * FROM responses;
DROP TABLE responses;

-- Each done schedule's engagement, kept aside, then cleared: no schedule names one as it goes.
CREATE TABLE schedule_links_kept AS
SELECT id, engagement_id FROM schedules WHERE engagement_id IS NOT NULL;
UPDATE schedules SET engagement_id = NULL WHERE engagement_id IS NOT NULL;

DROP TABLE engagements;
ALTER TABLE engagements_next RENAME TO engagements;

-- Each schedule names its engagement again, on the table made anew, its key checked.
UPDATE schedules
SET engagement_id = (
    SELECT schedule_links_kept.engagement_id FROM schedule_links_kept
    WHERE schedule_links_kept.id = schedules.id)
WHERE id IN (SELECT id FROM schedule_links_kept);
DROP TABLE schedule_links_kept;

-- What someone did in answer to a member's comment: reacted to it, or replied to it, as a
-- LinkedIn notification told it (0006); its key on the engagements made anew.
CREATE TABLE responses (
    id TEXT PRIMARY KEY,
    org_id TEXT NOT NULL,
    engagement_id TEXT NOT NULL,
    -- `reaction` or `reply`.
    part TEXT NOT NULL,
    -- How they reacted; null when the notification does not say.
    reaction TEXT,
    -- A reply's text and its comment on LinkedIn; null for a reaction.
    text TEXT,
    linkedin_urn TEXT,
    by_name TEXT NOT NULL,
    -- Their profile, as a lead's is written (`canonical_url`); null when none is linked.
    by_url TEXT,
    -- About when it was made, as the notification tells it ("12m", "1d"), in milliseconds.
    made_at INTEGER NOT NULL,
    created_at INTEGER NOT NULL,
    FOREIGN KEY (org_id, engagement_id) REFERENCES engagements (org_id, id) ON DELETE CASCADE
) STRICT;

INSERT INTO responses
    (id, org_id, engagement_id, part, reaction, text, linkedin_urn, by_name, by_url, made_at,
     created_at)
SELECT id, org_id, engagement_id, part, reaction, text, linkedin_urn, by_name, by_url, made_at,
       created_at
FROM responses_kept;

DROP TABLE responses_kept;

-- A member's engagements on an activity, in the order they were made.
CREATE INDEX engagements_activity ON engagements (activity_id, member_id, made_at);
-- A member's comments, to find one by its URN.
CREATE INDEX engagements_member ON engagements (org_id, member_id, part);
-- A publication's engagements, by channel and advocate.
CREATE INDEX engagements_publication ON engagements (org_id, publication_id, channel, advocate_id);
-- LinkedIn keeps one reaction per person on a post, and a post is reposted once: so does this,
-- per member on an activity, per advocate on a post, however many requests record them at once.
CREATE UNIQUE INDEX engagements_reaction ON engagements (activity_id, member_id)
    WHERE part = 'reaction' AND undone_at IS NULL AND activity_id IS NOT NULL;
CREATE UNIQUE INDEX engagements_repost ON engagements (activity_id, member_id)
    WHERE part = 'repost' AND activity_id IS NOT NULL;
CREATE UNIQUE INDEX engagements_boost_reaction ON engagements (publication_id, channel, advocate_id)
    WHERE part = 'reaction' AND undone_at IS NULL AND publication_id IS NOT NULL;
CREATE UNIQUE INDEX engagements_boost_repost ON engagements (publication_id, channel, advocate_id)
    WHERE part = 'repost' AND publication_id IS NOT NULL;

-- A reply once per comment it is on LinkedIn; a reaction once per person.
CREATE UNIQUE INDEX responses_reply ON responses (engagement_id, linkedin_urn)
    WHERE part = 'reply';
CREATE UNIQUE INDEX responses_reaction ON responses (engagement_id, coalesce(by_url, by_name))
    WHERE part = 'reaction';
